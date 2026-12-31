//! Per-file facts the server needs: symbols, include directives, and the
//! tokens that may refer to symbols.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use qb_syntax::{BlockKind, Node, NodeKind, Parse, Role, TokenKind, lex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Sub,
    Function,
    Type,
    Class,
    Field,
    /// a member of a CLASS that is called: METHOD, CONSTRUCTOR, SUB, FUNCTION
    Method,
    Const,
    Label,
    LineNumber,
    Variable,
}

/// A definition found in a file.
#[derive(Clone, Debug)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// Whole construct (block or statement).
    pub range: Range<usize>,
    /// The name token.
    pub name_range: Range<usize>,
    /// First line of the construct, for hovers.
    pub detail: String,
    /// Fields of a TYPE or CLASS, and the methods of a CLASS.
    pub children: Vec<Symbol>,
    /// Declared type of a variable or field (`List` in `DIM names AS List`);
    /// the base class of a CLASS.
    pub type_name: Option<String>,
    /// The SUB/FUNCTION a parameter or local variable belongs to (its whole
    /// block); `None` for main-module names.
    pub scope: Option<Range<usize>>,
}

impl Symbol {
    /// Whether its declaration makes the name seen in every procedure.
    pub fn is_global(&self) -> bool {
        self.scope.is_none() && (self.kind != SymbolKind::Variable || self.detail.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.eq_ignore_ascii_case("SHARED")))
    }

    /// Whether a variable is visible at `offset` of its file: main-module
    /// names everywhere, parameters and locals inside their procedure.
    pub fn visible_at(&self, offset: usize) -> bool {
        self.scope.as_ref().is_none_or(|r| r.contains(&offset))
    }

    /// Whether this is a member of a CLASS that gives a value back: a FUNCTION, or a
    /// METHOD with a type suffix.
    pub fn is_function_method(&self) -> bool {
        self.kind == SymbolKind::Method
            && (qb_syntax::strip_suffix(&self.name) != self.name || self.type_name.is_some() || self.detail.get(..8).is_some_and(|w| w.eq_ignore_ascii_case("FUNCTION")))
    }
}

/// A token that may refer to a symbol.
#[derive(Clone, Debug)]
pub struct NameRef {
    pub name: String,
    pub range: Range<usize>,
    /// Line-number reference (`GOTO 100`) or line-number definition.
    pub is_line_number: bool,
    /// It names a type: `DIM x AS Name`.
    pub is_type: bool,
}

/// What came before a token in its statement, for the words that mean something of their
/// own in one place only.
#[derive(Default)]
struct Before {
    /// the first word of the statement
    first: String,
    /// the text of the last token, in upper case
    last: Option<String>,
    /// how deep in parentheses
    depth: i32,
    /// commas outside parentheses
    commas: usize,
    /// between the two `/` of COMMON /block/
    in_slashes: bool,
    /// a `_` came: the statement goes on in the next line
    continued: bool,
}

impl Before {
    fn add(&mut self, kind: TokenKind, up: String) {
        match kind {
            TokenKind::LineContinuation => {
                self.continued = true;
                return;
            }
            TokenKind::Newline if self.continued => {
                self.continued = false;
                return;
            }
            TokenKind::Newline | TokenKind::Colon => {
                *self = Before::default();
                return;
            }
            // the statement after them is one of its own
            TokenKind::Keyword if up == "THEN" || up == "ELSE" => {
                *self = Before::default();
                return;
            }
            TokenKind::Label | TokenKind::LineNumber | TokenKind::Whitespace => return,
            TokenKind::LParen => self.depth += 1,
            TokenKind::RParen => self.depth -= 1,
            TokenKind::Comma if self.depth == 0 => self.commas += 1,
            TokenKind::Operator if up == "/" => self.in_slashes = !self.in_slashes,
            _ => {}
        }
        if self.first.is_empty() {
            self.first.clone_from(&up);
        }
        self.last = Some(up);
    }

    fn last_is(&self, word: &str) -> bool {
        self.last.as_deref() == Some(word)
    }

    /// Whether the word `up` is a part of the statement here, not a name.
    fn is_part(&self, up: &str) -> bool {
        match up {
            // LINE (x1, y1)-(x2, y2), color, BF
            "B" | "BF" => self.first == "LINE" && self.depth == 0 && self.commas == 2 && self.last_is(","),
            "LIST" => self.last_is("KEY"),
            "EVERYCASE" => self.last_is("SELECT"),
            "ABSOLUTE" | "INTERRUPT" | "INTERRUPTX" => self.last_is("CALL"),
            "FREE" => self.first == "TIMER" && self.depth == 0 && self.last_is(")"),
            "ALIAS" => self.depth == 0 && matches!(self.first.as_str(), "SUB" | "FUNCTION"),
            // SUB name ALIAS name_in_the_library, COMMON /block/
            _ => self.last_is("ALIAS") || (self.first == "COMMON" && self.in_slashes),
        }
    }

    /// Whether the name after it is that of a type.
    fn is_type(&self) -> bool {
        match self.first.as_str() {
            // CLASS Dog EXTENDS Animal
            "TYPE" | "CLASS" => self.last.as_ref() == Some(&self.first) || self.last_is("EXTENDS") || self.last_is("AS"),
            "OPEN" | "NAME" | "FIELD" => false,
            _ => ["AS", "_UNSIGNED", "UNSIGNED"].iter().any(|w| self.last_is(w)),
        }
    }
}

/// A block with names of its own: a SUB or FUNCTION, a method of a CLASS, a `DEF FN`.
#[derive(Clone, Debug)]
struct Procedure {
    range: Range<usize>,
    def_fn: bool,
    /// index of the one around it (only in a program with an unclosed block)
    outer: Option<usize>,
}

/// Where a symbol is: its index, and its child's when it is one.
type Place = (usize, Option<usize>);

#[derive(Clone, Debug)]
pub struct Analysis {
    pub symbols: Vec<Symbol>,
    /// (path as written, range of the directive)
    pub includes: Vec<(String, Range<usize>)>,
    pub refs: Vec<NameRef>,
    /// in source order
    procedures: Vec<Procedure>,
    /// indices of the CLASS symbols, in source order
    classes: Vec<usize>,
    /// base name -> start of the procedure it is local to -> its symbols
    names: HashMap<String, HashMap<Option<usize>, Vec<Place>>>,
}

impl Analysis {
    /// The innermost procedure around `offset`, by its index.
    fn innermost(&self, offset: usize) -> Option<usize> {
        let mut at = self.procedures.partition_point(|p| p.range.start <= offset).checked_sub(1);
        while let Some(i) = at.filter(|&i| !self.procedures[i].range.contains(&offset)) {
            at = self.procedures[i].outer;
        }
        at
    }

    /// The start of the procedure around `offset`; with `def_fn` also of a `DEF FN`. A
    /// `DEF FN` shares the module's variables, but its parameters are its own, so a
    /// name can mean two things in the module.
    pub fn procedure_at(&self, offset: usize, def_fn: bool) -> Option<usize> {
        let mut at = self.innermost(offset);
        while let Some(i) = at.filter(|&i| self.procedures[i].def_fn && !def_fn) {
            at = self.procedures[i].outer;
        }
        at.map(|i| self.procedures[i].range.start)
    }

    /// The name at `start`, as it was found in the source; the inner one of two.
    pub fn name_ref(&self, start: usize) -> Option<&NameRef> {
        let after = self.refs.partition_point(|r| r.range.start <= start);
        self.refs[..after].last().filter(|r| start < r.range.end)
    }

    /// Whether a SUB or FUNCTION is declared in a `DECLARE LIBRARY`: its body, and so its
    /// name, is in another language.
    pub fn is_external(&self, s: &Symbol) -> bool {
        matches!(s.kind, SymbolKind::Sub | SymbolKind::Function) && self.procedures.binary_search_by_key(&s.range.start, |p| p.range.start).is_err()
    }

    /// The CLASS around `offset`.
    pub fn class_at(&self, offset: usize) -> Option<&Symbol> {
        let before = self.classes.partition_point(|&i| self.symbols[i].range.start <= offset);
        self.classes[..before].last().map(|&i| &self.symbols[i]).filter(|c| c.range.contains(&offset))
    }

    /// The symbols (members included) called `base` ([`base_name`]) that are seen at
    /// `offset` of this file, or from another file (`None`), in source order.
    pub fn named(&self, base: &str, offset: Option<usize>) -> Vec<&Symbol> {
        let Some(of) = self.names.get(base) else { return Vec::new() };
        let mut places: Vec<Place> = of.get(&None).cloned().unwrap_or_default();
        let mut at = offset.and_then(|o| self.innermost(o));
        while let Some(i) = at {
            places.extend(of.get(&Some(self.procedures[i].range.start)).into_iter().flatten());
            at = self.procedures[i].outer;
        }
        places.sort_unstable();
        places.into_iter().map(|(i, child)| child.map_or(&self.symbols[i], |c| &self.symbols[i].children[c])).collect()
    }
}

/// Upper-case name with any type suffix removed.
pub fn base_name(name: &str) -> String {
    qb_syntax::strip_suffix(name).to_ascii_uppercase()
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().to_string()
}

/// Statements that give names a type by their first letter: `DEFINT I-N`.
pub const LETTER_WORDS: &[&str] = &["DEFINT", "DEFLNG", "DEFSNG", "DEFDBL", "DEFSTR", "_DEFINE"];

const JUMP_WORDS: &[&str] = &["GOTO", "GOSUB", "THEN", "ELSE", "RESTORE", "RESUME", "RETURN", "RUN"];

pub fn analyze(p: &Parse) -> Analysis {
    let text = &p.text;
    let mut symbols = Vec::new();
    let mut includes = Vec::new();
    let mut refs = Vec::new();

    // Include directives, labels, line numbers and references come from the token stream.
    let mut prev_sig: Option<(TokenKind, String)> = None;
    let mut in_jump_list = false;
    let mut in_letters = false;
    let mut before = Before::default();
    for t in &p.tokens {
        let s = t.text(text);
        match t.kind {
            TokenKind::MetaComment | TokenKind::Metacommand => {
                if let Some(path) = qb_syntax::include_path(s) {
                    includes.push((path.to_string(), t.range()));
                }
            }
            TokenKind::Label => {
                symbols.push(Symbol {
                    name: s.to_string(),
                    kind: SymbolKind::Label,
                    range: t.range(),
                    name_range: t.range(),
                    detail: format!("{s}:"),
                    children: Vec::new(),
                    type_name: None,
                    scope: None,
                });
                refs.push(NameRef { name: s.to_string(), range: t.range(), is_line_number: false, is_type: false });
            }
            TokenKind::LineNumber => {
                symbols.push(Symbol {
                    name: s.to_string(),
                    kind: SymbolKind::LineNumber,
                    range: t.range(),
                    name_range: t.range(),
                    detail: format!("line {s}"),
                    children: Vec::new(),
                    type_name: None,
                    scope: None,
                });
                refs.push(NameRef { name: s.to_string(), range: t.range(), is_line_number: true, is_type: false });
            }
            // the letters of `DEFINT I-N` are not names
            TokenKind::Ident if in_letters || before.is_part(&s.to_ascii_uppercase()) => {}
            TokenKind::Ident => {
                refs.push(NameRef { name: s.to_string(), range: t.range(), is_line_number: false, is_type: before.is_type() });
                // the constructor of a class is called with the name of the class in its own
                if let Some(class) = constructed_class(s) {
                    let start = t.start as usize + GENERATED.len();
                    refs.push(NameRef { name: class.to_string(), range: start..start + class.len(), is_line_number: false, is_type: true });
                }
            }
            // a field with the name of a word: `a(1).name`
            TokenKind::Keyword if before.last_is(".") => refs.push(NameRef { name: s.to_string(), range: t.range(), is_line_number: false, is_type: false }),
            TokenKind::String if is_interpolated(text, t.start as usize) => interpolated_names(text, t.range(), 0, &mut refs),
            TokenKind::Number => {
                let after_jump = prev_sig.as_ref().is_some_and(|(k, w)| *k == TokenKind::Keyword && JUMP_WORDS.contains(&w.as_str()));
                if (after_jump || in_jump_list) && s.bytes().all(|b| b.is_ascii_digit()) {
                    refs.push(NameRef { name: s.to_string(), range: t.range(), is_line_number: true, is_type: false });
                }
            }
            _ => {}
        }
        if !t.kind.is_trivia() {
            let up = s.to_ascii_uppercase();
            // `ON x GOTO 10, 20, 30`
            if t.kind == TokenKind::Keyword && (up == "GOTO" || up == "GOSUB") {
                in_jump_list = true;
            } else if !matches!(t.kind, TokenKind::Comma | TokenKind::Number | TokenKind::Ident) {
                in_jump_list = false;
            }
            if t.kind == TokenKind::Keyword || !in_letters {
                in_letters = LETTER_WORDS.contains(&up.as_str());
            }
            prev_sig = Some((t.kind, up));
        }
        if t.kind == TokenKind::Newline || t.kind == TokenKind::Colon {
            in_jump_list = false;
            in_letters = false;
        }
        before.add(t.kind, s.to_ascii_uppercase());
    }

    let mut procedures: Vec<Procedure> = Vec::new();
    collect_defs(p, &p.root, &mut symbols, &mut procedures, None, None);
    symbols.sort_by_key(|s| s.range.start);
    // where such a field is declared
    let known: HashSet<usize> = refs.iter().map(|r| r.range.start).collect();
    let fields = symbols.iter().flat_map(|s| &s.children).filter(|m| !known.contains(&m.name_range.start));
    refs.extend(fields.map(|m| NameRef { name: m.name.clone(), range: m.name_range.clone(), is_line_number: false, is_type: false }));
    refs.sort_by_key(|r| r.range.start);
    let mut open: Vec<usize> = Vec::new();
    for i in 0..procedures.len() {
        while open.pop_if(|&mut o| procedures[o].range.end <= procedures[i].range.start).is_some() {}
        procedures[i].outer = open.last().copied();
        open.push(i);
    }
    let mut names: HashMap<String, HashMap<Option<usize>, Vec<Place>>> = HashMap::new();
    for (i, s) in symbols.iter().enumerate() {
        names.entry(base_name(&s.name)).or_default().entry(s.scope.as_ref().map(|r| r.start)).or_default().push((i, None));
        for (c, m) in s.children.iter().enumerate() {
            names.entry(base_name(&m.name)).or_default().entry(None).or_default().push((i, Some(c)));
        }
    }
    let classes = symbols.iter().enumerate().filter(|(_, s)| s.kind == SymbolKind::Class).map(|(i, _)| i).collect();
    Analysis { symbols, includes, refs, procedures, classes, names }
}

/// What the compiler puts before the name of a class to name its procedures.
pub const GENERATED: &str = "__QBNEX_";

/// `Dog` for `__QBNEX_Dog_CTOR`.
pub fn constructed_class(name: &str) -> Option<&str> {
    let (prefix, rest) = name.split_at_checked(GENERATED.len())?;
    let (class, end) = rest.split_at_checked(rest.len().checked_sub("_CTOR".len())?)?;
    (prefix.eq_ignore_ascii_case(GENERATED) && end.eq_ignore_ascii_case("_CTOR") && !class.is_empty()).then_some(class)
}

/// Whether the string at `start` is a `$"... {name} ..."`: the `$` before it does not end
/// a name.
fn is_interpolated(text: &str, start: usize) -> bool {
    let name_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    text[..start].strip_suffix('$').is_some_and(|before| !before.bytes().next_back().is_some_and(name_byte))
}

/// The names in the `{}` of an interpolated string, by the compiler's rules: `{{` is a
/// brace, and an expression can hold strings and braces of its own. `level`: the number
/// of interpolated strings around this one.
fn interpolated_names(text: &str, string: Range<usize>, level: usize, refs: &mut Vec<NameRef>) {
    /// Deeper strings are left out: no program nests so many, a damaged file can.
    const MOST_LEVELS: usize = 64;
    if level > MOST_LEVELS {
        return;
    }
    let b = text.as_bytes();
    let end = string.end - 1;
    let mut i = string.start + 1;
    while i < end {
        if (b[i] == b'{' || b[i] == b'}') && i + 1 < end && b[i + 1] == b[i] {
            i += 2;
            continue;
        }
        if b[i] != b'{' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let (mut depth, mut quoted) = (1, false);
        i = start;
        while i < end {
            match b[i] {
                b'"' => quoted = !quoted,
                b'{' if !quoted => depth += 1,
                b'}' if !quoted => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            i += 1;
        }
        let expression = &text[start..i];
        let mut after_dot = false;
        for t in lex(expression) {
            let range = start + t.start as usize..start + t.end as usize;
            let is_field = std::mem::replace(&mut after_dot, t.kind == TokenKind::Dot);
            match t.kind {
                TokenKind::Keyword if !is_field => {}
                TokenKind::Ident | TokenKind::Keyword => refs.push(NameRef { name: t.text(expression).to_string(), range, is_line_number: false, is_type: false }),
                TokenKind::String if is_interpolated(expression, t.start as usize) => interpolated_names(text, range, level + 1, refs),
                _ => {}
            }
        }
        i += 1;
    }
}

fn sig_tokens(p: &Parse, stmt: &Node) -> Vec<(TokenKind, Range<usize>, String)> {
    stmt.token_indices()
        .into_iter()
        .map(|i| p.tokens[i as usize])
        .filter(|t| !t.kind.is_trivia())
        .map(|t| (t.kind, t.range(), t.text(&p.text).to_string()))
        .collect()
}

fn is_name(k: TokenKind) -> bool {
    matches!(k, TokenKind::Ident | TokenKind::Keyword)
}

/// The fields a line of a TYPE or CLASS declares: `x AS LONG`, or `AS LONG x, y`.
fn fields(p: &Parse, stmt: &Node) -> Vec<Symbol> {
    let mut sig = sig_tokens(p, stmt);
    // `STATIC count AS LONG`, one for all objects
    if sig.len() > 2 && sig[0].2.eq_ignore_ascii_case("STATIC") && !sig[1].2.eq_ignore_ascii_case("AS") {
        sig.remove(0);
    }
    let is = |i: usize, word: &str| sig.get(i).is_some_and(|t| t.2.eq_ignore_ascii_case(word));
    let (ty, names) = if is(0, "AS") {
        let ty = if is(1, "_UNSIGNED") { 2 } else { 1 };
        // `AS STRING * 8 name`
        let first = if is(ty + 1, "*") { ty + 3 } else { ty + 1 };
        (ty, (first..sig.len()).filter(|&i| i == first || is(i - 1, ",")).collect())
    } else if is(1, "AS") {
        (2, vec![0])
    } else {
        return Vec::new();
    };
    let type_name = sig.get(ty).filter(|t| is_name(t.0)).map(|t| t.2.clone());
    let range = stmt.range(&p.tokens);
    names
        .into_iter()
        .map(|i| &sig[i])
        .filter(|t| is_name(t.0))
        .map(|t| Symbol {
            name: t.2.clone(),
            kind: SymbolKind::Field,
            range: range.clone(),
            name_range: t.1.clone(),
            detail: first_line(&p.text[range.clone()]),
            children: Vec::new(),
            type_name: type_name.clone(),
            scope: None,
        })
        .collect()
}

/// The symbol a block defines, named by word `name` of its header.
fn block_symbol(p: &Parse, block: &Node, kind: SymbolKind, name: usize) -> Option<Symbol> {
    let header = block.header()?;
    sig_tokens(p, header).get(name).filter(|t| is_name(t.0)).map(|t| Symbol {
        name: t.2.clone(),
        kind,
        range: block.range(&p.tokens),
        name_range: t.1.clone(),
        detail: first_line(&p.text[header.range(&p.tokens)]),
        children: Vec::new(),
        type_name: None,
        scope: None,
    })
}

/// The symbol of a member of a CLASS that is called: `STATIC FUNCTION name`,
/// `PROPERTY GET name`, ... Its type is what it gives, `(...) AS type`.
fn member_symbol(p: &Parse, block: &Node, member: BlockKind) -> Option<Symbol> {
    let sig = sig_tokens(p, block.header()?);
    let is = |i: usize, words: &[&str]| sig.get(i).is_some_and(|t| words.iter().any(|w| t.2.eq_ignore_ascii_case(w)));
    let mut name = usize::from(member != BlockKind::Constructor) + usize::from(is(0, &["STATIC"]));
    if member == BlockKind::Property && is(name, &["GET", "SET", "LET"]) && sig.get(name + 1).is_some_and(|t| is_name(t.0)) && !is(name + 1, &["AS"]) {
        name += 1;
    }
    let mut s = block_symbol(p, block, SymbolKind::Method, name)?;
    if let [.., before, ty] = &sig[..]
        && before.2.eq_ignore_ascii_case("AS")
        && is_name(ty.0)
    {
        s.type_name = Some(ty.2.clone());
    }
    Some(s)
}

/// `within`: the innermost block around `node`.
fn collect_defs(p: &Parse, node: &Node, out: &mut Vec<Symbol>, procedures: &mut Vec<Procedure>, within: Option<BlockKind>, scope: Option<&Range<usize>>) {
    let in_library = within == Some(BlockKind::DeclareLibrary);
    for child in node.child_nodes() {
        match child.kind {
            NodeKind::Block(kind) => {
                // (without one, the header is in another branch of a `$IF`)
                let Some(header) = child.header() else {
                    collect_defs(p, child, out, procedures, Some(kind), scope);
                    continue;
                };
                let sig = sig_tokens(p, header);
                let block_range = child.range(&p.tokens);
                let procedure = kind.is_procedure() || kind == BlockKind::DefFn;
                if procedure {
                    procedures.push(Procedure { range: block_range.clone(), def_fn: kind == BlockKind::DefFn, outer: None });
                    // (a CLASS has its members already)
                    if within != Some(BlockKind::Class) {
                        out.extend(block_symbol(p, child, if kind == BlockKind::Sub { SymbolKind::Sub } else { SymbolKind::Function }, 1));
                    }
                    for (i, ty) in params(&sig) {
                        let t = &sig[i];
                        out.push(Symbol {
                            name: t.2.clone(),
                            kind: SymbolKind::Variable,
                            range: t.1.clone(),
                            name_range: t.1.clone(),
                            detail: ty.as_ref().map_or_else(|| t.2.clone(), |ty| format!("{} AS {ty}", t.2)),
                            children: Vec::new(),
                            type_name: ty,
                            scope: Some(block_range.clone()),
                        });
                    }
                }
                if let BlockKind::Type | BlockKind::Class = kind
                    && let Some(mut s) = block_symbol(p, child, if kind == BlockKind::Type { SymbolKind::Type } else { SymbolKind::Class }, 1)
                {
                    for part in child.child_nodes().filter(|n| n.kind == NodeKind::Body).flat_map(Node::child_nodes) {
                        match part.kind {
                            NodeKind::Block(member) if member.is_procedure() => {
                                s.children.extend(member_symbol(p, part, member));
                            }
                            NodeKind::Statement(_) => s.children.extend(fields(p, part)),
                            _ => {}
                        }
                    }
                    if kind == BlockKind::Class && sig.get(2).is_some_and(|t| t.2.eq_ignore_ascii_case("EXTENDS")) {
                        s.type_name = sig.get(3).map(|t| t.2.clone());
                    }
                    out.push(s);
                }
                if kind != BlockKind::Type {
                    // A procedure's header holds its parameters (above); other
                    // headers can be definitions (`IF ... THEN DIM`). Bodies
                    // hold more definitions.
                    let inner = if procedure { Some(&block_range) } else { scope };
                    if !procedure {
                        statement_defs(p, header, out, in_library, scope);
                    }
                    collect_defs(p, child, out, procedures, Some(kind), inner);
                }
            }
            NodeKind::Statement(_) => statement_defs(p, child, out, in_library, scope),
            NodeKind::Body | NodeKind::Root => collect_defs(p, child, out, procedures, within, scope),
        }
    }
}

/// Parameters in a SUB/FUNCTION header, `(a AS List, OPTIONAL b$ = "", c() AS Box)`:
/// the index in `sig` of each name and its declared type.
fn params(sig: &[(TokenKind, Range<usize>, String)]) -> Vec<(usize, Option<String>)> {
    let Some(open) = sig.iter().position(|t| t.0 == TokenKind::LParen) else { return Vec::new() };
    let mut out: Vec<(usize, Option<String>)> = Vec::new();
    let (mut depth, mut expect_name, mut after_as) = (0, true, false);
    for (i, t) in sig.iter().enumerate().skip(open) {
        match t.0 {
            TokenKind::LParen => {
                depth += 1;
                if depth == 1 {
                    continue;
                }
            }
            TokenKind::RParen => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            TokenKind::Comma if depth == 1 => {
                (expect_name, after_as) = (true, false);
                continue;
            }
            _ => {}
        }
        if depth != 1 {
            continue;
        }
        let up = t.2.to_ascii_uppercase();
        if after_as {
            after_as = false;
            if let Some(last) = out.last_mut().filter(|_| is_name(t.0)) {
                last.1 = Some(t.2.clone());
            }
        } else if is_name(t.0) && up == "AS" {
            after_as = true;
        } else if expect_name && !(is_name(t.0) && matches!(up.as_str(), "BYVAL" | "BYREF" | "OPTIONAL")) && t.0 == TokenKind::Ident {
            out.push((i, None));
            expect_name = false;
        }
    }
    out
}

fn statement_defs(p: &Parse, stmt: &Node, out: &mut Vec<Symbol>, in_library: bool, scope: Option<&Range<usize>>) {
    if !matches!(stmt.kind, NodeKind::Statement(Role::Plain | Role::Open(_))) {
        return;
    }
    let sig = sig_tokens(p, stmt);
    let Some(first) = sig.first() else { return };
    let head = first.2.to_ascii_uppercase();
    let range = stmt.range(&p.tokens);
    let detail = first_line(&p.text[range.clone()]);
    // `DIM SHARED` in a procedure declares for the whole program
    let modifier = |t: &&(TokenKind, Range<usize>, String)| matches!(t.2.to_ascii_uppercase().as_str(), "SHARED" | "_PRESERVE" | "PRESERVE");
    let shared = head != "SHARED" && sig.iter().skip(1).take_while(modifier).any(|t| t.2.eq_ignore_ascii_case("SHARED"));
    let push = |out: &mut Vec<Symbol>, kind, t: &(TokenKind, Range<usize>, String)| {
        out.push(Symbol {
            name: t.2.clone(),
            kind,
            range: range.clone(),
            name_range: t.1.clone(),
            detail: detail.clone(),
            children: Vec::new(),
            type_name: None,
            // Only variables are local; a CONST in a SUB is found program-wide as before.
            scope: if kind == SymbolKind::Variable && !shared { scope.cloned() } else { None },
        })
    };
    match head.as_str() {
        // External procedures in DECLARE LIBRARY.
        "SUB" | "FUNCTION" if in_library => {
            if let Some(t) = sig.get(1).filter(|t| is_name(t.0)) {
                push(out, if head == "SUB" { SymbolKind::Sub } else { SymbolKind::Function }, t);
            }
        }
        "CONST" => {
            // CONST a = 1, b = 2
            let mut depth = 0;
            for (i, t) in sig.iter().enumerate().skip(1) {
                match t.0 {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => depth -= 1,
                    _ => {}
                }
                let starts_item = i == 1 || (depth == 0 && sig[i - 1].0 == TokenKind::Comma);
                if starts_item && t.0 == TokenKind::Ident && sig.get(i + 1).is_some_and(|n| n.2 == "=") {
                    push(out, SymbolKind::Const, t);
                }
            }
        }
        "DIM" | "REDIM" | "COMMON" | "STATIC" | "SHARED" => {
            let mut depth = 0;
            let mut expect_name = true;
            let mut after_as = false;
            // QB64 `DIM AS LONG a, b` puts the type first; it then applies to every name.
            let mut lead_type: Option<String> = None;
            let mut own_var: Option<usize> = None;
            for (i, t) in sig.iter().enumerate().skip(1) {
                // the length in `SHARED AS STRING * size a, b`
                if sig[i - 1].2 == "*" {
                    continue;
                }
                match t.0 {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => depth -= 1,
                    TokenKind::Comma if depth == 0 => {
                        expect_name = true;
                        after_as = false;
                        continue;
                    }
                    _ => {}
                }
                if depth != 0 {
                    continue;
                }
                let up = t.2.to_ascii_uppercase();
                if after_as {
                    // DIM d AS NEW Dog(...)
                    if up == "NEW" && sig.get(i + 1).is_some_and(|n| n.0 == TokenKind::Ident) {
                        continue;
                    }
                    after_as = false;
                    if is_name(t.0) {
                        match own_var.filter(|_| !expect_name) {
                            Some(i) => out[i].type_name = Some(t.2.clone()),
                            None => lead_type = Some(t.2.clone()),
                        }
                    }
                    continue;
                }
                if t.0 == TokenKind::Keyword && up == "AS" {
                    after_as = true;
                    continue;
                }
                if expect_name {
                    // Skip modifiers.
                    if t.0 == TokenKind::Keyword && matches!(up.as_str(), "SHARED" | "_PRESERVE" | "PRESERVE") {
                        continue;
                    }
                    if t.0 == TokenKind::Ident {
                        push(out, SymbolKind::Variable, t);
                        let i = out.len() - 1;
                        out[i].type_name = lead_type.clone();
                        own_var = Some(i);
                        expect_name = false;
                    }
                }
            }
        }
        _ => {}
    }
}

/// The identifier segment at `offset` (dotted names are split at `.`), with
/// its byte range and whether it follows a dot (`p.x`, or `a(1).x` where the
/// dot is a token of its own after the index).
pub fn word_at(p: &Parse, offset: usize) -> Option<(TokenKind, String, Range<usize>, bool)> {
    let at = |t: &qb_syntax::Token| !t.kind.is_trivia();
    let i = p
        .tokens
        .iter()
        .position(|t| (t.start as usize) <= offset && offset < t.end as usize && at(t))
        .or_else(|| p.tokens.iter().position(|t| t.end as usize == offset && at(t)))?;
    let tok = &p.tokens[i];
    let text = tok.text(&p.text);
    let r = tok.range();
    let after_index = i >= 2 && p.tokens[i - 1].kind == TokenKind::Dot && p.tokens[i - 2].kind == TokenKind::RParen;
    if tok.kind == TokenKind::Ident && text.contains('.') {
        let rel = offset.saturating_sub(r.start).min(text.len());
        let seg_start = text[..rel].rfind('.').map_or(0, |i| i + 1);
        let seg_end = text[rel..].find('.').map_or(text.len(), |i| rel + i);
        let member = seg_start > 0 || after_index;
        return Some((tok.kind, text[seg_start..seg_end].to_string(), r.start + seg_start..r.start + seg_end, member));
    }
    Some((tok.kind, text.to_string(), r, tok.kind == TokenKind::Ident && after_index))
}

/// The dotted name before `offset` on its line, split at `.`: `names.Ad`
/// gives `["names", "Ad"]`, `p.items.` gives `["p", "items", ""]`. An array
/// index is skipped, so `boxes(i + 1).Ad` gives `["boxes", "Ad"]`. Empty when
/// the text there is not a name.
pub fn dotted_before(text: &str, offset: usize) -> Vec<&str> {
    dotted_span(text, offset).map(|(_, parts)| parts).unwrap_or_default()
}

/// As [`dotted_before`], with the byte offset where the dotted name starts.
pub fn dotted_span(text: &str, offset: usize) -> Option<(usize, Vec<&str>)> {
    let b = text.as_bytes();
    let name_byte = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'.';
    let mut end = offset.min(text.len());
    let mut pieces = Vec::new();
    let start = loop {
        let mut start = end;
        while start > 0 && name_byte(b[start - 1]) {
            start -= 1;
        }
        pieces.push(&text[start..end]);
        if !(text[start..end].starts_with('.') && start > 0 && b[start - 1] == b')') {
            break start;
        }
        // Back over the balanced index `( ... )` on this line.
        let mut depth = 0;
        let mut i = start;
        loop {
            i = i.checked_sub(1)?;
            match b[i] {
                b')' => depth += 1,
                b'(' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                b'\n' | b'\r' => return None,
                _ => {}
            }
        }
        end = i;
    };
    pieces.reverse();
    if !pieces[0].starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        return None;
    }
    let mut parts: Vec<&str> = pieces[0].split('.').collect();
    for p in &pieces[1..] {
        parts.extend(p.split('.').skip(1));
    }
    Some((start, parts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_definitions() {
        let src = "CONST A = 1, B$ = \"x\"\nTYPE pt\nx AS INTEGER\ny AS INTEGER\nEND TYPE\nDIM SHARED p AS pt, q(10)\nstart:\nSUB s (n)\nGOTO 100\nEND SUB\nFUNCTION f$ ()\nEND FUNCTION\n100 PRINT\n";
        let a = analyze(&qb_syntax::parse(src));
        let names: Vec<(&str, SymbolKind)> = a.symbols.iter().map(|s| (s.name.as_str(), s.kind)).collect();
        assert_eq!(
            names,
            vec![
                ("A", SymbolKind::Const),
                ("B$", SymbolKind::Const),
                ("pt", SymbolKind::Type),
                ("p", SymbolKind::Variable),
                ("q", SymbolKind::Variable),
                ("start", SymbolKind::Label),
                ("s", SymbolKind::Sub),
                ("n", SymbolKind::Variable),
                ("f$", SymbolKind::Function),
                ("100", SymbolKind::LineNumber),
            ]
        );
        assert_eq!(a.symbols[2].children.len(), 2);
        assert!(a.refs.iter().any(|r| r.is_line_number && r.name == "100" && r.range.start < 120));
        assert_eq!(base_name("f$"), "F");
        assert_eq!(base_name("x~&"), "X");
    }

    #[test]
    fn letters_of_a_type_statement_are_not_names() {
        let a = analyze(&qb_syntax::parse("DEFINT I-K, X\n_DEFINE A-B AS LONG\ni = x\nDEFSTR S: s = b\n"));
        let names: Vec<&str> = a.refs.iter().map(|r| r.name.as_str()).filter(|n| *n != "_DEFINE").collect();
        assert_eq!(names, ["i", "x", "s", "b"]);
    }

    #[test]
    fn words_that_belong_to_their_statement() {
        let names = |src: &str| analyze(&qb_syntax::parse(src)).refs.iter().map(|r| if r.is_type { format!("AS {}", r.name) } else { r.name.clone() }).collect::<Vec<_>>();
        assert_eq!(names("LINE (b, 2)-(3, bf), b, BF, bf\nLINE -(1, 2), , _\n B\n"), ["b", "bf", "b", "bf"]);
        assert_eq!(names("KEY LIST: list = 1: SELECT EVERYCASE x\nCALL ABSOLUTE(a)"), ["list", "x", "a"]);
        assert_eq!(names("COMMON /block/ x\nSUB q ALIAS zz (alias)\n"), ["x", "q", "alias"]);
        assert_eq!(names("DIM list AS List, n AS _UNSIGNED LONG\nIF n THEN OPEN f$ FOR INPUT AS n\nNAME a AS b"), ["list", "AS List", "n", "n", "f$", "n", "a", "b"]);
        assert_eq!(names("TIMER(t) FREE: free = t\nDIM k AS UNSIGNED BIT * 5"), ["t", "free", "t", "k", "AS UNSIGNED", "AS BIT"]);
        assert_eq!(names("TYPE r\nname AS LONG\nEND TYPE\na(1).name = 2"), ["AS r", "name", "a", "name"]);
        assert_eq!(names("CLASS Dog EXTENDS Animal\nEND CLASS\ntype = class"), ["AS Dog", "AS Animal"]);
    }

    /// Every level of nesting used stack: a line of 40 KB ended the server.
    #[test]
    fn deeply_nested_interpolation() {
        let nested = |n: usize| format!("PRINT {}x{}\n", "$\"{".repeat(n), "}\"".repeat(n));
        let mut refs = Vec::new();
        for n in [2, 20_000] {
            let text = nested(n);
            let end = text.trim_end().len();
            interpolated_names(&text, 7..end, 0, &mut refs);
        }
    }

    #[test]
    fn names_in_interpolated_strings() {
        let src = "PRINT $\"é {{no}} {n% + 1} {f$(\"}{x\", $\"{deep}\")} no\"; a$\"{no}\"; \"{no}\"\n";
        let a = analyze(&qb_syntax::parse(src));
        assert_eq!(a.refs.iter().map(|r| &src[r.range.clone()]).collect::<Vec<_>>(), ["n%", "f$", "deep", "a$"]);
        for broken in ["$\"{", "$\"{a", "$\"{a\"", "$\"}{\"", "$\"{{{\"", "$\"{\"\"", "$\"{é}\""] {
            analyze(&qb_syntax::parse(broken));
        }
    }

    #[test]
    fn the_length_of_a_leading_type_is_no_declaration() {
        let a = analyze(&qb_syntax::parse("SUB s\nSHARED AS STRING * size v, w()\nEND SUB\n"));
        let names: Vec<&str> = a.symbols.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["s", "v", "w"]);
    }

    #[test]
    fn records_declared_types() {
        let src = "TYPE Box\nitems AS List\nEND TYPE\nDIM names AS List, n AS INTEGER, k\nDIM AS Dict a, b\nREDIM q(5) AS Box\n";
        let a = analyze(&qb_syntax::parse(src));
        let ty = |n: &str| a.symbols.iter().find(|s| s.name == n).and_then(|s| s.type_name.as_deref());
        assert_eq!(ty("names"), Some("List"));
        assert_eq!(ty("n"), Some("INTEGER"));
        assert_eq!(ty("k"), None);
        assert_eq!((ty("a"), ty("b")), (Some("Dict"), Some("Dict")));
        assert_eq!(ty("q"), Some("Box"));
        assert!(a.symbols.iter().all(|s| s.name != "Dict"));
        assert_eq!(a.symbols[0].children[0].type_name.as_deref(), Some("List"));
        // the type first, for every field of the line
        let a = analyze(&qb_syntax::parse("TYPE Rec\nAS LONG x, y\nAS _UNSIGNED LONG u,v\nAS STRING * 8 tag\nAS Box b\nz AS SINGLE\nEND TYPE\n"));
        let fields: Vec<(&str, Option<&str>)> = a.symbols[0].children.iter().map(|f| (f.name.as_str(), f.type_name.as_deref())).collect();
        assert_eq!(fields, vec![("x", Some("LONG")), ("y", Some("LONG")), ("u", Some("LONG")), ("v", Some("LONG")), ("tag", Some("STRING")), ("b", Some("Box")), ("z", Some("SINGLE"))]);
    }

    #[test]
    fn splits_dotted_text_before_cursor() {
        assert_eq!(dotted_before("PRINT names.Ad", 14), vec!["names", "Ad"]);
        assert_eq!(dotted_before("x = p.items.", 12), vec!["p", "items", ""]);
        assert_eq!(dotted_before("PRINT ", 6), Vec::<&str>::new());
        assert_eq!(dotted_before("x = 1.5", 7), Vec::<&str>::new());
        assert_eq!(dotted_before("boxes(i + 1).Ad", 15), vec!["boxes", "Ad"]);
        assert_eq!(dotted_before("a(f(1)).b(2).", 13), vec!["a", "b", ""]);
        assert_eq!(dotted_before("x = (1).", 8), Vec::<&str>::new());
        assert_eq!(dotted_span("PRINT b(1).items.Add", 20), Some((6, vec!["b", "items", "Add"])));
    }

    #[test]
    fn parameters_and_locals_are_scoped() {
        let src = "DIM g AS Dict\nSUB s (BYVAL n AS LONG, l AS List, OPTIONAL t$ = \"(,)\", a() AS Box)\nDIM k AS Set\nEND SUB\n";
        let a = analyze(&qb_syntax::parse(src));
        let var = |n: &str| a.symbols.iter().find(|s| s.name == n && s.kind == SymbolKind::Variable).unwrap();
        assert_eq!(var("g").scope, None);
        let sub = a.symbols.iter().find(|s| s.kind == SymbolKind::Sub).unwrap();
        for (n, ty) in [("n", Some("LONG")), ("l", Some("List")), ("t$", None), ("a", Some("Box")), ("k", Some("Set"))] {
            assert_eq!(var(n).type_name.as_deref(), ty, "{n}");
            assert_eq!(var(n).scope.as_ref(), Some(&sub.range), "{n}");
        }
        assert!(var("l").visible_at(sub.range.start + 1) && !var("l").visible_at(0));
    }}
