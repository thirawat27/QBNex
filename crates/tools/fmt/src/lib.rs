//! Source formatter for QBasic / QB64 / QBNex, built on `qb-syntax`.
//!
//! What it changes:
//! * keyword case ([`KeywordCase`]);
//! * indentation of block bodies (IF/FOR/DO/WHILE/SELECT/SUB/FUNCTION/TYPE/...;
//!   CASE lines one level inside SELECT); line numbers and labels go to column 0;
//! * spacing between tokens (one space around binary operators and after
//!   commas, none inside parentheses, ...); trailing blanks; line endings.
//!
//! What it never changes: the tokens themselves (apart from keyword case),
//! comments, strings, `DATA` items and metacommands. Lines holding a lexical
//! error are only re-indented. Formatting is idempotent; [`equivalent`]
//! checks that two texts have the same tokens.

use qb_syntax::keywords::{self, KeywordKind};
use qb_syntax::{BlockKind, Element, Encoding, Node, NodeKind, Parse, Role, TokenKind, parse};

/// How to write keywords.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum KeywordCase {
    #[default]
    Upper,
    Lower,
    /// Leave keywords as written.
    Preserve,
}

/// Line ending of the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LineEnding {
    /// The first line ending found in the input (`\n` when there is none).
    #[default]
    Auto,
    Lf,
    CrLf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub keyword_case: KeywordCase,
    /// One indentation level (`"    "` by default; `"\t"` for tabs).
    pub indent: String,
    pub line_ending: LineEnding,
}

impl Default for Options {
    fn default() -> Self {
        Options { keyword_case: KeywordCase::Upper, indent: "    ".into(), line_ending: LineEnding::Auto }
    }
}

/// Formats source text.
pub fn format(text: &str, opts: &Options) -> String {
    let p = parse(text);
    Formatter::new(&p, opts).run()
}

/// Formats source bytes (CP437 or UTF-8), keeping the encoding.
pub fn format_bytes(bytes: &[u8], opts: &Options) -> Vec<u8> {
    let (text, enc): (String, Encoding) = qb_syntax::encoding::decode(bytes);
    qb_syntax::encoding::encode(&format(&text, opts), enc)
}

/// Meaningful tokens of a text, normalised for comparison: whitespace and
/// line continuations dropped, newlines as `\n`, keywords upper-case.
pub fn normalized_tokens(text: &str) -> Vec<(TokenKind, String)> {
    let tokens = qb_syntax::parse(text).tokens;
    let mut out = Vec::new();
    let mut skip_newline = false;
    for t in &tokens {
        match t.kind {
            TokenKind::Whitespace => {}
            TokenKind::LineContinuation => skip_newline = true,
            TokenKind::Newline if skip_newline => skip_newline = false,
            TokenKind::Newline => out.push((t.kind, "\n".to_string())),
            TokenKind::Keyword => {
                skip_newline = false;
                out.push((t.kind, t.text(text).to_ascii_uppercase()))
            }
            _ => {
                skip_newline = false;
                out.push((t.kind, t.text(text).to_string()))
            }
        }
    }
    out
}

/// `Ok` when both texts have the same meaningful tokens; otherwise describes
/// the first difference.
pub fn equivalent(a: &str, b: &str) -> Result<(), String> {
    let ta = normalized_tokens(a);
    let tb = normalized_tokens(b);
    for (i, (x, y)) in ta.iter().zip(&tb).enumerate() {
        if x != y {
            return Err(format!("token {i} differs: {x:?} vs {y:?}"));
        }
    }
    if ta.len() != tb.len() {
        return Err(format!("token count differs: {} vs {}", ta.len(), tb.len()));
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Ctx {
    depth: usize,
    in_library: bool,
}

struct Formatter<'a> {
    p: &'a Parse,
    opts: &'a Options,
    ctx: Vec<Ctx>,
}

impl<'a> Formatter<'a> {
    fn new(p: &'a Parse, opts: &'a Options) -> Self {
        let mut ctx = vec![Ctx { depth: 0, in_library: false }; p.tokens.len()];
        assign(&p.root, Ctx { depth: 0, in_library: false }, &mut ctx);
        Formatter { p, opts, ctx }
    }

    fn text(&self, i: usize) -> &'a str {
        self.p.tokens[i].text(&self.p.text)
    }

    fn newline(&self) -> &'static str {
        match self.opts.line_ending {
            LineEnding::Lf => "\n",
            LineEnding::CrLf => "\r\n",
            LineEnding::Auto => {
                match self.p.tokens.iter().find(|t| t.kind == TokenKind::Newline).map(|t| t.text(&self.p.text)) {
                    Some("\r\n") => "\r\n",
                    _ => "\n",
                }
            }
        }
    }

    fn run(&self) -> String {
        let nl = self.newline();
        let mut out = String::with_capacity(self.p.text.len() + 64);
        let mut line: Vec<usize> = Vec::new();
        let mut continued = false;
        let mut before: Option<usize> = None;
        for i in 0..self.p.tokens.len() {
            if self.p.tokens[i].kind == TokenKind::Newline {
                let next_continued = self.ends_with_continuation(&line);
                self.line(&line, continued, before, &mut out);
                before = line
                    .iter()
                    .rev()
                    .copied()
                    .find(|&j| !matches!(self.p.tokens[j].kind, TokenKind::Whitespace | TokenKind::LineContinuation));
                out.push_str(nl);
                line.clear();
                continued = next_continued;
            } else {
                line.push(i);
            }
        }
        self.line(&line, continued, before, &mut out);
        out
    }

    fn ends_with_continuation(&self, line: &[usize]) -> bool {
        line.iter().rev().map(|&i| self.p.tokens[i].kind).find(|k| *k != TokenKind::Whitespace)
            == Some(TokenKind::LineContinuation)
    }

    fn line(&self, line: &[usize], continued: bool, before: Option<usize>, out: &mut String) {
        let before = if continued { before } else { None };
        // Significant tokens with "had blank before".
        let mut sig: Vec<(usize, bool)> = Vec::new();
        let mut ws = false;
        for &i in line {
            if self.p.tokens[i].kind == TokenKind::Whitespace {
                ws = true;
            } else {
                sig.push((i, ws));
                ws = false;
            }
        }
        let Some(&(first, _)) = sig.first() else { return };
        let depth = self.ctx[first].depth + usize::from(continued);
        let first_kind = self.p.tokens[first].kind;
        let col0 = !continued && matches!(first_kind, TokenKind::LineNumber | TokenKind::Label);
        if !col0 {
            for _ in 0..depth {
                out.push_str(&self.opts.indent);
            }
        }
        let raw = sig.iter().any(|&(i, _)| matches!(self.p.tokens[i].kind, TokenKind::Error | TokenKind::UnterminatedString));
        if raw {
            let a = self.p.tokens[first].start as usize;
            let b = self.p.tokens[sig.last().unwrap().0].end as usize;
            out.push_str(&self.p.text[a..b]);
            return;
        }
        for (n, &(_, had_ws)) in sig.iter().enumerate() {
            if n > 0 && self.space_between(&sig, n, had_ws, before) {
                out.push(' ');
            }
            self.token(&sig, n, before, out);
        }
    }

    /// Writes the token at `sig[n]`. `before`: the last token of the line that this one continues.
    fn token(&self, sig: &[(usize, bool)], n: usize, before: Option<usize>, out: &mut String) {
        let i = sig[n].0;
        let t = self.p.tokens[i];
        let text = self.text(i);
        if t.kind != TokenKind::Keyword {
            out.push_str(text);
            return;
        }
        // External names in DECLARE LIBRARY keep their case (they are linked by name).
        let prev = if n == 0 { before } else { Some(sig[n - 1].0) };
        if self.ctx[i].in_library
            && let Some(prev) = prev
        {
            let prev = self.text(prev);
            if prev.eq_ignore_ascii_case("SUB") || prev.eq_ignore_ascii_case("FUNCTION") || prev.eq_ignore_ascii_case("ALIAS") {
                out.push_str(text);
                return;
            }
        }
        match self.opts.keyword_case {
            KeywordCase::Upper => out.push_str(&text.to_ascii_uppercase()),
            KeywordCase::Lower => out.push_str(&text.to_ascii_lowercase()),
            KeywordCase::Preserve => out.push_str(text),
        }
    }

    /// Is the operator at `sig[n]` a unary sign?
    fn is_unary(&self, sig: &[(usize, bool)], n: usize, before: Option<usize>) -> bool {
        let text = self.text(sig[n].0);
        if text != "-" && text != "+" {
            return false;
        }
        let prev = if n == 0 { before } else { Some(sig[n - 1].0) };
        let Some(p) = prev else { return true };
        let pk = self.p.tokens[p].kind;
        match pk {
            TokenKind::Operator
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::LBrace
            | TokenKind::Comma
            | TokenKind::Semicolon
            | TokenKind::Colon
            | TokenKind::Hash
            | TokenKind::Question
            | TokenKind::LineNumber => true,
            TokenKind::Keyword => {
                !matches!(keywords::lookup(self.text(p)).map(|k| k.kind), Some(KeywordKind::BuiltinFunction))
            }
            _ => false,
        }
    }

    fn space_between(&self, sig: &[(usize, bool)], n: usize, had_ws: bool, before: Option<usize>) -> bool {
        use TokenKind as K;
        let (p, _) = sig[n - 1];
        let (q, _) = sig[n];
        let pk = self.p.tokens[p].kind;
        let nk = self.p.tokens[q].kind;
        // A blank after a line-leading `#` would turn the line into a `#` comment.
        if pk == K::Hash && (nk.is_comment() || nk == K::LineContinuation) {
            return had_ws;
        }
        // `DATA _` has the item `_` instead
        if nk == K::LineContinuation && pk == K::Keyword && self.text(p).eq_ignore_ascii_case("DATA") {
            return false;
        }
        if nk.is_comment() || nk == K::LineContinuation {
            return true;
        }
        if pk == K::Label && nk == K::Colon {
            return false;
        }
        // `name :` at the start of a line must not become the label `name:`.
        if pk == K::Ident && nk == K::Colon && n == 1 && before.is_none() {
            return had_ws;
        }
        if matches!(nk, K::Comma) && pk == K::Keyword {
            return had_ws;
        }
        if matches!(nk, K::Comma | K::Semicolon | K::RParen | K::RBracket | K::RBrace | K::Colon) {
            return false;
        }
        if matches!(pk, K::LParen | K::LBracket | K::LBrace | K::Hash | K::At) {
            return false;
        }
        // What follows a lone `$` keeps its spacing: `$ IF` must not become the
        // metacommand `$IF`, nor `$ "{"` the start of an interpolated string.
        if pk == K::Dollar {
            return had_ws;
        }
        if pk == K::Dot || nk == K::Dot || pk == K::Ampersand || nk == K::Ampersand {
            return had_ws;
        }
        if matches!(pk, K::Comma | K::Semicolon | K::Colon) {
            return true;
        }
        // Letter ranges: `DEFINT A-Z`, `_DEFINE A-Z AS LONG`.
        let first = self.text(sig[0].0).to_ascii_uppercase();
        if matches!(first.as_str(), "DEFINT" | "DEFLNG" | "DEFSNG" | "DEFDBL" | "DEFSTR" | "_DEFINE")
            && (self.text(p) == "-" || self.text(q) == "-")
            && !(pk == K::Operator && nk == K::Operator)
        {
            return false;
        }
        if pk == K::Operator {
            // Two operators that had a blank between them keep it (`- =` is not `-=`).
            return !self.is_unary(sig, n - 1, before) || (nk == K::Operator && had_ws);
        }
        if nk == K::Operator {
            return true;
        }
        if nk == K::LParen || nk == K::LBracket || nk == K::LBrace {
            return match pk {
                K::Ident | K::Keyword | K::RParen | K::RBracket => had_ws,
                _ => true,
            };
        }
        if pk.is_wordlike() && nk.is_wordlike() {
            return true;
        }
        if matches!(pk, K::RParen | K::RBracket | K::RBrace) && nk.is_wordlike() {
            return true;
        }
        had_ws
    }
}

/// Records the depth (and library context) of every token.
fn assign(node: &Node, ctx: Ctx, out: &mut [Ctx]) {
    match node.kind {
        NodeKind::Block(kind) => {
            let lib = ctx.in_library || kind == BlockKind::DeclareLibrary;
            // (without its header, which another branch of a `$IF` has: also without that branch's CASE)
            let mut seen_case = node.header().is_none();
            for c in &node.children {
                match c {
                    Element::Token(t) => out[*t as usize] = ctx,
                    Element::Node(n) => match n.kind {
                        NodeKind::Body => {
                            let extra = if kind == BlockKind::Select && seen_case { 2 } else { 1 };
                            assign(n, Ctx { depth: ctx.depth + extra, in_library: lib }, out);
                        }
                        NodeKind::Statement(Role::Middle(BlockKind::Select)) => {
                            seen_case = true;
                            assign(n, Ctx { depth: ctx.depth + 1, in_library: lib }, out);
                        }
                        _ => assign(n, Ctx { depth: ctx.depth, in_library: lib }, out),
                    },
                }
            }
        }
        _ => {
            for c in &node.children {
                match c {
                    Element::Token(t) => out[*t as usize] = ctx,
                    Element::Node(n) => assign(n, ctx, out),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(s: &str) -> String {
        format(s, &Options::default())
    }

    #[test]
    fn indents_blocks() {
        let src = "sub s\nfor i=1 to 3\nif i>1 then\nprint i;\"x\",-i\nelse\nprint  -1\nend if\nnext\nend sub\n";
        let want = "SUB s\n    FOR i = 1 TO 3\n        IF i > 1 THEN\n            PRINT i; \"x\", -i\n        ELSE\n            PRINT -1\n        END IF\n    NEXT\nEND SUB\n";
        assert_eq!(fmt(src), want);
        assert_eq!(fmt(want), want);
    }

    #[test]
    fn indents_class_members() {
        let src = "class Counter\nn as long\nmethod Inc (by as long)\nme.n = me.n + by\nend method\nconstructor (n as long)\nme.n = n\nend constructor\nend class\nmethod = 1\nprint method\n";
        let want = "CLASS Counter\n    n AS LONG\n    METHOD Inc (by AS LONG)\n        me.n = me.n + by\n    END METHOD\n    CONSTRUCTOR (n AS LONG)\n        me.n = n\n    END CONSTRUCTOR\nEND CLASS\nmethod = 1\nPRINT method\n";
        assert_eq!(fmt(src), want);
        assert_eq!(fmt(want), want);
    }

    #[test]
    fn indents_properties_and_static_members() {
        let src = "class Dog\nstatic n as long = 0\nproperty get Size as long\nSize = n\nend property\nstatic sub Wipe\nn = 0\nend sub\nend class\nproperty = 1\n";
        let want = "CLASS Dog\n    STATIC n AS LONG = 0\n    PROPERTY GET Size AS LONG\n        Size = n\n    END PROPERTY\n    STATIC SUB Wipe\n        n = 0\n    END SUB\nEND CLASS\nproperty = 1\n";
        assert_eq!(fmt(src), want);
        assert_eq!(fmt(want), want);
    }

    #[test]
    fn names_that_open_a_block_elsewhere() {
        let src = "Try = 1\nenum = try - 1\ntry\nx = enum\ncatch Catch\nend try\nfinally = 2\nprint 1\n";
        let want = "Try = 1\nenum = try - 1\nTRY\n    x = enum\nCATCH Catch\nEND TRY\nfinally = 2\nPRINT 1\n";
        assert_eq!(fmt(src), want);
        assert_eq!(fmt(want), want);
    }

    #[test]
    fn indents_alternative_branches() {
        let src = "$IF WIN THEN\nfunction f&(a as long)\n$ELSE\nfunction f&(a as _offset)\n$END IF\nf& = 1\nend function\nselect case x\ncase 1\n$IF WIN THEN\nbeep\nend select\n$ELSE\ncls\ncase 2\nbeep\nend select\n$END IF\nprint 1\n";
        let want = "$IF WIN THEN\nFUNCTION f& (a AS LONG)\n$ELSE\nFUNCTION f& (a AS _OFFSET)\n$END IF\n    f& = 1\nEND FUNCTION\nSELECT CASE x\n    CASE 1\n        $IF WIN THEN\n        BEEP\nEND SELECT\n        $ELSE\n        CLS\n    CASE 2\n        BEEP\nEND SELECT\n$END IF\nPRINT 1\n";
        let want = want.replace("f& (", "f&(");
        assert_eq!(fmt(src), want);
        assert_eq!(fmt(&want), want);
    }

    #[test]
    fn select_labels_numbers() {
        let src = "SELECT CASE x\n' c\nCASE 1\ny=2\nCASE ELSE\nEND SELECT\n  start:\n   10 PRINT a ( 1 ) , b(2)\n";
        let want = "SELECT CASE x\n    ' c\n    CASE 1\n        y = 2\n    CASE ELSE\nEND SELECT\nstart:\n10 PRINT a (1), b(2)\n";
        assert_eq!(fmt(src), want);
    }

    #[test]
    fn keeps_data_strings_comments() {
        let src = "data  a  b ,\"x  y\" : print \"a  b\" 'x   y\r\nx = 1 _\r\n+2\r\n";
        let want = "DATA a  b ,\"x  y\": PRINT \"a  b\" 'x   y\r\nx = 1 _\r\n    + 2\r\n";
        assert_eq!(fmt(src), want);
    }

    #[test]
    fn library_names_keep_case() {
        let src = "declare library\nsub sleep (byval ms&)\nend declare\n";
        let opts = Options { keyword_case: KeywordCase::Upper, ..Options::default() };
        assert_eq!(format(src, &opts), "DECLARE LIBRARY\n    SUB sleep (BYVAL ms&)\nEND DECLARE\n");
        // the name on the next line, after _
        let src = "declare library\nsub zzz alias _\nSleep (byval ms&)\nfunction _\nsin# (byval x#)\nend declare\n";
        let out = format(src, &opts);
        assert!(out.contains("Sleep (BYVAL ms&)") && out.contains("sin#(BYVAL x#)"), "{out}");
    }

    #[test]
    fn lower_case_and_tabs() {
        let opts = Options { keyword_case: KeywordCase::Lower, indent: "\t".into(), ..Options::default() };
        assert_eq!(format("DO\nLOOP UNTIL INKEY$<>\"\"", &opts), "do\nloop until inkey$ <> \"\"");
        assert_eq!(format("WHILE 1\nCLS\nWEND\n", &opts), "while 1\n\tcls\nwend\n");
    }

    /// The check the corpus tests rest on: it lets through what the formatter may change and
    /// nothing else.
    #[test]
    fn equivalent_sees_every_change_of_the_program() {
        let a = "PRINT a; \"x  y\" ' note\nDATA one,  two\n";
        for same in ["print  a ;\"x  y\"   ' note\ndata one,  two\n", "PRINT a; _\n    \"x  y\" ' note\r\nDATA one,  two\r\n"] {
            assert_eq!(equivalent(a, same), Ok(()), "{same:?}");
        }
        for other in [
            "PRINT b; \"x  y\" ' note\nDATA one,  two\n",
            "PRINT A; \"x  y\" ' note\nDATA one,  two\n",
            "PRINT a; \"x y\" ' note\nDATA one,  two\n",
            "PRINT a, \"x  y\" ' note\nDATA one,  two\n",
            "PRINT a; \"x  y\" ' Note\nDATA one,  two\n",
            "PRINT a; \"x  y\" ' note\nDATA one, two\n",
            "PRINT a; \"x  y\" ' note\n\nDATA one,  two\n",
            "PRINT a; \"x  y\" ' note\n",
        ] {
            assert!(equivalent(a, other).is_err(), "{other:?}");
            assert!(equivalent(other, a).is_err(), "{other:?}");
        }
    }

    /// Old programs are CP437: the box drawing in their strings must not become UTF-8.
    #[test]
    fn a_file_keeps_its_encoding() {
        let opts = Options::default();
        assert_eq!(format_bytes(b"print \"\xC9\xCD\xBB\"\n", &opts), b"PRINT \"\xC9\xCD\xBB\"\n");
        assert_eq!(format_bytes("print \"╔═╗ ก\"\n".as_bytes(), &opts), "PRINT \"╔═╗ ก\"\n".as_bytes());
        assert_eq!(format_bytes(b"\xEF\xBB\xBFprint 1\n", &opts), b"\xEF\xBB\xBFPRINT 1\n");
    }

    #[test]
    fn line_endings() {
        let mixed = "cls\r\nbeep\nend";
        let with = |line_ending| format(mixed, &Options { line_ending, ..Options::default() });
        assert_eq!(with(LineEnding::Auto), "CLS\r\nBEEP\r\nEND", "as the first one");
        assert_eq!(with(LineEnding::Lf), "CLS\nBEEP\nEND");
        assert_eq!(with(LineEnding::CrLf), "CLS\r\nBEEP\r\nEND");
    }

    /// Spacing that would change what the line means is left alone.
    #[test]
    fn spacing_that_means_something_stays() {
        for line in ["DEFINT A-Z", "_DEFINE A-Z AS LONG", "x = -1", "x = a - -1", "PRINT -x; a - b", "x = (-1)", "IF -x THEN BEEP"] {
            assert_eq!(fmt(line), line);
        }
        assert_eq!(fmt("defint a - z"), "DEFINT a-z");
        assert_eq!(fmt("beep : cls"), "BEEP: CLS");
        assert_eq!(fmt("draw_it : cls"), "draw_it : CLS", "a call, not the label draw_it:");
    }

    /// A line the lexer cannot read is moved to its place and otherwise kept.
    #[test]
    fn a_line_with_an_error_is_only_indented() {
        assert_eq!(fmt("do\nprint   a ,\"never closed\nloop\n"), "DO\n    print   a ,\"never closed\nLOOP\n");
    }
}
