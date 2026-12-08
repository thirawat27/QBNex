//! Rename (F2): every use of a name in the file and its `$INCLUDE`s, with
//! the scope rules of the rest of the server. A parameter or local changes
//! only inside its procedure; a program-wide name skips procedures where a
//! local of the same name hides it. Each use keeps its own type suffix.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use lsp_types as lt;
use qb_syntax::{TokenKind, keywords};

use crate::analysis::{SymbolKind, base_name, word_at};
use crate::{Doc, Server, bare_name, same_doc, segments, uri_key};

/// Start of every error a refused rename answers with; the editor shows the text.
pub(crate) const REFUSED: &str = "cannot rename: ";

fn refuse<T>(why: impl std::fmt::Display) -> Result<T, String> {
    Err(format!("{REFUSED}{why}"))
}

/// Where the uses of the renamed name are.
enum Area {
    /// Inside this byte range of one file (a procedure's parameter or local).
    In(Rc<Doc>, Range<usize>),
    /// The main module of one file: outside every SUB and FUNCTION (an
    /// undeclared variable there).
    MainModule(Rc<Doc>),
    /// Every file of the set, except procedures with a local of the same name.
    Program,
}

/// What a rename would change: the name under the cursor and every use.
pub(crate) struct Plan {
    /// The name at the cursor without its suffix, and its range.
    pub at: Range<usize>,
    pub word: String,
    /// Byte ranges (suffix left out) of every use, per file.
    pub uses: Vec<(Rc<Doc>, Range<usize>)>,
}

/// A new name the program can use: a letter, then letters, digits and `_`,
/// not a keyword. A type suffix is left to each use.
fn check_new_name(new: &str) -> Result<(), String> {
    let new = new.trim();
    if new.ends_with(['%', '&', '!', '#', '$', '~', '`']) {
        return refuse("write the new name without a type suffix (each use keeps its own)");
    }
    let mut chars = new.chars();
    let starts = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    if !starts || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return refuse(format!("`{new}` is not a name (a letter, then letters, digits or _)"));
    }
    if keywords::is_keyword(new) {
        return refuse(format!("`{new}` is a keyword"));
    }
    Ok(())
}

/// Whether the token starting at `start` comes right after `).`, as `x` in `a(1).x`.
fn after_index(doc: &Doc, start: usize) -> bool {
    let toks = &doc.parse.tokens;
    let i = toks.partition_point(|t| (t.start as usize) < start);
    i >= 2 && toks[i - 1].kind == TokenKind::Dot && toks[i - 2].kind == TokenKind::RParen
}

/// Whether `range` is the name of a TYPE field's declaration.
fn is_field_decl(doc: &Doc, range: &Range<usize>) -> bool {
    doc.analysis.symbols.iter().any(|s| s.children.iter().any(|c| c.name_range == *range))
}

/// Type suffix of a name (`$` of `a$`), empty when it has none.
fn suffix(name: &str) -> &str {
    &name[bare_name(name).len()..]
}

impl Server {
    /// The uses a rename at `pos` would change, or why it cannot be done.
    /// `for_rename` false (highlighting) keeps the uses of a name that a
    /// rename would refuse only because it could miss some (method syntax, a
    /// field more than one TYPE has).
    pub(crate) fn rename_plan(&self, uri: &str, pos: lt::Position, for_rename: bool) -> Result<Plan, String> {
        let Some(doc) = self.load(uri) else { return refuse("the file is not open") };
        let off = doc.offset(pos);
        let Some((kind, word, range, member)) = word_at(&doc.parse, off) else {
            return refuse("put the cursor on a name");
        };
        match kind {
            TokenKind::Ident | TokenKind::Label => {}
            TokenKind::Keyword => return refuse(format!("`{word}` is a keyword")),
            _ => return refuse("put the cursor on a name (line numbers are renumbered, not renamed)"),
        }
        let files = self.file_set(uri);
        let at = (doc.as_ref(), off);
        if for_rename && member && self.method_of(&files, &Self::chain_at(&doc, pos).0, at).is_some() {
            return refuse(format!("`.{word}` calls a procedure through method syntax; rename the SUB or FUNCTION itself"));
        }
        let defs = self.definitions_of(&files, &word, member, false, at);
        let base = base_name(&word);
        let area = if defs.is_empty() {
            if member {
                return refuse(format!("`{word}` is not a field of a TYPE in this program"));
            }
            if qb_syntax::library::lookup(&word).is_some() || keywords::lookup(&word).is_some() {
                return refuse(format!("`{word}` is built in or comes from the standard library"));
            }
            // An undeclared variable belongs to the procedure it is used in, or to the main module.
            match doc.analysis.symbols.iter().find(|s| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function) && s.range.contains(&off)) {
                Some(p) => Area::In(doc.clone(), p.range.clone()),
                None => Area::MainModule(doc.clone()),
            }
        } else if let Some(scope) = defs.iter().find_map(|(_, s)| s.scope.clone()) {
            Area::In(doc.clone(), scope)
        } else {
            let fields: HashSet<_> = defs.iter().filter(|(_, s)| s.kind == SymbolKind::Field).map(|(d, s)| (uri_key(&d.uri), s.name_range.start)).collect();
            if for_rename && fields.len() > 1 {
                return refuse(format!("more than one TYPE has a field `{word}`; rename it by hand"));
            }
            for (_, s) in defs.iter().filter(|(_, s)| for_rename && matches!(s.kind, SymbolKind::Sub | SymbolKind::Function)) {
                let ty = s.name.split_once('_').map(|(t, _)| t);
                if ty.is_some_and(|ty| Self::type_fields(&files, ty).is_some()) {
                    return refuse(format!("`{}` can be called through method syntax (`x.{}`), which a rename would miss", s.name, &s.name[s.name.find('_').unwrap_or(0) + 1..]));
                }
            }
            Area::Program
        };
        let procedures = |d: &Doc| -> Vec<Range<usize>> {
            d.analysis.symbols.iter().filter(|s| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function)).map(|s| s.range.clone()).collect()
        };
        let mut uses = Vec::new();
        let mut seen = HashSet::new();
        for d in &files {
            // Where a use in this file counts.
            let inside: Box<dyn Fn(usize) -> bool> = match &area {
                Area::In(scope_doc, r) if same_doc(scope_doc, d) => {
                    let r = r.clone();
                    Box::new(move |o| r.contains(&o))
                }
                Area::MainModule(main) if same_doc(main, d) => {
                    let procs = procedures(d);
                    Box::new(move |o| !procs.iter().any(|p| p.contains(&o)))
                }
                Area::Program => {
                    let hidden: Vec<Range<usize>> = d
                        .analysis
                        .symbols
                        .iter()
                        .filter(|s| s.kind == SymbolKind::Variable && base_name(&s.name) == base)
                        .filter_map(|s| s.scope.clone())
                        .collect();
                    Box::new(move |o| !hidden.iter().any(|h| h.contains(&o)))
                }
                _ => continue,
            };
            for r in d.analysis.refs.iter().filter(|r| !r.is_line_number) {
                for (i, (seg, seg_range)) in segments(&r.name, r.range.start).into_iter().enumerate() {
                    let seg_member = i > 0 || after_index(d, r.range.start) || is_field_decl(d, &seg_range);
                    if seg_member != member || base_name(seg) != base || !inside(seg_range.start) {
                        continue;
                    }
                    // `a` is `a%` (the default type) but not `a$`.
                    let (s1, s2) = (suffix(seg), suffix(&word));
                    if !(s1.is_empty() || s2.is_empty() || s1 == s2) {
                        continue;
                    }
                    let bare = seg_range.start..seg_range.start + bare_name(seg).len();
                    if seen.insert((uri_key(&d.uri), bare.start)) {
                        uses.push((d.clone(), bare));
                    }
                }
            }
        }
        let at = range.start..range.start + bare_name(&word).len();
        if !uses.iter().any(|(d, r)| same_doc(d, &doc) && *r == at) {
            return refuse(format!("`{word}` here is not a use of a name this program defines"));
        }
        Ok(Plan { at, word: bare_name(&word).to_string(), uses })
    }

    /// `textDocument/prepareRename`: the name under the cursor, or why it cannot be renamed.
    pub fn prepare_rename(&self, uri: &str, pos: lt::Position) -> Result<lt::PrepareRenameResponse, String> {
        let plan = self.rename_plan(uri, pos, true)?;
        let doc = self.load(uri).ok_or_else(|| format!("{REFUSED}the file is not open"))?;
        Ok(lt::PrepareRenameResponse::RangeWithPlaceholder { range: doc.range(&plan.at), placeholder: plan.word })
    }

    /// `textDocument/rename`: edits for every use of the name under the cursor.
    // lsp-types keys WorkspaceEdit by its Uri, whose cached parts clippy takes for
    // mutable state; nothing changes them while the map exists.
    #[allow(clippy::mutable_key_type)]
    pub fn rename(&self, uri: &str, pos: lt::Position, new_name: &str) -> Result<lt::WorkspaceEdit, String> {
        check_new_name(new_name)?;
        let plan = self.rename_plan(uri, pos, true)?;
        let mut changes: HashMap<lt::Uri, Vec<lt::TextEdit>> = HashMap::new();
        for (d, r) in &plan.uses {
            let Ok(u) = d.uri.parse::<lt::Uri>() else { continue };
            changes.entry(u).or_default().push(lt::TextEdit { range: d.range(r), new_text: new_name.trim().to_string() });
        }
        Ok(lt::WorkspaceEdit { changes: Some(changes), ..Default::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Doc;

    fn server(text: &str) -> (Server, String) {
        let mut s = Server::new();
        let uri = "file:///t/main.bas".to_string();
        s.docs.insert(uri.clone(), Rc::new(Doc::new(uri.clone(), text)));
        (s, uri)
    }

    /// Text after renaming at the first `marker` (cursor on its first letter).
    fn renamed(text: &str, marker: &str, new: &str) -> Result<String, String> {
        let (s, uri) = server(text);
        let off = text.find(marker).unwrap();
        let doc = s.load(&uri).unwrap();
        let edit = s.rename(&uri, doc.position(off), new)?;
        let mut edits: Vec<_> = edit.changes.unwrap().into_values().flatten().collect();
        edits.sort_by_key(|e| std::cmp::Reverse((e.range.start.line, e.range.start.character)));
        let mut out = text.to_string();
        for e in edits {
            let (a, b) = (doc.offset(e.range.start), doc.offset(e.range.end));
            out.replace_range(a..b, &e.new_text);
        }
        Ok(out)
    }

    #[test]
    fn renames_a_sub_and_its_calls() {
        let src = "DECLARE SUB Greet (n$)\nGreet \"a\"\nCALL Greet(\"b\")\nSUB Greet (n$)\nPRINT n$\nEND SUB\n";
        let out = renamed(src, "Greet \"a\"", "Hello").unwrap();
        assert_eq!(out, "DECLARE SUB Hello (n$)\nHello \"a\"\nCALL Hello(\"b\")\nSUB Hello (n$)\nPRINT n$\nEND SUB\n");
    }

    #[test]
    fn a_parameter_changes_only_in_its_procedure() {
        let src = "n = 1\nSUB s (n)\nPRINT n\nEND SUB\nPRINT n\n";
        let out = renamed(src, "n)", "count").unwrap();
        assert_eq!(out, "n = 1\nSUB s (count)\nPRINT count\nEND SUB\nPRINT n\n");
    }

    #[test]
    fn a_global_skips_procedures_that_hide_it() {
        let src = "DIM SHARED total\ntotal = 1\nSUB a\ntotal = 2\nEND SUB\nSUB b (total)\nPRINT total\nEND SUB\n";
        let out = renamed(src, "total = 1", "sum").unwrap();
        assert_eq!(out, "DIM SHARED sum\nsum = 1\nSUB a\nsum = 2\nEND SUB\nSUB b (total)\nPRINT total\nEND SUB\n");
    }

    #[test]
    fn uses_keep_their_suffix() {
        let src = "count% = 1\nPRINT count\nb$ = \"x\"\n";
        let out = renamed(src, "count%", "n").unwrap();
        assert_eq!(out, "n% = 1\nPRINT n\nb$ = \"x\"\n");
    }

    #[test]
    fn an_undeclared_variable_stays_in_the_main_module() {
        let src = "x = 1\nPRINT x\nSUB s\nx = 2\nEND SUB\n";
        let out = renamed(src, "x = 1", "y").unwrap();
        assert_eq!(out, "y = 1\nPRINT y\nSUB s\nx = 2\nEND SUB\n");
    }

    #[test]
    fn fields_change_after_dots_only() {
        let src = "TYPE pt\nx AS INTEGER\nEND TYPE\nDIM p AS pt\nx = 3\np.x = 1\nPRINT p.x\n";
        let out = renamed(src, "p.x = 1", "corner").unwrap();
        // the cursor is on `p`: the variable, not the field
        assert_eq!(out, "TYPE pt\nx AS INTEGER\nEND TYPE\nDIM corner AS pt\nx = 3\ncorner.x = 1\nPRINT corner.x\n");
        let src2 = "TYPE pt\nx AS INTEGER\nEND TYPE\nDIM a(3) AS pt\nx = 3\na(1).x = 1\n";
        let (s, uri) = server(src2);
        let doc = s.load(&uri).unwrap();
        let off = src2.find(".x = 1").unwrap() + 1;
        let edit = s.rename(&uri, doc.position(off), "corner").unwrap();
        let n: usize = edit.changes.unwrap().values().map(Vec::len).sum();
        assert_eq!(n, 2, "the declaration and a(1).x, not the variable x");
    }

    #[test]
    fn labels_rename_with_their_jumps() {
        let src = "top:\nPRINT 1\nGOTO top\n";
        assert_eq!(renamed(src, "top", "again").unwrap(), "again:\nPRINT 1\nGOTO again\n");
    }

    #[test]
    fn refusals_say_why() {
        let src = "PRINT LEN(\"a\")\nx = 1\n";
        assert!(renamed(src, "PRINT", "p").unwrap_err().contains("keyword"));
        assert!(renamed(src, "x = 1", "PRINT").unwrap_err().contains("keyword"));
        assert!(renamed(src, "x = 1", "a$").unwrap_err().contains("suffix"));
        assert!(renamed(src, "x = 1", "1a").unwrap_err().contains("not a name"));
        assert!(renamed("GOTO 10\n10 PRINT\n", "10", "20").unwrap_err().starts_with(REFUSED));
    }
}
