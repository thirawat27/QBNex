//! Navigation helpers: highlighting the uses of a name, workspace symbol
//! search, call counts over SUBs and FUNCTIONs (code lenses), and the hint
//! that a procedure is never called.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use lsp_types as lt;
use qb_syntax::{BlockKind, Node, NodeKind};

use crate::analysis::{Symbol, SymbolKind, base_name};
use crate::{Doc, Server, path_to_uri, same_doc, segments};

/// Most files the workspace symbol search reads from disk.
const MAX_WORKSPACE_FILES: usize = 3000;
/// Most results of one workspace symbol search.
const MAX_WORKSPACE_SYMBOLS: usize = 500;

/// Whether every character of `query` appears in `name` in order (any case).
fn fuzzy(name: &str, query: &str) -> bool {
    let mut it = name.chars().flat_map(char::to_lowercase);
    query.chars().flat_map(char::to_lowercase).all(|q| it.any(|c| c == q))
}

/// The `.bas`, `.bi` and `.bm` files under `dir` (hidden folders, `target`
/// and `node_modules` skipped), up to `limit`.
fn source_files(dir: &Path, out: &mut Vec<PathBuf>, limit: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if out.len() >= limit {
            return;
        }
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if !name.starts_with('.') && name != "target" && name != "node_modules" {
                source_files(&p, out, limit);
            }
        } else if ft.is_file() && (name.ends_with(".bas") || name.ends_with(".bi") || name.ends_with(".bm")) {
            out.push(p);
        }
    }
}

/// Byte ranges of the `DECLARE LIBRARY` blocks under `node`: their SUBs and
/// FUNCTIONs are external, not the program's.
fn library_blocks(doc: &Doc, node: &Node, out: &mut Vec<Range<usize>>) {
    for child in node.child_nodes() {
        if child.kind == NodeKind::Block(BlockKind::DeclareLibrary) {
            out.push(child.range(&doc.parse.tokens));
        } else {
            library_blocks(doc, child, out);
        }
    }
}

/// Whether the line holding `offset` is a `DECLARE` statement.
fn on_declare_line(doc: &Doc, offset: usize) -> bool {
    let text = &doc.parse.text;
    let start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line = text[start..].trim_start();
    line.len() >= 8 && line[..8].eq_ignore_ascii_case("DECLARE ")
}

impl Server {
    /// `textDocument/documentHighlight`: the uses of the name under the cursor in this file.
    pub fn highlights(&self, uri: &str, pos: lt::Position) -> Vec<lt::DocumentHighlight> {
        let Some(doc) = self.load(uri) else { return vec![] };
        let Ok(plan) = self.rename_plan(uri, pos, false) else { return vec![] };
        let defs: Vec<Range<usize>> = doc.analysis.symbols.iter().flat_map(|s| std::iter::once(s).chain(&s.children)).map(|s| s.name_range.clone()).collect();
        plan.uses
            .iter()
            .filter(|(d, _)| same_doc(d, &doc))
            .map(|(_, r)| lt::DocumentHighlight {
                range: doc.range(r),
                kind: Some(if defs.iter().any(|d| d.start == r.start) { lt::DocumentHighlightKind::WRITE } else { lt::DocumentHighlightKind::READ }),
            })
            .collect()
    }

    /// `workspace/symbol`: SUBs, FUNCTIONs, TYPEs and their fields, CONSTs,
    /// labels and program-wide variables of the open files and the
    /// workspace folders' sources whose names hold the query's letters in order.
    #[allow(deprecated)]
    pub fn workspace_symbols(&self, query: &str) -> Vec<lt::SymbolInformation> {
        let mut uris: Vec<String> = self.docs.values().map(|d| d.uri.clone()).collect();
        let mut files = Vec::new();
        for root in &self.roots {
            source_files(root, &mut files, MAX_WORKSPACE_FILES);
        }
        uris.extend(files.iter().map(|p| path_to_uri(p)));
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for uri in uris {
            if !seen.insert(crate::uri_key(&uri)) {
                continue;
            }
            let Some(doc) = self.load(&uri) else { continue };
            let Ok(lt_uri) = doc.uri.parse::<lt::Uri>() else { continue };
            let mut add = |s: &Symbol, container: Option<&str>| {
                let wanted = match s.kind {
                    SymbolKind::LineNumber => false,
                    SymbolKind::Variable => s.scope.is_none(),
                    _ => true,
                };
                if wanted && fuzzy(&s.name, query) && out.len() < MAX_WORKSPACE_SYMBOLS {
                    out.push(lt::SymbolInformation {
                        name: s.name.clone(),
                        kind: match s.kind {
                            SymbolKind::Sub => lt::SymbolKind::METHOD,
                            SymbolKind::Function => lt::SymbolKind::FUNCTION,
                            SymbolKind::Type => lt::SymbolKind::STRUCT,
                            SymbolKind::Field => lt::SymbolKind::FIELD,
                            SymbolKind::Const => lt::SymbolKind::CONSTANT,
                            SymbolKind::Label | SymbolKind::LineNumber => lt::SymbolKind::KEY,
                            SymbolKind::Variable => lt::SymbolKind::VARIABLE,
                        },
                        tags: None,
                        deprecated: None,
                        location: lt::Location { uri: lt_uri.clone(), range: doc.range(&s.name_range) },
                        container_name: container.map(str::to_string),
                    });
                }
            };
            for s in &doc.analysis.symbols {
                add(s, None);
                for c in &s.children {
                    add(c, Some(&s.name));
                }
            }
        }
        out
    }

    /// Calls of a procedure: references in the file set outside its own body
    /// (a FUNCTION's result assignment and recursion are not calls) and
    /// outside `DECLARE` lines.
    fn calls_of(&self, files: &[Rc<Doc>], doc: &Doc, proc: &Symbol) -> Vec<lt::Location> {
        let base = base_name(&proc.name);
        let mut out = Vec::new();
        for d in files {
            let own = same_doc(d, doc);
            for r in d.analysis.refs.iter().filter(|r| !r.is_line_number) {
                let Some((seg, range)) = segments(&r.name, r.range.start).into_iter().next() else { continue };
                if base_name(seg) != base || (own && proc.range.contains(&range.start)) || on_declare_line(d, range.start) {
                    continue;
                }
                // a parameter or local of the same name in the procedure the use is in hides the SUB
                let hidden = d.analysis.symbols.iter().any(|s| s.kind == SymbolKind::Variable && s.scope.as_ref().is_some_and(|sc| sc.contains(&range.start)) && base_name(&s.name) == base);
                if hidden {
                    continue;
                }
                if let Some(l) = d.location(&range) {
                    out.push(l);
                }
            }
        }
        out
    }

    /// The program's own SUBs and FUNCTIONs in `doc` (not DECLARE LIBRARY ones,
    /// and not those method syntax can reach as `x.Name`).
    fn own_procedures<'a>(&self, files: &[Rc<Doc>], doc: &'a Doc) -> Vec<&'a Symbol> {
        let mut lib = Vec::new();
        library_blocks(doc, &doc.parse.root, &mut lib);
        doc.analysis
            .symbols
            .iter()
            .filter(|s| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function))
            .filter(|s| !lib.iter().any(|l| l.contains(&s.name_range.start)))
            .filter(|s| !s.name.split_once('_').is_some_and(|(ty, _)| Self::type_fields(files, ty).is_some()))
            .collect()
    }

    /// `textDocument/codeLens`: "N calls" above each SUB and FUNCTION; the
    /// lens runs the client command `qbnex.showReferences` with the places.
    pub fn code_lenses(&self, uri: &str) -> Vec<lt::CodeLens> {
        let Some(doc) = self.load(uri) else { return vec![] };
        let files = self.file_set(uri);
        let Ok(lt_uri) = doc.uri.parse::<lt::Uri>() else { return vec![] };
        self.own_procedures(&files, &doc)
            .into_iter()
            .map(|p| {
                let calls = self.calls_of(&files, &doc, p);
                let range = doc.range(&p.name_range);
                let title = match calls.len() {
                    0 => "no calls".to_string(),
                    1 => "1 call".to_string(),
                    n => format!("{n} calls"),
                };
                lt::CodeLens {
                    range,
                    command: Some(lt::Command {
                        title,
                        command: "qbnex.showReferences".into(),
                        arguments: Some(vec![
                            serde_json::json!(lt_uri.as_str()),
                            serde_json::to_value(range.start).unwrap_or_default(),
                            serde_json::to_value(&calls).unwrap_or_default(),
                        ]),
                    }),
                    data: None,
                }
            })
            .collect()
    }

    /// Hints (shown faded) for SUBs and FUNCTIONs of a `.bas` file that nothing
    /// in it or its includes calls. An include file (`.bi`, `.bm`) is left
    /// alone: the program that includes it may call them.
    pub(crate) fn unused_procedures(&self, doc: &Doc) -> Vec<lt::Diagnostic> {
        let is_bas = doc.path.as_deref().and_then(Path::extension).is_some_and(|e| e.eq_ignore_ascii_case("bas"));
        if !is_bas {
            return vec![];
        }
        let files = self.file_set(&doc.uri);
        self.own_procedures(&files, doc)
            .into_iter()
            .filter(|p| self.calls_of(&files, doc, p).is_empty())
            .map(|p| lt::Diagnostic {
                range: doc.range(&p.name_range),
                severity: Some(lt::DiagnosticSeverity::HINT),
                source: Some("qb".into()),
                message: format!("{} {} is never called", if p.kind == SymbolKind::Sub { "SUB" } else { "FUNCTION" }, p.name),
                tags: Some(vec![lt::DiagnosticTag::UNNECESSARY]),
                ..Default::default()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(text: &str) -> (Server, String) {
        let mut s = Server::new();
        let uri = "file:///t/nav.bas".to_string();
        s.docs.insert(crate::uri_key(&uri), Rc::new(Doc::new(uri.clone(), text)));
        (s, uri)
    }

    #[test]
    fn calls_unused_and_lenses() {
        let src = "DECLARE SUB Used ()\nDECLARE LIBRARY\n    SUB ext (BYVAL n AS LONG)\nEND DECLARE\nUsed\nCALL Used\nSUB Used\nEND SUB\nSUB Lonely\nLonely\nEND SUB\nFUNCTION Twice (n)\nTwice = n * 2\nEND FUNCTION\nPRINT Twice(2)\n";
        let (s, uri) = server(src);
        let doc = s.load(&uri).unwrap();
        let unused: Vec<String> = s.unused_procedures(&doc).into_iter().map(|d| d.message).collect();
        assert_eq!(unused, vec!["SUB Lonely is never called"]);
        let lenses: Vec<String> = s.code_lenses(&uri).into_iter().map(|l| l.command.unwrap().title).collect();
        assert_eq!(lenses, vec!["2 calls", "no calls", "1 call"]);
    }

    #[test]
    fn include_files_get_no_unused_hints() {
        let mut s = Server::new();
        let uri = "file:///t/lib.bi".to_string();
        s.docs.insert(crate::uri_key(&uri), Rc::new(Doc::new(uri.clone(), "SUB helper\nEND SUB\n")));
        let doc = s.load(&uri).unwrap();
        assert!(s.unused_procedures(&doc).is_empty());
    }

    #[test]
    fn highlights_follow_scopes() {
        let src = "n = 1\nSUB s (n)\nPRINT n\nEND SUB\nPRINT n\n";
        let (s, uri) = server(src);
        let lines: Vec<(u32, bool)> = s
            .highlights(&uri, lt::Position { line: 1, character: 7 })
            .into_iter()
            .map(|h| (h.range.start.line, h.kind == Some(lt::DocumentHighlightKind::WRITE)))
            .collect();
        assert_eq!(lines, vec![(1, true), (2, false)]);
    }

    #[test]
    fn workspace_symbols_match_letters_in_order() {
        let (s, _) = server("TYPE Player\nscore AS LONG\nEND TYPE\nSUB DrawPlayer\nEND SUB\nCONST MAXP = 4\nSUB s (local)\nEND SUB\n");
        let names: Vec<(String, Option<String>)> = s.workspace_symbols("dpl").into_iter().map(|x| (x.name, x.container_name)).collect();
        assert_eq!(names, vec![("DrawPlayer".to_string(), None)]);
        let all: Vec<String> = s.workspace_symbols("").into_iter().map(|x| x.name).collect();
        assert!(all.contains(&"score".to_string()) && all.contains(&"MAXP".to_string()) && !all.contains(&"local".to_string()), "{all:?}");
    }
}
