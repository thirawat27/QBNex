//! Rename: every occurrence of a name in all programs of the workspace it is part of,
//! or the reason why the program would not mean the same afterwards.

use std::collections::HashSet;
use std::rc::Rc;

use lsp_types as lt;
use qb_syntax::keywords::is_keyword;
use qb_syntax::{TokenKind, strip_suffix};
use serde_json::json;

use crate::analysis::{GENERATED, LETTER_WORDS, Symbol, SymbolKind, base_name, constructed_class};
use crate::workspace::Everywhere;
use crate::{Doc, Key, Method, Server, segments, uri_key};

/// The longest name the compiler takes (its NAME_MAX).
const NAME_MAX: usize = 100;

type Files = [Rc<Doc>];

/// Why `name` cannot be a name of the program, by the compiler's rules.
fn invalid(name: &str) -> Option<String> {
    let letter = name.find(|c: char| c.is_ascii_alphabetic());
    let digit = name.find(|c: char| c.is_ascii_digit());
    let bad = name.is_empty()
        || name.len() > NAME_MAX
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || letter.is_none()
        || digit.is_some_and(|d| letter.is_some_and(|l| d < l))
        || name.ends_with('_')
        || (name.starts_with('_') && !name.starts_with("__"))
        || name.to_ascii_uppercase().starts_with("QBNEXLIB_");
    if bad {
        return Some(format!("\"{name}\" is not a valid name: use letters, digits and _, starting with a letter, without a type suffix"));
    }
    is_keyword(name).then(|| format!("{name} is a word of the language"))
}

/// Whether some `DEFINT A-C` or `_DEFINE A-C AS ...` of the files gives names that start
/// with `a` another type than those that start with `b`.
fn default_types_differ(files: &Files, a: char, b: char) -> bool {
    files.iter().any(|d| {
        let text = &d.parse.text;
        let mut tokens = d.parse.tokens.iter().filter(|t| t.kind != TokenKind::Whitespace).peekable();
        while let Some(t) = tokens.next() {
            let word = t.text(text).to_ascii_uppercase();
            if !LETTER_WORDS.contains(&word.as_str()) {
                continue;
            }
            let (mut has_a, mut has_b) = (false, false);
            let mut from: Option<char> = None;
            let mut range = false;
            while let Some(t) = tokens.next_if(|t| !matches!(t.kind, TokenKind::Newline | TokenKind::Colon) && !t.text(text).eq_ignore_ascii_case("AS")) {
                let s = t.text(text);
                if s == "-" {
                    range = true;
                } else if let Some(c) = s.chars().next().filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase()) {
                    let start = if range { from.unwrap_or(c) } else { c };
                    has_a |= (start..=c).contains(&a);
                    has_b |= (start..=c).contains(&b);
                    (from, range) = (Some(c), false);
                }
            }
            if has_a != has_b {
                return true;
            }
        }
        false
    })
}

/// Whether `$NOPREFIX` makes `name` the word `_name` of the language in a program of `e`.
fn is_word_without_prefix(e: &Everywhere, name: &str) -> bool {
    let no_prefix = |d: &Rc<Doc>| d.parse.tokens.iter().any(|t| t.kind == TokenKind::Metacommand && t.text(&d.parse.text).eq_ignore_ascii_case("$NOPREFIX"));
    is_keyword(&format!("_{name}")) && e.sets.iter().flatten().any(no_prefix)
}

/// A definition that is renamed: its file, itself, and the TYPE or CLASS it is in.
struct Definition {
    doc: Rc<Doc>,
    symbol: Symbol,
    owner: Option<Symbol>,
}

fn definitions(e: &Everywhere) -> Vec<Definition> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in e.sets.iter().flatten() {
        let key = uri_key(&d.uri);
        let mut add = |s: &Symbol, owner: Option<&Symbol>| {
            if e.keys.contains(&Key::Def(key.clone(), s.name_range.start)) && seen.insert((key.clone(), s.name_range.start)) {
                out.push(Definition { doc: d.clone(), symbol: s.clone(), owner: owner.cloned() });
            }
        };
        for s in &d.analysis.symbols {
            add(s, None);
            s.children.iter().for_each(|m| add(m, Some(s)));
        }
    }
    out
}

/// How a name that can be a variable is used.
#[derive(PartialEq)]
enum Use {
    /// `RUN "x"`: it starts a statement that gives it no value
    Statement,
    /// `VARPTR(x)`
    Call,
    Other,
}

fn use_of(d: &Doc, start: usize) -> Use {
    let text = &d.parse.text;
    let tokens = &d.parse.tokens;
    let i = tokens.partition_point(|t| t.end as usize <= start);
    // (`b.Show` calls a method of the variable)
    if tokens.get(i).is_none_or(|t| t.start as usize != start || t.kind != TokenKind::Ident || t.text(text).contains('.')) {
        return Use::Other;
    }
    let mut after = tokens[i + 1..].iter().filter(|t| t.kind != TokenKind::Whitespace).peekable();
    let call = after.peek().is_some_and(|t| t.kind == TokenKind::LParen);
    if call {
        let mut depth = 0;
        for t in after.by_ref() {
            depth += match t.kind {
                TokenKind::LParen => 1,
                TokenKind::RParen => -1,
                _ => 0,
            };
            if depth == 0 {
                break;
            }
        }
    }
    let gets_value = after.next().is_some_and(|t| t.kind == TokenKind::Dot || (t.kind == TokenKind::Operator && t.text(text).ends_with('=')));
    let mut before = tokens[..i].iter().rev().filter(|t| t.kind != TokenKind::Whitespace);
    let starts = before.next().is_none_or(|t| match t.kind {
        TokenKind::Newline => before.next().is_none_or(|t| t.kind != TokenKind::LineContinuation),
        TokenKind::Colon | TokenKind::Label | TokenKind::LineNumber => true,
        TokenKind::Keyword => ["THEN", "ELSE"].iter().any(|w| t.text(text).eq_ignore_ascii_case(w)),
        _ => false,
    });
    match (starts, gets_value) {
        (true, false) => Use::Statement,
        (false, _) if call => Use::Call,
        _ => Use::Other,
    }
}

fn place(d: &Doc, offset: usize) -> String {
    let file = d.path.as_deref().and_then(|p| p.file_name()).map_or_else(|| "this file".into(), |f| f.to_string_lossy().into_owned());
    format!("{file}, line {}", d.position(offset).line + 1)
}

/// The new spelling of a name: whole, and as method syntax writes it (`b.Show` for `Box_Show`).
struct NewName {
    old: String,
    whole: String,
    method: Option<String>,
}

impl Server {
    /// The name under the cursor when it can be renamed: its range without the type
    /// suffix, and its text there.
    pub fn prepare_rename(&self, uri: &str, pos: lt::Position) -> Result<lt::PrepareRenameResponse, String> {
        let e = self.renamable(uri, pos)?;
        let doc = self.load(uri).ok_or("the file cannot be read")?;
        let placeholder = strip_suffix(&e.name).to_string();
        Ok(lt::PrepareRenameResponse::RangeWithPlaceholder { range: doc.range(&(e.range.start..e.range.start + placeholder.len())), placeholder })
    }

    fn renamable(&self, uri: &str, pos: lt::Position) -> Result<Everywhere, String> {
        let doc = self.load(uri).ok_or("the file cannot be read")?;
        let (name, range, member, is_line, kind) = Self::target(&doc, pos).ok_or("there is no name here")?;
        if kind == TokenKind::Keyword {
            return Err(format!("{} is a word of the language", name.to_ascii_uppercase()));
        }
        // (the compiler keeps names with one _ in front for itself)
        if name.starts_with('_') && !name.starts_with("__") {
            return Err(format!("{name} belongs to the language"));
        }
        if is_line {
            return Err("a line number cannot be renamed".into());
        }
        if name.eq_ignore_ascii_case("ME") && !member && doc.analysis.class_at(range.start).is_some() {
            return Err("ME is the object a method is called for".into());
        }
        let e = self.everywhere(uri, pos).ok_or("there is no name here")?;
        if doc.analysis.name_ref(e.range.start).is_none() && !definitions(&e).iter().any(|d| d.symbol.name_range == e.range) {
            return Err(format!("{name} is a word of the language here"));
        }
        if !member && definitions(&e).is_empty() && is_word_without_prefix(&e, &name) {
            return Err(format!("{name} is a word of the language in a program with $NOPREFIX"));
        }
        for k in &e.keys {
            match k {
                Key::Free(_, n) if n.starts_with("AS ") => return Err(format!("the type {name} is not declared in this program")),
                Key::Library(_) => return Err(format!("{name} is a procedure of the standard library")),
                Key::Free(_, n) if e.member || n.contains('.') => return Err(format!("the type of what is before .{name} is not known")),
                _ => {}
            }
        }
        for d in definitions(&e) {
            if d.doc.analysis.is_external(&d.symbol) {
                return Err(format!("{name} is the name of a procedure in an external library"));
            }
        }
        Ok(e)
    }

    /// The edits that give the name under the cursor another name, as a `WorkspaceEdit`.
    pub fn rename(&self, uri: &str, pos: lt::Position, new: &str) -> Result<serde_json::Value, String> {
        let mut e = self.renamable(uri, pos)?;
        let new = new.trim();
        // a suffix is not a part of the name: every occurrence keeps its own
        let suffix = &e.name[strip_suffix(&e.name).len()..];
        let new = if suffix.is_empty() { new } else { new.strip_suffix(suffix).unwrap_or(new) };
        if let Some(why) = invalid(new) {
            return Err(why);
        }
        e.name = strip_suffix(&e.name).to_string();
        let defs = definitions(&e);
        let names = Self::new_names(&e, &defs, new)?;
        let found = self.all_occurrences(&e);
        // a name of the program is declared or gets a value, unlike a statement or
        // function the tools do not know
        if !defs.iter().any(|d| matches!(d.symbol.kind, SymbolKind::Sub | SymbolKind::Function | SymbolKind::Method | SymbolKind::Label)) {
            let uses: Vec<Use> = found.iter().map(|o| if o.declared { Use::Other } else { use_of(&o.doc, o.range.start) }).collect();
            if let Some(i) = uses.iter().position(|u| *u == Use::Statement) {
                return Err(format!("{} is used as a statement ({})", e.name, place(&found[i].doc, found[i].range.start)));
            }
            if defs.is_empty() && uses.iter().all(|u| *u == Use::Call) {
                return Err(format!("{} is not declared in this program", e.name));
            }
        }
        if base_name(&names.whole) != names.old {
            self.check_new_name(&e, &defs, &found, &names)?;
        }
        self.check_programs(&e, &found)?;

        let mut changes = serde_json::Map::new();
        for o in &found {
            let written = &o.doc.parse.text[o.range.clone()];
            let old = strip_suffix(written);
            if !o.doc.utf8 {
                return Err(format!("{} is not UTF-8: the editor would damage its other text; convert it first", place(&o.doc, o.range.start)));
            }
            let text = if old.eq_ignore_ascii_case(&names.old) {
                &names.whole
            } else {
                names.method.as_ref().ok_or_else(|| {
                    let prefix = &names.old[..names.old.len() - old.len()];
                    format!("{} calls it as .{old}: the new name must start with {prefix}", place(&o.doc, o.range.start))
                })?
            };
            if is_keyword(&format!("{text}{}", &written[old.len()..])) {
                return Err(format!("{text}{} is a word of the language", &written[old.len()..]));
            }
            if !e.member && is_word_without_prefix(&e, &format!("{text}{}", &written[old.len()..])) {
                return Err(format!("{text}{} is a word of the language in a program with $NOPREFIX", &written[old.len()..]));
            }
            let range = o.doc.range(&(o.range.start..o.range.start + old.len()));
            // (one key for one file: the same path can be written in two ways)
            let key = self.docs.get(&uri_key(&o.doc.uri)).map_or(o.doc.uri.as_str(), |d| d.uri.as_str());
            let edits = changes.entry(key).or_insert_with(|| json!([]));
            edits.as_array_mut().expect("made as an array").push(json!({ "range": range, "newText": text }));
        }
        Ok(json!({ "changes": changes }))
    }

    fn new_names(e: &Everywhere, defs: &[Definition], new: &str) -> Result<NewName, String> {
        let asked = base_name(&e.name);
        let procedure = defs.iter().map(|d| &d.symbol).find(|s| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function));
        let Some(s) = procedure else { return Ok(NewName { old: asked, whole: new.into(), method: None }) };
        let old = base_name(&s.name);
        if old.starts_with("FN") && s.detail.get(..3).is_some_and(|w| w.eq_ignore_ascii_case("DEF")) && !new.get(..2).is_some_and(|w| w.eq_ignore_ascii_case("FN")) {
            return Err("the name of a DEF FN starts with FN".into());
        }
        if asked != old {
            // asked at `b.Show`
            let whole = format!("{}{new}", &s.name[..old.len() - asked.len()]);
            if let Some(why) = invalid(&whole) {
                return Err(why);
            }
            return Ok(NewName { old, whole, method: Some(new.into()) });
        }
        // `Box_Show` to `Box_Print`: `b.Show` follows
        let method = old.match_indices('_').map(|(i, _)| i + 1).find(|&i| {
            let is_type = |d: &Rc<Doc>| d.analysis.named(&old[..i - 1], None).iter().any(|s| matches!(s.kind, SymbolKind::Type | SymbolKind::Class));
            new.len() > i && new.is_char_boundary(i) && new[..i].eq_ignore_ascii_case(&old[..i]) && e.sets.iter().flatten().any(is_type)
        });
        Ok(NewName { old, whole: new.into(), method: method.map(|i| new[i..].to_string()) })
    }

    /// Whether the new name is free wherever the old one is used.
    fn check_new_name(&self, e: &Everywhere, defs: &[Definition], found: &[crate::Occurrence], names: &NewName) -> Result<(), String> {
        let new = &names.whole;
        let base = base_name(new);
        Self::check_generated(e, defs)?;
        let members: Vec<&Definition> = defs.iter().filter(|d| d.owner.is_some()).collect();
        for m in &members {
            self.check_member(e, m, &base)?;
        }
        if !members.is_empty() {
            return Ok(());
        }
        if let Some(p) = qb_syntax::library::lookup(new) {
            return Err(format!("{} is a procedure of the standard library ({})", p.name, p.module));
        }
        for d in defs.iter().filter(|d| matches!(d.symbol.kind, SymbolKind::Type | SymbolKind::Class)) {
            self.check_type(e, &d.symbol, &base)?;
        }
        // A type nobody wrote depends on the first letter.
        let untyped = |s: &Symbol| matches!(s.kind, SymbolKind::Variable | SymbolKind::Function) && s.type_name.is_none() && strip_suffix(&s.name) == s.name;
        let letter = |s: &str| s.chars().next().map(|c| c.to_ascii_uppercase());
        if let (Some(a), Some(b)) = (letter(&names.old), letter(new))
            && a != b
            && (defs.iter().any(|d| untyped(&d.symbol)) || (defs.is_empty() && found.iter().any(|o| !o.doc.parse.text[o.range.clone()].ends_with(['%', '&', '!', '#', '$', '~', '`']))))
            && e.sets.iter().any(|f| default_types_differ(f, a, b))
        {
            return Err(format!("a DEFINT, DEFSTR, ... or _DEFINE gives names with {b} another type than those with {a}: declare its type first"));
        }
        // The blocks the old name is used in; the main module is one over all files.
        let block = |d: &Doc, at: usize| d.analysis.procedure_at(at, false).map(|start| (uri_key(&d.uri), start));
        let used: HashSet<Option<(String, usize)>> = found.iter().map(|o| block(&o.doc, o.range.start)).collect();
        let global = defs.iter().any(|d| d.symbol.is_global());
        for d in e.sets.iter().flatten() {
            let taken = d.analysis.named(&base, None).into_iter().find(|s| s.is_global() && !matches!(s.kind, SymbolKind::Field | SymbolKind::Method)).map(|s| s.name_range.start);
            let taken = taken.or_else(|| {
                let same = |r: &&crate::analysis::NameRef| {
                    !r.is_line_number
                        && segments(&r.name, 0).first().is_some_and(|(s, _)| base_name(s) == base)
                        && !d.parse.text[..r.range.start].ends_with(").")
                        && (global || used.contains(&block(d, r.range.start)))
                };
                d.analysis.refs.iter().find(same).map(|r| r.range.start)
            });
            if let Some(at) = taken {
                return Err(format!("{new} is used already ({})", place(d, at)));
            }
        }
        Ok(())
    }

    /// A program can write what the compiler calls a method, `__QBNEX_Dog_Bark`, which holds
    /// both names.
    fn check_generated(e: &Everywhere, defs: &[Definition]) -> Result<(), String> {
        for d in e.sets.iter().flatten() {
            for r in d.analysis.refs.iter().filter(|r| r.name.get(..GENERATED.len()).is_some_and(|p| p.eq_ignore_ascii_case(GENERATED))) {
                let written = base_name(&r.name[GENERATED.len()..]);
                let holds = |s: &Symbol| match s.kind {
                    SymbolKind::Class => constructed_class(&r.name).is_none() && (written.starts_with(&format!("{}_", base_name(&s.name))) || written.ends_with(&format!("_{}", base_name(&s.name)))),
                    SymbolKind::Method => written.ends_with(&format!("_{}", base_name(&s.name))),
                    _ => false,
                };
                if defs.iter().any(|def| holds(&def.symbol)) {
                    return Err(format!("{} has the name in it ({}): rename both by hand", r.name, place(d, r.range.start)));
                }
            }
        }
        Ok(())
    }

    /// Whether a field or method can be called `base`, in its class and the related ones.
    fn check_member(&self, e: &Everywhere, m: &Definition, base: &str) -> Result<(), String> {
        let Some(owner) = &m.owner else { return Ok(()) };
        let old = base_name(&m.symbol.name);
        for files in e.sets.iter().filter(|f| f.iter().any(|d| uri_key(&d.uri) == uri_key(&m.doc.uri))) {
            // the class itself, those it extends, and those that extend it
            let up = Self::type_members(files, &owner.name);
            let types = files.iter().flat_map(|d| &d.analysis.symbols).filter(|s| s.kind == SymbolKind::Class && !s.name.eq_ignore_ascii_case(&owner.name));
            let mut related = vec![(owner.name.clone(), up)];
            for t in types {
                let all = Self::type_members(files, &t.name);
                if all.iter().any(|(d, s)| s.name_range == m.symbol.name_range && uri_key(&d.uri) == uri_key(&m.doc.uri)) {
                    related.push((t.name.clone(), all));
                }
            }
            for (ty, all) in related {
                if let Some((d, s)) = all.iter().find(|(_, s)| base_name(&s.name) == *base) {
                    return Err(format!("{ty} has a member {} already ({})", s.name, place(d, s.name_range.start)));
                }
                if let Some((d, s)) = all.iter().find(|(d, s)| base_name(&s.name) == old && !e.keys.contains(&Key::Def(uri_key(&d.uri), s.name_range.start))) {
                    return Err(format!("{ty} has it a second time, for a class that extends another ({}): rename both by hand", place(d, s.name_range.start)));
                }
                let method = format!("{}_{base}", ty.to_ascii_uppercase());
                if qb_syntax::library::lookup(&method).is_some() || files.iter().any(|d| !d.analysis.named(&method, None).is_empty()) {
                    return Err(format!("the procedure {method} is what .{base} of a {ty} calls"));
                }
            }
        }
        Ok(())
    }

    /// Method syntax finds `Box_Show` by the name of the TYPE: with another name of the
    /// TYPE, `b.Show` finds nothing, or a procedure of the library.
    fn check_type(&self, e: &Everywhere, ty: &Symbol, base: &str) -> Result<(), String> {
        let library = format!("{base}_");
        if let Some(p) = qb_syntax::library::all().find(|p| p.name.to_ascii_uppercase().starts_with(&library)) {
            return Err(format!("{} of the standard library would be a method of the TYPE", p.name));
        }
        let prefix = format!("{}_", ty.name.to_ascii_uppercase());
        for files in &e.sets {
            for d in files {
                for r in &d.analysis.refs {
                    let after_index = d.parse.text[..r.range.start].ends_with(").");
                    for (i, (seg, range)) in segments(&r.name, r.range.start).into_iter().enumerate() {
                        if i == 0 && !after_index {
                            continue;
                        }
                        let chain = crate::analysis::dotted_span(&d.parse.text, range.start + strip_suffix(seg).len()).map(|(_, parts)| parts).unwrap_or_default();
                        if let Some(Method::User(_, s)) = self.method_of(files, &chain, (d, range.start))
                            && s.name.to_ascii_uppercase().starts_with(&prefix)
                        {
                            return Err(format!("{} calls {} through the name of the TYPE: write that call as {} first", place(d, range.start), s.name, s.name));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether each place to edit means the same in every program its file is part of: a
    /// shared include can use a name that only some of them declare.
    fn check_programs(&self, e: &Everywhere, found: &[crate::Occurrence]) -> Result<(), String> {
        let edited: HashSet<String> = found.iter().map(|o| uri_key(&o.doc.uri)).collect();
        for (main, keys) in self.programs() {
            if keys.is_disjoint(&edited) {
                continue;
            }
            let files = self.file_set(&main);
            let same: HashSet<(String, usize)> = self.occurrences(&files, &e.keys, &e.name, false, None).iter().map(|o| (uri_key(&o.doc.uri), o.range.start)).collect();
            for o in found {
                let key = uri_key(&o.doc.uri);
                if keys.contains(&key) && !same.contains(&(key, o.range.start)) {
                    let program = files.first().map_or_else(String::new, |d| place(d, 0));
                    let program = program.split(',').next().unwrap_or_default();
                    return Err(format!("{} stands for something else in the program {program}", place(&o.doc, o.range.start)));
                }
            }
        }
        Ok(())
    }
}
