//! Typed register bytecode executed by [`crate::Vm`].
//!
//! The loader (`lower.rs`) turns QIR into this form once, at start-up:
//! every value has a static type, every variable and temporary is a register
//! of the frame, labels are absolute instruction indices and builtins are
//! resolved. The interpreter therefore never looks at names or type tags.
//!
//! Three register banks per frame:
//! - `r` numeric: 64-bit cells. Integers are stored sign-extended and already
//!   wrapped to their QBasic width (`INTEGER` = i16, `LONG` = i32,
//!   `_INTEGER64` = i64); `SINGLE`/`DOUBLE` are `f64` bits (`SINGLE` temporaries
//!   keep double precision until stored).
//! - `s` strings (`Vec<u8>`). A string *source* operand with [`K`] set names a
//!   constant of [`Module::kstr`] instead of a register.
//! - `a` arrays. An array operand with [`G`] set is a module-level array
//!   (absolute index), otherwise a register of the current frame.
//!
//! A numeric operand of `GetG`/`SetG` is an absolute index of the module frame
//! (frame 0 starts at 0), used for `DIM SHARED` variables inside SUBs.
//!
//! Every function's code ends with `Ret` (SUB/FUNCTION) or `End` (main), and
//! [`Module::validate`] checks all register operands against the frame sizes
//! before the VM runs, which is what lets the interpreter index unchecked.

use crate::codec::coded;
use std::fmt::Write as _;

pub type R = u32;

/// String source operand: constant pool index instead of a register.
pub const K: u32 = 1 << 31;
/// String source operand: the string variable in memory whose address is in numeric
/// register `r & !M` (a load fused into its only reader, so the string is not copied).
pub const M: u32 = 1 << 30;

/// String source operand: the module-level string register `r & !GS` (a load of a
/// SHARED / STATIC string fused into its only reader, so the string is not copied).
pub const GS: u32 = 1 << 29;

/// String operand `r` is not a register of the current frame: it is read from memory
/// ([`M`]) or from a module-level register ([`GS`]).
pub fn mem_str(r: R) -> bool {
    r & K == 0 && r & (M | GS) != 0
}
/// Array operand: module-level array (absolute index).
pub const G: u32 = 1 << 31;
/// "no operand" (optional register / handler).
pub const NONE: u32 = u32::MAX;

coded! {
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    I16,
    I32,
    I64,
    /// SINGLE (values are f64 that were rounded to f32 when stored)
    F32,
    F64,
    Str,
    /// `_FLOAT` (x87 80-bit): two numeric registers `r` (significand), `r + 1` (sign/exponent)
    F80,
}
}

impl Ty {
    pub fn is_int(self) -> bool {
        matches!(self, Ty::I16 | Ty::I32 | Ty::I64)
    }
    pub fn is_float(self) -> bool {
        matches!(self, Ty::F32 | Ty::F64 | Ty::F80)
    }
    pub fn is_num(self) -> bool {
        self != Ty::Str
    }
    pub fn width(self) -> W {
        match self {
            Ty::I16 => W::W16,
            Ty::I32 => W::W32,
            _ => W::W64,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Ty::I16 => "i16",
            Ty::I32 => "i32",
            Ty::I64 => "i64",
            Ty::F32 => "f32",
            Ty::F64 => "f64",
            Ty::Str => "str",
            Ty::F80 => "f80",
        }
    }
}

coded! {
/// Integer width of a wrapping/range-checked integer operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum W {
    W16,
    W32,
    W64,
    /// QIR widths: `_BYTE`, `_UNSIGNED _BYTE / INTEGER / LONG`
    W8,
    U8,
    U16,
    U32,
    /// `_UNSIGNED _INTEGER64`: same bits as W64; division, shifts, compares and
    /// float conversion are unsigned
    U64,
}
}

impl W {
    #[inline(always)]
    pub fn wrap(self, v: i64) -> i64 {
        match self {
            W::W16 => v as i16 as i64,
            W::W32 => v as i32 as i64,
            W::W64 => v,
            W::W8 => v as i8 as i64,
            W::U8 => v as u8 as i64,
            W::U16 => v as u16 as i64,
            W::U32 => v as u32 as i64,
            W::U64 => v,
        }
    }
    /// A `_FLOAT` value as an integer of this width: QB rounding (toward zero when
    /// `trunc`), wrapped. The VM and native code convert through this one function so
    /// they cannot disagree.
    pub fn of_f80(self, x: qb_float80::F80, trunc: bool) -> i64 {
        use qb_float80::Round;
        let n = if self == W::U64 {
            x.to_u64(if trunc { Round::Zero } else { Round::Nearest }) as i64
        } else if trunc {
            x.to_i64(Round::Zero)
        } else {
            qb_float80::qb::qbr(x)
        };
        self.wrap(n)
    }
    pub fn bits(self) -> u32 {
        match self {
            W::W8 | W::U8 => 8,
            W::W16 | W::U16 => 16,
            W::W32 | W::U32 => 32,
            W::W64 | W::U64 => 64,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            W::W16 => "i16",
            W::W32 => "i32",
            W::W64 => "i64",
            W::W8 => "i8",
            W::U8 => "u8",
            W::U16 => "u16",
            W::U32 => "u32",
            W::U64 => "u64",
        }
    }
}

coded! {
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// "not less than" and the three like it: the negation of an ordered comparison
    /// of floats, true when an operand is NaN (`>=` is false then). Only a float
    /// branch (`BrF`) carries them, see [`Cmp::negated`].
    Nlt,
    Nle,
    Ngt,
    Nge,
}
}

impl Cmp {
    /// The comparison that holds exactly when this one does not, for operands that
    /// are always ordered (integers, strings).
    pub fn inverse(self) -> Cmp {
        match self {
            Cmp::Eq => Cmp::Ne,
            Cmp::Ne => Cmp::Eq,
            Cmp::Lt | Cmp::Nge => Cmp::Ge,
            Cmp::Le | Cmp::Ngt => Cmp::Gt,
            Cmp::Gt | Cmp::Nle => Cmp::Le,
            Cmp::Ge | Cmp::Nlt => Cmp::Lt,
        }
    }
    /// The comparison that holds exactly when this one does not, for floats too:
    /// `NOT (a < b)` is not `a >= b` when one of them is NaN.
    pub fn negated(self) -> Cmp {
        match self {
            Cmp::Eq => Cmp::Ne,
            Cmp::Ne => Cmp::Eq,
            Cmp::Lt => Cmp::Nlt,
            Cmp::Le => Cmp::Nle,
            Cmp::Gt => Cmp::Ngt,
            Cmp::Ge => Cmp::Nge,
            Cmp::Nlt => Cmp::Lt,
            Cmp::Nle => Cmp::Le,
            Cmp::Ngt => Cmp::Gt,
            Cmp::Nge => Cmp::Ge,
        }
    }
    /// This comparison as one of the six plain ones, and whether its result is negated.
    pub fn plain(self) -> (Cmp, bool) {
        match self {
            Cmp::Nlt => (Cmp::Lt, true),
            Cmp::Nle => (Cmp::Le, true),
            Cmp::Ngt => (Cmp::Gt, true),
            Cmp::Nge => (Cmp::Ge, true),
            c => (c, false),
        }
    }
    /// This comparison on operands whose order is `o` (None: unordered, an operand
    /// is NaN), with the NaN rules of [`Cmp::test`]. `_FLOAT` values compare this
    /// way in the VM and in native code.
    pub fn test_ordering(self, o: Option<std::cmp::Ordering>) -> bool {
        use std::cmp::Ordering::*;
        let (c, negated) = self.plain();
        negated
            ^ match (c, o) {
                (Cmp::Ne, None) => true,
                (_, None) => false,
                (Cmp::Eq, Some(o)) => o == Equal,
                (Cmp::Ne, Some(o)) => o != Equal,
                (Cmp::Lt, Some(o)) => o == Less,
                (Cmp::Le, Some(o)) => o != Greater,
                (Cmp::Gt, Some(o)) => o == Greater,
                (Cmp::Ge, Some(o)) => o != Less,
                (Cmp::Nlt | Cmp::Nle | Cmp::Ngt | Cmp::Nge, _) => unreachable!("plain() returns one of the six"),
            }
    }
    #[inline(always)]
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN is the point of the last four
    pub fn test<T: PartialOrd>(self, a: T, b: T) -> bool {
        match self {
            Cmp::Eq => a == b,
            Cmp::Ne => a != b,
            Cmp::Lt => a < b,
            Cmp::Le => a <= b,
            Cmp::Gt => a > b,
            Cmp::Ge => a >= b,
            Cmp::Nlt => !(a < b),
            Cmp::Nle => !(a <= b),
            Cmp::Ngt => !(a > b),
            Cmp::Nge => !(a >= b),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Cmp::Eq => "eq",
            Cmp::Ne => "ne",
            Cmp::Lt => "lt",
            Cmp::Le => "le",
            Cmp::Gt => "gt",
            Cmp::Ge => "ge",
            Cmp::Nlt => "nlt",
            Cmp::Nle => "nle",
            Cmp::Ngt => "ngt",
            Cmp::Nge => "nge",
        }
    }
}

coded! {
/// Numeric unary operations (operand and result types fixed by the loader).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Un {
    NegI(W),
    NegF,
    /// bitwise NOT of a normalized integer (stays normalized)
    Not,
}
}

coded! {
/// Scalar type of a memory access (QIR `ld`/`st`, memory-backed variables).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MTy {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    /// `_FLOAT`: 10 bytes <-> register pair
    F80,
    Ptr,
    /// string handle (8 bytes); the register is a string register
    Str,
}
}

impl MTy {
    pub fn size(self) -> usize {
        match self {
            MTy::I8 | MTy::U8 => 1,
            MTy::I16 | MTy::U16 => 2,
            MTy::I32 | MTy::U32 | MTy::F32 => 4,
            MTy::F80 => 10,
            _ => 8,
        }
    }
}

coded! {
/// Memory-backed variables of a function stored in one block (`Ins::NewVA`): its
/// size, and where string handles are in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct VGroup {
    pub size: u32,
    /// offsets of the STRING variables
    pub strs: Vec<u32>,
    /// offsets of the STRING fields of the TYPE variables
    pub fields: Vec<u32>,
}
}

coded! {
/// Where the STRING fields (nested ones too) of a TYPE are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TypeStrs {
    /// bytes of the TYPE
    pub size: u32,
    /// offset of each field's string handle
    pub at: Vec<u32>,
}
}

/// `MVar::strs`: storage without string handles.
pub const NO_STRS: u32 = 0;
/// `MVar::strs`: a STRING, or an array of them.
pub const ALL_STRS: u32 = 1;
/// `MVar::strs` from here on: a TYPE (or an array of it), `Module::type_strs[strs - TYPE_STRS]`.
pub const TYPE_STRS: u32 = 2;

coded! {
/// Storage of a memory-backed variable or array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MVar {
    /// bytes of the variable / of one element
    pub size: u32,
    /// the string handles in it: [`NO_STRS`], [`ALL_STRS`] or [`TYPE_STRS`] + index
    pub strs: u32,
    pub array: bool,
}
}

coded! {
/// `_FLOAT` binary operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum XOp {
    Add,
    Sub,
    Mul,
    Div,
    /// QB `^` (powl semantics, error 5 on a domain error)
    Pow,
}
}

coded! {
/// Inner operation of the accumulate superinstruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccOp {
    Mul,
    IDiv,
    Mod,
    And,
    Or,
    Xor,
}
}

coded! {
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DimMode {
    Dim,
    /// static array: dimensioned once (a second DIM keeps it); ERASE clears it
    Static,
    Redim,
    RedimPreserve,
}
}

coded! {
/// What a COMMON variable (or each element of a COMMON array) holds, as CHAIN
/// passes it: the bytes of its QIR type, so a program lowered in memory mode
/// and one lowered in register mode read each other's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChainK {
    /// integer of `size` bytes (1, 2, 4, 8); `signed` = sign-extended into a register
    Int { size: u8, signed: bool },
    F32,
    F64,
    Str,
}
}

impl ChainK {
    /// Bytes of one value (`Str`: none, strings go with their length).
    pub fn size(self) -> u32 {
        match self {
            ChainK::Int { size, .. } => u32::from(size),
            ChainK::F32 => 4,
            ChainK::F64 => 8,
            ChainK::Str => 0,
        }
    }

    /// Bytes of a numeric register value.
    pub fn encode(self, bits: u64, out: &mut Vec<u8>) {
        match self {
            ChainK::Int { size, .. } => out.extend_from_slice(&bits.to_le_bytes()[..usize::from(size)]),
            ChainK::F32 => out.extend_from_slice(&(f64::from_bits(bits) as f32).to_le_bytes()),
            ChainK::F64 => out.extend_from_slice(&bits.to_le_bytes()),
            ChainK::Str => {}
        }
    }

    /// Numeric register value of `b` (exactly [`ChainK::size`] bytes).
    pub fn decode(self, b: &[u8]) -> u64 {
        let mut x = [0u8; 8];
        let n = b.len().min(8);
        x[..n].copy_from_slice(&b[..n]);
        let v = u64::from_le_bytes(x);
        match self {
            ChainK::Int { size, signed } if size < 8 => {
                let sh = 64 - 8 * u32::from(size);
                if signed { (((v << sh) as i64) >> sh) as u64 } else { v }
            }
            ChainK::F32 => f64::from(f32::from_le_bytes([x[0], x[1], x[2], x[3]])).to_bits(),
            _ => v,
        }
    }
}

coded! {
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResumeK {
    Same,
    Next,
    Label,
}
}

coded! {
/// One instruction. `d` = destination, `a`/`b`/`s` = sources, `t` = jump target.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub enum Ins {
    // ---- numeric moves and conversions
    Ldi { d: R, v: i32 },
    /// raw 64-bit constant `Module::nconst[k]`
    Ldk { d: R, k: u32 },
    Mov { d: R, s: R },
    GetG { d: R, g: R },
    SetG { g: R, s: R },
    IToF { d: R, s: R },
    /// unsigned 64-bit integer -> float
    IToFU { d: R, s: R },
    /// integer -> narrower integer (truncating cast, wraps)
    Wrap { d: R, s: R, w: W },
    /// f64 -> f32 -> f64 (store into SINGLE)
    RoundF32 { d: R, s: R },
    /// QIR `cvt`/`trunc` float -> int: ties-to-even (or toward zero), truncating cast, wrap; never an error
    CvtFI { d: R, s: R, w: W, trunc: bool },
    /// QIR shifts (count taken modulo the width)
    Shl { d: R, a: R, b: R, w: W },
    Shr { d: R, a: R, b: R, w: W },
    /// IEEE division (QIR `div`: no error on zero)
    DivFI { d: R, a: R, b: R },
    // ---- integer arithmetic (operands normalized, result wrapped)
    AddI16 { d: R, a: R, b: R },
    AddI32 { d: R, a: R, b: R },
    AddI64 { d: R, a: R, b: R },
    SubI16 { d: R, a: R, b: R },
    SubI32 { d: R, a: R, b: R },
    SubI64 { d: R, a: R, b: R },
    MulI16 { d: R, a: R, b: R },
    MulI32 { d: R, a: R, b: R },
    MulI64 { d: R, a: R, b: R },
    IDiv { d: R, a: R, b: R, w: W },
    Mod { d: R, a: R, b: R, w: W },
    And { d: R, a: R, b: R },
    Or { d: R, a: R, b: R },
    Xor { d: R, a: R, b: R },
    /// `d = wo(d + wi(a op b))` — superinstruction for `s = s + a op b`
    /// (reads `d`; never retargeted)
    Acc { op: AccOp, d: R, a: R, b: R, wi: W, wo: W },
    // ---- float arithmetic
    AddF { d: R, a: R, b: R },
    SubF { d: R, a: R, b: R },
    MulF { d: R, a: R, b: R },
    PowF { d: R, a: R, b: R },
    Un { op: Un, d: R, s: R },
    // ---- comparisons: d = -1 / 0 (INTEGER)
    CmpI { c: Cmp, d: R, a: R, b: R },
    CmpF { c: Cmp, d: R, a: R, b: R },
    CmpS { c: Cmp, d: R, a: R, b: R },
    /// unsigned 64-bit compare
    CmpU { c: Cmp, d: R, a: R, b: R },
    // ---- control flow
    Jmp { t: u32 },
    /// backward jump: event safe point
    Loop { t: u32 },
    JzI { s: R, t: u32 },
    JnzI { s: R, t: u32 },
    /// jump when `a c b` holds (compare fused with JZ/JNZ)
    BrI { c: Cmp, a: R, b: R, t: u32 },
    BrF { c: Cmp, a: R, b: R, t: u32 },
    BrS { c: Cmp, a: R, b: R, t: u32 },
    BrU { c: Cmp, a: R, b: R, t: u32 },
    /// FOR test with an explicit continue point: exit to `t` when done, else
    /// continue at this pc + `skip` (replaces the emitter's two-way step test)
    ForTestKI { v: R, lim: R, step: R, t: u32, skip: u8 },
    ForTestKF { v: R, lim: R, step: R, t: u32, skip: u8 },
    /// Back edge of an emitter FOR loop: `c = lim+1 (step) + iv` (i64 counter),
    /// `iv = w(c)`, then jump to `body` (safe point) while in range, else fall
    /// through to the loop exit. `lim` and `step` are registers `lim`, `lim + 1`.
    LoopForI { c: R, iv: R, lim: R, body: u32, w: W },
    Gosub { t: u32 },
    Return,
    /// RETURN label
    ReturnL { t: u32 },
    /// call function `f` with argument descriptor `Module::calls[desc]` (safe point)
    Call { f: u32, desc: u32 },
    Ret,
    End,
    /// SYSTEM [code]: `s == NONE` = 0
    System { s: R },
    OnError { t: u32 },
    /// ON TIMER(slot, secs) GOSUB t (`s` slot register, `x` seconds register)
    OnTimer { s: R, x: R, t: u32 },
    /// ON KEY(k) GOSUB t (s key number register)
    OnKey { s: R, t: u32 },
    /// ON PLAY(n) GOSUB t (s note count register)
    OnPlay { s: R, t: u32 },
    /// ON STRIG(n[, controller]) GOSUB t (s button function register, x controller register)
    OnStrig { s: R, x: R, t: u32 },
    /// DECLARE LIBRARY call (`Module::xcalls[c]`)
    XCall { c: u32 },
    /// `d` = C function pointer that calls BASIC procedure `Module::xcbs[c]`
    FnAddr { d: R, c: u32 },
    Resume { k: ResumeK, t: u32 },
    /// raise the error whose code is in register `s`
    Raise { s: R },
    // ---- strings
    MovS { d: R, s: R },
    /// move (swap buffers) — source is a dead temporary
    TakeS { d: R, s: R },
    GetGS { d: R, g: R },
    SetGS { g: R, s: R },
    /// g = g + a [+ b] (`b == NONE`: no second part), appended in place; error 14
    /// before anything is appended when the result would be too long
    AppGS { g: R, a: R, b: R },
    /// the string in memory at `s` (an [`M`] operand) = itself + a, appended in place;
    /// error 14 before anything is appended when the result would be too long
    AppM { s: R, a: R },
    /// `MID$(s, start[, n]) = v$` or `ASC(s, i) = c` written into `s` itself: a register,
    /// a module-level string or one in memory. The arguments after `s` are `bargs[args]`;
    /// a number as the last one makes it ASC
    PutS { s: R, args: u32 },
    /// d = a + b; `d == a` appends in place
    Concat { d: R, a: R, b: R },
    LenS { d: R, s: R },
    Chr { d: R, s: R },
    Asc { d: R, s: R },
    /// ASC(s, i): error 5 when i < 1, -1 past the end
    AscAt { d: R, s: R, i: R },
    /// INSTR([start,] a, b); `start` NONE = from 1
    /// _INSTRREV([start,] a, b) with `rev`; `start` NONE = from the end
    Instr { d: R, start: R, a: R, b: R, rev: bool },
    Left { d: R, s: R, n: R },
    Right { d: R, s: R, n: R },
    /// MID$(s, start[, n]); `n == NONE` = to the end
    Mid { d: R, s: R, start: R, n: R },
    /// QIR `rt` builtin `Module::rtfns[f]` (shared runtime, `qb_ir::builtins`); `d == NONE` = no result
    Rt { f: u32, d: R, args: u32 },
    // ---- arrays (`i`/`dims` = first of `n` / `2n` consecutive integer registers)
    Dim { a: R, dims: R, n: u32, mode: DimMode },
    LdE { d: R, a: R, i: R, n: u32 },
    StE { a: R, i: R, n: u32, s: R },
    LdES { d: R, a: R, i: R, n: u32 },
    StES { a: R, i: R, n: u32, s: R },
    LdE1 { d: R, a: R, i: R },
    StE1 { a: R, i: R, s: R },
    LdE1S { d: R, a: R, i: R },
    StE1S { a: R, i: R, s: R },
    /// a(i) = a(i) + s, in the element's own buffer; `s == NONE`: only checks the subscript
    AppE1S { a: R, i: R, s: R },
    Bound { d: R, a: R, dim: R, upper: bool },
    Erase { a: R },
    /// COMMON / CHAIN of the variable or whole array at `Module::places[pl]`
    /// (register mode): `get` = take the value the program that CHAINed here
    /// passed at this position, else add the value for the next program
    Chain { pl: u32, get: bool, k: ChainK },
    // ---- _FLOAT (register pairs, see Ty::F80)
    MovX { d: R, s: R },
    XBin { op: XOp, d: R, a: R, b: R },
    XNeg { d: R, s: R },
    /// compare -> -1 / 0 in a numeric register (NaN: only `ne` holds)
    XCmp { c: Cmp, d: R, a: R, b: R },
    /// integer register -> F80 (`u` = unsigned 64-bit source)
    XFromI { d: R, s: R, u: bool },
    /// f64 register -> F80
    XFromF { d: R, s: R },
    /// F80 -> f64 register (`f32` = round to SINGLE)
    XToF { d: R, s: R, f32: bool },
    /// F80 -> integer: qbr (or truncation), wrapped to `w`
    XToI { d: R, s: R, w: W, trunc: bool },
    // ---- memory (QIR programs with TYPE / STRING * n / pointers); `p`, `a` = pointer registers
    /// d = new storage for `Module::mvars[v]`, freed when the frame returns
    NewV { d: R, v: u32 },
    /// d = storage for all variables of `Module::vgroups[g]` (one block, freed when the
    /// frame returns); the first variable is at `d`, the others follow with `NewVO`
    NewVA { d: R, g: u32 },
    /// d = the storage `NewVA` just created + `off` (the next variable of its group)
    NewVO { d: R, off: u32 },
    LdM { t: MTy, d: R, p: R, off: u32 },
    StM { t: MTy, p: R, off: u32, s: R },
    LdFs { d: R, p: R, off: u32, len: u32 },
    StFs { p: R, off: u32, len: u32, s: R },
    PAddM { d: R, p: R, o: R },
    CopyM { d: R, s: R, n: u32 },
    DimM { a: R, dims: R, n: u32, mode: DimMode },
    AAddrM { d: R, a: R, i: R, n: u32 },
    BoundM { d: R, a: R, dim: R, upper: bool },
    EraseM { a: R },
    // ---- misc runtime
    /// READ: next DATA item as string (`str`) into s-register, else its VAL into r-register (f64)
    /// READ of a string: next DATA item
    ReadS { d: R },
    Restore { i: u32 },
    /// QIR numeric READ of the next DATA item into a target of QB type
    /// `typ` (`func_read_float` / `func_read_int64` / `func_read_uint64`):
    /// integer targets get the i64 value, float targets the f64 value;
    /// overflow = error 6, malformed number = error 2 (the item is not consumed)
    ReadN { d: R, typ: i32 },
    // ---- BYREF parameters that alias their argument ([`Slot::R`]): register `r`
    // holds the argument's index in the VM's reference table
    /// numeric load through reference parameter `r`
    LdR { d: R, r: R },
    /// numeric store through reference parameter `r`
    StR { r: R, s: R },
    /// string load through reference parameter `r`
    LdRS { d: R, r: R },
    /// string store through reference parameter `r` (`s` may carry [`K`] / [`M`])
    StRS { r: R, s: R },
}
}

coded! {
/// Where a BYREF argument lives.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub enum Place {
    /// numeric register of the frame
    N(R, Ty),
    /// module-level numeric (absolute)
    NG(R, Ty),
    S(R),
    SG(R),
    /// whole array (array operand, may carry [`G`])
    A(R),
    /// array element: array operand + `n` consecutive index registers
    E { a: R, i: R, n: u32, ty: Ty },
    /// what reference parameter `r` (of type `ty`) of the current frame refers to
    R(R, Ty),
}
}

impl Place {
    pub fn ty(&self) -> Option<Ty> {
        match *self {
            Place::N(_, t) | Place::NG(_, t) | Place::E { ty: t, .. } | Place::R(_, t) => Some(t),
            Place::S(_) | Place::SG(_) => Some(Ty::Str),
            Place::A(_) => None,
        }
    }
}

coded! {
/// One argument of a call, already converted to the parameter's type.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub enum Arg {
    /// copy numeric register
    N(R),
    /// copy string source operand (register or constant)
    S(R),
    /// move string out of a dead temporary
    SMove(R),
    /// BYREF: `Module::places[p]`. A whole array is shared with the callee; a scalar
    /// or element is copied in at the call and back at the return, or, for a
    /// [`Slot::R`] parameter, referred to (see `Vm::call`)
    Ref(u32),
}
}

coded! {
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct CallDesc {
    pub args: Vec<Arg>,
    /// FUNCTION result destination in the caller (register of the result type's bank)
    pub dest: Option<R>,
}
}

coded! {
/// Parameter / result slot of a function.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub enum Slot {
    N(R),
    S(R),
    A(R),
    /// BYREF scalar that aliases its argument: the numeric register holds the
    /// argument's index in the VM's reference table (the loader chooses this where
    /// a copy could be told apart from the argument, `byref.rs`)
    R(R),
}
}

coded! {
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Func {
    pub name: String,
    /// first instruction / one past the last
    pub entry: u32,
    pub end: u32,
    /// initial numeric registers (zeros + constants)
    pub num_init: Vec<u64>,
    /// first numeric register that is not a variable: statement temporaries,
    /// FOR limits, constants (what the JIT need not keep current in the frame)
    pub n_vars: u32,
    pub n_str: u32,
    /// element type of each array register (for implicit `DIM a(10)`)
    pub arr_tys: Vec<MTy>,
    pub params: Vec<Slot>,
    pub ret: Option<(Slot, Ty)>,
}
}

impl Func {
    pub fn n_num(&self) -> u32 {
        self.num_init.len() as u32
    }
    pub fn n_arr(&self) -> u32 {
        self.arr_tys.len() as u32
    }
}

coded! {
/// A loaded program: one flat code vector, function 0 is the main module.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct Module {
    pub code: Vec<Ins>,
    pub funcs: Vec<Func>,
    pub nconst: Vec<u64>,
    pub kstr: Vec<Vec<u8>>,
    pub places: Vec<Place>,
    pub calls: Vec<CallDesc>,
    pub bargs: Vec<Vec<(R, Ty)>>,
    /// QIR `rt` builtins: name, result type (`None` = no result)
    pub rtfns: Vec<(&'static str, Option<Ty>)>,
    /// memory-backed variables (`NewV`)
    pub mvars: Vec<MVar>,
    /// variables a function creates together on entry (`NewVA` / `NewVO`)
    pub vgroups: Vec<VGroup>,
    /// the TYPEs of the program and their STRING fields (`MVar::strs`)
    pub type_strs: Vec<TypeStrs>,
    /// statement starts: (pc, source line), sorted by pc
    pub stmts: Vec<(u32, u32)>,
    /// statements inside an `$INCLUDE` file: (index into `stmts`, line in that file,
    /// index into `srcfiles`), sorted by statement
    pub incls: Vec<(u32, u32, u32)>,
    /// `$INCLUDE` file names (QIR `srcfile`)
    pub srcfiles: Vec<Vec<u8>>,
    pub data: Vec<Vec<u8>>,
    /// DECLARE LIBRARY functions (QIR `meta extfn`) and their call sites
    pub xfns: Vec<XFn>,
    pub xcalls: Vec<XCall>,
    /// procedures whose address is taken (`FnAddr`)
    pub xcbs: Vec<XCb>,
    /// `$CONSOLE` (`Some(false)`) / `$CONSOLE:ONLY` (`Some(true)`)
    pub console: Option<bool>,
    /// `$SCREENHIDE`
    pub screenhide: bool,
    /// `$JIT:OFF` (QIR `meta jit off`): the interpreter runs everything unless `QB_JIT` says otherwise
    pub jit_off: bool,
    /// `OPTION BASE`: lower bound of an array used without DIM
    pub option_base: i64,
    /// `SUB _GL` (QIR `meta glsub`): (function, call descriptor without arguments)
    pub gl_sub: Option<(u32, u32)>,
}
}

coded! {
/// One `DECLARE LIBRARY` function: symbol name, library (`""` = the runner's own
/// symbols and the default system libraries), argument and result types.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct XFn {
    pub name: String,
    pub lib: String,
    /// library `opengl` (`_gl*` statements): resolved through the GL context,
    /// callable only while SUB _GL runs
    pub gl: bool,
    pub args: Vec<XTy>,
    pub ret: XTy,
    /// `...` after `args`: the call sites give the types of the rest (`XCall::tys`)
    pub variadic: bool,
}
}

coded! {
/// A BASIC SUB/FUNCTION whose address is taken (`_OFFSET(name)`): the C
/// signature of its trampoline (every parameter by value), the call
/// descriptor without arguments the VM calls it with, and where each
/// argument goes in the new frame.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct XCb {
    pub func: u32,
    pub args: Vec<XTy>,
    pub ret: XTy,
    pub desc: u32,
    pub binds: Vec<CbBind>,
}
}

coded! {
/// Where a callback argument goes in the callee's frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CbBind {
    /// numeric register (`_FLOAT`: the pair from there)
    N(R),
    /// string register
    S(R),
    /// memory mode, BYREF parameter: a new variable `Module::mvars[v]` of type `t`
    /// holds the value, the register its address
    M { r: R, v: u32, t: MTy },
}
}

coded! {
/// Machine-level type of an extern argument or result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum XTy {
    #[default]
    Void,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    /// `_FLOAT`: C `long double` (a register pair: significand, sign/exponent)
    F80,
    /// address (BYREF, `_OFFSET`)
    Ptr,
    /// string: pointer to the bytes (argument) / pointer to NUL-terminated bytes (result)
    Str,
}
}

coded! {
/// An extern call: function, argument registers (numeric or string), result register.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct XCall {
    pub f: u32,
    pub args: Vec<R>,
    /// the type of each argument (the declared ones, then those of a `...` list)
    pub tys: Vec<XTy>,
    pub dest: Option<R>,
}
}

/// Operand roles, for validation and for tools (disassembler, JIT).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Opnd {
    /// numeric register
    N(R),
    /// string destination register
    S(R),
    /// string source operand (may carry [`K`])
    SK(R),
    /// `n` consecutive numeric registers starting at `R`
    NRun(R, u32),
    /// array operand (may carry [`G`])
    A(R),
    /// module-level numeric (absolute)
    NG(R),
    SG(R),
    /// jump target inside the same function
    T(u32),
    /// jump target in the main module (handlers)
    TMain(u32),
    Place(u32),
    Call(u32),
    Func(u32),
    /// rt builtin + destination (bank from its result type, `NONE` = none)
    Rt(u32, R),
    BArgs(u32),
    NConst(u32),
    Data(u32),
}

impl Ins {
    /// Calls `f` with every operand of the instruction.
    pub fn operands(&self, f: &mut impl FnMut(Opnd)) {
        use Ins::*;
        use Opnd as O;
        // a string read from memory reads the numeric register holding its address
        let f = &mut |o: Opnd| match o {
            O::SK(r) if r & K == 0 && r & M != 0 => f(O::N(r & !M)),
            O::SK(r) if r & K == 0 && r & GS != 0 => f(O::SG(r & !GS)),
            o => f(o),
        };
        match *self {
            Ldi { d, .. } => f(O::N(d)),
            Ldk { d, k } => {
                f(O::N(d));
                f(O::NConst(k))
            }
            Mov { d, s } | IToF { d, s } | IToFU { d, s } | Wrap { d, s, .. } | RoundF32 { d, s } | Un { d, s, .. } | CvtFI { d, s, .. } => {
                f(O::N(d));
                f(O::N(s))
            }
            GetG { d, g } => {
                f(O::N(d));
                f(O::NG(g))
            }
            SetG { g, s } => {
                f(O::NG(g));
                f(O::N(s))
            }
            AddI16 { d, a, b }
            | AddI32 { d, a, b }
            | AddI64 { d, a, b }
            | SubI16 { d, a, b }
            | SubI32 { d, a, b }
            | SubI64 { d, a, b }
            | MulI16 { d, a, b }
            | MulI32 { d, a, b }
            | MulI64 { d, a, b }
            | IDiv { d, a, b, .. }
            | Mod { d, a, b, .. }
            | And { d, a, b }
            | Or { d, a, b }
            | Xor { d, a, b }
            | AddF { d, a, b }
            | SubF { d, a, b }
            | MulF { d, a, b }
            | PowF { d, a, b }
            | CmpI { d, a, b, .. }
            | CmpF { d, a, b, .. }
            | CmpU { d, a, b, .. }
            | Acc { d, a, b, .. }
            | Shl { d, a, b, .. }
            | Shr { d, a, b, .. }
            | DivFI { d, a, b } => {
                f(O::N(d));
                f(O::N(a));
                f(O::N(b))
            }
            CmpS { d, a, b, .. } => {
                f(O::N(d));
                f(O::SK(a));
                f(O::SK(b))
            }
            Jmp { t } | Loop { t } | Gosub { t } | ReturnL { t } => f(O::T(t)),
            JzI { s, t } | JnzI { s, t } => {
                f(O::N(s));
                f(O::T(t))
            }
            BrI { a, b, t, .. } | BrF { a, b, t, .. } | BrU { a, b, t, .. } => {
                f(O::N(a));
                f(O::N(b));
                f(O::T(t))
            }
            BrS { a, b, t, .. } => {
                f(O::SK(a));
                f(O::SK(b));
                f(O::T(t))
            }
            ForTestKI { v, lim, step, t, .. } | ForTestKF { v, lim, step, t, .. } => {
                f(O::N(v));
                f(O::N(lim));
                f(O::N(step));
                f(O::T(t))
            }
            LoopForI { c, iv, lim, body, .. } => {
                f(O::N(c));
                f(O::N(iv));
                f(O::NRun(lim, 2));
                f(O::T(body))
            }
            Return | Ret | End => {}
            System { s } => {
                if s != NONE {
                    f(O::N(s))
                }
            }
            Rt { f: b, d, args } => {
                f(O::Rt(b, d));
                f(O::BArgs(args))
            }
            Erase { a } => f(O::A(a)),
            Chain { pl, .. } => f(O::Place(pl)),
            NewV { d, .. } | NewVA { d, .. } | NewVO { d, .. } => f(O::N(d)),
            MovX { d, s } | XNeg { d, s } => {
                f(O::NRun(d, 2));
                f(O::NRun(s, 2))
            }
            XBin { d, a, b, .. } => {
                f(O::NRun(d, 2));
                f(O::NRun(a, 2));
                f(O::NRun(b, 2))
            }
            XCmp { d, a, b, .. } => {
                f(O::N(d));
                f(O::NRun(a, 2));
                f(O::NRun(b, 2))
            }
            XFromI { d, s, .. } | XFromF { d, s } => {
                f(O::NRun(d, 2));
                f(O::N(s))
            }
            XToF { d, s, .. } | XToI { d, s, .. } => {
                f(O::N(d));
                f(O::NRun(s, 2))
            }
            LdM { t, d, p, .. } => {
                f(if t == MTy::Str { O::S(d) } else if t == MTy::F80 { O::NRun(d, 2) } else { O::N(d) });
                f(O::N(p))
            }
            StM { t, p, s, .. } => {
                f(O::N(p));
                f(if t == MTy::Str { O::SK(s) } else if t == MTy::F80 { O::NRun(s, 2) } else { O::N(s) })
            }
            LdFs { d, p, .. } => {
                f(O::S(d));
                f(O::N(p))
            }
            StFs { p, s, .. } => {
                f(O::N(p));
                f(O::SK(s))
            }
            PAddM { d, p, o } => {
                f(O::N(d));
                f(O::N(p));
                f(O::N(o))
            }
            CopyM { d, s, .. } => {
                f(O::N(d));
                f(O::N(s))
            }
            DimM { a, dims, n, .. } => {
                f(O::N(a));
                f(O::NRun(dims, 2 * n))
            }
            AAddrM { d, a, i, n } => {
                f(O::N(d));
                f(O::N(a));
                f(O::NRun(i, n))
            }
            BoundM { d, a, dim, .. } => {
                f(O::N(d));
                f(O::N(a));
                f(O::N(dim))
            }
            EraseM { a } => f(O::N(a)),
            ReadN { d, .. } => f(O::N(d)),
            Call { f: func, desc } => {
                f(O::Func(func));
                f(O::Call(desc))
            }
            OnError { t } => {
                if t != NONE {
                    f(O::TMain(t))
                }
            }
            OnTimer { s, x, t } | OnStrig { s, x, t } => {
                f(O::N(s));
                f(O::N(x));
                f(O::TMain(t))
            }
            OnKey { s, t } | OnPlay { s, t } => {
                f(O::N(s));
                f(O::TMain(t))
            }
            XCall { .. } => {}
            FnAddr { d, .. } => f(O::N(d)),
            Resume { k, t } => {
                if k == ResumeK::Label {
                    f(O::TMain(t))
                }
            }
            Raise { s } => f(O::N(s)),
            MovS { d, s } => {
                f(O::S(d));
                f(O::SK(s))
            }
            // the VM swaps two frame registers: the source is a register too (no
            // constant or memory string), and it is left empty
            TakeS { d, s } => {
                f(O::S(d));
                f(O::S(s))
            }
            GetGS { d, g } => {
                f(O::S(d));
                f(O::SG(g))
            }
            SetGS { g, s } => {
                f(O::SG(g));
                f(O::SK(s))
            }
            AppGS { g, a, b } => {
                f(O::SG(g));
                f(O::SK(a));
                if b != NONE {
                    f(O::SK(b))
                }
            }
            PutS { s, args } => {
                f(O::SK(s));
                f(O::BArgs(args))
            }
            AppM { s, a } => {
                f(O::SK(s));
                f(O::SK(a))
            }
            Concat { d, a, b } => {
                f(O::S(d));
                f(O::SK(a));
                f(O::SK(b))
            }
            LenS { d, s } | Asc { d, s } => {
                f(O::N(d));
                f(O::SK(s))
            }
            AscAt { d, s, i } => {
                f(O::N(d));
                f(O::SK(s));
                f(O::N(i))
            }
            Instr { d, start, a, b, .. } => {
                f(O::N(d));
                if start != NONE {
                    f(O::N(start));
                }
                f(O::SK(a));
                f(O::SK(b))
            }
            Chr { d, s } => {
                f(O::S(d));
                f(O::N(s))
            }
            Left { d, s, n } | Right { d, s, n } => {
                f(O::S(d));
                f(O::SK(s));
                f(O::N(n))
            }
            Mid { d, s, start, n } => {
                f(O::S(d));
                f(O::SK(s));
                f(O::N(start));
                if n != NONE {
                    f(O::N(n))
                }
            }
            Dim { a, dims, n, .. } => {
                f(O::A(a));
                f(O::NRun(dims, 2 * n))
            }
            LdE { d, a, i, n } => {
                f(O::N(d));
                f(O::A(a));
                f(O::NRun(i, n))
            }
            StE { a, i, n, s } => {
                f(O::A(a));
                f(O::NRun(i, n));
                f(O::N(s))
            }
            LdES { d, a, i, n } => {
                f(O::S(d));
                f(O::A(a));
                f(O::NRun(i, n))
            }
            StES { a, i, n, s } => {
                f(O::A(a));
                f(O::NRun(i, n));
                f(O::SK(s))
            }
            LdE1 { d, a, i } => {
                f(O::N(d));
                f(O::A(a));
                f(O::N(i))
            }
            StE1 { a, i, s } => {
                f(O::A(a));
                f(O::N(i));
                f(O::N(s))
            }
            LdE1S { d, a, i } => {
                f(O::S(d));
                f(O::A(a));
                f(O::N(i))
            }
            StE1S { a, i, s } => {
                f(O::A(a));
                f(O::N(i));
                f(O::SK(s))
            }
            AppE1S { a, i, s } => {
                f(O::A(a));
                f(O::N(i));
                if s != NONE {
                    f(O::SK(s))
                }
            }
            Bound { d, a, dim, .. } => {
                f(O::N(d));
                f(O::A(a));
                f(O::N(dim))
            }
            Restore { i } => f(O::Data(i)),
            ReadS { d } => f(O::S(d)),
            LdR { d, r } => {
                f(O::N(d));
                f(O::N(r))
            }
            StR { r, s } => {
                f(O::N(r));
                f(O::N(s))
            }
            LdRS { d, r } => {
                f(O::S(d));
                f(O::N(r))
            }
            StRS { r, s } => {
                f(O::N(r));
                f(O::SK(s))
            }
        }
    }

    /// Mnemonic for the disassembler.
    pub fn mnemonic(&self) -> String {
        use Ins::*;
        match *self {
            Ldi { .. } => "ldi".into(),
            Ldk { .. } => "ldk".into(),
            Mov { .. } => "mov".into(),
            GetG { .. } => "getg".into(),
            SetG { .. } => "setg".into(),
            IToF { .. } => "itof".into(),
            IToFU { .. } => "itof.u64".into(),
            CmpU { c, .. } => format!("cmp.u {}", c.name()),
            BrU { c, .. } => format!("br.u {}", c.name()),
            Wrap { w, .. } => format!("wrap.{}", w.name()),
            RoundF32 { .. } => "round.f32".into(),
            CvtFI { w, trunc, .. } => format!("{}.{}", if trunc { "trunc" } else { "cvt" }, w.name()),
            Shl { w, .. } => format!("shl.{}", w.name()),
            Shr { w, .. } => format!("shr.{}", w.name()),
            DivFI { .. } => "div.ieee".into(),
            ReturnL { .. } => "return_l".into(),
            System { .. } => "system".into(),
            Rt { .. } => "rt".into(),
            Erase { .. } => "erase".into(),
            Chain { get, .. } => if get { "chain.get" } else { "chain.put" }.into(),
            NewV { v, .. } => format!("newv mvar{v}"),
            NewVA { g, .. } => format!("newv.a group{g}"),
            NewVO { off, .. } => format!("newv.o +{off}"),
            MovX { .. } => "mov.x".into(),
            XBin { op, .. } => format!("{}.x", format!("{op:?}").to_lowercase()),
            XNeg { .. } => "neg.x".into(),
            XCmp { c, .. } => format!("cmp.x {}", c.name()),
            XFromI { u, .. } => if u { "x.from_u64" } else { "x.from_int" }.into(),
            XFromF { .. } => "x.from_f".into(),
            XToF { f32, .. } => if f32 { "x.to_f32" } else { "x.to_f64" }.into(),
            XToI { w, trunc, .. } => format!("x.to_{}{}", w.name(), if trunc { ".trunc" } else { "" }),
            LdM { t, off, .. } => format!("ld.{} +{off}", format!("{t:?}").to_lowercase()),
            StM { t, off, .. } => format!("st.{} +{off}", format!("{t:?}").to_lowercase()),
            LdFs { off, len, .. } => format!("ldfs +{off} {len}"),
            StFs { off, len, .. } => format!("stfs +{off} {len}"),
            PAddM { .. } => "padd".into(),
            CopyM { n, .. } => format!("copy {n}"),
            DimM { mode, .. } => format!("dim.m.{mode:?}").to_lowercase(),
            AAddrM { .. } => "aaddr".into(),
            BoundM { upper, .. } => if upper { "ubound.m" } else { "lbound.m" }.into(),
            EraseM { .. } => "erase.m".into(),
            ReadN { .. } => "read.n".into(),
            AddI16 { .. } => "add.i16".into(),
            AddI32 { .. } => "add.i32".into(),
            AddI64 { .. } => "add.i64".into(),
            SubI16 { .. } => "sub.i16".into(),
            SubI32 { .. } => "sub.i32".into(),
            SubI64 { .. } => "sub.i64".into(),
            MulI16 { .. } => "mul.i16".into(),
            MulI32 { .. } => "mul.i32".into(),
            MulI64 { .. } => "mul.i64".into(),
            IDiv { w, .. } => format!("idiv.{}", w.name()),
            Mod { w, .. } => format!("mod.{}", w.name()),
            And { .. } => "and".into(),
            Or { .. } => "or".into(),
            Xor { .. } => "xor".into(),
            Acc { op, wi, wo, .. } => format!("acc.{} {}.{}", wo.name(), format!("{op:?}").to_lowercase(), wi.name()),
            AddF { .. } => "add.f".into(),
            SubF { .. } => "sub.f".into(),
            MulF { .. } => "mul.f".into(),
            PowF { .. } => "pow.f".into(),
            Un { op, .. } => format!("un.{op:?}").to_lowercase(),
            CmpI { c, .. } => format!("cmp.i {}", c.name()),
            CmpF { c, .. } => format!("cmp.f {}", c.name()),
            CmpS { c, .. } => format!("cmp.s {}", c.name()),
            Jmp { .. } => "jmp".into(),
            Loop { .. } => "loop".into(),
            JzI { .. } => "jz.i".into(),
            JnzI { .. } => "jnz.i".into(),
            BrI { c, .. } => format!("br.i {}", c.name()),
            BrF { c, .. } => format!("br.f {}", c.name()),
            BrS { c, .. } => format!("br.s {}", c.name()),
            ForTestKI { skip, .. } => format!("for_test.i +{skip}"),
            ForTestKF { skip, .. } => format!("for_test.f +{skip}"),
            LoopForI { w, .. } => format!("loop_for.{}", w.name()),
            Gosub { .. } => "gosub".into(),
            Return => "return".into(),
            Call { .. } => "call".into(),
            Ret => "ret".into(),
            End => "end".into(),
            OnError { .. } => "on_error".into(),
            OnTimer { .. } => "on_timer".into(),
            OnKey { .. } => "on_key".into(),
            OnPlay { .. } => "on_play".into(),
            OnStrig { .. } => "on_strig".into(),
            XCall { .. } => "xcall".into(),
            FnAddr { .. } => "fnaddr".into(),
            Resume { k, .. } => format!("resume.{k:?}").to_lowercase(),
            Raise { .. } => "raise".into(),
            MovS { .. } => "mov.s".into(),
            TakeS { .. } => "take.s".into(),
            GetGS { .. } => "getg.s".into(),
            SetGS { .. } => "setg.s".into(),
            AppGS { .. } => "app.gs".into(),
            PutS { .. } => "put.s".into(),
            AppM { .. } => "app.m".into(),
            Concat { .. } => "concat".into(),
            LenS { .. } => "len".into(),
            Chr { .. } => "chr".into(),
            Asc { .. } => "asc".into(),
            AscAt { .. } => "ascat".into(),
            Instr { .. } => "instr".into(),
            Left { .. } => "left".into(),
            Right { .. } => "right".into(),
            Mid { .. } => "mid".into(),
            Dim { mode, .. } => format!("dim.{mode:?}").to_lowercase(),
            LdE { .. } => "lde".into(),
            StE { .. } => "ste".into(),
            LdES { .. } => "lde.s".into(),
            StES { .. } => "ste.s".into(),
            LdE1 { .. } => "lde1".into(),
            StE1 { .. } => "ste1".into(),
            LdE1S { .. } => "lde1.s".into(),
            StE1S { .. } => "ste1.s".into(),
            AppE1S { .. } => "appe1.s".into(),
            Bound { upper, .. } => if upper { "ubound" } else { "lbound" }.into(),
            Restore { .. } => "restore".into(),
            ReadS { .. } => "read.s".into(),
            LdR { .. } => "ld.ref".into(),
            StR { .. } => "st.ref".into(),
            LdRS { .. } => "ld.ref.s".into(),
            StRS { .. } => "st.ref.s".into(),
        }
    }

    /// Destination register written by a plain value-producing instruction
    /// (used by the loader to retarget a temporary into a variable).
    pub fn dest_mut(&mut self) -> Option<(bool, &mut R)> {
        use Ins::*;
        match self {
            Ldi { d, .. }
            | Ldk { d, .. }
            | Mov { d, .. }
            | GetG { d, .. }
            | IToF { d, .. }
            | IToFU { d, .. }
            | CmpU { d, .. }
            | Wrap { d, .. }
            | RoundF32 { d, .. }
            | CvtFI { d, .. }
            | Shl { d, .. }
            | Shr { d, .. }
            | DivFI { d, .. }
            | AddI16 { d, .. }
            | AddI32 { d, .. }
            | AddI64 { d, .. }
            | SubI16 { d, .. }
            | SubI32 { d, .. }
            | SubI64 { d, .. }
            | MulI16 { d, .. }
            | MulI32 { d, .. }
            | MulI64 { d, .. }
            | IDiv { d, .. }
            | Mod { d, .. }
            | And { d, .. }
            | Or { d, .. }
            | Xor { d, .. }
            | AddF { d, .. }
            | SubF { d, .. }
            | MulF { d, .. }
            | PowF { d, .. }
            | Un { d, .. }
            | CmpI { d, .. }
            | CmpF { d, .. }
            | CmpS { d, .. }
            | LenS { d, .. }
            | Asc { d, .. }
            | AscAt { d, .. }
            | Instr { d, .. }
            | LdE { d, .. }
            | LdE1 { d, .. }
            | Bound { d, .. }
            | LdR { d, .. } => Some((false, d)),
            MovS { d, .. }
            | TakeS { d, .. }
            | GetGS { d, .. }
            | Concat { d, .. }
            | Chr { d, .. }
            | Left { d, .. }
            | Right { d, .. }
            | Mid { d, .. }
            | LdES { d, .. }
            | LdE1S { d, .. }
            | LdRS { d, .. } => Some((true, d)),
            _ => None,
        }
    }

    /// Mutable jump target (for label fix-ups).
    pub fn target_mut(&mut self) -> Option<&mut u32> {
        use Ins::*;
        match self {
            Jmp { t }
            | Loop { t }
            | JzI { t, .. }
            | JnzI { t, .. }
            | BrI { t, .. }
            | BrF { t, .. }
            | BrS { t, .. }
            | BrU { t, .. }
            | ForTestKI { t, .. }
            | ForTestKF { t, .. }
            | Gosub { t }
            | ReturnL { t }
            | OnError { t }
            | OnTimer { t, .. }
            | OnKey { t, .. }
            | OnPlay { t, .. }
            | OnStrig { t, .. }
            | Resume { t, .. }

 => Some(t),
            LoopForI { body, .. } => Some(body),
            _ => None,
        }
    }
}

fn fmt_opnd(o: Opnd) -> String {
    match o {
        Opnd::N(r) => format!("r{r}"),
        Opnd::S(r) => format!("s{r}"),
        Opnd::SK(r) if r & K != 0 => format!("k{}", r & !K),
        Opnd::SK(r) => format!("s{r}"),
        Opnd::NRun(r, n) => format!("r{r}..+{n}"),
        Opnd::A(a) if a & G != 0 => format!("g:a{}", a & !G),
        Opnd::A(a) => format!("a{a}"),
        Opnd::NG(g) => format!("g:r{g}"),
        Opnd::SG(g) => format!("g:s{g}"),
        Opnd::T(t) | Opnd::TMain(t) => format!("@{t}"),
        Opnd::Place(p) => format!("place{p}"),
        Opnd::Call(c) => format!("desc{c}"),
        Opnd::Func(f) => format!("f{f}"),
        Opnd::Rt(b, d) if d == NONE => format!("rt{b}"),
        Opnd::Rt(b, d) => format!("rt{b} -> {d}"),
        Opnd::BArgs(a) => format!("args{a}"),
        Opnd::NConst(k) => format!("#{k}"),
        Opnd::Data(i) => format!("data{i}"),
    }
}

impl Module {
    /// Human-readable listing (one instruction per line).
    pub fn disasm(&self) -> String {
        let mut s = String::new();
        for (fi, f) in self.funcs.iter().enumerate() {
            let _ = writeln!(s, "func {fi} {} [{}..{}) r={} s={} a={}", f.name, f.entry, f.end, f.n_num(), f.n_str, f.n_arr());
            for pc in f.entry..f.end {
                let ins = &self.code[pc as usize];
                let mut ops = Vec::new();
                ins.operands(&mut |o| ops.push(fmt_opnd(o)));
                let imm = match *ins {
                    Ins::Ldi { v, .. } => format!(", {v}"),
                    _ => String::new(),
                };
                let _ = writeln!(s, "{pc:6}  {} {}{imm}", ins.mnemonic(), ops.join(", "));
            }
        }
        s
    }

    /// Checks every operand against frame sizes and tables. The VM indexes
    /// registers without bounds checks, so this must pass before running.
    pub fn validate(&self) -> Result<(), String> {
        let n = self.code.len() as u32;
        let main = self.funcs.first().ok_or("no main function")?;
        if self.stmts.windows(2).any(|w| w[0].0 > w[1].0) {
            return Err("statement table not sorted".into());
        }
        let check_func = |fi: usize| {
            let f = &self.funcs[fi];
            if f.entry >= f.end || f.end > n {
                return Err(format!("func {fi}: bad range"));
            }
            match self.code[f.end as usize - 1] {
                Ins::Ret | Ins::End => {}
                _ => return Err(format!("func {fi}: does not end with ret/end")),
            }
            for p in &f.params {
                check_slot(f, *p)?;
            }
            if let Some((s, t)) = f.ret {
                check_slot(f, s)?;
                // a _FLOAT result is a register pair
                if t == Ty::F80 && !matches!(s, Slot::N(r) if r + 1 < f.n_num()) {
                    return Err(format!("func {fi}: bad result slot"));
                }
            }
            let mut bad: Option<String> = None;
            for pc in f.entry..f.end {
                let ins = &self.code[pc as usize];
                let mut chk = |o: Opnd| {
                    if bad.is_none()
                        && let Err(e) = self.check(f, main, o) {
                            bad = Some(format!("pc {pc} ({}): {e}", ins.mnemonic()));
                        }
                };
                ins.operands(&mut chk);
                // the VM goes on at pc + skip without a bounds check: it must stay in
                // the function like a jump target
                if let Ins::ForTestKI { skip, .. } | Ins::ForTestKF { skip, .. } = *ins
                    && !(f.entry..f.end).contains(&(pc + u32::from(skip)))
                {
                    return Err(format!("pc {pc}: for_test skip leaves the function"));
                }
                if let Ins::Call { f: callee, desc } = *ins {
                    let (Some(cf), Some(cd)) = (self.funcs.get(callee as usize), self.calls.get(desc as usize)) else {
                        return Err(format!("pc {pc}: bad call"));
                    };
                    if cd.args.len() != cf.params.len() || cd.dest.is_some() != cf.ret.is_some() {
                        return Err(format!("pc {pc}: call does not match {}", cf.name));
                    }
                    for (a, p) in cd.args.iter().zip(&cf.params) {
                        // the bank of a BYREF place must be the parameter's (the VM moves
                        // values between them without looking)
                        let ok = match (a, p) {
                            (Arg::N(r), Slot::N(_)) => *r < f.n_num(),
                            // a register or a constant: the VM reads it without the memory
                            // form a string operand elsewhere may have
                            (Arg::S(r), Slot::S(_)) => if r & K != 0 { ((r & !K) as usize) < self.kstr.len() } else { *r < f.n_str },
                            (Arg::SMove(r), Slot::S(_)) => *r < f.n_str,
                            (Arg::Ref(pl), s) => match (self.places.get(*pl as usize).map(|p| (p, p.ty())), s) {
                                (Some((Place::A(_), _)), Slot::A(_)) => true,
                                (Some((_, Some(Ty::Str))), Slot::S(_) | Slot::R(_)) => true,
                                (Some((_, Some(Ty::F80))), _) => false,
                                (Some((_, Some(_))), Slot::N(_) | Slot::R(_)) => true,
                                _ => false,
                            },
                            _ => false,
                        };
                        if !ok {
                            return Err(format!("pc {pc}: bad argument"));
                        }
                    }
                    if let (Some(d), Some((s, rty))) = (cd.dest, cf.ret) {
                        let ok = match s {
                            Slot::N(_) => d.checked_add(u32::from(rty == Ty::F80)).is_some_and(|e| e < f.n_num()),
                            Slot::S(_) => d < f.n_str,
                            Slot::A(_) | Slot::R(_) => false,
                        };
                        if !ok {
                            return Err(format!("pc {pc}: bad result register"));
                        }
                    }
                }
                match *ins {
                    Ins::NewV { v, .. } if v as usize >= self.mvars.len() => return Err(format!("pc {pc}: bad memory variable")),
                    Ins::NewVA { g, .. } if g as usize >= self.vgroups.len() => return Err(format!("pc {pc}: bad variable group")),
                    Ins::NewVO { off, .. } => {
                        // right after the NewVA of its group (or another NewVO of it)
                        let mut q = pc;
                        let g = loop {
                            q = q.checked_sub(1).filter(|&q| q >= f.entry).ok_or_else(|| format!("pc {pc}: newv.o without newv.a"))?;
                            match self.code[q as usize] {
                                Ins::NewVO { .. } => {}
                                Ins::NewVA { g, .. } => break g,
                                _ => return Err(format!("pc {pc}: newv.o without newv.a")),
                            }
                        };
                        if self.vgroups.get(g as usize).is_none_or(|v| off >= v.size) {
                            return Err(format!("pc {pc}: bad variable offset"));
                        }
                    }
                    Ins::XCall { c } => {
                        let Some(xc) = self.xcalls.get(c as usize) else { return Err(format!("pc {pc}: bad extern call")) };
                        let Some(xf) = self.xfns.get(xc.f as usize) else { return Err(format!("pc {pc}: bad extern function")) };
                        let count_ok = if xf.variadic { xc.tys.len() >= xf.args.len() } else { xc.tys.len() == xf.args.len() };
                        if !count_ok || xc.args.len() != xc.tys.len() || xc.tys.iter().zip(&xf.args).any(|(a, b)| a != b) || (xc.dest.is_some() && xf.ret == XTy::Void) {
                            return Err(format!("pc {pc}: extern call does not match {}", xf.name));
                        }
                        let reg_ok = |r: R, t: XTy| match t {
                            XTy::Str => self.sk_ok(f, r),
                            XTy::F80 => r + 1 < f.n_num(),
                            _ => r < f.n_num(),
                        };
                        if !xc.args.iter().zip(&xc.tys).all(|(&r, &t)| reg_ok(r, t)) || xc.dest.is_some_and(|d| !(if xf.ret == XTy::Str { self.sk_ok(f, d) && d < f.n_str } else { reg_ok(d, xf.ret) })) {
                            return Err(format!("pc {pc}: bad extern call register"));
                        }
                    }
                    Ins::FnAddr { d, c } => {
                        let Some(cb) = self.xcbs.get(c as usize) else { return Err(format!("pc {pc}: bad callback")) };
                        if d >= f.n_num() || cb.func as usize >= self.funcs.len() || cb.func == 0 || cb.binds.len() != cb.args.len() {
                            return Err(format!("pc {pc}: bad callback"));
                        }
                        let g = &self.funcs[cb.func as usize];
                        let ok = cb.binds.iter().zip(&cb.args).all(|(b, &t)| match *b {
                            CbBind::N(r) => r + u32::from(t == XTy::F80) < g.n_num(),
                            CbBind::S(r) => r < g.n_str,
                            CbBind::M { r, v, .. } => r < g.n_num() && (v as usize) < self.mvars.len(),
                        });
                        if !ok || self.calls.get(cb.desc as usize).is_none_or(|d| !d.args.is_empty() || d.dest.is_some()) {
                            return Err(format!("pc {pc}: bad callback"));
                        }
                    }
                    Ins::Chain { pl, .. } => {
                        let p = self.places.get(pl as usize).ok_or_else(|| format!("pc {pc}: bad place"))?;
                        self.check_place(f, main, p).map_err(|e| format!("pc {pc}: {e}"))?
                    }
                    _ => {}
                }
                if let Ins::Rt { args, .. } | Ins::PutS { args, .. } = *ins {
                    let Some(list) = self.bargs.get(args as usize) else {
                        return Err(format!("pc {pc}: bad argument list"));
                    };
                    for &(r, ty) in list {
                        let ok = match ty {
                            Ty::Str => self.sk_ok(f, r),
                            Ty::F80 => r.checked_add(2).is_some_and(|e| e <= f.n_num()),
                            _ => r < f.n_num(),
                        };
                        if !ok {
                            return Err(format!("pc {pc}: bad builtin argument"));
                        }
                    }
                }
            }
            if let Some(e) = bad {
                return Err(format!("func {fi} {}: {e}", f.name));
            }
            // places used by this function's calls must be valid in this frame
            for pc in f.entry..f.end {
                if let Ins::Call { desc, .. } = self.code[pc as usize] {
                    for a in &self.calls[desc as usize].args {
                        if let Arg::Ref(pl) = a {
                            self.check_place(f, main, &self.places[*pl as usize])?;
                        }
                    }
                }
            }
            Ok(())
        };
        // (the error reported is the first function's)
        crate::par::map(self.funcs.len(), self.code.len(), check_func).into_iter().collect()
    }

    fn sk_ok(&self, f: &Func, r: R) -> bool {
        if r & K != 0 {
            ((r & !K) as usize) < self.kstr.len()
        } else if r & M != 0 {
            (r & !M) < f.n_num()
        } else {
            r < f.n_str
        }
    }

    fn check_place(&self, f: &Func, main: &Func, p: &Place) -> Result<(), String> {
        // a _FLOAT value is a register pair
        let ok = match *p {
            Place::N(r, t) => r.checked_add(1 + u32::from(t == Ty::F80)).is_some_and(|e| e <= f.n_num()),
            Place::NG(g, t) => g.checked_add(1 + u32::from(t == Ty::F80)).is_some_and(|e| e <= main.n_num()),
            Place::R(r, t) => r < f.n_num() && t != Ty::F80,
            Place::S(r) => r < f.n_str,
            Place::SG(g) => g < main.n_str,
            Place::A(a) => arr_ok(f, main, a),
            Place::E { a, i, n, .. } => arr_ok(f, main, a) && n >= 1 && i.checked_add(n).is_some_and(|e| e <= f.n_num()),
        };
        if ok {
            Ok(())
        } else {
            Err(format!("bad place {p:?}"))
        }
    }

    fn check(&self, f: &Func, main: &Func, o: Opnd) -> Result<(), String> {
        let ok = match o {
            Opnd::N(r) => r < f.n_num(),
            Opnd::S(r) => r < f.n_str,
            Opnd::SK(r) => self.sk_ok(f, r),
            Opnd::NRun(r, n) => r.checked_add(n).is_some_and(|e| e <= f.n_num()),
            Opnd::A(a) => arr_ok(f, main, a),
            Opnd::NG(g) => g < main.n_num(),
            Opnd::SG(g) => g < main.n_str,
            Opnd::T(t) => t >= f.entry && t < f.end,
            Opnd::TMain(t) => t >= main.entry && t < main.end,
            Opnd::Place(p) => (p as usize) < self.places.len(),
            Opnd::Call(c) => (c as usize) < self.calls.len(),
            Opnd::Func(x) => (x as usize) < self.funcs.len(),
            Opnd::Rt(b, d) => match self.rtfns.get(b as usize) {
                None => false,
                Some((_, None)) => d == NONE,
                Some((_, Some(Ty::Str))) => d < f.n_str,
                Some((_, Some(Ty::F80))) => d.checked_add(2).is_some_and(|e| e <= f.n_num()),
                Some((_, Some(_))) => d < f.n_num(),
            },
            Opnd::BArgs(a) => (a as usize) < self.bargs.len(),
            Opnd::NConst(k) => (k as usize) < self.nconst.len(),
            Opnd::Data(i) => (i as usize) <= self.data.len(),
        };
        if ok {
            Ok(())
        } else {
            Err(format!("operand out of range: {o:?}"))
        }
    }
}

fn arr_ok(f: &Func, main: &Func, a: R) -> bool {
    if a & G != 0 {
        (a & !G) < main.n_arr()
    } else {
        a < f.n_arr()
    }
}

fn check_slot(f: &Func, s: Slot) -> Result<(), String> {
    let ok = match s {
        Slot::N(r) | Slot::R(r) => r < f.n_num(),
        Slot::S(r) => r < f.n_str,
        Slot::A(r) => r < f.n_arr(),
    };
    if ok {
        Ok(())
    } else {
        Err(format!("{}: bad parameter slot", f.name))
    }
}
