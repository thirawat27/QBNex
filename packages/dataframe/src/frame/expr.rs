//! The small expression language of filters and computed columns.
//!
//! ```text
//! age > 30 and city = 'Bangkok'          comparisons: = == <> != < <= > >=
//! not (dept = "HR" or isna(salary))      and, or, not, parentheses, isna(x), notna(x)
//! city in ('Bangkok', 'Chiang Mai')      membership
//! price * qty        (a + b) / 2         arithmetic: + - * / % ^, abs sqrt log log10 exp round floor ceil min max
//! ```
//! Column names are written as they are (letters, digits, `_`), or between backticks when
//! they hold spaces or other characters. Texts go between single or double quotes.
//! A comparison with a missing value is false (`<>` is true).

use super::{Col, Frame};
use crate::{DfError, Result, bail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ty {
    Num,
    Text,
    Bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

enum Node {
    Num(f64),
    Str(String),
    Col(usize),
    Neg(Box<Expr>),
    Arith(char, Box<Expr>, Box<Expr>),
    Call1(fn(f64) -> f64, Box<Expr>),
    Call2(fn(f64, f64) -> f64, Box<Expr>, Box<Expr>),
    Cmp(Cmp, Box<Expr>, Box<Expr>),
    In(Box<Expr>, Vec<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    IsNa(Box<Expr>, bool),
}

/// A checked expression, ready to evaluate on the frame it was parsed against.
pub struct Expr {
    node: Node,
    ty: Ty,
}

enum Val<'a> {
    Num(f64),
    Text(Option<&'a str>),
    Bool(bool),
}

impl Val<'_> {
    fn num(&self) -> f64 {
        match self {
            Val::Num(v) => *v,
            Val::Bool(b) => f64::from(*b),
            Val::Text(_) => f64::NAN,
        }
    }
}

impl Expr {
    fn eval<'a>(&'a self, f: &'a Frame, r: usize) -> Val<'a> {
        match &self.node {
            Node::Num(v) => Val::Num(*v),
            Node::Str(s) => Val::Text(Some(s.as_str())),
            Node::Col(c) => match &f.cols[*c] {
                Col::Num(v) => Val::Num(v[r]),
                Col::Text(v) => Val::Text(v[r].as_deref()),
            },
            Node::Neg(a) => Val::Num(-a.eval(f, r).num()),
            Node::Arith(op, a, b) => {
                let (x, y) = (a.eval(f, r).num(), b.eval(f, r).num());
                Val::Num(match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    '/' => x / y,
                    '%' => x - y * (x / y).floor(),
                    _ => x.powf(y),
                })
            }
            Node::Call1(g, a) => Val::Num(g(a.eval(f, r).num())),
            Node::Call2(g, a, b) => Val::Num(g(a.eval(f, r).num(), b.eval(f, r).num())),
            Node::Cmp(op, a, b) => Val::Bool(compare(*op, &a.eval(f, r), &b.eval(f, r))),
            Node::In(a, list) => {
                let x = a.eval(f, r);
                Val::Bool(list.iter().any(|e| compare(Cmp::Eq, &x, &e.eval(f, r))))
            }
            Node::And(a, b) => Val::Bool(a.truth(f, r) && b.truth(f, r)),
            Node::Or(a, b) => Val::Bool(a.truth(f, r) || b.truth(f, r)),
            Node::Not(a) => Val::Bool(!a.truth(f, r)),
            Node::IsNa(a, negate) => {
                let missing = match a.eval(f, r) {
                    Val::Num(v) => v.is_nan(),
                    Val::Text(t) => t.is_none(),
                    Val::Bool(_) => false,
                };
                Val::Bool(missing != *negate)
            }
        }
    }

    fn truth(&self, f: &Frame, r: usize) -> bool {
        matches!(self.eval(f, r), Val::Bool(true))
    }

    /// The condition for every row (the expression must be a comparison or a logic expression).
    pub fn mask(&self, f: &Frame) -> Result<Vec<bool>> {
        if self.ty != Ty::Bool {
            bail!("a filter needs a condition such as age > 30, not a value");
        }
        Ok((0..f.nrows).map(|r| self.truth(f, r)).collect())
    }

    /// The value for every row as a column (a condition gives 1 or 0).
    pub fn column(&self, f: &Frame) -> Col {
        match self.ty {
            Ty::Text => Col::Text(
                (0..f.nrows)
                    .map(|r| match self.eval(f, r) {
                        Val::Text(t) => t.map(str::to_string),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => Col::Num((0..f.nrows).map(|r| self.eval(f, r).num()).collect()),
        }
    }
}

fn compare(op: Cmp, a: &Val, b: &Val) -> bool {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let ord = match (a, b) {
        (Val::Text(x), Val::Text(y)) => match (x, y) {
            (Some(x), Some(y)) => Some(x.cmp(y)),
            _ => None,
        },
        (x, y) => x.num().partial_cmp(&y.num()),
    };
    match ord {
        None => op == Cmp::Ne,
        Some(o) => match op {
            Cmp::Eq => o == Equal,
            Cmp::Ne => o != Equal,
            Cmp::Lt => o == Less,
            Cmp::Le => o != Greater,
            Cmp::Gt => o == Greater,
            Cmp::Ge => o != Less,
        },
    }
}

// ---------------------------------------------------------------- lexer

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    /// A name; true when it came between backticks (then it is never a keyword).
    Id(String, bool),
    Sym(&'static str),
    End,
}

fn lex(src: &str) -> Result<Vec<(Tok, usize)>> {
    let ch: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        let at = i;
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && ch.get(i + 1).is_some_and(char::is_ascii_digit)) {
            let mut j = i;
            while j < ch.len() && (ch[j].is_ascii_digit() || ch[j] == '.') {
                j += 1;
            }
            if j < ch.len() && (ch[j] == 'e' || ch[j] == 'E') {
                let mut k = j + 1;
                if k < ch.len() && (ch[k] == '+' || ch[k] == '-') {
                    k += 1;
                }
                if k < ch.len() && ch[k].is_ascii_digit() {
                    while k < ch.len() && ch[k].is_ascii_digit() {
                        k += 1;
                    }
                    j = k;
                }
            }
            let s: String = ch[i..j].iter().collect();
            let v = s.parse::<f64>().map_err(|_| DfError(format!("expression: '{s}' is not a number (position {at})")))?;
            out.push((Tok::Num(v), at));
            i = j;
        } else if c == '\'' || c == '"' {
            let mut s = String::new();
            let mut j = i + 1;
            loop {
                match ch.get(j) {
                    None => bail!("expression: the text starting at position {at} has no closing quote"),
                    Some(&q) if q == c => {
                        if ch.get(j + 1) == Some(&c) {
                            s.push(c);
                            j += 2;
                        } else {
                            j += 1;
                            break;
                        }
                    }
                    Some(&x) => {
                        s.push(x);
                        j += 1;
                    }
                }
            }
            out.push((Tok::Str(s), at));
            i = j;
        } else if c == '`' {
            let Some(len) = ch[i + 1..].iter().position(|&x| x == '`') else {
                bail!("expression: the column name starting at position {at} has no closing backtick");
            };
            out.push((Tok::Id(ch[i + 1..i + 1 + len].iter().collect(), true), at));
            i += len + 2;
        } else if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while j < ch.len() && (ch[j].is_alphanumeric() || ch[j] == '_') {
                j += 1;
            }
            out.push((Tok::Id(ch[i..j].iter().collect(), false), at));
            i = j;
        } else {
            let two: String = ch[i..(i + 2).min(ch.len())].iter().collect();
            let sym = match two.as_str() {
                "==" => Some("="),
                "<>" => Some("<>"),
                "!=" => Some("<>"),
                "<=" => Some("<="),
                ">=" => Some(">="),
                _ => None,
            };
            if let Some(s) = sym {
                out.push((Tok::Sym(s), at));
                i += 2;
                continue;
            }
            let s = match c {
                '(' => "(",
                ')' => ")",
                ',' => ",",
                '+' => "+",
                '-' => "-",
                '*' => "*",
                '/' => "/",
                '%' => "%",
                '^' => "^",
                '=' => "=",
                '<' => "<",
                '>' => ">",
                _ => bail!("expression: unexpected '{c}' at position {at}"),
            };
            out.push((Tok::Sym(s), at));
            i += 1;
        }
    }
    out.push((Tok::End, src.chars().count()));
    Ok(out)
}

// ---------------------------------------------------------------- parser

struct Parser<'f> {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    frame: &'f Frame,
    depth: u32,
}

/// How deep `not`, signs and brackets may nest; parsing, evaluating and dropping
/// an expression all recurse once per level.
const MAX_DEPTH: u32 = 100;

/// Parses `src` against the columns of `frame`.
pub fn parse(frame: &Frame, src: &str) -> Result<Expr> {
    if src.trim().is_empty() {
        bail!("the expression is empty");
    }
    let mut p = Parser { toks: lex(src)?, pos: 0, frame, depth: 0 };
    let e = p.or_expr()?;
    match p.peek() {
        Tok::End => Ok(e),
        t => bail!("expression: unexpected {} at position {}", p.show(t), p.at()),
    }
}

fn numeric(t: Ty) -> bool {
    t != Ty::Text
}

fn fn1(name: &str) -> Option<fn(f64) -> f64> {
    Some(match name {
        "abs" => f64::abs,
        "sqrt" => f64::sqrt,
        "log" | "ln" => f64::ln,
        "log10" => f64::log10,
        "exp" => f64::exp,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        "round" => |x| x.round(),
        _ => return None,
    })
}

impl Parser<'_> {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }

    fn at(&self) -> usize {
        self.toks[self.pos].1
    }

    fn show(&self, t: &Tok) -> String {
        match t {
            Tok::Num(v) => format!("number {v}"),
            Tok::Str(s) => format!("text '{s}'"),
            Tok::Id(s, _) => format!("'{s}'"),
            Tok::Sym(s) => format!("'{s}'"),
            Tok::End => "end of the expression".to_string(),
        }
    }

    fn next(&mut self) -> Tok {
        let t = self.toks[self.pos].0.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn sym(&mut self, s: &str) -> bool {
        if matches!(self.peek(), Tok::Sym(x) if *x == s) {
            self.next();
            true
        } else {
            false
        }
    }

    fn keyword(&mut self, k: &str) -> bool {
        if matches!(self.peek(), Tok::Id(x, false) if x.eq_ignore_ascii_case(k)) {
            self.next();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, s: &str) -> Result<()> {
        if self.sym(s) {
            Ok(())
        } else {
            bail!("expression: expected '{s}' but found {} at position {}", self.show(&self.peek().clone()), self.at())
        }
    }

    fn mk(node: Node, ty: Ty) -> Expr {
        Expr { node, ty }
    }

    fn nested(&mut self, f: impl FnOnce(&mut Self) -> Result<Expr>) -> Result<Expr> {
        if self.depth >= MAX_DEPTH {
            bail!("expression: nested more than {MAX_DEPTH} deep at position {}", self.at());
        }
        self.depth += 1;
        let e = f(self);
        self.depth -= 1;
        e
    }

    fn or_expr(&mut self) -> Result<Expr> {
        let mut a = self.and_expr()?;
        while self.keyword("or") {
            let b = self.and_expr()?;
            if a.ty != Ty::Bool || b.ty != Ty::Bool {
                bail!("expression: 'or' joins two conditions (such as a > 1 or b = 'x')");
            }
            a = Self::mk(Node::Or(Box::new(a), Box::new(b)), Ty::Bool);
        }
        Ok(a)
    }

    fn and_expr(&mut self) -> Result<Expr> {
        let mut a = self.not_expr()?;
        while self.keyword("and") {
            let b = self.not_expr()?;
            if a.ty != Ty::Bool || b.ty != Ty::Bool {
                bail!("expression: 'and' joins two conditions (such as a > 1 and b = 'x')");
            }
            a = Self::mk(Node::And(Box::new(a), Box::new(b)), Ty::Bool);
        }
        Ok(a)
    }

    fn not_expr(&mut self) -> Result<Expr> {
        if self.keyword("not") {
            let a = self.nested(Self::not_expr)?;
            if a.ty != Ty::Bool {
                bail!("expression: 'not' needs a condition after it");
            }
            return Ok(Self::mk(Node::Not(Box::new(a)), Ty::Bool));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Expr> {
        let a = self.sum()?;
        let op = match self.peek() {
            Tok::Sym("=") => Some(Cmp::Eq),
            Tok::Sym("<>") => Some(Cmp::Ne),
            Tok::Sym("<") => Some(Cmp::Lt),
            Tok::Sym("<=") => Some(Cmp::Le),
            Tok::Sym(">") => Some(Cmp::Gt),
            Tok::Sym(">=") => Some(Cmp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.next();
            let b = self.sum()?;
            if numeric(a.ty) != numeric(b.ty) {
                bail!("expression: cannot compare a number with a text (put texts in quotes, numbers without)");
            }
            return Ok(Self::mk(Node::Cmp(op, Box::new(a), Box::new(b)), Ty::Bool));
        }
        if self.keyword("in") {
            self.expect("(")?;
            let mut list = Vec::new();
            loop {
                let e = self.sum()?;
                if numeric(e.ty) != numeric(a.ty) {
                    bail!("expression: the values after 'in' must be of the same kind as the left side");
                }
                list.push(e);
                if !self.sym(",") {
                    break;
                }
            }
            self.expect(")")?;
            return Ok(Self::mk(Node::In(Box::new(a), list), Ty::Bool));
        }
        Ok(a)
    }

    fn arith(&mut self, op: char, a: Expr, b: Expr) -> Result<Expr> {
        if !numeric(a.ty) || !numeric(b.ty) {
            bail!("expression: '{op}' works on numbers, not on text");
        }
        Ok(Self::mk(Node::Arith(op, Box::new(a), Box::new(b)), Ty::Num))
    }

    fn sum(&mut self) -> Result<Expr> {
        let mut a = self.product()?;
        loop {
            let op = if self.sym("+") {
                '+'
            } else if self.sym("-") {
                '-'
            } else {
                return Ok(a);
            };
            let b = self.product()?;
            a = self.arith(op, a, b)?;
        }
    }

    fn product(&mut self) -> Result<Expr> {
        let mut a = self.unary()?;
        loop {
            let op = if self.sym("*") {
                '*'
            } else if self.sym("/") {
                '/'
            } else if self.sym("%") {
                '%'
            } else {
                return Ok(a);
            };
            let b = self.unary()?;
            a = self.arith(op, a, b)?;
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        if self.sym("-") {
            let a = self.nested(Self::unary)?;
            if !numeric(a.ty) {
                bail!("expression: '-' works on numbers, not on text");
            }
            return Ok(Self::mk(Node::Neg(Box::new(a)), Ty::Num));
        }
        if self.sym("+") {
            return self.nested(Self::unary);
        }
        let a = self.atom()?;
        if self.sym("^") {
            let b = self.nested(Self::unary)?;
            return self.arith('^', a, b);
        }
        Ok(a)
    }

    fn atom(&mut self) -> Result<Expr> {
        let at = self.at();
        match self.next() {
            Tok::Num(v) => Ok(Self::mk(Node::Num(v), Ty::Num)),
            Tok::Str(s) => Ok(Self::mk(Node::Str(s), Ty::Text)),
            Tok::Sym("(") => {
                let e = self.nested(Self::or_expr)?;
                self.expect(")")?;
                Ok(e)
            }
            Tok::Id(name, quoted) => {
                if !quoted && matches!(self.peek(), Tok::Sym("(")) {
                    self.next();
                    return self.call(&name.to_ascii_lowercase());
                }
                let c = self.frame.index_of(&name).map_err(|e| DfError(format!("expression: {e} (position {at})")))?;
                let ty = if matches!(self.frame.cols[c], Col::Num(_)) { Ty::Num } else { Ty::Text };
                Ok(Self::mk(Node::Col(c), ty))
            }
            t => bail!("expression: unexpected {} at position {at}", self.show(&t)),
        }
    }

    fn call(&mut self, name: &str) -> Result<Expr> {
        let mut args = Vec::new();
        if !self.sym(")") {
            loop {
                args.push(self.nested(Self::or_expr)?);
                if !self.sym(",") {
                    break;
                }
            }
            self.expect(")")?;
        }
        let want = |n: usize, args: &[Expr]| -> Result<()> {
            if args.len() == n { Ok(()) } else { bail!("expression: {name}() takes {n} value(s), not {}", args.len()) }
        };
        match name {
            "isna" | "notna" => {
                want(1, &args)?;
                let a = args.remove_first();
                Ok(Self::mk(Node::IsNa(Box::new(a), name == "notna"), Ty::Bool))
            }
            "min" | "max" | "pow" | "round" if args.len() == 2 => {
                if args.iter().any(|a| !numeric(a.ty)) {
                    bail!("expression: {name}() works on numbers");
                }
                let g: fn(f64, f64) -> f64 = match name {
                    "min" => f64::min,
                    "max" => f64::max,
                    "pow" => f64::powf,
                    _ => |x, d| {
                        let k = 10f64.powi(d as i32);
                        (x * k).round() / k
                    },
                };
                let b = args.pop().unwrap_or_else(|| unreachable!());
                let a = args.pop().unwrap_or_else(|| unreachable!());
                Ok(Self::mk(Node::Call2(g, Box::new(a), Box::new(b)), Ty::Num))
            }
            _ => {
                let Some(g) = fn1(name) else { bail!("expression: unknown function {name}()") };
                want(1, &args)?;
                let a = args.remove_first();
                if !numeric(a.ty) {
                    bail!("expression: {name}() works on numbers");
                }
                Ok(Self::mk(Node::Call1(g, Box::new(a)), Ty::Num))
            }
        }
    }
}

trait RemoveFirst<T> {
    fn remove_first(&mut self) -> T;
}

impl<T> RemoveFirst<T> for Vec<T> {
    fn remove_first(&mut self) -> T {
        self.remove(0)
    }
}
