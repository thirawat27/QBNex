//! Signature help and parameter-name inlay hints. Signatures come from the
//! program's own SUB / FUNCTION headers, the standard library declarations,
//! and the syntax lines of the compiler's keyword tables (`LOCATE [row%][,
//! column%]`); a syntax line with ` or ` gives one signature per form.

use std::ops::Range;
use std::rc::Rc;

use lsp_types as lt;
use qb_syntax::{Token, TokenKind, keywords};

use crate::analysis::{SymbolKind, base_name};
use crate::{Doc, Method, Server};

/// One signature: its label and the byte range of each parameter in it.
pub(crate) struct Sig {
    pub label: String,
    pub params: Vec<Range<usize>>,
    pub doc: String,
}

impl Sig {
    /// The parameter's name as written in the label (`x` of `x AS INTEGER`, `row%`).
    pub fn param_name(&self, i: usize) -> Option<&str> {
        let p = self.params.get(i)?;
        self.label[p.clone()].split_whitespace().find(|w| !w.eq_ignore_ascii_case("BYVAL") && !w.eq_ignore_ascii_case("OPTIONAL"))
    }
}

/// A declaration line (`SUB s (a AS LONG, b$)`): each parameter between the
/// first `(` and its `)`.
fn declared(label: &str, doc: String) -> Sig {
    let mut params = Vec::new();
    if let Some(open) = label.find('(') {
        let mut depth = 0;
        let mut start = open + 1;
        for (i, c) in label.char_indices().skip_while(|(i, _)| *i < open) {
            match c {
                '(' => depth += 1,
                ')' | ',' if depth == 1 => {
                    let piece = &label[start..i];
                    let lead = piece.len() - piece.trim_start().len();
                    let trimmed = piece.trim();
                    if !trimmed.is_empty() {
                        params.push(start + lead..start + lead + trimmed.len());
                    }
                    start = i + 1;
                    if c == ')' {
                        break;
                    }
                }
                ')' => depth -= 1,
                _ => {}
            }
        }
    }
    Sig { label: label.to_string(), params, doc }
}

/// A keyword's syntax line: the lower-case names after the keyword are the
/// parameters (`LINE [STEP] (column1, row1)-...` gives column1, row1, ...).
fn from_syntax(name: &str, label: &str, doc: &str) -> Sig {
    let up = label.to_ascii_uppercase();
    let bare = name.trim_end_matches(['%', '&', '!', '#', '$', '~', '`']).to_ascii_uppercase();
    let from = up.find(&bare).map_or(0, |i| i + bare.len());
    let b = label.as_bytes();
    let mut params = Vec::new();
    let mut i = from;
    while i < b.len() {
        let c = b[i];
        let starts = c.is_ascii_lowercase() && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'));
        if !starts {
            i += 1;
            continue;
        }
        let s = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        while i < b.len() && matches!(b[i], b'%' | b'&' | b'!' | b'#' | b'$' | b'~' | b'`') {
            i += 1;
        }
        // `or` between two forms is split off before; any other lower-case word is a parameter
        params.push(s..i);
    }
    Sig { label: label.to_string(), params, doc: doc.to_string() }
}

/// Converts a byte offset in `s` to UTF-16 units (LSP label offsets).
fn utf16(s: &str, byte: usize) -> u32 {
    s[..byte].encode_utf16().count() as u32
}

/// What the cursor is in: a call `name(...)` or a statement `NAME args`, and
/// which argument (counted from 0).
struct CallAt {
    name: String,
    arg: u32,
}

fn text<'a>(doc: &'a Doc, t: &Token) -> &'a str {
    t.text(&doc.parse.text)
}

fn is_word(t: &Token) -> bool {
    matches!(t.kind, TokenKind::Ident | TokenKind::Keyword)
}

/// Index of the first token of the statement holding `end` (exclusive end index).
fn statement_start(doc: &Doc, end: usize) -> usize {
    let toks = &doc.parse.tokens;
    let mut start = end;
    while start > 0 {
        let t = &toks[start - 1];
        match t.kind {
            TokenKind::Newline => {
                let continued = toks[..start - 1].iter().rev().find(|t| t.kind != TokenKind::Whitespace).is_some_and(|p| p.kind == TokenKind::LineContinuation);
                if !continued {
                    break;
                }
            }
            TokenKind::Colon => break,
            TokenKind::Keyword if matches!(text(doc, t).to_ascii_uppercase().as_str(), "THEN" | "ELSE") => break,
            _ => {}
        }
        start -= 1;
    }
    start
}

fn call_at(doc: &Doc, off: usize) -> Option<CallAt> {
    let toks = &doc.parse.tokens;
    let end = toks.partition_point(|t| (t.end as usize) <= off);
    if let Some(t) = toks.get(end)
        && (t.start as usize) < off
        && matches!(t.kind, TokenKind::String | TokenKind::UnterminatedString | TokenKind::Comment | TokenKind::MetaComment | TokenKind::DataText)
    {
        return None;
    }
    let start = statement_start(doc, end);
    let sig: Vec<&Token> = toks[start..end].iter().filter(|t| !t.kind.is_trivia()).collect();
    if sig.iter().any(|t| matches!(t.kind, TokenKind::Comment | TokenKind::MetaComment | TokenKind::UnterminatedString | TokenKind::DataText | TokenKind::Metacommand)) {
        return None;
    }
    let mut h = 0;
    while h < sig.len() && matches!(sig[h].kind, TokenKind::LineNumber | TokenKind::Label) {
        h += 1;
    }
    if sig.get(h).is_some_and(|t| t.kind == TokenKind::Colon) {
        h += 1;
    }
    if sig.get(h).is_some_and(|t| text(doc, t).eq_ignore_ascii_case("CALL")) {
        h += 1;
    }
    // (name of the call or None for a grouping, commas so far)
    let mut stack: Vec<(Option<String>, u32)> = Vec::new();
    let mut statement_args = 0u32;
    for i in h..sig.len() {
        let t = sig[i];
        match t.kind {
            TokenKind::LParen => {
                // `PSET (x, y)`: the parenthesis after a statement's own name groups coordinates
                let named = i > 0 && is_word(sig[i - 1]) && !(i - 1 == h && stack.is_empty() && is_statement(text(doc, sig[i - 1])));
                stack.push((named.then(|| text(doc, sig[i - 1]).to_string()), 0));
            }
            TokenKind::RParen => {
                stack.pop();
            }
            TokenKind::Comma => {
                if stack.iter().all(|(n, _)| n.is_none()) && stack.len() <= 1 {
                    statement_args += 1;
                }
                if let Some(top) = stack.last_mut() {
                    top.1 += 1;
                }
            }
            // `LINE (a, b)-(c, d)`: the dash between two points separates arguments
            TokenKind::Operator if stack.is_empty() && text(doc, t) == "-" && i > 0 && sig[i - 1].kind == TokenKind::RParen => statement_args += 1,
            _ => {}
        }
    }
    if let Some((name, commas)) = stack.iter().rev().find_map(|(n, c)| n.clone().map(|n| (n, *c))) {
        return Some(CallAt { name, arg: commas });
    }
    let head = sig.get(h).filter(|t| is_word(t))?;
    // an assignment is not a call
    if sig.get(h + 1).is_some_and(|t| t.kind == TokenKind::Operator && text(doc, t) == "=") {
        return None;
    }
    // the cursor must be past the statement's name
    if (head.end as usize) >= off {
        return None;
    }
    Some(CallAt { name: text(doc, head).to_string(), arg: statement_args })
}

/// A built-in statement (as opposed to a function): its own `(...)` is not a call.
fn is_statement(word: &str) -> bool {
    keywords::lookup(word).is_some_and(|k| !matches!(k.kind, keywords::KeywordKind::BuiltinFunction))
}

impl Server {
    /// Signatures of `name` as seen at `at`: a SUB / FUNCTION of the program
    /// (also through method syntax), a standard library procedure, or a keyword.
    pub(crate) fn signatures(&self, files: &[Rc<Doc>], name: &str, at: (&Doc, usize)) -> Vec<Sig> {
        if name.contains('.') {
            let chain: Vec<&str> = name.split('.').collect();
            return match self.method_of(files, &chain, at) {
                Some(Method::User(_, s)) => vec![declared(&s.detail, String::new())],
                Some(Method::Library(p)) => vec![declared(p.syntax, p.doc.to_string())],
                None => vec![],
            };
        }
        let user: Vec<Sig> = self
            .definitions_of(files, name, false, false, at)
            .into_iter()
            .filter(|(_, s)| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function))
            .map(|(_, s)| declared(&s.detail, String::new()))
            .collect();
        if !user.is_empty() {
            return user;
        }
        if let Some(p) = qb_syntax::library::lookup(name) {
            return vec![declared(p.syntax, p.doc.to_string())];
        }
        match keywords::lookup(name) {
            Some(k) if !k.syntax.is_empty() => k.syntax.split(" or ").map(|form| from_syntax(&k.name, form.trim(), &k.doc)).collect(),
            _ => vec![],
        }
    }

    pub fn signature_help(&self, uri: &str, pos: lt::Position) -> Option<lt::SignatureHelp> {
        let doc = self.load(uri)?;
        let off = doc.offset(pos);
        let call = call_at(&doc, off)?;
        let files = self.file_set(uri);
        let sigs = self.signatures(&files, &call.name, (&doc, off));
        if sigs.is_empty() {
            return None;
        }
        let active = sigs.iter().position(|s| s.params.len() as u32 > call.arg).unwrap_or(0) as u32;
        let signatures = sigs
            .into_iter()
            .map(|s| lt::SignatureInformation {
                parameters: Some(
                    s.params
                        .iter()
                        .map(|p| lt::ParameterInformation {
                            label: lt::ParameterLabel::LabelOffsets([utf16(&s.label, p.start), utf16(&s.label, p.end)]),
                            documentation: None,
                        })
                        .collect(),
                ),
                documentation: (!s.doc.is_empty()).then(|| lt::Documentation::String(s.doc.clone())),
                label: s.label,
                active_parameter: None,
            })
            .collect();
        Some(lt::SignatureHelp { signatures, active_signature: Some(active), active_parameter: Some(call.arg) })
    }

    /// Parameter names before the arguments of calls with two or more
    /// parameters, in `range`: the program's SUBs and FUNCTIONs and standard
    /// library procedures. An argument that is already the parameter's name
    /// gets none.
    pub fn inlay_hints(&self, uri: &str, range: lt::Range) -> Vec<lt::InlayHint> {
        let Some(doc) = self.load(uri) else { return vec![] };
        let (from, to) = (doc.offset(range.start), doc.offset(range.end));
        let files = self.file_set(uri);
        let toks = &doc.parse.tokens;
        // built-ins are left out: their syntax lines name parameters at length
        // (`numberOfCharacters%`) and many have optional ones in front
        let sig_of = |name: &str, off: usize| -> Option<Sig> {
            if keywords::is_keyword(name) {
                return None;
            }
            let mut sigs = self.signatures(&files, name, (&doc, off));
            if sigs.len() != 1 || sigs[0].params.len() < 2 {
                return None;
            }
            sigs.pop()
        };
        let mut out = Vec::new();
        // frames: (signature, argument index, depth at which its commas count)
        let mut frames: Vec<(Rc<Sig>, usize, usize)> = Vec::new();
        let mut depth = 0usize;
        let mut pending: Option<(Rc<Sig>, usize)> = None;
        let mut at_statement_start = true;
        let mut prev: Option<&Token> = None;
        for (i, t) in toks.iter().enumerate() {
            if t.kind.is_trivia() {
                if t.kind == TokenKind::Newline && prev.is_none_or(|p| p.kind != TokenKind::LineContinuation) {
                    at_statement_start = true;
                    frames.retain(|f| f.2 != 0);
                    depth = 0;
                    pending = None;
                }
                if t.kind == TokenKind::LineContinuation {
                    prev = Some(t);
                }
                continue;
            }
            if (t.start as usize) > to {
                break;
            }
            if let Some((s, idx)) = pending.take()
                && !matches!(t.kind, TokenKind::RParen | TokenKind::Comma | TokenKind::Colon)
            {
                let name = s.param_name(idx).unwrap_or("");
                let arg = (t.kind == TokenKind::Ident).then(|| text(&doc, t));
                let same = arg.is_some_and(|a| base_name(a) == base_name(name));
                if !name.is_empty() && !same && (t.start as usize) >= from {
                    out.push(lt::InlayHint {
                        position: doc.position(t.start as usize),
                        label: lt::InlayHintLabel::String(format!("{name}:")),
                        kind: Some(lt::InlayHintKind::PARAMETER),
                        text_edits: None,
                        tooltip: None,
                        padding_left: None,
                        padding_right: Some(true),
                        data: None,
                    });
                }
            }
            match t.kind {
                TokenKind::LineNumber | TokenKind::Label => {
                    prev = Some(t);
                    continue;
                }
                TokenKind::Colon => {
                    at_statement_start = true;
                    frames.retain(|f| f.2 != 0);
                    prev = Some(t);
                    continue;
                }
                TokenKind::Keyword if matches!(text(&doc, t).to_ascii_uppercase().as_str(), "THEN" | "ELSE") => {
                    at_statement_start = true;
                    frames.retain(|f| f.2 != 0);
                    prev = Some(t);
                    continue;
                }
                TokenKind::LParen => {
                    depth += 1;
                    if let Some(p) = prev.filter(|p| is_word(p))
                        && let Some(s) = sig_of(text(&doc, p), p.start as usize)
                    {
                        let s = Rc::new(s);
                        frames.push((s.clone(), 0, depth));
                        pending = Some((s, 0));
                    }
                }
                TokenKind::RParen => {
                    frames.retain(|f| f.2 != depth);
                    depth = depth.saturating_sub(1);
                }
                TokenKind::Comma => {
                    if let Some(f) = frames.iter_mut().rev().find(|f| f.2 == depth) {
                        f.1 += 1;
                        pending = Some((f.0.clone(), f.1));
                    }
                }
                _ => {}
            }
            if at_statement_start && t.kind != TokenKind::LParen {
                at_statement_start = false;
                // `DrawBox 1, 2` (a user SUB, not an assignment)
                let next = toks[i + 1..].iter().find(|n| !n.kind.is_trivia());
                let assigns = next.is_some_and(|n| n.kind == TokenKind::Operator && text(&doc, n) == "=");
                let word = if text(&doc, t).eq_ignore_ascii_case("CALL") { None } else { Some(t) };
                if let Some(w) = word.filter(|w| w.kind == TokenKind::Ident && !assigns)
                    && next.is_some_and(|n| n.kind != TokenKind::LParen)
                    && let Some(s) = sig_of(text(&doc, w), w.start as usize)
                {
                    let s = Rc::new(s);
                    frames.push((s.clone(), 0, 0));
                    pending = Some((s, 0));
                }
            }
            prev = Some(t);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(text: &str) -> (Server, String) {
        let mut s = Server::new();
        let uri = "file:///t/sig.bas".to_string();
        s.docs.insert(uri.clone(), Rc::new(Doc::new(uri.clone(), text)));
        (s, uri)
    }

    /// (labels, active signature, active parameter's text) at the `|` in `src`.
    fn help(src: &str) -> Option<(Vec<String>, u32, String)> {
        let off = src.find('|').unwrap();
        let text = src.replacen('|', "", 1);
        let (s, uri) = server(&text);
        let doc = s.load(&uri).unwrap();
        let h = s.signature_help(&uri, doc.position(off))?;
        let sig = &h.signatures[h.active_signature.unwrap() as usize];
        let param = sig
            .parameters
            .as_ref()
            .and_then(|ps| ps.get(h.active_parameter.unwrap() as usize))
            .map(|p| match p.label {
                lt::ParameterLabel::LabelOffsets([a, b]) => sig.label[a as usize..b as usize].to_string(),
                lt::ParameterLabel::Simple(ref s) => s.clone(),
            })
            .unwrap_or_default();
        Some((h.signatures.iter().map(|s| s.label.clone()).collect(), h.active_signature.unwrap(), param))
    }

    #[test]
    fn user_procedures() {
        let src = "SUB DrawBox (x AS INTEGER, y AS INTEGER, c$)\nEND SUB\nDrawBox 1, |\n";
        assert_eq!(help(src).unwrap().2, "y AS INTEGER");
        let src = "FUNCTION Area! (w!, h!)\nEND FUNCTION\nPRINT Area!(2, Area!(1|, 2))\n";
        assert_eq!(help(src).unwrap().2, "w!");
        let src = "SUB s (a, b)\nEND SUB\nCALL s(1, |\n";
        assert_eq!(help(src).unwrap().2, "b");
    }

    #[test]
    fn built_in_functions_and_statements() {
        assert_eq!(help("PRINT LEFT$(a$, |\n").unwrap().2, "numberOfCharacters%");
        assert_eq!(help("LOCATE 3, |\n").unwrap().2, "column%");
        assert_eq!(help("CIRCLE (10, 20), |\n").unwrap().2, "radius!");
        assert_eq!(help("PSET (1, |\n").unwrap().2, "row%");
        // two forms: the one with enough parameters is active
        let (labels, active, param) = help("c~& = _RGB32(1, 2, |\n").unwrap();
        assert_eq!(labels.len(), 2);
        assert_eq!(active, 0);
        assert_eq!(param, "blue&");
    }

    #[test]
    fn nothing_in_strings_comments_or_assignments() {
        assert!(help("PRINT \"LEFT$(a$, |\"\n").is_none());
        assert!(help("' LOCATE 1, |\n").is_none());
        assert!(help("x = |\n").is_none());
    }

    fn hints(src: &str) -> Vec<(u32, u32, String)> {
        let (s, uri) = server(src);
        let end = lt::Position { line: 1000, character: 0 };
        s.inlay_hints(&uri, lt::Range { start: lt::Position { line: 0, character: 0 }, end })
            .into_iter()
            .map(|h| {
                let lt::InlayHintLabel::String(l) = h.label else { unreachable!() };
                (h.position.line, h.position.character, l)
            })
            .collect()
    }

    #[test]
    fn parameter_name_hints() {
        let src = "SUB DrawBox (x, y, c$)\nEND SUB\nDrawBox 1, y, \"r\"\nPRINT MID$(t$, 2, 3)\nPRINT LEFT$(t$, 1): z = Area(4, 5)\nFUNCTION Area (w, h)\nEND FUNCTION\n";
        assert_eq!(
            hints(src),
            vec![
                (2, 8, "x:".to_string()),
                (2, 14, "c$:".to_string()),
                (4, 29, "w:".to_string()),
                (4, 32, "h:".to_string()),
            ],
            "built-ins (MID$, LEFT$) get no hints; y is already the parameter's name"
        );
    }
}
