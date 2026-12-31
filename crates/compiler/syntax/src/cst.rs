//! Concrete syntax tree: statements grouped into blocks. Lossless: walking the
//! tree in order visits every token exactly once.

use crate::lexer::{Token, TokenKind, lex};

/// Deepest block nesting the tree keeps; an opener beyond it is a plain statement
/// with an error (real programs stay far below).
const MAX_BLOCK_DEPTH: usize = 256;

/// Kinds of block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockKind {
    If,
    For,
    Do,
    While,
    Select,
    Sub,
    Function,
    Type,
    DefFn,
    DeclareLibrary,
    Class,
    /// `METHOD` of a CLASS (its `SUB`s and `FUNCTION`s keep their own kind).
    Method,
    Constructor,
    /// `PROPERTY GET name` and `PROPERTY SET name` of a CLASS.
    Property,
    Enum,
    Try,
}

impl BlockKind {
    /// SUB, FUNCTION, METHOD, PROPERTY or CONSTRUCTOR: what a CLASS has as members.
    pub fn is_procedure(self) -> bool {
        matches!(self, BlockKind::Sub | BlockKind::Function | BlockKind::Method | BlockKind::Constructor | BlockKind::Property)
    }
    /// Opening keyword(s), for messages.
    pub fn opener(self) -> &'static str {
        match self {
            BlockKind::If => "IF",
            BlockKind::For => "FOR",
            BlockKind::Do => "DO",
            BlockKind::While => "WHILE",
            BlockKind::Select => "SELECT CASE",
            BlockKind::Sub => "SUB",
            BlockKind::Function => "FUNCTION",
            BlockKind::Type => "TYPE",
            BlockKind::DefFn => "DEF FN",
            BlockKind::DeclareLibrary => "DECLARE LIBRARY",
            BlockKind::Class => "CLASS",
            BlockKind::Method => "METHOD",
            BlockKind::Constructor => "CONSTRUCTOR",
            BlockKind::Property => "PROPERTY",
            BlockKind::Enum => "ENUM",
            BlockKind::Try => "TRY",
        }
    }
    /// Closing keyword(s), for messages.
    pub fn closer(self) -> &'static str {
        match self {
            BlockKind::If => "END IF",
            BlockKind::For => "NEXT",
            BlockKind::Do => "LOOP",
            BlockKind::While => "WEND",
            BlockKind::Select => "END SELECT",
            BlockKind::Sub => "END SUB",
            BlockKind::Function => "END FUNCTION",
            BlockKind::Type => "END TYPE",
            BlockKind::DefFn => "END DEF",
            BlockKind::DeclareLibrary => "END DECLARE",
            BlockKind::Class => "END CLASS",
            BlockKind::Method => "END METHOD",
            BlockKind::Constructor => "END CONSTRUCTOR",
            BlockKind::Property => "END PROPERTY",
            BlockKind::Enum => "END ENUM",
            BlockKind::Try => "END TRY",
        }
    }
}

/// What a statement does to the block structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Plain,
    Open(BlockKind),
    /// `ELSE`, `ELSEIF`, `CASE`, `CATCH`, `FINALLY`.
    Middle(BlockKind),
    /// Closes this many blocks of the kind (`NEXT j, i` closes two).
    Close(BlockKind, u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Root,
    /// Header statement, then alternating bodies and middle statements, then
    /// the closing statement (missing when the block is unclosed or closed
    /// by a shared `NEXT`). The branches of a `$IF` can hold the header or the
    /// end of one block several times: each branch then has a block of its own,
    /// without what the others have.
    Block(BlockKind),
    /// Contents of a block between two of its statements.
    Body,
    Statement(Role),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Element {
    Node(Node),
    /// Index into [`Parse::tokens`].
    Token(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub kind: NodeKind,
    pub children: Vec<Element>,
}

impl Node {
    fn new(kind: NodeKind) -> Self {
        Node { kind, children: Vec::new() }
    }

    /// Token indices of this node, in order.
    pub fn token_indices(&self) -> Vec<u32> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect(&self, out: &mut Vec<u32>) {
        for c in &self.children {
            match c {
                Element::Token(t) => out.push(*t),
                Element::Node(n) => n.collect(out),
            }
        }
    }

    fn first_token(&self) -> Option<u32> {
        self.children.iter().find_map(|c| match c {
            Element::Token(t) => Some(*t),
            Element::Node(n) => n.first_token(),
        })
    }

    fn last_token(&self) -> Option<u32> {
        self.children.iter().rev().find_map(|c| match c {
            Element::Token(t) => Some(*t),
            Element::Node(n) => n.last_token(),
        })
    }

    /// Byte range covered by the node (empty at 0 for an empty node).
    pub fn range(&self, tokens: &[Token]) -> std::ops::Range<usize> {
        match (self.first_token(), self.last_token()) {
            (Some(a), Some(b)) => tokens[a as usize].start as usize..tokens[b as usize].end as usize,
            _ => 0..0,
        }
    }

    /// Child nodes.
    pub fn child_nodes(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(|c| match c {
            Element::Node(n) => Some(n),
            Element::Token(_) => None,
        })
    }

    /// The header statement of a block; none when another branch of a `$IF` has it.
    pub fn header(&self) -> Option<&Node> {
        match self.kind {
            NodeKind::Block(_) => self.child_nodes().next().filter(|n| matches!(n.kind, NodeKind::Statement(Role::Open(_)))),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub range: std::ops::Range<usize>,
    pub severity: Severity,
    pub message: String,
}

/// Result of parsing one source text.
#[derive(Clone, Debug)]
pub struct Parse {
    pub text: String,
    pub tokens: Vec<Token>,
    pub root: Node,
    pub diagnostics: Vec<Diagnostic>,
}

impl Parse {
    pub fn token_text(&self, idx: u32) -> &str {
        self.tokens[idx as usize].text(&self.text)
    }

    /// Every statement node with its block depth, in source order.
    pub fn statements(&self) -> Vec<(&Node, usize)> {
        fn walk<'a>(n: &'a Node, depth: usize, out: &mut Vec<(&'a Node, usize)>) {
            for c in n.child_nodes() {
                match c.kind {
                    NodeKind::Statement(_) => out.push((c, depth)),
                    NodeKind::Block(_) => walk(c, depth, out),
                    NodeKind::Body => walk(c, depth + 1, out),
                    NodeKind::Root => walk(c, depth, out),
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root, 0, &mut out);
        out
    }

    /// Reassembles the text from the tree (equals [`Parse::text`]).
    pub fn to_text(&self) -> String {
        self.root.token_indices().iter().map(|&i| self.token_text(i)).collect()
    }
}

/// Parses source text. Never panics; problems become diagnostics.
pub fn parse(text: &str) -> Parse {
    let mut tokens = lex(text);
    let mut diagnostics = Vec::new();
    for t in &tokens {
        match t.kind {
            TokenKind::UnterminatedString => diagnostics.push(Diagnostic {
                range: t.range(),
                severity: Severity::Error,
                message: "unterminated string literal".into(),
            }),
            TokenKind::Error => diagnostics.push(Diagnostic {
                range: t.range(),
                severity: Severity::Error,
                message: format!("unexpected character {:?}", t.text(text)),
            }),
            _ => {}
        }
    }
    let items = split_statements(text, &tokens);
    let (root, retag) = Builder { text, tokens: &tokens, diagnostics: &mut diagnostics, stack: Vec::new(), root: Node::new(NodeKind::Root), conditionals: Vec::new(), retag: Vec::new() }.build(items);
    for (i, kind) in retag {
        tokens[i as usize].kind = kind;
    }
    diagnostics.sort_by_key(|d| d.range.start);
    Parse { text: text.to_owned(), tokens, root, diagnostics }
}

enum Item {
    Token(u32),
    Stmt(Vec<u32>),
}

fn upper(text: &str, t: &Token) -> String {
    t.text(text).to_ascii_uppercase()
}

fn split_statements(text: &str, tokens: &[Token]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut cur: Vec<u32> = Vec::new();
    let mut held: Vec<u32> = Vec::new();
    let mut then_seen = false;
    let mut single_if = false;

    fn flush(items: &mut Vec<Item>, cur: &mut Vec<u32>, held: &mut Vec<u32>) {
        if !cur.is_empty() {
            items.push(Item::Stmt(std::mem::take(cur)));
        }
        items.extend(held.drain(..).map(Item::Token));
    }

    for (i, t) in tokens.iter().enumerate() {
        let i = i as u32;
        match t.kind {
            TokenKind::Whitespace | TokenKind::LineContinuation => {
                if cur.is_empty() {
                    items.push(Item::Token(i));
                } else {
                    held.push(i);
                }
            }
            TokenKind::Newline => {
                let continued = !cur.is_empty()
                    && held.iter().rev().map(|&h| tokens[h as usize].kind).find(|k| *k != TokenKind::Whitespace)
                        == Some(TokenKind::LineContinuation);
                if continued {
                    held.push(i);
                } else {
                    flush(&mut items, &mut cur, &mut held);
                    items.push(Item::Token(i));
                    then_seen = false;
                    single_if = false;
                }
            }
            // `IF x THEN : stmt` is a single-line IF too.
            TokenKind::Colon if (single_if || then_seen) && !cur.is_empty() => {
                single_if = true;
                cur.append(&mut held);
                cur.push(i);
            }
            TokenKind::Comment
            | TokenKind::MetaComment
            | TokenKind::Colon
            | TokenKind::LineNumber
            | TokenKind::Label
            | TokenKind::Metacommand => {
                flush(&mut items, &mut cur, &mut held);
                items.push(Item::Token(i));
                if t.kind != TokenKind::Colon || !single_if {
                    then_seen = false;
                    single_if = false;
                }
            }
            _ => {
                // `ELSE IF c THEN` at the start of a line is ELSE and a statement of its
                // own, a block IF with its own END IF when THEN ends the line (the
                // compiler reads it so; as one ELSE line, the END IF of the inner IF
                // was reported as "END IF without IF").
                let else_alone = cur.len() == 1 && {
                    let e = &tokens[cur[0] as usize];
                    e.kind == TokenKind::Keyword && upper(text, e) == "ELSE"
                };
                if else_alone && t.kind == TokenKind::Keyword && upper(text, t) == "IF" {
                    flush(&mut items, &mut cur, &mut held);
                }
                if cur.is_empty() {
                    then_seen = false;
                    single_if = false;
                }
                cur.append(&mut held);
                cur.push(i);
                let first_is_if = cur.first().is_some_and(|&f| {
                    let ft = &tokens[f as usize];
                    ft.kind == TokenKind::Keyword && matches!(upper(text, ft).as_str(), "IF" | "ELSEIF")
                });
                if then_seen && first_is_if {
                    single_if = true;
                } else if first_is_if && t.kind == TokenKind::Keyword && upper(text, t) == "THEN" {
                    then_seen = true;
                }
            }
        }
    }
    flush(&mut items, &mut cur, &mut held);
    items
}

/// Whether a word the lexer takes for a keyword is a name here: the words of the
/// extensions and of a few clauses are not reserved, and mean something in one place
/// only. `words`: the statement (upper case), `n`: which of them, `role`: what the
/// statement does, `within`: the block it is directly in.
fn is_name(words: &[String], n: usize, role: Role, within: Option<BlockKind>) -> bool {
    let at = |i: usize| words.get(i).map_or("", String::as_str);
    let first = at(0);
    let library = within == Some(BlockKind::DeclareLibrary);
    if n == 0 && is_field(within, at(1)) {
        return true;
    }
    !match at(n) {
        // the word of the block the statement opens, divides or closes
        "TRY" | "CATCH" | "FINALLY" | "ENUM" => match role {
            Role::Open(BlockKind::Try | BlockKind::Enum) | Role::Middle(BlockKind::Try) => n == 0,
            Role::Close(BlockKind::Try | BlockKind::Enum, _) => n == 1,
            _ => false,
        },
        "EACH" => n == 1 && first == "FOR" && at(2) != "=",
        "IN" => n > 2 && first == "FOR" && at(1) == "EACH" && at(2) != "=",
        // (`CLASS name EXTENDS base IMPLEMENTS a, b`: the names are at the odd places)
        "EXTENDS" | "IMPLEMENTS" => first == "CLASS" && n.is_multiple_of(2),
        // before a parameter
        "OPTIONAL" => {
            (first == "DECLARE" || matches!(role, Role::Open(kind) if kind.is_procedure())) && ["(", ","].contains(&at(n - 1)) && !["AS", ",", ")", "("].contains(&at(n + 1))
        }
        "LIBRARY" | "DYNAMIC" | "CUSTOMTYPE" => first == "DECLARE",
        "ALIAS" => first == "DECLARE" || library,
        "EXPLICIT" => n == 1 && first == "OPTION",
        "PRESERVE" => n == 1 && first == "REDIM",
        _ => true,
    }
}

/// `name AS type` directly in a TYPE or CLASS: `name` is a field, also when it is a word
/// like NEXT or DO. `second`: the second word (upper case).
fn is_field(within: Option<BlockKind>, second: &str) -> bool {
    matches!(within, Some(BlockKind::Type | BlockKind::Class)) && second == "AS"
}

/// What a statement does to the blocks. `within`: the block it is directly in;
/// `in_class`: whether it is somewhere in a CLASS.
fn classify(text: &str, tokens: &[Token], stmt: &[u32], within: Option<BlockKind>, in_class: bool) -> Role {
    let sig: Vec<&Token> = stmt.iter().map(|&i| &tokens[i as usize]).filter(|t| !t.kind.is_trivia()).collect();
    let Some(first) = sig.first() else { return Role::Plain };
    if first.kind == TokenKind::Ident && within == Some(BlockKind::Class) {
        let word = first.text(text);
        if word.eq_ignore_ascii_case("METHOD") && sig.len() > 1 {
            return Role::Open(BlockKind::Method);
        }
        if word.eq_ignore_ascii_case("CONSTRUCTOR") {
            return Role::Open(BlockKind::Constructor);
        }
        if word.eq_ignore_ascii_case("PROPERTY") && sig.len() > 1 {
            return Role::Open(BlockKind::Property);
        }
    }
    if first.kind != TokenKind::Keyword || is_field(within, &sig.get(1).map(|t| upper(text, t)).unwrap_or_default()) {
        return Role::Plain;
    }
    let has = |s: &str| sig.iter().any(|t| t.text(text) == s);
    let kw = |n: usize| -> String {
        sig.get(n).filter(|t| t.kind == TokenKind::Keyword).map(|t| upper(text, t)).unwrap_or_default()
    };
    let head = kw(0);
    let last_is_then = sig.last().is_some_and(|t| t.kind == TokenKind::Keyword && upper(text, t) == "THEN");
    // STATIC SUB, FUNCTION and METHOD of a CLASS
    if head == "STATIC" && within == Some(BlockKind::Class) {
        match sig.get(1).map(|t| upper(text, t)).unwrap_or_default().as_str() {
            "SUB" => return Role::Open(BlockKind::Sub),
            "FUNCTION" => return Role::Open(BlockKind::Function),
            "METHOD" => return Role::Open(BlockKind::Method),
            _ => return Role::Plain,
        }
    }
    match head.as_str() {
        "IF" if last_is_then => Role::Open(BlockKind::If),
        "ELSEIF" | "ELSE" => Role::Middle(BlockKind::If),
        "ENDIF" => Role::Close(BlockKind::If, 1),
        "END" => {
            // `END method` elsewhere ends the program with that exit code
            if in_class && let Some(t) = sig.get(1).filter(|t| t.kind == TokenKind::Ident) {
                if t.text(text).eq_ignore_ascii_case("METHOD") {
                    return Role::Close(BlockKind::Method, 1);
                }
                if t.text(text).eq_ignore_ascii_case("CONSTRUCTOR") {
                    return Role::Close(BlockKind::Constructor, 1);
                }
                if t.text(text).eq_ignore_ascii_case("PROPERTY") {
                    return Role::Close(BlockKind::Property, 1);
                }
            }
            let k = match kw(1).as_str() {
                "IF" => BlockKind::If,
                "SELECT" => BlockKind::Select,
                "SUB" => BlockKind::Sub,
                "FUNCTION" => BlockKind::Function,
                "TYPE" => BlockKind::Type,
                "DEF" => BlockKind::DefFn,
                "DECLARE" => BlockKind::DeclareLibrary,
                "CLASS" => BlockKind::Class,
                "ENUM" => BlockKind::Enum,
                "TRY" => BlockKind::Try,
                _ => return Role::Plain,
            };
            Role::Close(k, 1)
        }
        "FOR" => Role::Open(BlockKind::For),
        "NEXT" => {
            let mut depth = 0i32;
            let mut commas = 0u16;
            for t in &sig[1..] {
                match t.kind {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => depth -= 1,
                    TokenKind::Comma if depth == 0 => commas = commas.saturating_add(1),
                    _ => {}
                }
            }
            Role::Close(BlockKind::For, commas.saturating_add(1))
        }
        "DO" => Role::Open(BlockKind::Do),
        "LOOP" => Role::Close(BlockKind::Do, 1),
        "WHILE" => Role::Open(BlockKind::While),
        "WEND" => Role::Close(BlockKind::While, 1),
        "SELECT" => Role::Open(BlockKind::Select),
        "CASE" => Role::Middle(BlockKind::Select),
        // `Sub = 5`: what a method named Sub gives
        "SUB" | "FUNCTION" if in_class && sig.get(1).is_some_and(|t| t.text(text) == "=") => Role::Plain,
        "SUB" => Role::Open(BlockKind::Sub),
        "FUNCTION" => Role::Open(BlockKind::Function),
        // (names of commands that are not reserved too: `TYPE point`, `TYPE key`)
        "TYPE" if sig.get(1).is_some_and(|t| t.kind == TokenKind::Ident || (sig.len() == 2 && t.kind == TokenKind::Keyword)) => {
            Role::Open(BlockKind::Type)
        }
        "DEF" => {
            let fn_name = sig.get(1).is_some_and(|t| {
                t.kind == TokenKind::Ident && t.text(text).get(..2).is_some_and(|p| p.eq_ignore_ascii_case("FN"))
            });
            let mut depth = 0i32;
            let has_eq = sig.iter().any(|t| {
                match t.kind {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => depth -= 1,
                    _ => {}
                }
                depth == 0 && t.kind == TokenKind::Operator && t.text(text) == "="
            });
            if fn_name && !has_eq { Role::Open(BlockKind::DefFn) } else { Role::Plain }
        }
        "DECLARE" if sig.iter().any(|t| t.kind == TokenKind::Keyword && upper(text, t) == "LIBRARY") => {
            Role::Open(BlockKind::DeclareLibrary)
        }
        "CLASS" => Role::Open(BlockKind::Class),
        // the lines of these three blocks are names, of members or fields
        "ENUM" | "TRY" | "CATCH" | "FINALLY" if within == Some(BlockKind::Enum) => Role::Plain,
        "ENUM" if !has("=") && !has("(") => Role::Open(BlockKind::Enum),
        "TRY" | "CATCH" | "FINALLY" if matches!(within, Some(BlockKind::Type | BlockKind::Class)) => Role::Plain,
        "TRY" if sig.len() == 1 => Role::Open(BlockKind::Try),
        "CATCH" if !has("=") && sig.get(1).is_none_or(|t| t.kind.is_wordlike()) => Role::Middle(BlockKind::Try),
        "FINALLY" if sig.len() == 1 => Role::Middle(BlockKind::Try),
        _ => Role::Plain,
    }
}

/// What a metacommand is to conditional compilation.
enum Conditional {
    If,
    /// `$ELSE`, `$ELSEIF`
    Else,
    End,
}

fn conditional(metacommand: &str) -> Option<Conditional> {
    let up = metacommand.to_ascii_uppercase();
    let mut words = up.split_ascii_whitespace();
    match words.next()? {
        "$IF" => Some(Conditional::If),
        "$ELSE" | "$ELSEIF" => Some(Conditional::Else),
        "$ENDIF" => Some(Conditional::End),
        "$END" if words.next() == Some("IF") => Some(Conditional::End),
        _ => None,
    }
}

struct Frame {
    kind: BlockKind,
    block: Node,
    body: Node,
    header_range: std::ops::Range<usize>,
}

/// The blocks open at some point, outermost first: (kind, range of the header).
type Open = Vec<(BlockKind, std::ops::Range<usize>)>;

/// An open `$IF`. Only one of its branches is compiled, so each starts from the
/// blocks that were open at the `$IF`.
struct Alternatives {
    start: Open,
    /// the blocks at the end of the first branch that opened or closed some
    end: Option<Open>,
}

struct Builder<'a> {
    text: &'a str,
    tokens: &'a [Token],
    diagnostics: &'a mut Vec<Diagnostic>,
    stack: Vec<Frame>,
    root: Node,
    /// the `$IF`s around; none for one nested deeper than [`MAX_BLOCK_DEPTH`]
    conditionals: Vec<Option<Alternatives>>,
    /// tokens that are something else here than the lexer says: words that are names
    /// ([`is_name`]), and METHOD, PROPERTY and CONSTRUCTOR where they are keywords
    retag: Vec<(u32, TokenKind)>,
}

impl Builder<'_> {
    fn container(&mut self) -> &mut Node {
        match self.stack.last_mut() {
            Some(f) => &mut f.body,
            None => &mut self.root,
        }
    }

    fn range_of(&self, stmt: &[u32]) -> std::ops::Range<usize> {
        let a = &self.tokens[*stmt.first().unwrap() as usize];
        let b = &self.tokens[*stmt.last().unwrap() as usize];
        a.start as usize..b.end as usize
    }

    fn error(&mut self, range: std::ops::Range<usize>, message: String) {
        self.diagnostics.push(Diagnostic { range, severity: Severity::Error, message });
    }

    /// Pops the top frame and appends the finished block to the new container.
    fn pop(&mut self, closer: Option<Node>) {
        let mut f = self.stack.pop().unwrap();
        f.block.children.push(Element::Node(f.body));
        if let Some(c) = closer {
            f.block.children.push(Element::Node(c));
        }
        self.container().children.push(Element::Node(f.block));
    }

    fn pop_unclosed(&mut self) {
        let f = self.stack.last().unwrap();
        let (range, kind) = (f.header_range.clone(), f.kind);
        self.error(range, format!("{} without {}", kind.opener(), kind.closer()));
        self.pop(None);
    }

    /// Makes the innermost frame of `kind` the top one, closing frames above it.
    fn unwind_to(&mut self, kind: BlockKind) -> bool {
        let Some(pos) = self.stack.iter().rposition(|f| f.kind == kind) else { return false };
        while self.stack.len() > pos + 1 {
            self.pop_unclosed();
        }
        true
    }

    fn build(mut self, items: Vec<Item>) -> (Node, Vec<(u32, TokenKind)>) {
        for item in items {
            match item {
                Item::Token(t) if self.tokens[t as usize].kind == TokenKind::Metacommand => self.metacommand(t),
                Item::Token(t) => self.container().children.push(Element::Token(t)),
                Item::Stmt(stmt) => self.statement(stmt),
            }
        }
        while !self.stack.is_empty() {
            self.pop_unclosed();
        }
        (self.root, self.retag)
    }

    fn open_blocks(&self) -> Open {
        self.stack.iter().map(|f| (f.kind, f.header_range.clone())).collect()
    }

    /// Makes `open` the open blocks: ends those a branch opened, and gives those it
    /// closed another block node, without a header.
    fn restore(&mut self, open: &Open) {
        let same = self.stack.iter().zip(open).take_while(|(f, (kind, header))| f.kind == *kind && f.header_range == *header).count();
        while self.stack.len() > same {
            self.pop(None);
        }
        for (kind, header) in &open[same..] {
            self.stack.push(Frame { kind: *kind, block: Node::new(NodeKind::Block(*kind)), body: Node::new(NodeKind::Body), header_range: header.clone() });
        }
    }

    fn metacommand(&mut self, t: u32) {
        match conditional(self.tokens[t as usize].text(self.text)) {
            Some(Conditional::If) => {
                let tracked = self.conditionals.len() < MAX_BLOCK_DEPTH;
                self.conditionals.push(tracked.then(|| Alternatives { start: self.open_blocks(), end: None }));
            }
            Some(Conditional::Else) => {
                if self.conditionals.last().is_some_and(Option::is_some)
                    && let Some(Some(mut c)) = self.conditionals.pop()
                {
                    let end = self.open_blocks();
                    if c.end.is_none() && end != c.start {
                        c.end = Some(end);
                    }
                    self.restore(&c.start);
                    self.conditionals.push(Some(c));
                }
            }
            Some(Conditional::End) => {
                if let Some(Some(c)) = self.conditionals.pop() {
                    // a last branch that changes nothing leaves what another one opened or closed
                    if let Some(end) = c.end.filter(|_| self.open_blocks() == c.start) {
                        self.restore(&end);
                    }
                    // right after the header a branch holds, the line belongs beside it
                    if self.stack.len() > c.start.len()
                        && let Some(f) = self.stack.last_mut().filter(|f| f.body.child_nodes().next().is_none())
                    {
                        let body = std::mem::replace(&mut f.body, Node::new(NodeKind::Body));
                        f.block.children.push(Element::Node(body));
                        f.block.children.push(Element::Token(t));
                        return;
                    }
                }
            }
            None => {}
        }
        self.container().children.push(Element::Token(t));
    }

    fn statement(&mut self, stmt: Vec<u32>) {
        let (text, tokens) = (self.text, self.tokens);
        let in_class = self.stack.iter().any(|f| f.kind == BlockKind::Class);
        let within = self.stack.last().map(|f| f.kind);
        let mut role = classify(text, tokens, &stmt, within, in_class);
        let sig: Vec<u32> = stmt.iter().copied().filter(|&i| !tokens[i as usize].kind.is_trivia()).collect();
        let words: Vec<String> = sig.iter().map(|&i| upper(text, &tokens[i as usize])).collect();
        match role {
            Role::Open(BlockKind::Method | BlockKind::Constructor | BlockKind::Property) => {
                let at = usize::from(words[0] == "STATIC");
                self.retag.push((sig[at], TokenKind::Keyword));
            }
            Role::Close(BlockKind::Method | BlockKind::Constructor | BlockKind::Property, _) => self.retag.push((sig[1], TokenKind::Keyword)),
            _ => {}
        }
        for (n, &i) in sig.iter().enumerate() {
            if tokens[i as usize].kind == TokenKind::Keyword && is_name(&words, n, role, within) {
                self.retag.push((i, TokenKind::Ident));
            }
        }
        // any of the four ends the member of a CLASS that is open
        if let Role::Close(kind, n) = role
            && kind.is_procedure()
            && in_class
            && let Some(member) = self.stack.iter().rev().map(|f| f.kind).take_while(|k| *k != BlockKind::Class).find(|k| k.is_procedure())
        {
            role = Role::Close(member, n);
        }
        // Inside DECLARE LIBRARY, SUB/FUNCTION lines are declarations, not blocks.
        if matches!(role, Role::Open(BlockKind::Sub | BlockKind::Function))
            && within == Some(BlockKind::DeclareLibrary)
        {
            role = Role::Plain;
        }
        let range = self.range_of(&stmt);
        let node = |role| Node { kind: NodeKind::Statement(role), children: stmt.iter().map(|&t| Element::Token(t)).collect() };
        match role {
            Role::Plain => self.container().children.push(Element::Node(node(role))),
            Role::Open(kind) => {
                if kind.is_procedure() && self.stack.iter().any(|f| f.kind.is_procedure()) {
                    self.error(range.clone(), format!("{} inside another SUB or FUNCTION", kind.opener()));
                }
                // The tree is walked recursively and indented by depth: unbounded nesting
                // (thousands of unclosed openers) overflowed the stack of the tools.
                if self.stack.len() >= MAX_BLOCK_DEPTH {
                    self.error(range, format!("{} nested too deeply", kind.opener()));
                    self.container().children.push(Element::Node(node(Role::Plain)));
                    return;
                }
                let mut block = Node::new(NodeKind::Block(kind));
                block.children.push(Element::Node(node(role)));
                self.stack.push(Frame { kind, block, body: Node::new(NodeKind::Body), header_range: range });
            }
            Role::Middle(kind) => {
                if self.unwind_to(kind) {
                    let f = self.stack.last_mut().unwrap();
                    let body = std::mem::replace(&mut f.body, Node::new(NodeKind::Body));
                    f.block.children.push(Element::Node(body));
                    f.block.children.push(Element::Node(node(role)));
                } else {
                    let word = self.tokens[stmt[0] as usize].text(self.text).to_ascii_uppercase();
                    self.error(range, format!("{word} without {}", kind.opener()));
                    self.container().children.push(Element::Node(node(Role::Plain)));
                }
            }
            Role::Close(kind, count) => {
                let available = self.stack.iter().filter(|f| f.kind == kind).count();
                if available == 0 {
                    self.error(range, format!("{} without {}", kind.closer(), kind.opener()));
                    self.container().children.push(Element::Node(node(Role::Plain)));
                    return;
                }
                if (count as usize) > available {
                    self.error(range, format!("{} closes more blocks than are open", kind.closer()));
                }
                let n = (count as usize).min(available);
                for k in 0..n {
                    self.unwind_to(kind);
                    if k + 1 == n {
                        self.pop(Some(node(role)));
                    } else {
                        self.pop(None);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(src: &str) -> Vec<(Role, usize)> {
        let p = parse(src);
        p.statements().into_iter().map(|(n, d)| match n.kind {
            NodeKind::Statement(r) => (r, d),
            _ => unreachable!(),
        }).collect()
    }

    #[test]
    fn nesting_depths() {
        let src = "SUB s\nFOR i = 1 TO 2\nIF i THEN\nPRINT i\nELSE\nPRINT 0\nEND IF\nNEXT\nEND SUB\n";
        let p = parse(src);
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        let d: Vec<usize> = roles(src).into_iter().map(|r| r.1).collect();
        assert_eq!(d, vec![0, 1, 2, 3, 2, 3, 2, 1, 0]);
        assert_eq!(p.to_text(), src);
    }

    #[test]
    fn single_line_if_and_colons() {
        let src = "IF a THEN PRINT 1: PRINT 2 ELSE PRINT 3\nFOR i = 1 TO 3: PRINT i: NEXT\nIF b THEN : RETURN\n";
        let p = parse(src);
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        assert_eq!(roles(src).len(), 5);
    }

    #[test]
    fn declare_library_bodies() {
        let p = parse("DECLARE LIBRARY\nFUNCTION GetTicks& ()\nSUB Beep2 (BYVAL f&)\nEND DECLARE\n");
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        let d: Vec<usize> = p.statements().into_iter().map(|s| s.1).collect();
        assert_eq!(d, vec![0, 1, 1, 0]);
    }

    #[test]
    fn next_closes_many() {
        let p = parse("FOR i = 1 TO 2\nFOR j = 1 TO 2\nNEXT j, i\n");
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    }

    #[test]
    fn else_if_opens_a_block() {
        // ELSE followed by a block IF: two END IFs, as the compiler wants
        let p = parse("IF x = 1 THEN\nPRINT 1\nELSE IF x = 2 THEN\nPRINT 2\nEND IF\nEND IF\n");
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        // with one END IF the outer IF stays open
        let p = parse("IF x = 1 THEN\nPRINT 1\nELSE IF x = 2 THEN\nPRINT 2\nEND IF\n");
        let msgs: Vec<&str> = p.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(msgs, vec!["IF without END IF"]);
        // ELSE with a single-line IF, and ELSE IF inside a single-line IF, open nothing
        let p = parse("IF x = 1 THEN\nPRINT 1\nELSE IF x = 2 THEN PRINT 2\nEND IF\nIF a THEN b = 1 ELSE IF c THEN b = 2\n");
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    }

    fn messages(src: &str) -> Vec<String> {
        let p = parse(src);
        assert_eq!(p.to_text(), src);
        assert_eq!(p.root.token_indices(), (0..p.tokens.len() as u32).collect::<Vec<_>>());
        p.diagnostics.into_iter().map(|d| d.message).collect()
    }

    fn depths(src: &str) -> Vec<usize> {
        roles(src).into_iter().map(|r| r.1).collect()
    }

    #[test]
    fn class_members_are_blocks() {
        // (END SUB closes a METHOD too, as in compiler/utilities/classes.bas)
        let src = "CLASS Counter\nn AS LONG\nCONSTRUCTOR (start AS LONG)\nME.n = start\nEND CONSTRUCTOR\nMETHOD Inc (by AS LONG)\nIF by THEN\nME.n = ME.n + by\nEND IF\nEND METHOD\nMETHOD Get& ()\nGet& = ME.n\nEND SUB\nFUNCTION Two&\nTwo& = 2\nEND METHOD\nCONSTRUCTOR\nEND SUB\nEND CLASS\nPRINT 1\n";
        assert_eq!(messages(src), Vec::<String>::new());
        assert_eq!(depths(src), vec![0, 1, 1, 2, 1, 1, 2, 3, 2, 1, 1, 2, 1, 1, 2, 1, 1, 1, 0, 0]);
        assert_eq!(messages("CLASS c\nCONSTRUCTOR(n AS LONG)\nEND CONSTRUCTOR\nEND CLASS\n"), Vec::<String>::new());
        assert_eq!(messages("CLASS c\nMETHOD m\nEND CLASS\n"), vec!["METHOD without END METHOD"]);
        // what a method named Sub or Function gives opens nothing
        assert_eq!(messages("CLASS c\nMETHOD Sub AS LONG\nSub = 5\nEND METHOD\nMETHOD Function AS LONG\nFunction = 6\nEND METHOD\nEND CLASS\n"), Vec::<String>::new());
        // PROPERTY and STATIC members; STATIC with a field opens nothing
        let src = "CLASS c\nSTATIC n AS LONG = 1\nPROPERTY GET Size AS LONG\nSize = 2\nEND PROPERTY\nPROPERTY SET Size (v AS LONG)\nEXIT PROPERTY\nEND PROPERTY\nSTATIC SUB Hi\nEND SUB\nSTATIC METHOD Two ()\nEND METHOD\nEND CLASS\nproperty = 1\n";
        assert_eq!(messages(src), Vec::<String>::new());
        assert_eq!(depths(src), vec![0, 1, 1, 2, 1, 1, 2, 1, 1, 1, 1, 1, 0, 0]);
        assert_eq!(messages("CLASS c\nEND METHOD\nEND CLASS\n"), vec!["END METHOD without METHOD"]);
        // elsewhere both are names like any other
        assert_eq!(messages("method = 1: constructor = 2\nPRINT method\nSUB method\nEND SUB\nmethod\nEND method\n"), Vec::<String>::new());
    }

    /// `try`, `catch`, `finally` and `enum` are names unless they stand where the
    /// compiler takes them for the block (compiler/utilities/syntax_ext.bas).
    #[test]
    fn block_words_that_are_names() {
        for src in [
            "try = 1\nPRINT try\n",
            "enum = 1: enum(2) = 3\n",
            "catch = 1: finally = 2\n",
            "TRY\ncatch = 1\nfinally = 2\nCATCH\nEND TRY\n",
            "TYPE t\ncatch AS LONG\ntry AS LONG\nEND TYPE\n",
            "TYPE point\nx AS LONG\nEND TYPE\nTYPE Key ' a command\ntype AS LONG\nEND TYPE\n",
            "TYPE node\nnext AS LONG\ndo AS LONG\nloop AS LONG\nselect AS LONG\ncase AS LONG\nEND TYPE\n",
            "CLASS node\nnext AS LONG: do AS LONG\nMETHOD Go\nDO\nLOOP\nEND METHOD\nEND CLASS\n",
            "ENUM words\nTry\nCatch, Finally = 5\nEND ENUM\n",
            "DIM try AS LONG, enum AS LONG\nIF try THEN enum = try - 1\n",
        ] {
            assert_eq!(messages(src), Vec::<String>::new(), "{src:?}");
        }
        let src = "TRY\nx = 1\nCATCH err1\nx = 2\nFINALLY ' always\nx = 3\nEND TRY\nENUM Col\nRed, Green = 5\nEND ENUM\nENUM\nBlue\nEND ENUM\n";
        assert_eq!(messages(src), Vec::<String>::new());
        assert_eq!(depths(src), vec![0, 1, 0, 1, 0, 1, 0, 0, 1, 0, 0, 1, 0]);
        // as names they are identifiers, so the tools find and spell them as such
        let p = parse("Try = Enum + 1\nTRY\nEND TRY\n");
        let words: Vec<(TokenKind, &str)> = p.tokens.iter().filter(|t| t.kind.is_wordlike()).map(|t| (t.kind, t.text(&p.text))).collect();
        assert_eq!(words[..2], [(TokenKind::Ident, "Try"), (TokenKind::Ident, "Enum")]);
        assert_eq!(words[3..], [(TokenKind::Keyword, "TRY"), (TokenKind::Keyword, "END"), (TokenKind::Keyword, "TRY")]);
        assert_eq!(messages("TRY\nEND SUB\n"), vec!["TRY without END TRY", "END SUB without SUB"]);
    }

    /// The words of clauses that are not reserved, each with those that are keywords in it.
    #[test]
    fn clause_words_that_are_names() {
        for (src, keywords) in [
            ("in = each + (optional + 1)", vec![]),
            ("FOR EACH in IN each\nNEXT", vec!["EACH", "IN"]),
            ("FOR each = 1 TO in\nNEXT", vec![]),
            ("CLASS extends EXTENDS implements IMPLEMENTS x\nEND CLASS", vec!["EXTENDS", "IMPLEMENTS"]),
            ("SUB s (OPTIONAL a AS LONG, optional AS LONG, OPTIONAL optional)\nEND SUB", vec!["OPTIONAL", "OPTIONAL"]),
            ("DIM library, dynamic AS LONG, alias, explicit, preserve, customtype", vec![]),
            ("DECLARE DYNAMIC LIBRARY \"x\"\nSUB a ALIAS \"b\" (BYVAL in)\nEND DECLARE", vec!["DYNAMIC", "LIBRARY", "ALIAS"]),
            ("OPTION EXPLICIT: REDIM PRESERVE preserve(3)", vec!["EXPLICIT", "PRESERVE"]),
        ] {
            let p = parse(src);
            assert!(p.diagnostics.is_empty(), "{src}: {:?}", p.diagnostics);
            let clause = ["EACH", "IN", "EXTENDS", "IMPLEMENTS", "OPTIONAL", "LIBRARY", "DYNAMIC", "CUSTOMTYPE", "ALIAS", "EXPLICIT", "PRESERVE"];
            let words: Vec<String> = p.tokens.iter().filter(|t| t.kind == TokenKind::Keyword).map(|t| t.text(src).to_ascii_uppercase()).filter(|w| clause.contains(&w.as_str())).collect();
            assert_eq!(words, keywords, "{src}");
        }
    }

    /// Only one branch of `$IF` is compiled: each starts from the blocks open at it.
    #[test]
    fn conditional_branches_hold_alternatives() {
        // two headers of one block
        let src = "$IF WIN THEN\nFUNCTION f& (a AS LONG)\n$ELSE\nFUNCTION f& (a AS _OFFSET)\n$END IF\nIF a THEN\nf& = 1\nEND IF\nEND FUNCTION\nPRINT 1\n";
        assert_eq!(messages(src), Vec::<String>::new());
        assert_eq!(depths(src), vec![0, 0, 1, 2, 1, 0, 0]);
        // three, with $ELSEIF, spelled freely
        let src = "$if WIN then\nIF a THEN\n$ELSEIF LINUX THEN\nIF b THEN\n$else\nIF c THEN\n$endif\nPRINT 1\nEND IF\n";
        assert_eq!(messages(src), Vec::<String>::new());
        assert_eq!(depths(src), vec![0, 0, 0, 1, 0]);
        // two ends of one block
        let src = "FOR i = 1 TO 3\n$IF WIN THEN\nPRINT 1\nNEXT\n$ELSE\nPRINT 2\nNEXT i\n$END IF\nPRINT 3\n";
        assert_eq!(messages(src), Vec::<String>::new());
        assert_eq!(depths(src), vec![0, 1, 0, 1, 0, 0]);
        // a block only one platform has, closed under the same condition
        for (a, b) in [("IF a THEN", ""), ("", "IF a THEN")] {
            let (c, d) = if a.is_empty() { ("", "END IF") } else { ("END IF", "") };
            let src = format!("$IF WIN THEN\n{a}\n$ELSE\n{b}\n$END IF\nPRINT 1\n$IF WIN THEN\n{c}\n$ELSE\n{d}\n$END IF\nPRINT 2\n");
            assert_eq!(messages(&src), Vec::<String>::new(), "{src}");
        }
        let src = "$IF WIN THEN\nIF a THEN\n$END IF\nPRINT 1\n$IF WIN THEN\nEND IF\n$END IF\nPRINT 2\n";
        assert_eq!(messages(src), Vec::<String>::new());
        // whole blocks in the branches, and one inside the other
        let src = "SUB s\n$IF WIN THEN\nDO\n$IF 64BIT THEN\nFOR i = 1 TO 2\n$ELSE\nFOR i = 1 TO 1\n$END IF\nNEXT\nLOOP\n$ELSE\nPRINT 1\n$END IF\nEND SUB\n";
        assert_eq!(messages(src), Vec::<String>::new());
        // what is wrong stays wrong
        assert_eq!(messages("$IF WIN THEN\nIF a THEN\n$ELSE\nIF b THEN\n$END IF\nPRINT 1\n"), vec!["IF without END IF"]);
        assert_eq!(messages("$IF WIN THEN\nEND IF\n$ELSE\nPRINT 1\n$END IF\n"), vec!["END IF without IF"]);
        assert_eq!(messages("$ELSE\nIF a THEN\n$END IF\n"), vec!["IF without END IF"]);
        // an $ELSE of an $IF nested too deep to follow leaves the ones around it alone
        let (open, close) = ("$IF WIN THEN\n".repeat(MAX_BLOCK_DEPTH), "$END IF\n".repeat(MAX_BLOCK_DEPTH));
        let src = format!("$IF WIN THEN\nFOR i = 1 TO 2\n{open}$ELSE\n{close}$ELSE\nFOR i = 1 TO 3\n$END IF\nNEXT\n");
        assert_eq!(messages(&src), Vec::<String>::new());
    }

    #[test]
    fn recovery() {
        let p = parse("FOR i = 1 TO 2\nIF x THEN\nNEXT\nEND IF\nWEND\n");
        let msgs: Vec<&str> = p.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(msgs, vec!["IF without END IF", "END IF without IF", "WEND without WHILE"]);
        let p = parse("SUB a\nPRINT \"x\n");
        assert_eq!(p.diagnostics.len(), 2);
    }
}
