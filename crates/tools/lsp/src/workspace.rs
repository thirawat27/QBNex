//! The source files of the workspace folders: symbol search over all of them, and
//! which program an included file belongs to.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use lsp_types as lt;

use crate::analysis::{Symbol, SymbolKind};
use crate::{Doc, Key, MAX_SOURCE, Occurrence, Server, Stamp, path_to_uri, symbol_kind, uri_key, uri_to_path};

/// Most source files read, and folders looked into, below the workspace folders: a
/// home folder opened as a workspace must not keep the server busy for minutes.
const MAX_FILES: usize = 5000;
const MAX_FOLDERS: usize = 20_000;
/// Most symbols one search gives back; the editor asks again as more is typed.
const MAX_SYMBOLS: usize = 2000;
/// How long the list of files is trusted (as the include checks are).
const LIST_FRESH: Duration = Duration::from_secs(2);

/// A symbol the workspace search shows.
struct Entry {
    name: String,
    kind: SymbolKind,
    /// the TYPE or CLASS a member is in
    container: Option<String>,
    range: lt::Range,
}

/// What is kept of a file: its whole analysis is many times larger.
pub(crate) struct Facts {
    uri: String,
    includes: Vec<String>,
    entries: Vec<Entry>,
}

impl Facts {
    fn new(doc: &Doc) -> Facts {
        let mut entries = Vec::new();
        for s in &doc.analysis.symbols {
            // (a member's own name says little: `Add` of which class?)
            let entry = |s: &Symbol, container| Entry { name: s.name.clone(), kind: s.kind, container, range: doc.range(&s.name_range) };
            if matches!(s.kind, SymbolKind::Sub | SymbolKind::Function | SymbolKind::Type | SymbolKind::Class | SymbolKind::Const) {
                entries.push(entry(s, None));
            }
            entries.extend(s.children.iter().filter(|m| m.kind == SymbolKind::Method).map(|m| entry(m, Some(s.name.clone()))));
        }
        Facts { uri: doc.uri.clone(), includes: doc.analysis.includes.iter().map(|(p, _)| p.clone()).collect(), entries }
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    /// the files found, and when
    list: Option<(Instant, Rc<Vec<PathBuf>>)>,
    facts: HashMap<String, (Stamp, Rc<Facts>)>,
}

/// A name under the cursor with everything it means, in every program it is part of.
pub(crate) struct Everywhere {
    pub name: String,
    pub range: Range<usize>,
    pub member: bool,
    pub is_line: bool,
    pub keys: Vec<Key>,
    /// The file with its includes, then each program of the workspace to look in.
    pub sets: Vec<Vec<Rc<Doc>>>,
}

fn is_source(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["bas", "bi", "bm"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The source files below `roots`. Hidden folders, `node_modules` and links are left out.
fn list_sources(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut folders: std::collections::VecDeque<PathBuf> = roots.iter().cloned().collect();
    let mut looked = 0;
    while let Some(dir) = folders.pop_front() {
        looked += 1;
        if looked > MAX_FOLDERS || out.len() >= MAX_FILES {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut names: Vec<_> = entries.filter_map(Result::ok).collect();
        names.sort_by_key(std::fs::DirEntry::file_name);
        for e in names {
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name();
            if kind.is_dir() && !name.to_string_lossy().starts_with('.') && name != "node_modules" {
                folders.push_back(e.path());
            } else if kind.is_file() && is_source(&e.path()) {
                out.push(e.path());
            }
        }
    }
    out.truncate(MAX_FILES);
    out
}

impl Server {
    /// What every source file of the workspace holds, open documents as they are in the
    /// editor (also those outside the workspace folders).
    fn workspace_facts(&self) -> Vec<Rc<Facts>> {
        let mut cache = self.workspace.borrow_mut();
        let list = match &cache.list {
            Some((at, list)) if at.elapsed() < LIST_FRESH => list.clone(),
            _ => {
                let list = Rc::new(list_sources(&self.roots));
                cache.list = Some((Instant::now(), list.clone()));
                list
            }
        };
        let mut out: Vec<Rc<Facts>> = self.docs.values().map(|d| Rc::new(Facts::new(d))).collect();
        out.sort_by(|a, b| a.uri.cmp(&b.uri));
        let mut known = HashMap::new();
        for path in list.iter() {
            let uri = path_to_uri(path);
            let key = uri_key(&uri);
            if self.docs.contains_key(&key) || known.contains_key(&key) {
                continue;
            }
            let Some(stamp) = std::fs::metadata(path).ok().and_then(|m| Some((m.modified().ok()?, m.len()))) else { continue };
            let facts = match cache.facts.remove(&key) {
                Some((s, f)) if s == stamp => f,
                _ if stamp.1 > MAX_SOURCE => continue,
                _ => {
                    let Ok(bytes) = std::fs::read(path) else { continue };
                    Rc::new(Facts::new(&Doc::new(uri, &qb_syntax::encoding::decode(&bytes).0)))
                }
            };
            out.push(facts.clone());
            known.insert(key, (stamp, facts));
        }
        // (what is left in the old table are files that are gone)
        cache.facts = known;
        out
    }

    /// The SUBs, FUNCTIONs, TYPEs, CLASSes with their methods and CONSTs of the workspace
    /// whose names have the letters of `query` in that order.
    pub fn workspace_symbols(&self, query: &str) -> Vec<lt::WorkspaceSymbol> {
        let want: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
        let mut out = Vec::new();
        for f in self.workspace_facts() {
            let Ok(uri) = f.uri.parse::<lt::Uri>() else { continue };
            let file = uri_to_path(&f.uri).and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
            for e in &f.entries {
                let mut letters = e.name.chars().flat_map(char::to_lowercase);
                if !want.iter().all(|w| letters.any(|c| c == *w)) {
                    continue;
                }
                out.push(lt::WorkspaceSymbol {
                    name: e.name.clone(),
                    kind: symbol_kind(e.kind),
                    tags: None,
                    container_name: e.container.clone().or_else(|| file.clone()),
                    location: lt::OneOf::Left(lt::Location { uri: uri.clone(), range: e.range }),
                    data: None,
                });
                if out.len() == MAX_SYMBOLS {
                    return out;
                }
            }
        }
        out
    }

    /// The programs of the workspace that are made of several files: the URI of each
    /// main file (one that no other includes) and the keys of all its files.
    pub(crate) fn programs(&self) -> Vec<(String, HashSet<String>)> {
        let facts = self.workspace_facts();
        let by_key: HashMap<String, &Rc<Facts>> = facts.iter().map(|f| (uri_key(&f.uri), f)).collect();
        let mut programs = Vec::new();
        let mut included = HashSet::new();
        for f in facts.iter().filter(|f| !f.includes.is_empty()) {
            let main = uri_to_path(&f.uri).and_then(|p| p.parent().map(Path::to_path_buf));
            let mut files = HashSet::from([uri_key(&f.uri)]);
            let mut next = vec![f.uri.clone()];
            while let Some(uri) = next.pop() {
                let path = uri_to_path(&uri);
                let outside;
                let includes = match by_key.get(&uri_key(&uri)) {
                    Some(f) => &f.includes,
                    None => {
                        outside = self.load(&uri).map(|d| d.analysis.includes.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>()).unwrap_or_default();
                        &outside
                    }
                };
                for inc in includes {
                    if let Some(u) = self.resolve_include_from(path.as_deref(), main.as_deref(), inc)
                        && files.insert(uri_key(&u))
                    {
                        next.push(u);
                    }
                }
            }
            included.extend(files.iter().filter(|k| **k != uri_key(&f.uri)).cloned());
            programs.push((f.uri.clone(), files));
        }
        programs.retain(|(uri, _)| !included.contains(&uri_key(uri)));
        programs
    }

    /// What the cursor is on, looked up in every program its file is part of: the file
    /// alone does not know what the program that includes it declares, nor who uses what
    /// it declares itself.
    pub(crate) fn everywhere(&self, uri: &str, pos: lt::Position) -> Option<Everywhere> {
        let doc = self.load(uri)?;
        let (name, range, member, is_line, _) = Self::target(&doc, pos)?;
        let own = self.file_set(uri);
        let mean = |files: &[Rc<Doc>]| self.meaning(files, (&doc, doc.analysis.procedure_at(range.start, false)), &name, &range, member, is_line);
        let mut keys = mean(&own);
        let mut sets = vec![own];
        let local = |k: &Key| matches!(k, Key::Def(file, at) if *file == uri_key(&doc.uri) && doc.analysis.symbols.iter().any(|s| s.name_range.start == *at && s.scope.is_some()));
        if !is_line && !keys.iter().all(local) {
            let mut programs = self.programs();
            // the programs with the file, then those with the file that declares the name
            let mut wanted = HashSet::from([uri_key(uri)]);
            for _ in 0..2 {
                let (take, rest): (Vec<_>, Vec<_>) = programs.into_iter().partition(|(_, files)| !files.is_disjoint(&wanted));
                programs = rest;
                for (main, files) in take {
                    if uri_key(&main) == uri_key(uri) {
                        continue;
                    }
                    let set = self.file_set(&main);
                    if files.contains(&uri_key(uri)) {
                        keys.extend(mean(&set));
                    }
                    sets.push(set);
                }
                // a definition says more than that nothing declares the name
                if keys.iter().any(|k| matches!(k, Key::Def(..))) {
                    keys.retain(|k| matches!(k, Key::Def(..)));
                }
                wanted = keys.iter().filter_map(|k| if let Key::Def(file, _) = k { Some(file.clone()) } else { None }).collect();
            }
        }
        Some(Everywhere { name, range, member, is_line, keys, sets })
    }

    /// Every occurrence of what was found, once each.
    pub(crate) fn all_occurrences(&self, e: &Everywhere) -> Vec<Occurrence> {
        let mut seen = HashSet::new();
        e.sets
            .iter()
            .flat_map(|files| self.occurrences(files, &e.keys, &e.name, e.is_line, None))
            .filter(|o| seen.insert((uri_key(&o.doc.uri), o.range.start)))
            .collect()
    }
}
