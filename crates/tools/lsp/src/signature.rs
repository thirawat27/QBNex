//! Signature help: the parameters of the call the cursor is in, for procedures of the
//! program, the standard library, and built-in functions and statements.

use std::ops::Range;
use std::rc::Rc;

use lsp_types as lt;
use qb_syntax::keywords::{self, KeywordKind};
use qb_syntax::{TokenKind, strip_suffix};

use crate::analysis::{Symbol, SymbolKind, dotted_span};
use crate::{Doc, Method, Server};

/// One way to write a call.
struct Signature {
    label: String,
    /// where each parameter is in `label`
    params: Vec<Range<usize>>,
    doc: String,
}

/// The parts of `label[region]` between the commas that separate parameters: those
/// outside parentheses, braces and strings. A bracket only says that what is in it can
/// be left out (`x[, y[, z]]`).
fn split_params(label: &str, region: Range<usize>) -> Vec<Range<usize>> {
    let text = &label[region.clone()];
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut cuts = vec![0];
    let (mut depth, mut quoted) = (0i32, false);
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' | '{' => depth += 1,
            ')' | '}' => depth -= 1,
            ',' if depth == 0 => cuts.push(i + 1),
            _ => {}
        }
    }
    if depth != 0 {
        return Vec::new();
    }
    cuts.push(text.len() + 1);
    cuts.windows(2)
        .map(|w| {
            let (mut a, mut b) = (w[0], w[1] - 1);
            loop {
                let s = &text[a..b];
                let count = |c| s.matches(c).count();
                if s.ends_with([' ', '[']) || (s.ends_with(']') && count(']') > count('[')) {
                    b -= 1;
                } else if s.starts_with([' ', ']']) || (s.starts_with('[') && count('[') > count(']')) {
                    a += 1;
                } else {
                    return region.start + a..region.start + b;
                }
            }
        })
        .collect()
}

/// The end of the parenthesis that opens at `open` of `text`.
fn matching(text: &str, open: usize) -> Option<usize> {
    let (mut depth, mut quoted) = (0, false);
    for (i, c) in text[open..].char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The parameters of a declaration `SUB name (a AS LONG, b$)`.
fn declared_params(label: &str) -> Vec<Range<usize>> {
    label.find('(').and_then(|open| Some(split_params(label, open + 1..matching(label, open)?))).unwrap_or_default()
}

/// The header of a procedure up to its parameters' `)`, on one line.
fn header(doc: &Doc, s: &Symbol) -> String {
    let mut out = String::new();
    let mut depth = 0;
    let mut continued = false;
    let from = doc.parse.tokens.partition_point(|t| (t.start as usize) < s.range.start);
    for t in &doc.parse.tokens[from..] {
        match t.kind {
            TokenKind::LineContinuation => {
                continued = true;
                continue;
            }
            TokenKind::Newline if !continued => break,
            TokenKind::Newline => {
                continued = false;
                continue;
            }
            TokenKind::Colon | TokenKind::Comment | TokenKind::MetaComment => break,
            TokenKind::Whitespace => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                continue;
            }
            TokenKind::LParen => depth += 1,
            TokenKind::RParen => depth -= 1,
            _ => {}
        }
        out.push_str(t.text(&doc.parse.text));
        if t.kind == TokenKind::RParen && depth == 0 {
            break;
        }
    }
    out.trim_end().to_string()
}

/// The ways to write a built-in, from the line that hover shows.
fn builtin(name: &str) -> Vec<Signature> {
    let Some(info) = keywords::lookup(name) else { return vec![] };
    let function = match info.kind {
        KeywordKind::BuiltinFunction => true,
        // (`_OFFSET` is a type and a function)
        KeywordKind::Type => info.syntax.contains(&format!(" or {}(", info.name)),
        KeywordKind::BuiltinSub => false,
        _ => return vec![],
    };
    // PRINT and its like take a list of any length
    if info.syntax.contains("{;|,") {
        return vec![];
    }
    let between = format!(" or {}", info.name);
    let mut out = Vec::new();
    let mut rest = info.syntax.as_str();
    while !rest.is_empty() {
        let end = rest.find(&between).unwrap_or(rest.len());
        let label = rest[..end].trim();
        rest = rest.get(end + 4..).unwrap_or("");
        let Some(args) = label.strip_prefix(info.name.as_str()) else { continue };
        let params = if !function {
            split_params(label, info.name.len()..label.len())
        } else if args.trim_start().starts_with(['(', '[']) {
            declared_params(label)
        } else {
            Vec::new()
        };
        out.push(Signature { label: label.to_string(), params, doc: info.doc.clone() });
    }
    out
}

impl Server {
    pub fn signature_help(&self, uri: &str, pos: lt::Position) -> Option<lt::SignatureHelp> {
        let doc = self.load(uri)?;
        let offset = doc.offset(pos);
        let tokens = &doc.parse.tokens;
        let before = tokens.partition_point(|t| t.end as usize <= offset);
        if tokens.get(before).is_some_and(|t| (t.start as usize) < offset && (t.kind.is_comment() || t.kind == TokenKind::DataText)) {
            return None;
        }
        // Back from the cursor: the parenthesis it is in, else the start of its statement.
        let (mut depth, mut commas) = (0, 0);
        let mut first = None;
        for i in (0..before).rev() {
            let t = &tokens[i];
            match t.kind {
                TokenKind::Newline => {
                    if tokens[..i].iter().rev().find(|t| t.kind != TokenKind::Whitespace).is_none_or(|t| t.kind != TokenKind::LineContinuation) {
                        break;
                    }
                }
                TokenKind::Whitespace | TokenKind::LineContinuation => continue,
                TokenKind::Colon | TokenKind::Comment | TokenKind::MetaComment | TokenKind::Metacommand => break,
                TokenKind::Keyword if ["THEN", "ELSE"].iter().any(|w| t.text(&doc.parse.text).eq_ignore_ascii_case(w)) => break,
                TokenKind::RParen => depth += 1,
                TokenKind::LParen if depth > 0 => depth -= 1,
                TokenKind::LParen => {
                    let callee = tokens[..i].iter().rposition(|t| t.kind != TokenKind::Whitespace);
                    if let Some(help) = callee.and_then(|c| self.call_help(&doc, uri, c, true, commas)) {
                        return Some(help);
                    }
                    // a group, or the index of an array: a part of one argument outside
                    commas = 0;
                }
                TokenKind::Comma if depth == 0 => commas += 1,
                _ => {}
            }
            if !t.kind.is_trivia() {
                first = Some(i);
            }
        }
        // `name a, b`: the callee is the first word, `boxes(1).Add` with its index
        let mut callee = first?;
        while tokens.get(callee + 1).is_some_and(|t| t.kind == TokenKind::LParen) {
            let mut depth = 0;
            let close = (callee + 1..before).find(|&i| {
                depth += match tokens[i].kind {
                    TokenKind::LParen => 1,
                    TokenKind::RParen => -1,
                    _ => 0,
                };
                depth == 0
            })?;
            if tokens.get(close + 1).is_none_or(|t| t.kind != TokenKind::Dot) || close + 2 >= before {
                break;
            }
            callee = close + 2;
        }
        let next = tokens[callee + 1..].iter().find(|t| t.kind != TokenKind::Whitespace);
        if tokens[callee].end as usize >= offset || next.is_some_and(|t| t.kind == TokenKind::Operator && t.text(&doc.parse.text).ends_with('=')) {
            return None;
        }
        self.call_help(&doc, uri, callee, false, commas)
    }

    /// Help for the call of token `callee`, with the cursor in its argument `active`;
    /// `value`: it is called for its value, with its arguments in parentheses.
    fn call_help(&self, doc: &Rc<Doc>, uri: &str, callee: usize, value: bool, active: usize) -> Option<lt::SignatureHelp> {
        let t = &doc.parse.tokens[callee];
        let name = t.text(&doc.parse.text);
        let (signatures, active) = match t.kind {
            TokenKind::Keyword => {
                let is_function = keywords::lookup(name)?.kind != KeywordKind::BuiltinSub;
                if is_function != value {
                    return None;
                }
                (builtin(name), active)
            }
            TokenKind::Ident => self.procedure_help(doc, uri, callee, active)?,
            _ => return None,
        };
        let best = signatures.iter().position(|s| active < s.params.len()).or_else(|| signatures.iter().position(|s| active == 0 && s.params.is_empty()))?;
        let utf16 = |s: &str| s.encode_utf16().count() as u32;
        let signatures = signatures
            .iter()
            .map(|s| lt::SignatureInformation {
                label: s.label.clone(),
                documentation: (!s.doc.is_empty()).then(|| lt::Documentation::String(s.doc.clone())),
                parameters: Some(
                    s.params
                        .iter()
                        .map(|r| lt::ParameterInformation { label: lt::ParameterLabel::LabelOffsets([utf16(&s.label[..r.start]), utf16(&s.label[..r.end])]), documentation: None })
                        .collect(),
                ),
                active_parameter: None,
            })
            .collect();
        Some(lt::SignatureHelp { signatures, active_signature: Some(best as u32), active_parameter: Some(active as u32) })
    }

    /// The signature of a procedure or method, and the argument the cursor is in: one
    /// more for method syntax, where the object is the first.
    fn procedure_help(&self, doc: &Rc<Doc>, uri: &str, callee: usize, active: usize) -> Option<(Vec<Signature>, usize)> {
        let t = &doc.parse.tokens[callee];
        let files = self.file_set(uri);
        let at = (doc.as_ref(), t.start as usize);
        let user = |d: &Doc, s: &Symbol| {
            let label = header(d, s);
            Signature { params: declared_params(&label), label, doc: String::new() }
        };
        let library = |p: &qb_syntax::library::LibraryProc| Signature {
            label: p.syntax.to_string(),
            params: declared_params(p.syntax),
            doc: format!("{}{}$IMPORT:'{}'", p.doc, if p.doc.is_empty() { "" } else { "\n\n" }, p.module),
        };
        let chain = dotted_span(&doc.parse.text, t.start as usize + strip_suffix(t.text(&doc.parse.text)).len()).map(|(_, parts)| parts).unwrap_or_default();
        if chain.len() > 1 {
            if let Some((d, m)) = Self::member_at(&files, &chain, at) {
                return (m.kind == SymbolKind::Method).then(|| (vec![user(&d, &m)], active));
            }
            return match self.method_of(&files, &chain, at)? {
                Method::User(d, s) => Some((vec![user(&d, &s)], active + 1)),
                Method::Library(p) => Some((vec![library(p)], active + 1)),
            };
        }
        let name = t.text(&doc.parse.text);
        let defs = self.definitions_of(&files, name, false, false, at);
        if let Some((d, s)) = defs.iter().find(|(_, s)| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function | SymbolKind::Method)) {
            return Some((vec![user(d, s)], active));
        }
        if !defs.is_empty() {
            return None;
        }
        qb_syntax::library::lookup(strip_suffix(name)).map(|p| (vec![library(p)], active))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(label: &str) -> Vec<&str> {
        let params = if label.starts_with("SUB") { declared_params(label) } else { split_params(label, label.find(' ').unwrap()..label.len()) };
        params.into_iter().map(|r| &label[r]).collect()
    }

    #[test]
    fn splits_parameters() {
        assert_eq!(parts("SUB s (BYVAL n AS LONG, a() AS Box, OPTIONAL t AS STRING = \"(,\")"), ["BYVAL n AS LONG", "a() AS Box", "OPTIONAL t AS STRING = \"(,\""]);
        assert_eq!(parts("PAINT [STEP] (x!, y!)[,[fillColor&] [,[bordercolor&] [,pattern$]]]"), ["[STEP] (x!, y!)", "[fillColor&]", "[bordercolor&]", "pattern$"]);
        assert_eq!(parts("SUB s ()"), Vec::<&str>::new());
        assert_eq!(parts("SUB s"), Vec::<&str>::new());
    }

    #[test]
    fn built_ins_have_every_form() {
        let labels = |n| builtin(n).into_iter().map(|s| (s.params.iter().map(|r| s.label[r.clone()].to_string()).collect::<Vec<_>>(), s.label)).collect::<Vec<_>>();
        assert_eq!(labels("mid$")[0].0, ["stringValue$", "startPosition%", "bytes%"]);
        let strig = labels("STRIG");
        assert_eq!(strig.len(), 2, "{strig:?}");
        assert_eq!(strig[1].0, ["button_function%", "device_number%"]);
        assert_eq!(labels("PSET")[0].0, ["[STEP](column%, row%)", "colorAttribute"]);
        assert!(labels("PRINT").is_empty() && labels("IF").is_empty());
        // (no word makes it panic)
        for k in keywords::all() {
            builtin(&k.name);
        }
        for p in qb_syntax::library::all() {
            declared_params(p.syntax);
        }
    }
}
