//! Several turns of a loop at a time (SIMD).
//!
//! The turns of an innermost counted loop that reads and writes neighbouring elements
//! are done 8 or 16 at a time, before the loop itself: [`Gen::vector_loop`] runs where a
//! loop is entered, does a multiple of that many turns, and leaves at least the last one
//! to the ordinary code after it. So that code alone decides how the loop ends and what
//! its variables hold then, and it does the whole loop whenever something is out of the
//! ordinary: a subscript out of range, places that overlap, a value that does not fit.
//! All of that is checked once, before the first turn.
//!
//! Every result is the one the ordinary code gives, bit for bit. Sums of floating-point
//! numbers depend on the order they are added in, so those loops, and others that cannot
//! be done side by side, are left to [`ordered`]: one turn after the other, with the same
//! checks before the first one.
//!
//! It goes in three steps: the body becomes a graph of values ([`Body`]), with a mask for
//! what is under an IF; [`Lower`] chooses how wide each value has to be; and the result
//! is written out as Cranelift vector code.

#[path = "ordered.rs"]
mod ordered;

use super::*;
use cranelift_codegen::ir::{ConstantData, Endianness, Type};

/// Most blocks, values and places in memory of a loop worth looking at.
const MAX_BLOCKS: usize = 24;
const MAX_NODES: usize = 400;
const MAX_PLACES: usize = 12;
/// Most turns done without going back to the ordinary loop.
const MAX_TURNS: i64 = 1 << 30;

type N = u32;

/// The STEP of a loop, where its value is not known, in what a value grows by every turn:
/// 3 + 2 * STEP is 3 more, and twice the STEP.
const STEP: i64 = 1 << 32;

/// `k` as a plain number and how many times [`STEP`].
fn parts(k: i64) -> (i64, i64) {
    let s = (k + (STEP >> 1)) >> 32;
    (k - s * STEP, s)
}

fn plain(k: i64) -> bool {
    parts(k).0.unsigned_abs() < 1 << 24
}

/// A value of the loop body. Integers are 64 bits wide, floating-point numbers DOUBLEs.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Int(i64),
    /// the bits of a DOUBLE
    Flt(u64),
    /// a slot the loop does not write
    Inv(Reg),
    /// a slot as it is when a turn starts
    Phi(Reg),
    /// different on the ways that meet here, and nobody should care
    Undef,
    Glob(u32),
    SLen(u32, u32, StrLayout),
    Bin(BinOp, N, N),
    Cmp(Cc, N, N),
    Neg(N),
    Not(N),
    Sel(N, N, N),
    Math(MathOp, N),
    ToF(N),
    /// rounded; a turn with a value that is no LONG is left to the ordinary loop
    ToI(N),
    /// addresses
    MAddr(N, N, Option<N>),
    MemAt(N, N, N),
    /// the place, and how many stores came before
    Load(usize, u32),
}

/// Where neighbouring turns read or write.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    View { table: u32, index: u32, view_off: u32, elem: MemTy, i: N, j: Option<N> },
    Str { table: u32, index: u32, layout: StrLayout, i: N },
    Mem { ptr: N, off: i64, mem: MemTy },
    Plot { x: N, y: N },
}

impl Place {
    fn elem(&self) -> MemTy {
        match *self {
            Place::View { elem, .. } => elem,
            Place::Str { .. } => MemTy::U8,
            Place::Mem { mem, .. } => mem,
            Place::Plot { .. } => MemTy::U32,
        }
    }
}

enum Item {
    Load(N),
    Store { place: usize, val: N, mask: Option<N> },
    /// leave when one of the turns has this set
    Guard(N),
}

struct Body {
    nodes: Vec<Op>,
    float: Vec<bool>,
    places: Vec<Place>,
    items: Vec<Item>,
    stores: u32,
    /// a slot known to be above 0: the STEP of the loop
    up: Option<Reg>,
}

type Env = HashMap<Reg, N>;
type R<T> = Option<T>;

impl Body {
    fn node(&mut self, op: Op, float: bool) -> R<N> {
        let op = self.fold(op);
        if let Some(k) = self.nodes.iter().position(|o| *o == op) {
            return Some(k as N);
        }
        if self.nodes.len() >= MAX_NODES {
            return None;
        }
        self.nodes.push(op);
        self.float.push(float);
        Some(self.nodes.len() as N - 1)
    }

    /// An operation on constants is one.
    fn fold(&self, op: Op) -> Op {
        let int = |n: N| self.cint(n);
        if let Op::Bin(BinOp::Xor, a, b) = op
            && int(b) == Some(0)
        {
            return self.at(a);
        }
        if let Op::Cmp(Cc::Lt, a, b) = op
            && int(b) == Some(0)
            && self.up.is_some_and(|r| self.at(a) == Op::Inv(r))
        {
            return Op::Int(0);
        }
        let v = match op {
            Op::Math(MathOp::Wrap32, a) => int(a).map(|v| i64::from(v as i32)),
            Op::Math(MathOp::Wrap16, a) => int(a).map(|v| i64::from(v as i16)),
            Op::Math(MathOp::Clamp255, a) => int(a).map(|v| v.clamp(0, 255)),
            Op::Bin(op, a, b) => match (op, int(a), int(b)) {
                (BinOp::Add, Some(a), Some(b)) => Some(a.wrapping_add(b)),
                (BinOp::Sub, Some(a), Some(b)) => Some(a.wrapping_sub(b)),
                (BinOp::Mul, Some(a), Some(b)) => Some(a.wrapping_mul(b)),
                (BinOp::And, Some(a), Some(b)) => Some(a & b),
                (BinOp::Or, Some(a), Some(b)) => Some(a | b),
                (BinOp::Xor, Some(a), Some(b)) => Some(a ^ b),
                (BinOp::Shl, Some(a), Some(b @ 0..64)) => Some(a << b),
                _ => None,
            },
            // (the direction of a FOR loop whose STEP is taken to be 1)
            Op::Cmp(cc, a, b) => match (cc, int(a), int(b)) {
                (Cc::Lt, Some(a), Some(b)) => Some(-i64::from(a < b)),
                (Cc::Ne, Some(a), Some(b)) => Some(-i64::from(a != b)),
                _ => None,
            },
            Op::Sel(c, a, b) => match int(c) {
                Some(0) => return self.at(b),
                Some(_) => return self.at(a),
                None => None,
            },
            Op::ToF(a) => return int(a).map_or(op, |v| Op::Flt((v as f64).to_bits())),
            _ => None,
        };
        v.map_or(op, Op::Int)
    }

    fn int(&mut self, v: i64) -> R<N> {
        self.node(Op::Int(v), false)
    }

    fn at(&self, n: N) -> Op {
        self.nodes[n as usize]
    }

    fn is_float(&self, n: N) -> bool {
        self.float[n as usize]
    }

    fn cint(&self, n: N) -> Option<i64> {
        if let Op::Int(v) = self.at(n) { Some(v) } else { None }
    }

    fn place(&mut self, p: Place) -> R<usize> {
        if let Some(k) = self.places.iter().position(|o| *o == p) {
            return Some(k);
        }
        if self.places.len() >= MAX_PLACES {
            return None;
        }
        self.places.push(p);
        Some(self.places.len() - 1)
    }

    fn load(&mut self, p: Place) -> R<N> {
        let k = self.place(p)?;
        let had = self.nodes.len();
        let n = self.node(Op::Load(k, self.stores), p.elem().is_float())?;
        if n as usize == had {
            self.items.push(Item::Load(n));
        }
        Some(n)
    }

    fn store(&mut self, p: Place, val: N, mask: Option<N>) -> R<()> {
        let place = self.place(p)?;
        self.items.push(Item::Store { place, val, mask });
        self.stores += 1;
        Some(())
    }

    fn guard(&mut self, cond: N, mask: Option<N>) -> R<()> {
        if self.stores > 0 {
            return None; // (what was stored in this turn would be stored again)
        }
        let c = self.truth(cond)?;
        let c = self.and(mask, c)?;
        self.items.push(Item::Guard(c));
        Some(())
    }

    /// The operands of a value.
    fn args(&self, n: N) -> Vec<N> {
        match self.at(n) {
            Op::Int(_) | Op::Flt(_) | Op::Inv(_) | Op::Phi(_) | Op::Undef | Op::Glob(_) | Op::SLen(..) => vec![],
            Op::Bin(_, a, b) | Op::Cmp(_, a, b) => vec![a, b],
            Op::Neg(a) | Op::Not(a) | Op::Math(_, a) | Op::ToF(a) | Op::ToI(a) => vec![a],
            Op::Sel(a, b, c) | Op::MemAt(a, b, c) => vec![a, b, c],
            Op::MAddr(a, b, c) => [Some(a), Some(b), c].into_iter().flatten().collect(),
            Op::Load(p, _) => self.address(p),
        }
    }

    /// The values the address of place `p` is made of.
    fn address(&self, p: usize) -> Vec<N> {
        match self.places[p] {
            Place::View { i, j, .. } => [Some(i), j].into_iter().flatten().collect(),
            Place::Str { i, .. } => vec![i],
            Place::Mem { ptr, .. } => vec![ptr],
            Place::Plot { x, y } => vec![x, y],
        }
    }

    /// The wraps in `roots` of values that change: they are worked out once or twice before
    /// the loop, so a wrap must leave them what they are.
    fn wraps(&self, mut roots: Vec<N>, moving: &[bool]) -> Vec<N> {
        let mut wraps = Vec::new();
        let mut seen = vec![false; self.nodes.len()];
        while let Some(n) = roots.pop() {
            if std::mem::replace(&mut seen[n as usize], true) {
                continue;
            }
            if moving[n as usize] && self.wrapped(n).is_some() {
                wraps.push(n);
            }
            roots.extend(self.args(n));
        }
        wraps.sort_unstable();
        wraps
    }

    fn uses(&self, n: N, of: N) -> bool {
        let mut seen = vec![false; self.nodes.len()];
        let mut todo = vec![n];
        while let Some(k) = todo.pop() {
            if k == of {
                return true;
            }
            if !std::mem::replace(&mut seen[k as usize], true) {
                todo.extend(self.args(k));
            }
        }
        false
    }

    /// -1 where `n` is not zero, 0 elsewhere.
    fn truth(&mut self, n: N) -> R<N> {
        if self.is_mask(n) {
            return Some(n);
        }
        let z = self.int(0)?;
        self.node(Op::Cmp(Cc::Ne, n, z), false)
    }

    fn is_mask(&self, n: N) -> bool {
        match self.at(n) {
            Op::Cmp(..) => true,
            Op::Not(a) => self.is_mask(a),
            Op::Bin(BinOp::And | BinOp::Or | BinOp::Xor, a, b) => self.is_mask(a) && self.is_mask(b),
            _ => false,
        }
    }

    fn and(&mut self, a: Option<N>, b: N) -> R<N> {
        match a {
            None => Some(b),
            Some(a) => self.node(Op::Bin(BinOp::And, a, b), false),
        }
    }

    /// The range of integer `n`, as far as it is plain to see.
    fn range(&self, n: N) -> Option<(i64, i64)> {
        const I32: (i64, i64) = (i32::MIN as i64, i32::MAX as i64);
        let pos = |r: Option<(i64, i64)>| r.filter(|r| r.0 >= 0);
        match self.at(n) {
            Op::Int(v) => Some((v, v)),
            Op::Cmp(..) => Some((-1, 0)),
            Op::ToI(_) => Some(I32),
            Op::Load(p, _) => match self.places[p].elem() {
                MemTy::I8 => Some((-128, 127)),
                MemTy::U8 => Some((0, 255)),
                MemTy::I16 => Some((-0x8000, 0x7FFF)),
                MemTy::U16 => Some((0, 0xFFFF)),
                MemTy::I32 => Some(I32),
                MemTy::U32 => Some((0, 0xFFFF_FFFF)),
                _ => None,
            },
            Op::Math(op, a) => {
                let to = match op {
                    MathOp::Wrap16 => (-0x8000, 0x7FFF),
                    MathOp::Wrap32 => I32,
                    MathOp::Clamp255 => (0, 255),
                    _ => return None,
                };
                Some(self.range(a).filter(|r| r.0 >= to.0 && r.1 <= to.1).unwrap_or(to))
            }
            Op::Not(a) => self.range(a).map(|(l, h)| (!h, !l)),
            Op::Neg(a) => self.range(a).and_then(|(l, h)| Some((h.checked_neg()?, l.checked_neg()?))),
            Op::Sel(_, a, b) => {
                let ((a, b), (c, d)) = (self.range(a)?, self.range(b)?);
                Some((a.min(c), b.max(d)))
            }
            Op::Bin(op, a, b) => {
                let (x, y) = (self.range(a), self.range(b));
                match op {
                    BinOp::And => match (pos(x), pos(y)) {
                        (Some(a), Some(b)) => Some((0, a.1.min(b.1))),
                        (Some(a), None) | (None, Some(a)) => Some((0, a.1)),
                        _ => Self::signed32(x?, y?),
                    },
                    BinOp::Or | BinOp::Xor => match (pos(x), pos(y)) {
                        (Some(a), Some(b)) => Some((0, (u64::MAX >> (a.1 | b.1).max(1).leading_zeros()) as i64)),
                        _ => Self::signed32(x?, y?),
                    },
                    BinOp::Add => Some((x?.0.checked_add(y?.0)?, x?.1.checked_add(y?.1)?)),
                    BinOp::Sub => Some((x?.0.checked_sub(y?.1)?, x?.1.checked_sub(y?.0)?)),
                    BinOp::Mul => {
                        let ((a, b), (c, d)) = (x?, y?);
                        let all = [a.checked_mul(c)?, a.checked_mul(d)?, b.checked_mul(c)?, b.checked_mul(d)?];
                        Some((*all.iter().min()?, *all.iter().max()?))
                    }
                    BinOp::IDiv | BinOp::UDiv => {
                        let c = self.cint(b).filter(|c| *c > 0)?;
                        x.filter(|x| op == BinOp::IDiv || x.0 >= 0).map(|(l, h)| (l / c, h / c))
                    }
                    BinOp::Mod | BinOp::UMod => {
                        let c = self.cint(b).filter(|c| *c > 0)?;
                        match pos(x) {
                            Some(x) => Some((0, x.1.min(c - 1))),
                            None if op == BinOp::Mod => Some((1 - c, c - 1)),
                            None => None,
                        }
                    }
                    BinOp::Shr | BinOp::UShr => {
                        let k = self.cint(b).filter(|k| (0..64).contains(k))?;
                        x.filter(|x| op == BinOp::Shr || x.0 >= 0).map(|(l, h)| (l >> k, h >> k))
                    }
                    BinOp::Shl => {
                        let k = self.cint(b).filter(|k| (0..32).contains(k))?;
                        let (l, h) = x?;
                        Some((l.checked_mul(1 << k)?, h.checked_mul(1 << k)?))
                    }
                    BinOp::FDiv | BinOp::Pow => None,
                }
            }
            _ => None,
        }
    }

    fn signed32(a: (i64, i64), b: (i64, i64)) -> Option<(i64, i64)> {
        let ok = |r: (i64, i64)| r.0 >= i64::from(i32::MIN) && r.1 <= i64::from(i32::MAX);
        (ok(a) && ok(b)).then_some((i64::from(i32::MIN), i64::from(i32::MAX)))
    }

    /// Bits that are set in every value of `n`.
    fn ones(&self, n: N) -> i64 {
        match self.at(n) {
            Op::Int(v) => v,
            Op::Bin(BinOp::Or, a, b) => self.ones(a) | self.ones(b),
            Op::Bin(BinOp::And, a, b) => self.ones(a) & self.ones(b),
            Op::Math(MathOp::Wrap32, a) => self.ones(a) & 0xFFFF_FFFF,
            _ => 0,
        }
    }

    /// What wraps `n`: the value before, and the bits kept (negative: sign-extended).
    fn wrapped(&self, n: N) -> Option<(N, i64)> {
        match self.at(n) {
            Op::Math(MathOp::Wrap32, a) => Some((a, -32)),
            Op::Math(MathOp::Wrap16, a) => Some((a, -16)),
            Op::Bin(BinOp::And, a, b) => match self.cint(b) {
                Some(0xFFFF_FFFF) => Some((a, 32)),
                Some(0xFFFF) => Some((a, 16)),
                Some(0xFF) => Some((a, 8)),
                _ => None,
            },
            _ => None,
        }
    }
}

/// How a sum (or XOR, ...) over the turns is kept.
struct Acc {
    reg: Reg,
    op: BinOp,
    /// see [`Body::wrapped`]
    wrap: Option<i64>,
    ty: Type,
    /// its values at the end of a turn
    out: L,
}

type L = usize;

/// A vector instruction. The type of its result says how wide the lanes are.
#[derive(Clone, Copy, PartialEq)]
enum V {
    /// the same in every lane: a value the loop does not change
    Splat(N),
    /// a value that grows by this much every turn
    Iota(N, i64),
    Load(usize),
    Same(usize),
    Acc(usize),
    Bin(VBin, L, L),
    /// shift by a constant: left, signed right, unsigned right
    Shift(u8, L, i64),
    Un(VUn, L),
    ICmp(IntCC, L, L),
    FCmp(FloatCC, L, L),
    Sel(L, L, L),
    /// I32 to I64
    Wide(bool, L),
    /// the low halves of I64
    Low(L),
    /// I32 to F64 or F32
    FromInt(L),
    /// F64 to I32
    ToInt(L),
    Promote(L),
    Demote(L),
    Store(usize, L, Option<L>),
    Guard(L),
}

#[derive(Clone, Copy, PartialEq)]
enum VBin {
    Add,
    Sub,
    Mul,
    And,
    Or,
    Xor,
    Max,
    Min,
    FAdd,
    FSub,
    FMul,
    FDiv,
}

#[derive(Clone, Copy, PartialEq)]
enum VUn {
    Neg,
    Not,
    FNeg,
    FAbs,
    Sqrt,
    Floor,
    Trunc,
    Nearest,
}

const I32S: Type = types::I32X4;
const I64S: Type = types::I64X2;
const F32S: Type = types::F32X4;
const F64S: Type = types::F64X2;

/// Chooses the width of every value.
struct Lower<'b> {
    body: &'b mut Body,
    /// slots that change by the same amount every turn
    steps: HashMap<Reg, i64>,
    /// slots that hold SINGLE values only
    singles: &'b HashSet<Reg>,
    code: Vec<(V, Type)>,
    known: HashMap<(N, Type), Option<L>>,
    /// values that must fit a LONG in the first and the last turn
    fits: Vec<N>,
}

impl Lower<'_> {
    /// How much `n` grows every turn, if it is always the same ([`STEP`] for each time the
    /// STEP of the loop is in it).
    fn lin(&self, n: N) -> Option<i64> {
        let b = &self.body;
        match b.at(n) {
            Op::Int(_) | Op::Flt(_) | Op::Inv(_) | Op::Glob(_) | Op::SLen(..) => Some(0),
            Op::Phi(r) => self.steps.get(&r).copied(),
            Op::Undef | Op::Load(..) | Op::MAddr(..) | Op::MemAt(..) | Op::ToI(_) => None,
            Op::Bin(op, x, y) => {
                let (p, q) = (self.lin(x)?, self.lin(y)?);
                if p == 0 && q == 0 {
                    let safe = match op {
                        BinOp::IDiv | BinOp::Mod | BinOp::UDiv | BinOp::UMod => b.cint(y).is_some_and(|c| c != 0 && c != -1),
                        BinOp::Pow => false,
                        _ => true,
                    };
                    return safe.then_some(0);
                }
                match op {
                    BinOp::Add if !b.is_float(n) => p.checked_add(q),
                    BinOp::Sub if !b.is_float(n) => p.checked_sub(q),
                    BinOp::Mul if !b.is_float(n) => match (b.cint(x), b.cint(y)) {
                        (Some(c), _) => q.checked_mul(c),
                        (_, Some(c)) => p.checked_mul(c),
                        _ => None,
                    },
                    BinOp::And if b.wrapped(n).is_some() => Some(p),
                    _ => None,
                }
                .filter(|k| plain(*k) && parts(*k).1.unsigned_abs() < 1 << 8)
            }
            Op::Math(MathOp::Wrap16 | MathOp::Wrap32, a) => self.lin(a),
            _ => b.args(n).iter().all(|a| self.lin(*a) == Some(0)).then_some(0),
        }
    }

    /// Another turn follows while the first value is at most (or at least, when it falls)
    /// the second; how much it grows every turn; and whether they must differ.
    fn goes_on(&self, cond: N, go: bool) -> R<(N, N, i64, bool)> {
        let Op::Cmp(mut cc, mut test, mut limit) = self.body.at(cond) else { return None };
        if self.body.is_float(test) {
            return None;
        }
        if self.lin(test)? == 0 {
            std::mem::swap(&mut test, &mut limit);
            cc = match cc {
                Cc::Lt => Cc::Gt,
                Cc::Le => Cc::Ge,
                Cc::Gt => Cc::Lt,
                Cc::Ge => Cc::Le,
                _ => return None,
            };
        }
        if !go {
            cc = match cc {
                Cc::Lt => Cc::Ge,
                Cc::Le => Cc::Gt,
                Cc::Gt => Cc::Le,
                Cc::Ge => Cc::Lt,
                _ => return None,
            };
        }
        let by = self.lin(test)?;
        if self.lin(limit)? != 0 || by == 0 {
            return None;
        }
        let strict = match (cc, by > 0) {
            (Cc::Le, true) | (Cc::Ge, false) => false,
            (Cc::Lt, true) | (Cc::Gt, false) => true,
            _ => return None,
        };
        // (a STEP and something else could come to nothing)
        let (k, s) = parts(by);
        (k == 0 || s == 0).then_some((test, limit, by, strict))
    }

    /// Is `n`, which grows evenly, made of something cut to its low bits? `x AND 255` starts
    /// again at 0 now and then: as a value it is worked out in every turn.
    fn cut(&self, n: N) -> bool {
        let b = &self.body;
        self.lin(n) != Some(0)
            && (b.wrapped(n).is_some_and(|(_, w)| w != -32) || b.args(n).iter().any(|a| self.cut(*a)))
    }

    fn push(&mut self, v: V, t: Type) -> L {
        if let Some(k) = self.code.iter().position(|o| *o == (v, t)) {
            return k;
        }
        self.code.push((v, t));
        self.code.len() - 1
    }

    fn bin(&mut self, op: VBin, t: Type, a: L, b: L) -> L {
        self.push(V::Bin(op, a, b), t)
    }

    /// Is `n` a LONG in every turn? (Perhaps only once that was checked before the loop.)
    fn long(&mut self, n: N) -> R<()> {
        match self.body.range(n) {
            Some((l, h)) if l >= i64::from(i32::MIN) && h <= i64::from(i32::MAX) => Some(()),
            _ => {
                self.lin(n)?;
                if !self.fits.contains(&n) {
                    self.fits.push(n);
                }
                Some(())
            }
        }
    }

    fn unsigned(&self, n: N) -> bool {
        self.body.range(n).is_some_and(|(l, h)| l >= 0 && h <= 0xFFFF_FFFF)
    }

    /// `n` in lanes of type `t`. I32 lanes hold its low 32 bits, F32 lanes the SINGLE
    /// nearest to it, the others the value itself.
    fn want(&mut self, n: N, t: Type) -> R<L> {
        if let Some(l) = self.known.get(&(n, t)) {
            return *l;
        }
        if self.code.len() > 2 * MAX_NODES {
            return None;
        }
        let l = self.make(n, t);
        self.known.insert((n, t), l);
        l
    }

    fn make(&mut self, n: N, t: Type) -> R<L> {
        let float = self.body.is_float(n);
        if float != t.lane_type().is_float() {
            return None;
        }
        match self.lin(n) {
            Some(0) => return Some(self.push(V::Splat(n), t)),
            Some(k) if !float && !self.cut(n) => return Some(self.push(V::Iota(n, k), t)),
            _ => {}
        }
        match t {
            I32S => self.make_i32(n),
            I64S => self.make_i64(n),
            F32S => self.make_f32(n),
            _ => self.make_f64(n),
        }
    }

    fn mask(&mut self, n: N) -> R<L> {
        let n = self.body.truth(n)?;
        self.want(n, I32S)
    }

    fn make_i32(&mut self, n: N) -> R<L> {
        let (t, op) = (I32S, self.body.at(n));
        Some(match op {
            Op::Load(p, _) => match self.body.places[p].elem() {
                MemTy::I64 => {
                    let w = self.want(n, I64S)?;
                    self.push(V::Low(w), t)
                }
                _ => self.natural(n)?,
            },
            Op::Neg(a) => {
                let a = self.want(a, t)?;
                self.push(V::Un(VUn::Neg, a), t)
            }
            Op::Not(a) => {
                let a = self.want(a, t)?;
                self.push(V::Un(VUn::Not, a), t)
            }
            Op::Sel(c, a, b) => {
                let (c, a, b) = (self.mask(c)?, self.want(a, t)?, self.want(b, t)?);
                self.push(V::Sel(c, a, b), t)
            }
            Op::Math(MathOp::Wrap32, a) => self.want(a, t)?,
            Op::Math(MathOp::Wrap16, a) => {
                let a = self.want(a, t)?;
                let s = self.push(V::Shift(0, a, 16), t);
                self.push(V::Shift(1, s, 16), t)
            }
            Op::Math(MathOp::Clamp255, a) => {
                self.long(a)?;
                let mut x = self.want(a, t)?;
                let r = self.body.range(a);
                if r.is_none_or(|r| r.0 < 0) {
                    let z = self.constant(0)?;
                    x = self.bin(VBin::Max, t, x, z);
                }
                if r.is_none_or(|r| r.1 > 255) {
                    let m = self.constant(255)?;
                    x = self.bin(VBin::Min, t, x, m);
                }
                x
            }
            Op::ToI(a) => {
                let a = self.want(a, F64S)?;
                let a = self.push(V::Un(VUn::Nearest, a), F64S);
                self.push(V::ToInt(a), t)
            }
            Op::Cmp(cc, a, b) if self.body.is_float(a) => {
                let cc = float_cc(cc)?;
                let ft = if self.single(a) && self.single(b) { F32S } else { F64S };
                let (a, b) = (self.want(a, ft)?, self.want(b, ft)?);
                self.push(V::FCmp(cc, a, b), t)
            }
            Op::Cmp(cc, a, b) => {
                let (signed, unsigned) = match cc {
                    Cc::Eq => (IntCC::Equal, IntCC::Equal),
                    Cc::Ne => (IntCC::NotEqual, IntCC::NotEqual),
                    Cc::Lt => (IntCC::SignedLessThan, IntCC::UnsignedLessThan),
                    Cc::Le => (IntCC::SignedLessThanOrEqual, IntCC::UnsignedLessThanOrEqual),
                    Cc::Gt => (IntCC::SignedGreaterThan, IntCC::UnsignedGreaterThan),
                    Cc::Ge => (IntCC::SignedGreaterThanOrEqual, IntCC::UnsignedGreaterThanOrEqual),
                    _ => return None,
                };
                let (cc, w) = if self.unsigned(a) && self.unsigned(b) {
                    (unsigned, I32S)
                } else if self.long(a).is_some() && self.long(b).is_some() {
                    (signed, I32S)
                } else {
                    (signed, I64S)
                };
                let (a, b) = (self.want(a, w)?, self.want(b, w)?);
                self.push(V::ICmp(cc, a, b), t)
            }
            Op::Bin(op, a, b) => {
                let plain = match op {
                    BinOp::Add => Some(VBin::Add),
                    BinOp::Sub => Some(VBin::Sub),
                    BinOp::Mul => Some(VBin::Mul),
                    BinOp::And => Some(VBin::And),
                    BinOp::Or => Some(VBin::Or),
                    BinOp::Xor => Some(VBin::Xor),
                    _ => None,
                };
                if let Some(op) = plain {
                    let (a, b) = (self.want(a, t)?, self.want(b, t)?);
                    return Some(self.bin(op, t, a, b));
                }
                let c = self.body.cint(b)?;
                match op {
                    BinOp::Shl if (0..32).contains(&c) => {
                        let a = self.want(a, t)?;
                        self.push(V::Shift(0, a, c), t)
                    }
                    BinOp::Shr if (0..64).contains(&c) && !self.unsigned(a) => {
                        self.long(a)?;
                        let a = self.want(a, t)?;
                        self.push(V::Shift(1, a, c.min(31)), t)
                    }
                    BinOp::Shr | BinOp::UShr if (0..32).contains(&c) && self.unsigned(a) => {
                        let a = self.want(a, t)?;
                        self.push(V::Shift(2, a, c), t)
                    }
                    BinOp::IDiv | BinOp::UDiv if c > 0 && c & (c - 1) == 0 && c < 1 << 32 && self.unsigned(a) => {
                        let a = self.want(a, t)?;
                        self.push(V::Shift(2, a, i64::from(c.trailing_zeros())), t)
                    }
                    BinOp::Mod | BinOp::UMod if c > 0 && c & (c - 1) == 0 && c <= 1 << 32 && self.unsigned(a) => {
                        let a = self.want(a, t)?;
                        let m = self.constant(c - 1)?;
                        self.bin(VBin::And, t, a, m)
                    }
                    BinOp::IDiv | BinOp::Mod if c != 0 && c.unsigned_abs() < 1 << 31 => {
                        // the quotient of two LONGs is right in DOUBLE, once the fraction is gone
                        self.long(a)?;
                        let x = self.want(a, t)?;
                        let f = self.push(V::FromInt(x), F64S);
                        let d = self.body.node(Op::Flt((c as f64).to_bits()), true)?;
                        let d = self.want(d, F64S)?;
                        let q = self.bin(VBin::FDiv, F64S, f, d);
                        let q = self.push(V::Un(VUn::Trunc, q), F64S);
                        // (the smallest LONG by -1 is the one that does not fit)
                        if c == -1 {
                            return None;
                        }
                        let q = self.push(V::ToInt(q), t);
                        if op == BinOp::IDiv {
                            q
                        } else {
                            let d = self.constant(c)?;
                            let m = self.bin(VBin::Mul, t, q, d);
                            self.bin(VBin::Sub, t, x, m)
                        }
                    }
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    fn constant(&mut self, v: i64) -> R<L> {
        let n = self.body.int(v)?;
        self.want(n, I32S)
    }

    fn make_i64(&mut self, n: N) -> R<L> {
        let t = I64S;
        if let Op::Load(p, _) = self.body.at(n)
            && self.body.places[p].elem() == MemTy::I64
        {
            return self.natural(n);
        }
        if self.unsigned(n) {
            let a = self.want(n, I32S)?;
            return Some(self.push(V::Wide(false, a), t));
        }
        if self.body.range(n).is_some_and(|(l, h)| l >= i64::from(i32::MIN) && h <= i64::from(i32::MAX)) {
            let a = self.want(n, I32S)?;
            return Some(self.push(V::Wide(true, a), t));
        }
        Some(match self.body.at(n) {
            Op::Bin(op @ (BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor), a, b) => {
                let (a, b) = (self.want(a, t)?, self.want(b, t)?);
                let op = match op {
                    BinOp::Add => VBin::Add,
                    BinOp::Sub => VBin::Sub,
                    BinOp::And => VBin::And,
                    BinOp::Or => VBin::Or,
                    _ => VBin::Xor,
                };
                self.bin(op, t, a, b)
            }
            Op::Bin(BinOp::Shl, a, b) => {
                let c = self.body.cint(b).filter(|c| (0..64).contains(c))?;
                let a = self.want(a, t)?;
                self.push(V::Shift(0, a, c), t)
            }
            Op::Sel(c, a, b) => {
                let (c, a, b) = (self.mask(c)?, self.want(a, t)?, self.want(b, t)?);
                self.push(V::Sel(c, a, b), t)
            }
            Op::Not(a) => {
                let a = self.want(a, t)?;
                self.push(V::Un(VUn::Not, a), t)
            }
            _ => return None,
        })
    }

    /// Is `n` a SINGLE in every turn?
    fn single(&self, n: N) -> bool {
        match self.body.at(n) {
            Op::Flt(b) => {
                let v = f64::from_bits(b);
                f64::from(v as f32).to_bits() == b
            }
            Op::Inv(r) => self.singles.contains(&r),
            Op::Math(MathOp::RoundF32, _) => true,
            Op::Math(MathOp::Abs, a) | Op::Neg(a) => self.single(a),
            Op::Sel(_, a, b) => self.single(a) && self.single(b),
            Op::ToF(a) => self.body.range(a).is_some_and(|(l, h)| l >= -(1 << 24) && h <= 1 << 24),
            Op::Load(p, _) => self.body.places[p].elem() == MemTy::F32,
            _ => false,
        }
    }

    fn make_f32(&mut self, n: N) -> R<L> {
        let t = F32S;
        // one operation on SINGLEs rounds to the same SINGLE whether it is done in single
        // or in double precision
        let direct = match self.body.at(n) {
            Op::Load(p, _) if self.body.places[p].elem() == MemTy::F32 => return self.natural(n),
            Op::Math(MathOp::RoundF32, a) => return self.want(a, t),
            Op::Bin(op, a, b) if self.single(a) && self.single(b) => {
                let op = match op {
                    BinOp::Add => VBin::FAdd,
                    BinOp::Sub => VBin::FSub,
                    BinOp::Mul => VBin::FMul,
                    BinOp::FDiv => VBin::FDiv,
                    _ => return None,
                };
                (|| {
                    let (a, b) = (self.want(a, t)?, self.want(b, t)?);
                    Some(self.bin(op, t, a, b))
                })()
            }
            Op::Math(MathOp::Sqrt, a) if self.single(a) => self.want(a, t).map(|a| self.push(V::Un(VUn::Sqrt, a), t)),
            Op::Math(MathOp::Abs, a) => self.want(a, t).map(|a| self.push(V::Un(VUn::FAbs, a), t)),
            Op::Neg(a) => self.want(a, t).map(|a| self.push(V::Un(VUn::FNeg, a), t)),
            Op::ToF(a) => (|| {
                self.long(a)?;
                let a = self.want(a, I32S)?;
                Some(self.push(V::FromInt(a), t))
            })(),
            Op::Sel(c, a, b) => (|| {
                let (c, a, b) = (self.mask(c)?, self.want(a, t)?, self.want(b, t)?);
                Some(self.push(V::Sel(c, a, b), t))
            })(),
            _ => None,
        };
        if direct.is_some() {
            return direct;
        }
        let w = self.want(n, F64S)?;
        Some(self.push(V::Demote(w), t))
    }

    fn make_f64(&mut self, n: N) -> R<L> {
        let t = F64S;
        let op = self.body.at(n);
        Some(match op {
            Op::Load(p, _) => {
                let l = self.natural(n)?;
                if self.body.places[p].elem() == MemTy::F32 { self.push(V::Promote(l), t) } else { l }
            }
            Op::Math(MathOp::RoundF32, _) => {
                let l = self.want(n, F32S)?;
                self.push(V::Promote(l), t)
            }
            Op::Math(op, a) => {
                let op = match op {
                    MathOp::Sqrt => VUn::Sqrt,
                    MathOp::Floor => VUn::Floor,
                    MathOp::Trunc => VUn::Trunc,
                    MathOp::Abs => VUn::FAbs,
                    _ => return None,
                };
                let a = self.want(a, t)?;
                self.push(V::Un(op, a), t)
            }
            Op::Neg(a) => {
                let a = self.want(a, t)?;
                self.push(V::Un(VUn::FNeg, a), t)
            }
            Op::ToF(a) => {
                self.long(a)?;
                let a = self.want(a, I32S)?;
                self.push(V::FromInt(a), t)
            }
            Op::Sel(c, a, b) => {
                let (c, a, b) = (self.mask(c)?, self.want(a, t)?, self.want(b, t)?);
                self.push(V::Sel(c, a, b), t)
            }
            Op::Bin(op, a, b) => {
                let op = match op {
                    BinOp::Add => VBin::FAdd,
                    BinOp::Sub => VBin::FSub,
                    BinOp::Mul => VBin::FMul,
                    BinOp::FDiv => VBin::FDiv,
                    _ => return None,
                };
                let (a, b) = (self.want(a, t)?, self.want(b, t)?);
                self.bin(op, t, a, b)
            }
            _ => return None,
        })
    }

    /// Load `n` as it is in memory (small integers widened to 32 bits).
    fn natural(&mut self, n: N) -> R<L> {
        let Op::Load(p, _) = self.body.at(n) else { return None };
        let t = lanes(self.body.places[p].elem());
        if let Some(Some(l)) = self.known.get(&(n, t)) {
            return Some(*l);
        }
        let v = match self.stride(p)? {
            0 => V::Same(p),
            _ => V::Load(p),
        };
        // (not `push`: a load after a store is another one)
        self.code.push((v, t));
        let l = self.code.len() - 1;
        self.known.insert((n, t), Some(l));
        Some(l)
    }

    /// How far place `p` moves every turn: not at all, or to the next element.
    fn stride(&self, p: usize) -> R<i64> {
        let by = |n: Option<N>| n.map_or(Some(0), |n| self.lin(n));
        let k = match self.body.places[p] {
            Place::View { i, j: None, .. } | Place::Str { i, .. } => by(Some(i))?,
            Place::View { i, j, .. } if by(Some(i))? == 0 => by(j)?,
            Place::Plot { x, y } if by(Some(y))? == 0 => by(Some(x))?,
            Place::View { .. } | Place::Plot { .. } => return None,
            Place::Mem { ptr, mem, .. } => match self.body.at(ptr) {
                // (columns first)
                Op::MAddr(d, i, j) if by(Some(d))? == 0 && by(j)? == 0 => by(Some(i))?,
                Op::MemAt(m, o, _) if by(Some(m))? == 0 => {
                    let (k, size) = (by(Some(o))?, i64::from(mem.size()));
                    if k % size != 0 {
                        return None;
                    }
                    k / size
                }
                Op::MAddr(..) | Op::MemAt(..) => return None,
                _ if self.lin(ptr)? == 0 => 0,
                _ => return None,
            },
        };
        (k == 0 || k == 1).then_some(k)
    }
}

fn lanes(m: MemTy) -> Type {
    match m {
        MemTy::F32 => F32S,
        MemTy::F64 => F64S,
        MemTy::I64 => I64S,
        _ => I32S,
    }
}

/// The loop as [`Gen::vector_loop`] writes it out.
struct Plan {
    body: Body,
    /// a slot that has to be 1
    step: Option<Reg>,
    steps: HashMap<Reg, i64>,
    accs: Vec<Acc>,
    code: Vec<(V, Type)>,
    live: Vec<bool>,
    fits: Vec<N>,
    /// wraps of values that grow evenly: they must not change the value
    wraps: Vec<N>,
    /// another turn follows while `test <= limit` (or `>=` when it falls), `by` a turn
    test: N,
    limit: N,
    by: i64,
    /// `test < limit`
    strict: bool,
    /// the loop asks before a turn, not after it (DO WHILE)
    first: bool,
    turns: i64,
    /// place -> stride, for those that are used
    strides: HashMap<usize, i64>,
    /// for [`ordered`]: what each value grows by every turn
    lins: Vec<Option<i64>>,
    /// slots one turn hands to the next: their value at its start and at its end
    carried: Vec<(Reg, N, N)>,
    /// values that are needed
    needed: Vec<bool>,
}

impl<'a, M: cranelift_module::Module> Gen<'a, M> {
    /// The slots that only ever get SINGLE values in this function.
    fn single_slots(&self) -> HashSet<Reg> {
        let mut yes = HashSet::new();
        let mut no: HashSet<Reg> = self.f.params.iter().copied().collect();
        for i in self.f.blocks.iter().flat_map(|b| &b.insts) {
            match i {
                Inst::Math { op: MathOp::RoundF32, dst, .. } | Inst::VAElem { load: true, reg: dst, elem: MemTy::F32, .. } => {
                    yes.insert(*dst);
                }
                Inst::Const { dst, imm: Imm::F(v) } if f64::from(*v as f32) == *v => {
                    yes.insert(*dst);
                }
                _ => written(i, &mut |r| {
                    no.insert(r);
                }),
            }
        }
        yes.retain(|r| !no.contains(r));
        yes
    }

    /// The integer constants of the whole function (`Inst::Known`).
    fn known_ints(&self) -> HashMap<Reg, i64> {
        let mut k = HashMap::new();
        for i in self.f.blocks.iter().flat_map(|b| &b.insts) {
            if let Inst::Known { dst, imm: Imm::I(v) } = i {
                k.insert(*dst, *v);
            }
        }
        k
    }

    /// The body of the loop `head..=latch` as a graph, and its condition to go on:
    /// `(values of the slots at the end, condition, true when it means to go on, true when
    /// it is asked before the turn)`.
    /// `step`: a slot taken to be 1, or (false) to be above 0.
    fn body(&self, head: usize, latch: usize, step: Option<(Reg, bool)>) -> R<(Body, Env, N, bool, bool)> {
        let f = self.f;
        let count = latch - head + 1;
        if count > MAX_BLOCKS {
            return None;
        }
        //         // where each block goes (inside the loop), and what surely runs before and after it
        let mut next: Vec<Vec<usize>> = Vec::new();
        // the block that leaves the loop: the last one, or one every turn gets to
        let mut exit = None;
        let mut live = vec![false; count];
        live[0] = true;
        for (k, b) in f.blocks[head..=latch].iter().enumerate() {
            next.push(vec![]);
            if !live[k] {
                continue;
            }
            let to: Vec<BlockId> = match b.term {
                Term::Jmp(t) | Term::Goto(t) => vec![t],
                Term::Br { then, els, .. } | Term::BrNoPoll { then, els, .. } if then != els => vec![then, els],
                _ => return None,
            };
            let (stay, out): (Vec<usize>, Vec<usize>) =
                to.into_iter().map(|t| t as usize).partition(|t| (head..=latch).contains(t));
            if !out.is_empty() && (stay.is_empty() || exit.replace(k).is_some()) {
                return None;
            }
            if k == count - 1 {
                if stay[..] != [head] {
                    return None;
                }
                continue;
            }
            if stay.iter().any(|&t| t <= head + k) {
                return None;
            }
            stay.iter().for_each(|&t| live[t - head] = true);
            next[k] = stay.into_iter().map(|t| t - head).collect();
        }
        let exit = exit.filter(|_| live[count - 1])?;
        let mut prev: Vec<Vec<usize>> = vec![vec![]; count];
        for (k, to) in next.iter().enumerate() {
            to.iter().for_each(|&t| prev[t].push(k));
        }
        let all = (1u64 << count) - 1;
        let mut before = vec![all; count]; // dominators
        before[0] = 1;
        for k in (1..count).filter(|&k| live[k]) {
            before[k] = prev[k].iter().fold(all, |m, &p| m & before[p]) | 1 << k;
        }
        let mut after = vec![all; count];
        after[count - 1] = 1 << (count - 1);
        for k in (0..count - 1).rev().filter(|&k| live[k]) {
            after[k] = next[k].iter().fold(all, |m, &p| m & after[p]) | 1 << k;
        }
        if after[0] >> exit & 1 == 0 {
            return None;
        }
let mut written_here = HashSet::new();
        for i in f.blocks[head..=latch].iter().flat_map(|b| &b.insts) {
            written(i, &mut |r| {
                written_here.insert(r);
            });
        }
        let temps = f.temps_from.map_or(f.frame_len(), |t| f.frame_len().min(t as usize)) as Reg;
        let mut known = self.known_ints();
        if let Some((r, true)) = step {
            known.insert(r, 1);
        }
        let mut b = Body { nodes: vec![], float: vec![], places: vec![], items: vec![], stores: 0, up: step.filter(|s| !s.1).map(|s| s.0) };
        let mut masks: Vec<Option<N>> = vec![None; count];
        let mut envs: Vec<Env> = vec![Env::new(); count];
        // the condition of every way between two blocks
        let mut ways: HashMap<(usize, usize), Option<N>> = HashMap::new();
        let start = |b: &mut Body, r: Reg| -> R<N> {
            if self.resident[r as usize] {
                return None;
            }
            let float = match self.ty(r) {
                Ty::F64 => true,
                Ty::I64 | Ty::I32 | Ty::Ptr => false,
                _ => return None,
            };
            if written_here.contains(&r) {
                b.node(Op::Phi(r), float)
            } else if let Some(&v) = known.get(&r) {
                b.int(v)
            } else {
                b.node(Op::Inv(r), float)
            }
        };
        let mut end = None;
        for k in (0..count).filter(|&k| live[k]) {
            if k > 0 {
                // the nearest block on every way here
                let dom = (0..k).rev().find(|&d| before[k] >> d & 1 == 1)?;
                let mut env = envs[prev[k][0]].clone();
                for &p in &prev[k][1..] {
                    let way = ways[&(p, k)];
                    let keys: HashSet<Reg> = env.keys().chain(envs[p].keys()).copied().collect();
                    let mut keys: Vec<Reg> = keys.into_iter().collect();
                    keys.sort_unstable();
                    for r in keys {
                        let x = match env.get(&r) {
                            Some(&x) => x,
                            None => start(&mut b, r)?,
                        };
                        let y = match envs[p].get(&r) {
                            Some(&y) => y,
                            None => start(&mut b, r)?,
                        };
                        let v = if x == y {
                            x
                        } else if r >= temps {
                            b.node(Op::Undef, false)?
                        } else {
                            b.node(Op::Sel(way?, y, x), b.is_float(x))?
                        };
                        env.insert(r, v);
                    }
                }
                masks[k] = if after[dom] >> k & 1 == 1 {
                    masks[dom]
                } else {
                    let mut m = ways[&(prev[k][0], k)]?;
                    for &p in &prev[k][1..] {
                        m = b.node(Op::Bin(BinOp::Or, m, ways[&(p, k)]?), false)?;
                    }
                    Some(m)
                };
                envs[k] = env;
            }
            let mask = masks[k];
            let mut env = std::mem::take(&mut envs[k]);
            let blk = &f.blocks[head + k];
            for i in &blk.insts {
                let get = |b: &mut Body, r: Reg| match env.get(&r) {
                    Some(&n) => Some(n),
                    None => start(b, r),
                };
                let (dst, v) = match i {
                    Inst::At { .. } => continue,
                    Inst::Const { dst, imm } | Inst::Known { dst, imm } => {
                        let float = self.ty(*dst).is_float();
                        let v = match *imm {
                            Imm::I(v) if float => Op::Flt((v as f64).to_bits()),
                            Imm::I(v) => Op::Int(wrap_imm(self.ty(*dst), v)),
                            Imm::F(v) => Op::Flt(v.to_bits()),
                        };
                        (*dst, b.node(v, float)?)
                    }
                    Inst::Mov { dst, src } => (*dst, get(&mut b, *src)?),
                    Inst::Conv { dst, src } => {
                        let s = get(&mut b, *src)?;
                        let v = match (self.ty(*src), self.ty(*dst)) {
                            (x, y) if x == y => s,
                            (Ty::I32, Ty::I64) => s,
                            (Ty::I64, Ty::I32) => b.node(Op::Math(MathOp::Wrap32, s), false)?,
                            (Ty::I64 | Ty::I32, Ty::F64) => b.node(Op::ToF(s), true)?,
                            (Ty::F64, Ty::I64) => {
                                // (every other value is left to the ordinary loop)
                                let r = b.node(Op::ToI(s), false)?;
                                let top = b.node(Op::Flt(2147483647f64.to_bits()), true)?;
                                let a = b.node(Op::Math(MathOp::Abs, s), true)?;
                                let ok = b.node(Op::Cmp(Cc::Le, a, top), false)?;
                                let bad = b.node(Op::Not(ok), false)?;
                                b.guard(bad, mask)?;
                                r
                            }
                            _ => return None,
                        };
                        (*dst, v)
                    }
                    Inst::Bin { op, dst, a, b: c } => {
                        let (x, y) = (get(&mut b, *a)?, get(&mut b, *c)?);
                        let float = match self.ty(*dst) {
                            Ty::F64 => true,
                            Ty::I64 => false,
                            // the operators that cannot leave the type
                            Ty::I32 if matches!(op, BinOp::IDiv | BinOp::Mod | BinOp::And | BinOp::Or | BinOp::Xor) => false,
                            _ => return None,
                        };
                        // (constants to the right)
                        let turn = b.cint(x).is_some() && matches!(op, BinOp::Add | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor);
                        let (x, y) = if turn { (y, x) } else { (x, y) };
                        (*dst, b.node(Op::Bin(*op, x, y), float)?)
                    }
                    Inst::Cmp { cc, dst, a, b: c } => {
                        let (x, y) = (get(&mut b, *a)?, get(&mut b, *c)?);
                        (*dst, b.node(Op::Cmp(*cc, x, y), false)?)
                    }
                    Inst::Neg { dst, src } | Inst::Not { dst, src } => {
                        let s = get(&mut b, *src)?;
                        if !matches!(self.ty(*src), Ty::I64 | Ty::F64) {
                            return None;
                        }
                        let op = if matches!(i, Inst::Neg { .. }) { Op::Neg(s) } else { Op::Not(s) };
                        (*dst, b.node(op, b.is_float(s))?)
                    }
                    Inst::Select { dst, cond, a, b: c } => {
                        let (m, x, y) = (get(&mut b, *cond)?, get(&mut b, *a)?, get(&mut b, *c)?);
                        let m = b.truth(m)?;
                        (*dst, b.node(Op::Sel(m, x, y), b.is_float(x))?)
                    }
                    Inst::Math { op, dst, src } => {
                        let s = get(&mut b, *src)?;
                        (*dst, b.node(Op::Math(*op, s), b.is_float(s))?)
                    }
                    Inst::GLoad { dst, slot } => {
                        let float = match self.ty(*dst) {
                            Ty::F64 => true,
                            Ty::I64 => false,
                            _ => return None,
                        };
                        (*dst, b.node(Op::Glob(*slot), float)?)
                    }
                    Inst::SLen { dst, table, index, layout } => (*dst, b.node(Op::SLen(*table, *index, *layout), false)?),
                    Inst::SByte { dst, table, index, layout, idx } => {
                        let i = get(&mut b, *idx)?;
                        (*dst, b.load(Place::Str { table: *table, index: *index, layout: *layout, i })?)
                    }
                    Inst::VAElem { load, reg, table, index, view_off, elem, idx, idx2, .. } => {
                        let i = get(&mut b, *idx)?;
                        let j = match idx2 {
                            Some(j) => Some(get(&mut b, *j)?),
                            None => None,
                        };
                        let p = Place::View { table: *table, index: *index, view_off: *view_off, elem: *elem, i, j };
                        if *load {
                            (*reg, b.load(p)?)
                        } else {
                            let v = get(&mut b, *reg)?;
                            b.store(p, v, mask)?;
                            continue;
                        }
                    }
                    Inst::MAddr { dst, desc, idx, idx2, .. } => {
                        let (d, i) = (get(&mut b, *desc)?, get(&mut b, *idx)?);
                        let j = match idx2 {
                            Some(j) => Some(get(&mut b, *j)?),
                            None => None,
                        };
                        (*dst, b.node(Op::MAddr(d, i, j), false)?)
                    }
                    Inst::MemAt { dst, m, o, n, .. } => {
                        let (m, o, n) = (get(&mut b, *m)?, get(&mut b, *o)?, get(&mut b, *n)?);
                        (*dst, b.node(Op::MemAt(m, o, n), false)?)
                    }
                    Inst::MLoad { ptr, off, mem, .. } | Inst::MStore { ptr, off, mem, .. } => {
                        let (mut p, mut off) = (get(&mut b, *ptr)?, i64::from(*off));
                        while let Op::Bin(BinOp::Add, x, y) = b.at(p)
                            && let Some(c) = b.cint(y).filter(|c| (0..1 << 24).contains(c))
                        {
                            (p, off) = (x, off + c);
                        }
                        let place = Place::Mem { ptr: p, off, mem: *mem };
                        match i {
                            Inst::MLoad { dst, .. } => (*dst, b.load(place)?),
                            Inst::MStore { src, .. } => {
                                let v = get(&mut b, *src)?;
                                b.store(place, v, mask)?;
                                continue;
                            }
                            _ => return None,
                        }
                    }
                    Inst::Plot { x, y, color, .. } => {
                        // (the image remembers its last point: the ordinary loop does that one)
                        if mask.is_some() || !matches!((self.ty(*x), self.ty(*y)), (Ty::I64, Ty::I64)) {
                            return None;
                        }
                        let (x, y, c) = (get(&mut b, *x)?, get(&mut b, *y)?, get(&mut b, *color)?);
                        b.store(Place::Plot { x, y }, c, None)?;
                        continue;
                    }
                    Inst::Trap { cond, .. } => {
                        let c = get(&mut b, *cond)?;
                        b.guard(c, mask)?;
                        continue;
                    }
                    // (PSET: what its slow way is called with)
                    Inst::Bitcast { dst, .. } => (*dst, b.node(Op::Undef, false)?),
                    Inst::GStore { .. } | Inst::AddrOf { .. } | Inst::Call { .. } | Inst::Host { .. } | Inst::VmOp { .. } => {
                        return None;
                    }
                };
                if self.resident[dst as usize] {
                    return None;
                }
                env.insert(dst, v);
            }
            match blk.term {
                Term::Br { cond, then, .. } | Term::BrNoPoll { cond, then, .. } => {
                    let c = match env.get(&cond) {
                        Some(&c) => c,
                        None => start(&mut b, cond)?,
                    };
                    if k == exit {
                        // (only turns that go on are done here)
                        end = Some((c, (head..=latch).contains(&(then as usize))));
                        if let Some(&to) = next[k].first() {
                            ways.insert((k, to), mask);
                        }
                    } else {
                        let c = b.truth(c)?;
                        let no = b.node(Op::Not(c), false)?;
                        let (c, no) = (b.and(mask, c)?, b.and(mask, no)?);
                        let t = then as usize - head;
                        for &to in &next[k] {
                            ways.insert((k, to), Some(if to == t { c } else { no }));
                        }
                    }
                }
                _ => {
                    if let Some(&to) = next[k].first() {
                        ways.insert((k, to), mask);
                    }
                }
            }
            envs[k] = env;
        }
        let (c, go) = end?;
        Some((b, envs.pop()?, c, go, exit < count - 1))
    }

    /// `r + step` (perhaps wrapped) in `e`: the step.
    fn step_of(b: &Body, e: N, r: Reg) -> Option<i64> {
        if let Some((a, _)) = b.wrapped(e) {
            return Self::step_of(b, a, r);
        }
        match b.at(e) {
            Op::Phi(p) if p == r => Some(0),
            Op::Bin(BinOp::Add, a, c) => {
                let by = match b.at(c) {
                    Op::Inv(s) if b.up == Some(s) => STEP,
                    _ => b.cint(c).filter(|c| plain(*c) && parts(*c).1 == 0)?,
                };
                Self::step_of(b, a, r)?.checked_add(by)
            }
            Op::Bin(BinOp::Sub, a, c) => Self::step_of(b, a, r)?.checked_sub(b.cint(c).filter(|c| plain(*c) && parts(*c).1 == 0)?),
            _ => None,
        }
    }

    /// What slot `phi` is put together with in `e`, and how that is wrapped.
    fn acc_of(b: &Body, e: N, phi: N, op: &mut Option<BinOp>, wrap: &mut Option<i64>) -> R<()> {
        if e == phi {
            return Some(());
        }
        if !b.uses(e, phi) {
            return None;
        }
        if let Some((a, w)) = b.wrapped(e) {
            if wrap.is_some_and(|o| o != w) {
                return None;
            }
            *wrap = Some(w);
            return Self::acc_of(b, a, phi, op, wrap);
        }
        match b.at(e) {
            Op::Bin(o, x, y) => {
                let kind = match o {
                    BinOp::Sub if !b.uses(y, phi) => BinOp::Add,
                    BinOp::Add | BinOp::Xor | BinOp::Or | BinOp::And => o,
                    _ => return None,
                };
                if op.is_some_and(|o| o != kind) {
                    return None;
                }
                *op = Some(kind);
                match (b.uses(x, phi), b.uses(y, phi)) {
                    (true, false) => Self::acc_of(b, x, phi, op, wrap),
                    (false, true) => Self::acc_of(b, y, phi, op, wrap),
                    _ => None,
                }
            }
            Op::Sel(c, x, y) if !b.uses(c, phi) => {
                Self::acc_of(b, x, phi, op, wrap)?;
                Self::acc_of(b, y, phi, op, wrap)
            }
            _ => None,
        }
    }

    /// Does `e` end in a wrap (or leave `phi` alone) whichever way the turn goes?
    fn wrap_ends(b: &Body, e: N, phi: N) -> bool {
        match b.at(e) {
            _ if e == phi || b.wrapped(e).is_some() => true,
            Op::Sel(_, x, y) => Self::wrap_ends(b, x, phi) && Self::wrap_ends(b, y, phi),
            _ => false,
        }
    }

    /// The lanes of [`Gen::acc_of`] at the end of a turn.
    fn acc_code(lw: &mut Lower, e: N, phi: N, start: L, t: Type) -> R<L> {
        if e == phi {
            return Some(start);
        }
        if let Some((a, _)) = lw.body.wrapped(e) {
            return Self::acc_code(lw, a, phi, start, t);
        }
        match lw.body.at(e) {
            Op::Bin(o, x, y) => {
                let o = match o {
                    BinOp::Sub => VBin::Sub,
                    BinOp::Add => VBin::Add,
                    BinOp::Xor => VBin::Xor,
                    BinOp::Or => VBin::Or,
                    _ => VBin::And,
                };
                let (a, x) = if lw.body.uses(x, phi) { (x, y) } else { (y, x) };
                let a = Self::acc_code(lw, a, phi, start, t)?;
                let x = lw.want(x, t)?;
                Some(lw.bin(o, t, a, x))
            }
            Op::Sel(c, x, y) => {
                let c = lw.mask(c)?;
                let (x, y) = (Self::acc_code(lw, x, phi, start, t)?, Self::acc_code(lw, y, phi, start, t)?);
                Some(lw.push(V::Sel(c, x, y), t))
            }
            _ => None,
        }
    }

    /// The STEP whose sign decides about condition `cond`.
    fn sign_of(b: &Body, cond: N) -> Option<Reg> {
        b.args(cond).into_iter().find_map(|n| match b.at(n) {
            Op::Cmp(Cc::Lt, s, z) if b.cint(z) == Some(0) => match b.at(s) {
                Op::Inv(r) => Some(r),
                _ => None,
            },
            Op::Bin(BinOp::Xor, ..) => Self::sign_of(b, n),
            _ => None,
        })
    }

    /// First slot that is a temporary, not a variable.
    fn temps(&self) -> Reg {
        self.f.temps_from.map_or(self.f.frame_len(), |t| self.f.frame_len().min(t as usize)) as Reg
    }

    /// Slot `r` gets a new value every turn that no later turn reads. The turns done
    /// together do not write it, the ordinary turn after them does: `None` (no plan) where
    /// an error in that turn, before it is written, would show the value from before the loop.
    fn set_every_turn(&self, r: Reg) -> R<()> {
        (!self.f.resumes || r >= self.temps()).then_some(())
    }

    /// The slots a turn changes, in order: each with its value as the turn starts and as
    /// it ends. `None` (no plan) where [`Self::set_every_turn`] finds none for a slot
    /// that is written before it is read.
    fn changed_slots(&self, body: &Body, env: &HashMap<Reg, N>) -> R<Vec<(Reg, N, N)>> {
        let mut regs: Vec<(Reg, N)> = env.iter().map(|(r, n)| (*r, *n)).collect();
        regs.sort_unstable();
        let mut changed = Vec::new();
        for (r, e) in regs {
            match body.nodes.iter().position(|o| *o == Op::Phi(r)) {
                Some(phi) => changed.push((r, phi as N, e)),
                None => self.set_every_turn(r)?,
            }
        }
        Some(changed)
    }

    /// Gives the slots that go up or down evenly the values they have after the loop;
    /// `by` makes how far a slot with the given step has moved.
    fn move_slots(&mut self, p: &Plan, mut by: impl FnMut(&mut Self, i64) -> Value) {
        let mut steps: Vec<(Reg, i64)> = p.steps.iter().map(|(r, k)| (*r, *k)).filter(|s| s.1 != 0).collect();
        steps.sort_unstable();
        for (r, k) in steps {
            let v = self.get_i64(r);
            let d = by(self, k);
            let v = self.b.ins().iadd(v, d);
            let v = if self.ty(r) == Ty::I32 { self.b.ins().ireduce(types::I32, v) } else { v };
            self.set(r, v);
        }
    }

    fn plan(&self, head: usize, latch: usize) -> R<Plan> {
        let (mut body, mut env, mut cond, mut go, first) = self.body(head, latch, None)?;
        // a FOR loop whose STEP is not known here goes by its sign: most are 1
        let step = Self::sign_of(&body, cond);
        if let Some(r) = step {
            (body, env, cond, go, _) = self.body(head, latch, Some((r, true)))?;
        }
        let temps = self.temps();
        // the slots that go up or down evenly, and those something is added to
        let mut steps = HashMap::new();
        let mut accs = Vec::new();
        let mut ends = Vec::new();
        for (r, phi, e) in self.changed_slots(&body, &env)? {
            if e == phi {
                // (written on no way through: it stays what it is)
                steps.insert(r, 0);
                continue;
            }
            if let Some(k) = Self::step_of(&body, e, r) {
                steps.insert(r, k);
                ends.push(e);
                continue;
            }
            let (mut op, mut wrap) = (None, None);
            let sum = !body.is_float(phi) && self.ty(r) == Ty::I64 && Self::acc_of(&body, e, phi, &mut op, &mut wrap).is_some() && (wrap.is_none() || Self::wrap_ends(&body, e, phi));
            if sum {
                accs.push((r, e, phi, op?, wrap));
            } else if (r < temps && body.uses(e, phi)) || env.iter().any(|(&other, &end)| other != r && body.uses(end, phi)) {
                // the turns done together do not write this slot: the turn after them would
                // read the value from before the loop, here or in another slot (`x = prev`)
                return None;
            }
            // (a guard, a condition or a store that reads the value of the turn before
            // finds neither a step nor a sum)
        }
        if accs.is_empty() && body.stores == 0 {
            return None;
        }
        let singles = self.single_slots();
        let mut lw = Lower { body: &mut body, steps, singles: &singles, code: vec![], known: HashMap::new(), fits: vec![] };
        // when the loop goes on
        let (test, limit, by, strict) = lw.goes_on(cond, go)?;

        let mut strides = HashMap::new();
        for k in 0..lw.body.items.len() {
            match lw.body.items[k] {
                Item::Load(n) => {
                    lw.natural(n)?;
                }
                Item::Guard(n) => {
                    let m = lw.mask(n)?;
                    lw.code.push((V::Guard(m), I32S));
                }
                Item::Store { place, val, mask } => {
                    if lw.stride(place)? != 1 {
                        return None;
                    }
                    let t = lanes(lw.body.places[place].elem());
                    let v = lw.want(val, t)?;
                    let m = match mask {
                        Some(m) => Some(lw.mask(m)?),
                        None => None,
                    };
                    lw.code.push((V::Store(place, v, m), t));
                }
            }
        }
        let mut done = Vec::new();
        for (k, (reg, e, phi, op, wrap)) in accs.into_iter().enumerate() {
            // (what is XORed into a value that keeps 64 bits needs all of them)
            let ty = if wrap.is_some() { I32S } else { I64S };
            let start = lw.push(V::Acc(k), ty);
            let out = Self::acc_code(&mut lw, e, phi, start, ty)?;
            done.push(Acc { reg, op, wrap, ty, out });
        }
        let moving: Vec<bool> = (0..lw.body.nodes.len() as N).map(|n| lw.lin(n).is_some_and(|k| k != 0)).collect();
        let Lower { steps, code, fits, .. } = lw;

        // what is needed
        let mut live = vec![false; code.len()];
        for a in &done {
            live[a.out] = true;
        }
        for k in (0..code.len()).rev() {
            live[k] |= matches!(code[k].0, V::Store(..) | V::Guard(_) | V::Acc(_));
            if !live[k] {
                continue;
            }
            let args = match code[k].0 {
                V::Bin(_, a, b) | V::ICmp(_, a, b) | V::FCmp(_, a, b) => vec![a, b],
                V::Shift(_, a, _)
                | V::Un(_, a)
                | V::Wide(_, a)
                | V::Low(a)
                | V::FromInt(a)
                | V::ToInt(a)
                | V::Promote(a)
                | V::Demote(a)
                | V::Guard(a) => vec![a],
                V::Sel(a, b, c) => vec![a, b, c],
                V::Store(_, a, m) => [Some(a), m].into_iter().flatten().collect(),
                V::Splat(_) | V::Iota(..) | V::Load(_) | V::Same(_) | V::Acc(_) => vec![],
            };
            args.into_iter().for_each(|a| live[a] = true);
        }
        let mut wide = false;
        // (a place is checked even when nobody looks at what was read there)
        for i in &body.items {
            if let Item::Load(n) = i
                && let Op::Load(p, _) = body.at(*n)
            {
                strides.insert(p, i64::from(code.iter().any(|(v, _)| *v == V::Load(p))));
            }
        }
        for (v, t) in code.iter().zip(&live).filter(|(_, l)| **l).map(|(c, _)| c) {
            match *v {
                V::Store(p, ..) | V::Load(p) => {
                    strides.insert(p, 1);
                }
                V::Same(p) => {
                    strides.insert(p, 0);
                }
                _ => {}
            }
            wide |= t.lane_bits() == 64;
        }
        // values worked out once or twice before the loop: their wraps must change nothing
        let mut roots = ends;
        roots.extend([test, limit]);
        roots.extend(&fits);
        for (v, _) in code.iter().zip(&live).filter(|(_, l)| **l).map(|(c, _)| c) {
            if let V::Splat(n) | V::Iota(n, _) = v {
                roots.push(*n);
            }
        }
        for p in strides.keys() {
            roots.extend(body.address(*p));
        }
        let wraps = body.wraps(roots, &moving);
        let turns = if wide { 8 } else { 16 };
        Some(Plan { body, step, steps, accs: done, code, live, fits, wraps, test, limit, by, strict, first, turns, strides, lins: vec![], carried: vec![], needed: vec![] })
    }

    /// Writes the code that does most turns of the loop `head..=latch` several at a time.
    /// Called where the loop is entered; the ordinary loop follows. The result is the slot
    /// whose value says how far the loop is, with its step, when there is anything.
    pub(super) fn vector_loop(&mut self, head: usize, latch: usize) -> Option<(Reg, i64)> {
        if !self.unrolled {
            return None;
        }
        // the arrays must be among those whose views are in registers
        let found = |p: &Plan| {
            p.body.places.iter().all(|place| match *place {
                Place::View { table, index, view_off, j, .. } => {
                    self.views.iter().any(|v| (v.table, v.index, v.view_off, v.two) == (table, index, view_off, j.is_some()))
                }
                _ => true,
            })
        };
        let side = if self.simd { self.plan(head, latch).filter(found) } else { None };
        // (a STEP that was taken to be 1 may be another)
        let ordered =
            if side.as_ref().is_none_or(|p| p.step.is_some()) { self.plan_ordered(head, latch).filter(found) } else { None };
        if std::env::var_os("QB_JIT_STATS").is_some_and(|v| v == "2") {
            let how = match (&side, &ordered) {
                (Some(_), _) => "vector",
                (_, Some(_)) => "in order",
                _ => "ordinary",
            };
            eprintln!("qb-jit: {} loop at {:?}: {how}", self.f.name, self.f.blocks[head].pc);
        }
        let step = side.as_ref().or(ordered.as_ref())?;
        let step = step.steps.iter().filter(|(_, k)| k.unsigned_abs() == 1).map(|(r, k)| (*r, *k)).min();
        let header = self.blocks[head];
        if let Some(p) = &side {
            let skip = if ordered.is_some() { self.b.create_block() } else { header };
            Emit::new(skip).run(self, p);
            if ordered.is_some() {
                self.b.ins().jump(header, &[]);
                self.to(skip);
            }
        }
        if let Some(p) = &ordered {
            Emit::new(header).run_ordered(self, p);
        }
        step
    }
}

/// What [`Gen::vector_loop`] has worked out before the loop.
struct Emit {
    /// the number of the last turn it does
    turns: Option<Value>,
    /// values in the first and the last turn
    first: HashMap<N, Value>,
    last: HashMap<N, Value>,
    skip: CBlock,
    /// address of each place in the first turn
    bases: HashMap<usize, Value>,
}

impl Emit {
    fn new(skip: CBlock) -> Emit {
        Emit { turns: None, first: HashMap::new(), last: HashMap::new(), skip, bases: HashMap::new() }
    }

    /// `k` (see [`STEP`]) as a value.
    fn grow<M: cranelift_module::Module>(&self, g: &mut Gen<M>, p: &Plan, k: i64) -> Value {
        match (parts(k), p.body.up) {
            ((c, s), Some(r)) if s != 0 => {
                let v = g.get_i64(r);
                let v = g.b.ins().imul_imm_s(v, s);
                g.b.ins().iadd_imm_s(v, c)
            }
            _ => g.b.ins().iconst(types::I64, k),
        }
    }

    /// Goes on only when `ok`; the ordinary loop does everything otherwise.
    fn need<M: cranelift_module::Module>(&self, g: &mut Gen<M>, ok: Value) {
        let next = g.b.create_block();
        g.b.ins().brif(ok, next, &[], self.skip, &[]);
        g.to(next);
    }

    /// Value `n`, which grows evenly, in the first or the last turn.
    fn eval<M: cranelift_module::Module>(&mut self, g: &mut Gen<M>, p: &Plan, n: N, last: bool) -> Value {
        let memo = if last { &self.last } else { &self.first };
        if let Some(&v) = memo.get(&n) {
            return v;
        }
        let b = &p.body;
        let v = match b.at(n) {
            Op::Int(v) => g.b.ins().iconst(types::I64, v),
            Op::Flt(v) => g.b.ins().f64const(f64::from_bits(v)),
            Op::Inv(r) => {
                if g.ty(r).is_float() { g.get(r) } else { g.get_i64(r) }
            }
            Op::Phi(r) => {
                let v = if g.ty(r).is_float() { g.get(r) } else { g.get_i64(r) };
                match (p.steps.get(&r), self.turns.filter(|_| last)) {
                    (Some(&k), Some(t)) if k != 0 => {
                        let by = self.grow(g, p, k);
                        let d = g.b.ins().imul(t, by);
                        g.b.ins().iadd(v, d)
                    }
                    _ => v,
                }
            }
            Op::Glob(slot) => {
                let t = if b.is_float(n) { types::F64 } else { types::I64 };
                let at = g.gl();
                g.b.ins().load(t, MemFlagsData::trusted(), at, (slot * 8) as i32)
            }
            Op::SLen(table, index, layout) => {
                let s = g.str_at(table, index, layout);
                g.b.ins().load(types::I64, MemFlagsData::trusted(), s, layout.len as i32)
            }
            Op::Bin(op, x, y) => {
                let (x, y) = (self.eval(g, p, x, last), self.eval(g, p, y, last));
                g.bin(op, if b.is_float(n) { Ty::F64 } else { Ty::I64 }, x, y)
            }
            Op::Cmp(cc, x, y) => {
                let t = if b.is_float(x) { Ty::F64 } else { Ty::I64 };
                let (x, y) = (self.eval(g, p, x, last), self.eval(g, p, y, last));
                g.compare(cc, t, types::I64, x, y)
            }
            Op::Neg(a) => {
                let v = self.eval(g, p, a, last);
                if b.is_float(a) { g.b.ins().fneg(v) } else { g.b.ins().ineg(v) }
            }
            Op::Not(a) => {
                let v = self.eval(g, p, a, last);
                g.b.ins().bnot(v)
            }
            Op::Sel(c, x, y) => {
                let (c, x, y) = (self.eval(g, p, c, last), self.eval(g, p, x, last), self.eval(g, p, y, last));
                g.b.ins().select(c, x, y)
            }
            Op::Math(op, a) => {
                let v = self.eval(g, p, a, last);
                g.math(op, v)
            }
            Op::ToF(a) => {
                let v = self.eval(g, p, a, last);
                g.conv(Ty::I64, Ty::F64, v)
            }
            // (never asked for: `Lower::lin` knows none of these)
            Op::Undef | Op::ToI(_) | Op::MAddr(..) | Op::MemAt(..) | Op::Load(..) => {
                g.fail.get_or_insert_with(|| "a value of a vector loop".into());
                g.b.ins().iconst(types::I64, 0)
            }
        };
        if last { self.last.insert(n, v) } else { self.first.insert(n, v) };
        v
    }

    /// `n` is below `len` in both turns.
    fn inside<M: cranelift_module::Module>(&mut self, g: &mut Gen<M>, p: &Plan, n: N, lb: Value, len: Value) -> Value {
        let (a, z) = (self.eval(g, p, n, false), self.eval(g, p, n, true));
        let (a, z) = (g.b.ins().isub(a, lb), g.b.ins().isub(z, lb));
        let x = g.b.ins().icmp(IntCC::UnsignedLessThan, a, len);
        let y = g.b.ins().icmp(IntCC::UnsignedLessThan, z, len);
        g.b.ins().band(x, y)
    }

    /// Nothing can be made when the checks failed: the ordinary loop does all turns.
    fn gave_up<M: cranelift_module::Module>(&self, g: &mut Gen<M>) -> bool {
        if g.fail.is_none() {
            return false;
        }
        g.b.ins().jump(self.skip, &[]);
        let dead = g.b.create_block();
        g.b.switch_to_block(dead);
        true
    }

    /// Checks place `k` for all turns and works out where the first one is.
    fn base<M: cranelift_module::Module>(&mut self, g: &mut Gen<M>, p: &Plan, k: usize) {
        let tl = MemFlagsData::trusted();
        let at = match p.body.places[k] {
            Place::View { table, index, view_off, elem, i, j } => {
                let shift = i64::from(elem.size().trailing_zeros());
                let Some(v) = g.views.iter().find(|v| (v.table, v.index, v.view_off, v.two) == (table, index, view_off, j.is_some())).copied()
                else {
                    g.fail.get_or_insert_with(|| "a vector loop without its array".into());
                    return;
                };
                let data = g.b.use_var(v.data);
                let (lb, len) = (g.b.use_var(v.lb[0]), g.b.use_var(v.len[0]));
                let ok = self.inside(g, p, i, lb, len);
                self.need(g, ok);
                let x = self.eval(g, p, i, false);
                let mut e = g.b.ins().isub(x, lb);
                if let Some(j) = j {
                    let (lb, len) = (g.b.use_var(v.lb[1]), g.b.use_var(v.len[1]));
                    let ok = self.inside(g, p, j, lb, len);
                    self.need(g, ok);
                    let x = self.eval(g, p, j, false);
                    let c = g.b.ins().isub(x, lb);
                    let row = g.b.ins().imul(e, len);
                    e = g.b.ins().iadd(row, c);
                }
                let o = g.b.ins().ishl_imm_s(e, shift);
                g.b.ins().iadd(data, o)
            }
            Place::Str { table, index, layout, i } => {
                let s = g.str_at(table, index, layout);
                let len = g.b.ins().load(types::I64, tl, s, layout.len as i32);
                let one = g.b.ins().iconst(types::I64, 1);
                let ok = self.inside(g, p, i, one, len);
                self.need(g, ok);
                let at = g.b.ins().load(types::I64, tl, s, layout.ptr as i32);
                let x = self.eval(g, p, i, false);
                let x = g.b.ins().iadd_imm_s(x, -1);
                g.b.ins().iadd(at, x)
            }
            Place::Plot { x, y } => {
                let (w, h) = (g.ctx_load(types::I64, OFF_PLOT_W), g.ctx_load(types::I64, OFF_PLOT_H));
                let z = g.b.ins().iconst(types::I64, 0);
                let (a, b) = (self.inside(g, p, x, z, w), self.inside(g, p, y, z, h));
                let ok = g.b.ins().band(a, b);
                self.need(g, ok);
                let px = g.ctx_load(types::I64, OFF_PLOT_PX);
                let (x, y) = (self.eval(g, p, x, false), self.eval(g, p, y, false));
                let row = g.b.ins().imul(y, w);
                let e = g.b.ins().iadd(row, x);
                let o = g.b.ins().ishl_imm_s(e, 2);
                g.b.ins().iadd(px, o)
            }
            Place::Mem { ptr, off, mem } => {
                let a = match p.body.at(ptr) {
                    Op::MAddr(d, i, j) => {
                        let moves = p.strides.get(&k) == Some(&1);
                        let d = self.eval(g, p, d, false);
                        let id = g.b.ins().band_imm_s(d, i64::MAX);
                        let tagged = g.b.ins().icmp_imm_s(IntCC::SignedLessThan, d, 0);
                        let n = g.b.use_var(g.v_mlen);
                        let known = g.b.ins().icmp(IntCC::UnsignedLessThan, id, n);
                        let ok = g.b.ins().band(tagged, known);
                        self.need(g, ok);
                        let all = g.b.use_var(g.v_mviews);
                        let o = g.b.ins().ishl_imm_s(id, i64::from(MEM_VIEW_SHIFT));
                        let v = g.b.ins().iadd(all, o);
                        let ndim = g.b.ins().load(types::I64, tl, v, OFF_MV_NDIM);
                        let ok = g.b.ins().icmp_imm_s(IntCC::Equal, ndim, if j.is_some() { 2 } else { 1 });
                        self.need(g, ok);
                        let esize = g.b.ins().load(types::I64, tl, v, OFF_MV_ESIZE);
                        if moves {
                            let ok = g.b.ins().icmp_imm_s(IntCC::Equal, esize, i64::from(mem.size()));
                            self.need(g, ok);
                        }
                        let data = g.b.ins().load(types::I64, tl, v, OFF_MV_DATA);
                        let lb = g.b.ins().load(types::I64, tl, v, OFF_MV_LB);
                        let len = g.b.ins().load(types::I64, tl, v, OFF_MV_LEN);
                        let ok = self.inside(g, p, i, lb, len);
                        self.need(g, ok);
                        let x = self.eval(g, p, i, false);
                        let mut e = g.b.ins().isub(x, lb);
                        if let Some(j) = j {
                            let lb = g.b.ins().load(types::I64, tl, v, OFF_MV_LB + 8);
                            let len2 = g.b.ins().load(types::I64, tl, v, OFF_MV_LEN + 8);
                            let ok = self.inside(g, p, j, lb, len2);
                            self.need(g, ok);
                            let x = self.eval(g, p, j, false);
                            let c = g.b.ins().isub(x, lb);
                            let c = g.b.ins().imul(c, len);
                            e = g.b.ins().iadd(e, c);
                        }
                        let o = g.b.ins().imul(e, esize);
                        g.b.ins().iadd(data, o)
                    }
                    Op::MemAt(m, o, n) => {
                        let mv = self.eval(g, p, m, false);
                        let blk = g.ctx_load(types::I64, OFF_BLK);
                        let same = g.b.ins().icmp(IntCC::Equal, mv, blk);
                        self.need(g, same);
                        let fl = MemFlagsData::new().with_notrap();
                        let [start, size, id, lock] = BLOCK_FIELDS.map(|f| g.b.ins().load(types::I64, fl, mv, f));
                        let cached = g.ctx_load(types::I64, OFF_BLK_LOCK);
                        let ok = g.b.ins().icmp(IntCC::Equal, lock, cached);
                        self.need(g, ok);
                        let alive = g.b.ins().load(types::I64, tl, cached, 0);
                        let ok = g.b.ins().icmp(IntCC::Equal, alive, id);
                        self.need(g, ok);
                        let nv = self.eval(g, p, n, false);
                        let room = g.b.ins().isub(size, nv);
                        let (a, z) = (self.eval(g, p, o, false), self.eval(g, p, o, true));
                        // the offset may fall from turn to turn (a loop "in order"
                        // takes any linear offset): the lowest and the highest of the
                        // two ends are checked, not the first and the last turn
                        let (lo, hi) = (g.b.ins().smin(a, z), g.b.ins().smax(a, z));
                        let d = g.b.ins().isub(lo, start);
                        let ok = g.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, d, 0);
                        self.need(g, ok);
                        let d = g.b.ins().isub(hi, start);
                        let ok = g.b.ins().icmp(IntCC::SignedLessThanOrEqual, d, room);
                        self.need(g, ok);
                        // (as many bytes as are read or written)
                        let ok = g.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, nv, off + i64::from(mem.size()));
                        self.need(g, ok);
                        a
                    }
                    _ => self.eval(g, p, ptr, false),
                };
                let a = g.b.ins().iadd_imm_s(a, off);
                let ok = g.b.ins().icmp_imm_s(IntCC::SignedGreaterThan, a, 0);
                self.need(g, ok);
                a
            }
        };
        self.bases.insert(k, at);
    }

    /// The checks before the first turn that are not about an address. The result is the
    /// number of turns to do.
    fn start<M: cranelift_module::Module>(&mut self, g: &mut Gen<M>, p: &Plan) -> Value {
        let i64t = types::I64;
        if let Some(r) = p.step {
            let v = g.get_i64(r);
            let ok = g.b.ins().icmp_imm_s(IntCC::Equal, v, 1);
            self.need(g, ok);
        }
        // how many turns surely have another one after them
        let (x, lim) = (self.eval(g, p, p.test, false), self.eval(g, p, p.limit, false));
        let (lo, hi) = if p.by > 0 { (x, lim) } else { (lim, x) };
        let cc = if p.strict { IntCC::SignedLessThan } else { IntCC::SignedLessThanOrEqual };
        let some = g.b.ins().icmp(cc, lo, hi);
        self.need(g, some);
        if let Some(r) = p.body.up {
            // (nothing made of so many STEPs leaves 64 bits)
            let v = g.get_i64(r);
            let v = g.b.ins().iadd_imm_s(v, -1);
            let mut ok = g.b.ins().icmp_imm_s(IntCC::UnsignedLessThan, v, 1 << 31);
            for v in [lo, hi] {
                let v = g.b.ins().iadd_imm_s(v, 1 << 40);
                let c = g.b.ins().icmp_imm_s(IntCC::UnsignedLessThan, v, 1 << 41);
                ok = g.b.ins().band(ok, c);
            }
            self.need(g, ok);
        }
        let d = g.b.ins().isub(hi, lo);
        let d = if p.strict { g.b.ins().iadd_imm_s(d, -1) } else { d };
        let d = if p.by.unsigned_abs() == 1 {
            d
        } else {
            let k = self.grow(g, p, p.by.abs());
            g.b.ins().udiv(d, k)
        };
        let top = g.b.ins().iconst(i64t, MAX_TURNS);
        let d = g.b.ins().umin(d, top);
        // (the last turn is the ordinary loop's)
        let n = if p.first { d } else { g.b.ins().iadd_imm_s(d, 1) };
        let n = g.b.ins().band_imm_s(n, -p.turns);
        let many = g.b.ins().icmp_imm_s(IntCC::UnsignedGreaterThanOrEqual, n, p.turns.max(8));
        self.need(g, many);
        self.turns = Some(g.b.ins().iadd_imm_s(n, -1));

        // nothing wraps and everything fits from the first turn to the last
        let mut ok: Option<Value> = None;
        let mut also = |g: &mut Gen<M>, c: Value| ok = Some(ok.map_or(c, |o| g.b.ins().band(o, c)));
        for &w in &p.wraps {
            let Some((a, _)) = p.body.wrapped(w) else { continue };
            for last in [false, true] {
                let (v, a) = (self.eval(g, p, w, last), self.eval(g, p, a, last));
                let c = g.b.ins().icmp(IntCC::Equal, v, a);
                also(g, c);
            }
        }
        for &f in &p.fits {
            for last in [false, true] {
                let v = self.eval(g, p, f, last);
                let s = g.b.ins().ireduce(types::I32, v);
                let s = g.b.ins().sextend(i64t, s);
                let c = g.b.ins().icmp(IntCC::Equal, v, s);
                also(g, c);
            }
        }
        for a in &p.accs {
            if let Some(w) = a.wrap {
                let v = g.get(a.reg);
                let s = wrap_to(g, v, w);
                let c = g.b.ins().icmp(IntCC::Equal, v, s);
                also(g, c);
            }
        }
        let faint = |i: &Item| match i {
            Item::Store { place, val, .. } => {
                matches!(p.body.places[*place], Place::Plot { .. }) && p.body.ones(*val) & 0xFF00_0000 != 0xFF00_0000
            }
            _ => false,
        };
        if p.body.items.iter().any(faint) {
            let f = g.ctx_load(i64t, OFF_PLOT_FORCE);
            let f = g.b.ins().band_imm_s(f, 0xFF00_0000);
            let c = g.b.ins().icmp_imm_s(IntCC::Equal, f, 0xFF00_0000);
            also(g, c);
        }
        if let Some(ok) = ok {
            self.need(g, ok);
        }
        n
    }

    fn run<M: cranelift_module::Module>(mut self, g: &mut Gen<M>, p: &Plan) {
        let i64t = types::I64;
        let n = self.start(g, p);

        let mut used: Vec<(usize, i64)> = p.strides.iter().map(|(k, s)| (*k, *s)).collect();
        used.sort_unstable();
        for &(k, _) in &used {
            self.base(g, p, k);
        }
        if self.gave_up(g) {
            return;
        }
        // what is written overlaps nothing else
        let size = |k: usize| i64::from(p.body.places[k].elem().size());
        let end = |g: &mut Gen<M>, at: Value, k: usize, s: i64| {
            if s == 0 {
                g.b.ins().iadd_imm_s(at, size(k))
            } else {
                let o = g.b.ins().imul_imm_s(n, size(k));
                g.b.ins().iadd(at, o)
            }
        };
        let stored = |k: usize| p.body.items.iter().any(|i| matches!(i, Item::Store { place, .. } if *place == k));
        for (a, &(k, s)) in used.iter().enumerate() {
            for &(l, r) in &used[a + 1..] {
                if !stored(k) && !stored(l) {
                    continue;
                }
                let (x, y) = (self.bases[&k], self.bases[&l]);
                let (xe, ye) = (end(g, x, k, s), end(g, y, l, r));
                let before = g.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, xe, y);
                let after = g.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, ye, x);
                let ok = g.b.ins().bor(before, after);
                self.need(g, ok);
            }
        }

        // the values that stay the same
        let mut fixed: HashMap<L, Value> = HashMap::new();
        for (k, &(v, t)) in p.code.iter().enumerate().filter(|(k, _)| p.live[*k]) {
            let x = match v {
                V::Splat(n) | V::Iota(n, _) => {
                    let v = self.eval(g, p, n, false);
                    match t {
                        I32S => g.b.ins().ireduce(types::I32, v),
                        F32S => g.b.ins().fdemote(types::F32, v),
                        _ => v,
                    }
                }
                V::Same(place) => {
                    let v = g.mem_load(p.body.places[place].elem(), self.bases[&place]);
                    match t {
                        I32S => g.b.ins().ireduce(types::I32, v),
                        F32S => g.b.ins().fdemote(types::F32, v),
                        _ => v,
                    }
                }
                _ => continue,
            };
            let x = g.b.ins().splat(t, x);
            fixed.insert(k, x);
        }
        // the loop: the turns done so far, then the parts of every sum
        let (top, body, done) = (g.b.create_block(), g.b.create_block(), g.b.create_block());
        let zero = g.b.ins().iconst(i64t, 0);
        let mut args: Vec<ir::BlockArg> = vec![zero.into()];
        g.b.append_block_param(top, i64t);
        g.b.append_block_param(done, i64t);
        let parts = |t: Type| (p.turns / i64::from(t.lane_count())) as usize;
        for a in &p.accs {
            let e = g.b.ins().iconst(a.ty.lane_type(), if a.op == BinOp::And { -1 } else { 0 });
            let e = g.b.ins().splat(a.ty, e);
            for _ in 0..parts(a.ty) {
                args.push(e.into());
                g.b.append_block_param(top, a.ty);
                g.b.append_block_param(done, a.ty);
            }
        }
        g.b.ins().jump(top, &args);
        g.b.switch_to_block(top);
        let params = g.b.block_params(top).to_vec();
        let t = params[0];
        let now: Vec<ir::BlockArg> = params.iter().map(|v| (*v).into()).collect();
        // an event: the ordinary loop sees to it
        let ev = g.event_word();
        g.b.ins().brif(ev, done, &now, body, &[]);
        g.to(body);

        let mut vals: Vec<Vec<Value>> = vec![vec![]; p.code.len()];
        let mut acc_at = 1;
        for (k, &(v, ty)) in p.code.iter().enumerate() {
            if !p.live[k] {
                continue;
            }
            let np = parts(ty);
            let out: Vec<Value> = match v {
                V::Splat(_) | V::Same(_) => vec![fixed[&k]; np],
                V::Iota(_, by) => {
                    let lane = ty.lane_type();
                    let t = if lane == types::I32 { g.b.ins().ireduce(lane, t) } else { t };
                    let o = g.b.ins().imul_imm_s(t, by);
                    let o = g.b.ins().splat(ty, o);
                    let x = g.b.ins().iadd(fixed[&k], o);
                    (0..np)
                        .map(|j| {
                            let n = i64::from(ty.lane_count());
                            let c: Vec<u8> = (0..n)
                                .flat_map(|l| {
                                    let v = (j as i64 * n + l).wrapping_mul(by);
                                    v.to_le_bytes()[..(lane.bits() / 8) as usize].to_vec()
                                })
                                .collect();
                            let c = g.b.func.dfg.constants.insert(ConstantData::from(&c[..]));
                            let c = g.b.ins().vconst(ty, c);
                            g.b.ins().iadd(x, c)
                        })
                        .collect()
                }
                V::Acc(_) => {
                    let r = params[acc_at..acc_at + np].to_vec();
                    acc_at += np;
                    r
                }
                V::Load(place) => {
                    let a = self.place_at(g, p, place, t);
                    load(g, p.body.places[place].elem(), a, np)
                }
                V::Store(place, v, m) => {
                    let a = self.place_at(g, p, place, t);
                    let elem = p.body.places[place].elem();
                    let mut v = vals[v].clone();
                    if let Some(m) = m {
                        let old = load(g, elem, a, np);
                        v = select(g, ty, &vals[m], &v, &old);
                    }
                    store(g, elem, a, &v);
                    vec![]
                }
                V::Guard(m) => {
                    let mut any = vals[m][0];
                    for x in &vals[m][1..] {
                        any = g.b.ins().bor(any, *x);
                    }
                    let any = g.b.ins().vany_true(any);
                    let next = g.b.create_block();
                    g.b.ins().brif(any, done, &now, next, &[]);
                    g.to(next);
                    vec![]
                }
                V::Bin(op, a, b) => {
                    let pairs: Vec<(Value, Value)> = vals[a].iter().copied().zip(vals[b].iter().copied()).collect();
                    pairs
                        .into_iter()
                        .map(|(x, y)| {
                            let i = g.b.ins();
                            match op {
                                VBin::Add => i.iadd(x, y),
                                VBin::Sub => i.isub(x, y),
                                VBin::Mul => i.imul(x, y),
                                VBin::And => i.band(x, y),
                                VBin::Or => i.bor(x, y),
                                VBin::Xor => i.bxor(x, y),
                                VBin::Max => i.smax(x, y),
                                VBin::Min => i.smin(x, y),
                                VBin::FAdd => i.fadd(x, y),
                                VBin::FSub => i.fsub(x, y),
                                VBin::FMul => i.fmul(x, y),
                                VBin::FDiv => i.fdiv(x, y),
                            }
                        })
                        .collect()
                }
                V::Shift(dir, a, by) => {
                    let by = g.b.ins().iconst(types::I32, by);
                    let a = vals[a].clone();
                    a.into_iter()
                        .map(|x| match dir {
                            0 => g.b.ins().ishl(x, by),
                            1 => g.b.ins().sshr(x, by),
                            _ => g.b.ins().ushr(x, by),
                        })
                        .collect()
                }
                V::Un(op, a) => {
                    let a = vals[a].clone();
                    a.into_iter()
                        .map(|x| {
                            let i = g.b.ins();
                            match op {
                                VUn::Neg => i.ineg(x),
                                VUn::Not => i.bnot(x),
                                VUn::FNeg => i.fneg(x),
                                VUn::FAbs => i.fabs(x),
                                VUn::Sqrt => i.sqrt(x),
                                VUn::Floor => i.floor(x),
                                VUn::Trunc => i.trunc(x),
                                VUn::Nearest => i.nearest(x),
                            }
                        })
                        .collect()
                }
                V::ICmp(cc, a, b) => {
                    let wide = p.code[a].1;
                    let pairs: Vec<(Value, Value)> = vals[a].iter().copied().zip(vals[b].iter().copied()).collect();
                    let m: Vec<Value> = pairs.into_iter().map(|(x, y)| g.b.ins().icmp(cc, x, y)).collect();
                    if wide == I64S { halves(g, &m) } else { m }
                }
                V::FCmp(cc, a, b) => {
                    let wide = p.code[a].1;
                    let pairs: Vec<(Value, Value)> = vals[a].iter().copied().zip(vals[b].iter().copied()).collect();
                    let m: Vec<Value> = pairs.into_iter().map(|(x, y)| g.b.ins().fcmp(cc, x, y)).collect();
                    if wide == F64S { halves(g, &m) } else { m }
                }
                V::Sel(m, a, b) => {
                    let (m, a, b) = (vals[m].clone(), vals[a].clone(), vals[b].clone());
                    select(g, ty, &m, &a, &b)
                }
                V::Wide(signed, a) => {
                    let a = vals[a].clone();
                    a.into_iter()
                        .flat_map(|x| {
                            if signed {
                                [g.b.ins().swiden_low(x), g.b.ins().swiden_high(x)]
                            } else {
                                [g.b.ins().uwiden_low(x), g.b.ins().uwiden_high(x)]
                            }
                        })
                        .collect()
                }
                V::Low(a) => {
                    let a = vals[a].clone();
                    halves(g, &a)
                }
                V::FromInt(a) => {
                    let a = vals[a].clone();
                    if ty == F32S {
                        a.into_iter().map(|x| g.b.ins().fcvt_from_sint(F32S, x)).collect()
                    } else {
                        a.into_iter()
                            .flat_map(|x| {
                                let h = high(g, x);
                                [x, h].map(|x| {
                                    let w = g.b.ins().swiden_low(x);
                                    g.b.ins().fcvt_from_sint(F64S, w)
                                })
                            })
                            .collect()
                    }
                }
                V::ToInt(a) => {
                    let z = g.b.func.dfg.constants.insert(ConstantData::from(&[0u8; 16][..]));
                    let z = g.b.ins().vconst(I64S, z);
                    let a = vals[a].clone();
                    let h: Vec<Value> = a
                        .into_iter()
                        .map(|x| {
                            let x = g.b.ins().fcvt_to_sint_sat(I64S, x);
                            g.b.ins().snarrow(x, z)
                        })
                        .collect();
                    h.chunks(2).map(|c| join(g, c[0], c[1])).collect()
                }
                V::Promote(a) => {
                    let a = vals[a].clone();
                    a.into_iter()
                        .flat_map(|x| {
                            let h = high(g, x);
                            [x, h].map(|x| g.b.ins().fvpromote_low(x))
                        })
                        .collect()
                }
                V::Demote(a) => {
                    let h: Vec<Value> = vals[a].clone().into_iter().map(|x| g.b.ins().fvdemote(x)).collect();
                    h.chunks(2).map(|c| join(g, c[0], c[1])).collect()
                }
            };
            vals[k] = out;
        }
        let t2 = g.b.ins().iadd_imm_s(t, p.turns);
        let mut args: Vec<ir::BlockArg> = vec![t2.into()];
        for a in &p.accs {
            args.extend(vals[a.out].iter().map(|v| ir::BlockArg::from(*v)));
        }
        let more = g.b.ins().icmp(IntCC::UnsignedLessThan, t2, n);
        g.b.ins().brif(more, top, &args, done, &args);
        g.b.seal_block(top);

        // the slots as they are after so many turns
        g.to(done);
        let params = g.b.block_params(done).to_vec();
        g.move_slots(p, |g, k| g.b.ins().imul_imm_s(params[0], k));
        let mut at = 1;
        for a in &p.accs {
            let np = parts(a.ty);
            let lane = a.ty.lane_type();
            let put = |g: &mut Gen<M>, x: Value, y: Value| match a.op {
                BinOp::Add => g.b.ins().iadd(x, y),
                BinOp::Xor => g.b.ins().bxor(x, y),
                BinOp::Or => g.b.ins().bor(x, y),
                _ => g.b.ins().band(x, y),
            };
            let mut sum = params[at];
            for &x in &params[at + 1..at + np] {
                sum = put(g, sum, x);
            }
            at += np;
            let mut one = g.b.ins().extractlane(sum, 0);
            for l in 1..a.ty.lane_count() {
                let x = g.b.ins().extractlane(sum, l as u8);
                one = put(g, one, x);
            }
            let one = if lane == types::I32 { g.b.ins().sextend(i64t, one) } else { one };
            let v = g.get(a.reg);
            let v = put(g, v, one);
            let v = match a.wrap {
                Some(w) => wrap_to(g, v, w),
                None => v,
            };
            g.set(a.reg, v);
        }
    }

    /// Where place `k` is in turn `t`.
    fn place_at<M: cranelift_module::Module>(&self, g: &mut Gen<M>, p: &Plan, k: usize, t: Value) -> Value {
        let shift = i64::from(p.body.places[k].elem().size().trailing_zeros());
        let o = g.b.ins().ishl_imm_s(t, shift);
        g.b.ins().iadd(self.bases[&k], o)
    }
}

/// `v` with `bits` kept (negative: as a signed number).
fn wrap_to<M: cranelift_module::Module>(g: &mut Gen<M>, v: Value, bits: i64) -> Value {
    let (t, signed) = match bits {
        -32 => (types::I32, true),
        32 => (types::I32, false),
        -16 => (types::I16, true),
        16 => (types::I16, false),
        _ => (types::I8, false),
    };
    let n = g.b.ins().ireduce(t, v);
    if signed { g.b.ins().sextend(types::I64, n) } else { g.b.ins().uextend(types::I64, n) }
}

fn recast<M: cranelift_module::Module>(g: &mut Gen<M>, t: Type, v: Value) -> Value {
    if g.b.func.dfg.value_type(v) == t {
        return v;
    }
    g.b.ins().bitcast(t, MemFlagsData::new().with_endianness(Endianness::Little), v)
}

fn shuffle<M: cranelift_module::Module>(g: &mut Gen<M>, a: Value, b: Value, lanes: [u8; 4]) -> Value {
    let t = g.b.func.dfg.value_type(a);
    let (a, b) = (recast(g, types::I8X16, a), recast(g, types::I8X16, b));
    let mask: Vec<u8> = lanes.iter().flat_map(|l| (0..4).map(move |k| l * 4 + k)).collect();
    let mask = g.b.func.dfg.immediates.push(ConstantData::from(&mask[..]));
    let r = g.b.ins().shuffle(a, b, mask);
    recast(g, t, r)
}

/// The high half of four lanes, in the low half.
fn high<M: cranelift_module::Module>(g: &mut Gen<M>, v: Value) -> Value {
    shuffle(g, v, v, [2, 3, 2, 3])
}

/// The low halves of `a` and `b`.
fn join<M: cranelift_module::Module>(g: &mut Gen<M>, a: Value, b: Value) -> Value {
    shuffle(g, a, b, [0, 1, 4, 5])
}

/// The low 32 bits of 64-bit lanes.
fn halves<M: cranelift_module::Module>(g: &mut Gen<M>, v: &[Value]) -> Vec<Value> {
    v.chunks(2)
        .map(|c| {
            let (a, b) = (recast(g, I32S, c[0]), recast(g, I32S, c[1]));
            shuffle(g, a, b, [0, 2, 4, 6])
        })
        .collect()
}

/// `a` where the 32-bit lanes of `m` are set, `b` elsewhere.
fn select<M: cranelift_module::Module>(g: &mut Gen<M>, t: Type, m: &[Value], a: &[Value], b: &[Value]) -> Vec<Value> {
    let m: Vec<Value> = if t.lane_bits() == 64 {
        m.iter().flat_map(|&x| [g.b.ins().swiden_low(x), g.b.ins().swiden_high(x)]).collect()
    } else {
        m.to_vec()
    };
    (0..a.len())
        .map(|k| {
            let m = recast(g, t, m[k]);
            g.b.ins().bitselect(m, a[k], b[k])
        })
        .collect()
}

/// `np` parts of elements from address `a` on (small integers widened to 32 bits).
fn load<M: cranelift_module::Module>(g: &mut Gen<M>, elem: MemTy, a: Value, np: usize) -> Vec<Value> {
    let fl = MemFlagsData::new().with_notrap();
    let full = |g: &mut Gen<M>, t: Type| (0..np as i32).map(|k| g.b.ins().load(t, fl, a, k * 16)).collect();
    match elem {
        MemTy::I8 | MemTy::U8 => (0..np as i32 / 2)
            .flat_map(|k| {
                if elem == MemTy::I8 {
                    let x = g.b.ins().sload8x8(fl, a, k * 8);
                    [g.b.ins().swiden_low(x), g.b.ins().swiden_high(x)]
                } else {
                    let x = g.b.ins().uload8x8(fl, a, k * 8);
                    [g.b.ins().uwiden_low(x), g.b.ins().uwiden_high(x)]
                }
            })
            .collect(),
        MemTy::I16 => (0..np as i32).map(|k| g.b.ins().sload16x4(fl, a, k * 8)).collect(),
        MemTy::U16 => (0..np as i32).map(|k| g.b.ins().uload16x4(fl, a, k * 8)).collect(),
        _ => full(g, lanes(elem)),
    }
}

fn store<M: cranelift_module::Module>(g: &mut Gen<M>, elem: MemTy, a: Value, v: &[Value]) {
    let fl = MemFlagsData::new().with_notrap();
    let small = match elem {
        MemTy::I8 | MemTy::U8 => Some(0xFF),
        MemTy::I16 | MemTy::U16 => Some(0xFFFF),
        _ => None,
    };
    let Some(mask) = small else {
        for (k, x) in v.iter().enumerate() {
            g.b.ins().store(fl, *x, a, k as i32 * 16);
        }
        return;
    };
    let m = g.b.ins().iconst(types::I32, mask);
    let m = g.b.ins().splat(I32S, m);
    let v: Vec<Value> = v.iter().map(|x| g.b.ins().band(*x, m)).collect();
    for (k, c) in v.chunks(2).enumerate() {
        let w = g.b.ins().unarrow(c[0], c[1]);
        if mask == 0xFFFF {
            g.b.ins().store(fl, w, a, k as i32 * 16);
        } else {
            let b = g.b.ins().unarrow(w, w);
            let b = recast(g, I64S, b);
            let b = g.b.ins().extractlane(b, 0);
            g.b.ins().store(fl, b, a, k as i32 * 8);
        }
    }
}
