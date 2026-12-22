//! JIT tier: VM bytecode -> `qb-jit` MIR -> native code.
//!
//! Native code runs on the VM's own numeric register window (`nums[nb..]`),
//! so entering and leaving it needs no translation:
//!
//! - numeric instructions, branches and FOR loops are compiled natively;
//! - instructions that touch strings, arrays or runtime state (PRINT, MID$,
//!   array elements, builtins, ...) become `VmOp`: native code calls back into
//!   the VM, which executes exactly that one instruction ([`Vm::step_one`]);
//! - control transfers the VM owns (CALL, RET, GOSUB/RETURN, END, ON ERROR,
//!   RESUME, events setup, string branches) end native code with "continue
//!   at pc" (deopt) and the VM carries on.
//!
//! Errors leave native code with (code, pc of the failing instruction), the
//! same pair the interpreter produces, so ON ERROR / RESUME are unchanged.
//! Events are polled at the same back-edges as the VM (`loop`, `for_next`).

use crate::bytecode::{self as bc, Cmp, Ins, Opnd, W};
use qb_jit::mir::{self, BinOp, Block, Cc, Imm, Inst, MathOp, Term, Ty};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Int,
    Float,
}

/// The unsigned condition code of a 64-bit compare (`CmpU`, `BrU`).
fn ucc(c: Cmp) -> Cc {
    match cc(c) {
        Cc::Lt => Cc::ULt,
        Cc::Le => Cc::ULe,
        Cc::Gt => Cc::UGt,
        Cc::Ge => Cc::UGe,
        c => c,
    }
}

/// The condition code of one of the six plain comparisons; a negated float comparison
/// is its plain one with the branch targets exchanged (`BrF`).
fn cc(c: Cmp) -> Cc {
    match c {
        Cmp::Eq => Cc::Eq,
        Cmp::Ne => Cc::Ne,
        Cmp::Lt | Cmp::Nge => Cc::Lt,
        Cmp::Le | Cmp::Ngt => Cc::Le,
        Cmp::Gt | Cmp::Nle => Cc::Gt,
        Cmp::Ge | Cmp::Nlt => Cc::Ge,
    }
}

/// Registers of function `fi` that hold a constant for the whole run: a
/// non-zero initial value (`num_init`; variables start at zero) and no
/// instruction that may write them.
fn constant_regs(m: &bc::Module, fi: usize) -> Vec<bool> {
    let written = written_regs(m, fi);
    written.iter().zip(&m.funcs[fi].num_init).map(|(w, init)| !w && *init != 0).collect()
}

/// Sets a handler that runs after an error or an event, or goes on after one.
fn resumes(i: &Ins) -> bool {
    use Ins::*;
    matches!(i, OnError { .. } | Resume { .. } | OnTimer { .. } | OnKey { .. } | OnPlay { .. } | OnStrig { .. })
}

/// Limits and STEPs of FOR loops of function `fi` with a value known here: the register
/// is written once, with a constant, and every instruction that reads it comes after that.
fn for_consts(m: &bc::Module, fi: usize) -> std::collections::HashMap<u32, i64> {
    use Ins::*;
    let mut known = std::collections::HashMap::new();
    // RESUME NEXT can go on behind a FOR that failed
    if m.code.iter().any(|i| matches!(i, OnError { .. } | Resume { .. })) {
        return known;
    }
    let f = &m.funcs[fi];
    let (lo, hi) = (f.entry, f.end);
    let code = &m.code[lo as usize..hi as usize];
    let mut cand = BTreeSet::new();
    for i in code {
        match *i {
            ForTestKI { lim, step, .. } => cand.extend([lim, step]),
            LoopForI { lim, .. } => cand.extend([lim, lim + 1]),
            _ => {}
        }
    }
    if cand.is_empty() || cand.len().saturating_mul(code.len()) > 4_000_000 {
        return known;
    }
    if fi == 0 {
        for g in main_shared(m) {
            cand.remove(&g);
        }
    }
    let konst = constant_regs(m, fi);
    // where each candidate is written and read; None: some other use of it
    type Use = Option<(Option<(u32, i64)>, Vec<u32>)>;
    let mut uses: std::collections::HashMap<u32, Use> =
        cand.iter().map(|&r| (r, Some((None, Vec::new())))).collect();
    for (k, i) in code.iter().enumerate() {
        let pc = lo + k as u32;
        let (def, reads) = match *i {
            Ldi { d, v } => (Some((d, i64::from(v))), vec![]),
            Mov { d, s } if konst.get(s as usize) == Some(&true) => (Some((d, f.num_init[s as usize] as i64)), vec![]),
            ForTestKI { lim, step, v, .. } if v != lim && v != step => (None, vec![lim, step]),
            LoopForI { c, iv, lim, .. } if ![c, iv].iter().any(|r| (lim..lim + 2).contains(r)) => (None, vec![lim, lim + 1]),
            AddI64 { d, a, b } if d != a && d != b => (None, vec![a, b]),
            BrI { a, b, .. } => (None, vec![a, b]),
            _ => (None, vec![]),
        };
        if let Some((d, v)) = def
            && let Some(u) = uses.get_mut(&d)
        {
            *u = match u.take() {
                Some((None, r)) => Some((Some((pc, v)), r)),
                _ => None,
            };
            continue;
        }
        for r in frame_regs(m, i, f.n_num(), fi == 0) {
            if let Some(u) = uses.get_mut(&r) {
                match u {
                    Some(u) if reads.contains(&r) => u.1.push(pc),
                    _ => *u = None,
                }
            }
        }
    }
    let mut seen = vec![0u32; code.len()];
    for (round, (r, u)) in uses.into_iter().enumerate() {
        let Some((Some((def, v)), reads)) = u else { continue };
        // every read is out of reach without the write
        let mark = round as u32 + 1;
        let mut todo = vec![lo];
        while let Some(pc) = todo.pop() {
            if pc == def || !(lo..hi).contains(&pc) || std::mem::replace(&mut seen[(pc - lo) as usize], mark) == mark {
                continue;
            }
            let i = &m.code[pc as usize];
            todo.extend(targets(i));
            match *i {
                ForTestKI { skip, .. } | ForTestKF { skip, .. } => todo.push(pc + u32::from(skip)),
                Jmp { .. } | Loop { .. } | Return | Ret | End => {}
                _ => todo.push(pc + 1),
            }
        }
        if reads.iter().all(|&pc| seen[(pc - lo) as usize] != mark) {
            known.insert(r, v);
        }
    }
    known
}

/// Registers of function `fi` some instruction may write. Every numeric operand of
/// an instruction native code does not compile itself counts as written; of the
/// others, the destination (their first operand).
pub(crate) fn written_regs(m: &bc::Module, fi: usize) -> Vec<bool> {
    let f = &m.funcs[fi];
    let n = f.n_num() as usize;
    let mut written = vec![false; n];
    let mut w = |r: u32| {
        if (r as usize) < n {
            written[r as usize] = true;
        }
    };
    for ins in &m.code[f.entry as usize..f.end as usize] {
        use Ins::*;
        match *ins {
            LoopForI { c, iv, .. } => {
                w(c);
                w(iv);
            }
            SetG { g, .. } if fi == 0 => w(g),
            SetG { .. } | StE1 { .. } | StE { .. } | StM { .. } | StR { .. } => {}
            Jmp { .. } | Loop { .. } | JzI { .. } | JnzI { .. } | BrI { .. } | BrF { .. } | BrU { .. } | BrS { .. } => {}
            ForTestKI { .. } | ForTestKF { .. } | Gosub { .. } | Return => {}
            // (builtins get the values of their arguments)
            Rt { f, d, .. } => {
                if let Some(t) = m.rtfns[f as usize].1
                    && d != bc::NONE
                    && t != bc::Ty::Str
                {
                    w(d);
                    if t == bc::Ty::F80 {
                        w(d + 1);
                    }
                }
            }
            // results that are strings or go to memory
            MovS { .. } | TakeS { .. } | GetGS { .. } | SetGS { .. } | AppGS { .. } | PutS { .. } | AppM { .. } | Concat { .. } | Chr { .. } => {}
            Left { .. } | Right { .. } | Mid { .. } | LdE1S { .. } | StE1S { .. } | AppE1S { .. } | LdES { .. } | StES { .. } => {}
            Dim { .. } | DimM { .. } | LdRS { .. } | StRS { .. } => {}
            Asc { d, .. } | Instr { d, .. } | BoundM { d, .. } => w(d),
            _ if light(m, ins) => {
                let mut first = true;
                ins.operands(&mut |o| {
                    if std::mem::take(&mut first) {
                        match o {
                            Opnd::N(r) => w(r),
                            Opnd::NRun(r, k) => (r..r + k).for_each(&mut w),
                            _ => {}
                        }
                    }
                });
                if let Some((false, d)) = ins.clone().dest_mut().map(|(s, d)| (s, *d)) {
                    w(d);
                }
            }
            _ => {
                for r in frame_regs(m, ins, n as u32, fi == 0) {
                    w(r);
                }
            }
        }
    }
    // Main-module registers SUBs can change are never constants.
    if fi == 0 {
        for g in main_shared(m) {
            w(g);
        }
    }
    written
}

/// Builtins native code runs itself or calls directly, without the VM: functions of
/// their numeric arguments, and the ones a program calls for every pixel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nat {
    AbsI,
    AbsF,
    SgnI,
    SgnF,
    IntF32,
    IntF64,
    Fix,
    Sqr,
    /// DOUBLE -> DOUBLE through this host function
    F(u32),
    Rnd,
    Rgb32,
    Rgba32,
    /// one component of a 32-bit color: its lowest bit
    Part(u32),
    /// PSET (0) or PRESET (1)
    Pset(i64),
    Point,
    MemGetP,
}

/// The [`Nat`] of builtin call `ins`, when its arguments have the types native code passes.
fn nat(m: &bc::Module, ins: &Ins) -> Option<Nat> {
    let Ins::Rt { f, d, args } = *ins else { return None };
    let (name, ret) = m.rtfns[f as usize];
    let args = &m.bargs[args as usize];
    let n = match name {
        "ABS.i64" => Nat::AbsI,
        "ABS.f32" | "ABS.f64" => Nat::AbsF,
        "SGN.i64" => Nat::SgnI,
        "SGN.f64" => Nat::SgnF,
        "INT.f32" => Nat::IntF32,
        "INT.f64" => Nat::IntF64,
        "FIX.f32" | "FIX.f64" => Nat::Fix,
        "SQR" => Nat::Sqr,
        "SIN" => Nat::F(H_SIN),
        "COS" => Nat::F(H_COS),
        "TAN" => Nat::F(H_TAN),
        "ATN" => Nat::F(H_ATN),
        "LOG" => Nat::F(H_LOG),
        "EXP" => Nat::F(H_EXP),
        "EXP.s" => Nat::F(H_EXPS),
        "RND" => Nat::Rnd,
        "func__rgb32" => Nat::Rgb32,
        "func__rgba32" => Nat::Rgba32,
        "func__red32" => Nat::Part(16),
        "func__green32" => Nat::Part(8),
        "func__blue32" => Nat::Part(0),
        "func__alpha32" => Nat::Part(24),
        "sub_pset" => Nat::Pset(0),
        "sub_preset" => Nat::Pset(1),
        "func_point" => Nat::Point,
        "_MEMGETP" => Nat::MemGetP,
        _ => return None,
    };
    let float = |t: bc::Ty| matches!(t, bc::Ty::F32 | bc::Ty::F64);
    let ints = |a: &[(u32, bc::Ty)], k: usize| a.len() == k && a.iter().all(|a| a.1.is_int());
    let ok = match n {
        Nat::AbsI | Nat::SgnI | Nat::Part(_) => ints(args, 1),
        Nat::AbsF | Nat::SgnF | Nat::IntF32 | Nat::IntF64 | Nat::Fix | Nat::Sqr | Nat::F(_) => args.len() == 1 && float(args[0].1),
        Nat::Rnd => args.is_empty(),
        Nat::Rgb32 => ints(args, 5),
        Nat::Rgba32 => ints(args, 4),
        Nat::Pset(_) => args.len() == 4 && args[..2].iter().all(|a| a.1.is_num()) && ints(&args[2..], 2),
        Nat::Point => args.len() == 3 && args[..2].iter().all(|a| float(a.1)) && ints(&args[2..], 1),
        Nat::MemGetP => ints(args, 3),
    };
    // the result goes to one register of its own kind
    let fret = matches!(n, Nat::AbsF | Nat::IntF32 | Nat::IntF64 | Nat::Fix | Nat::Sqr | Nat::F(_) | Nat::Rnd | Nat::Point);
    let ret_ok = match n {
        Nat::Pset(_) => d == bc::NONE,
        _ => d != bc::NONE && ret.is_some_and(|t| if fret { float(t) } else { t.is_int() }),
    };
    (ok && ret_ok).then_some(n)
}
/// The MIR type of a numeric memory value (None: strings and `_FLOAT`, which
/// the VM handles). `_UNSIGNED _INTEGER64` and `_OFFSET` are their 64 bits.
fn mem_ty(t: bc::MTy) -> Option<mir::MemTy> {
    use bc::MTy as T;
    use mir::MemTy as M;
    Some(match t {
        T::I8 => M::I8,
        T::U8 => M::U8,
        T::I16 => M::I16,
        T::U16 => M::U16,
        T::I32 => M::I32,
        T::U32 => M::U32,
        T::I64 | T::U64 | T::Ptr => M::I64,
        T::F32 => M::F32,
        T::F64 => M::F64,
        T::F80 | T::Str => return None,
    })
}

/// Is string operand `r` a register or a constant of the VM?
fn kept(r: u32) -> bool {
    r & bc::K != 0 || r & bc::M == 0
}

/// How often string register `r` of function `fi` is named, for every `r`.
fn str_mentions(m: &bc::Module, fi: usize) -> Vec<u32> {
    let f = &m.funcs[fi];
    let mut n = vec![0u32; f.n_str as usize];
    let mut one = |r: u32| {
        if let Some(c) = n.get_mut(r as usize) {
            *c += 1;
        }
    };
    // (the registers of the main module are the SHARED strings)
    let code = if fi == 0 { &m.code[..] } else { &m.code[f.entry as usize..f.end as usize] };
    for (pc, i) in code.iter().enumerate() {
        let own = fi != 0 || (pc as u32) < f.end && pc as u32 >= f.entry;
        let main = fi == 0;
        let place = |p: u32, one: &mut dyn FnMut(u32)| match m.places[p as usize] {
            bc::Place::S(r) if own => one(r),
            bc::Place::SG(g) if main => one(g),
            _ => {}
        };
        i.operands(&mut |o| match o {
            Opnd::S(r) if own => one(r),
            Opnd::SK(r) if own && kept(r) && r & bc::K == 0 => one(r),
            Opnd::SG(g) if main => one(g),
            Opnd::Rt(b, d) if own && m.rtfns[b as usize].1 == Some(bc::Ty::Str) => one(d),
            Opnd::BArgs(k) => {
                for &(r, t) in &m.bargs[k as usize] {
                    if t == bc::Ty::Str && r & (bc::K | bc::M) == 0 {
                        if r & bc::GS != 0 {
                            if main {
                                one(r & !bc::GS);
                            }
                        } else if own {
                            one(r);
                        }
                    }
                }
            }
            Opnd::Place(p) => place(p, &mut one),
            _ => {}
        });
        match *i {
            Ins::Call { f: g, desc } => {
                let c = &m.calls[desc as usize];
                for a in &c.args {
                    match *a {
                        bc::Arg::S(r) | bc::Arg::SMove(r) if own => one(r),
                        bc::Arg::Ref(p) => place(p, &mut one),
                        _ => {}
                    }
                }
                if let (true, Some(d), Some((bc::Slot::S(_), _))) = (own, c.dest, m.funcs[g as usize].ret) {
                    one(d);
                }
            }
            Ins::XCall { c } if own => {
                let c = &m.xcalls[c as usize];
                c.args.iter().zip(&c.tys).filter(|a| *a.1 == bc::XTy::Str).for_each(|a| one(*a.0));
                c.dest.iter().for_each(|&d| one(d));
            }
            _ => {}
        }
    }
    for p in f.params.iter().copied().chain(f.ret.map(|r| r.0)) {
        if let bc::Slot::S(r) = p {
            one(r);
        }
    }
    n
}

/// Compiled to native code (no VM callback).
fn light(m: &bc::Module, ins: &Ins) -> bool {
    use Ins::*;
    match ins {
        Shl { .. } | Shr { .. } | CmpU { .. } | BrU { .. } => true,
        // a string read from memory goes by its address
        LenS { .. } | AscAt { .. } => true,
        Rt { .. } => nat(m, ins).is_some(),
        Ldi { .. } | Ldk { .. } | Mov { .. } | GetG { .. } | SetG { .. } | IToF { .. } | Wrap { .. }
        | RoundF32 { .. } | AddI16 { .. } | AddI32 { .. } | AddI64 { .. } | SubI16 { .. } | SubI32 { .. }
        | SubI64 { .. } | MulI16 { .. } | MulI32 { .. } | MulI64 { .. } | IDiv { .. } | Mod { .. } | And { .. }
        | Or { .. } | Xor { .. } | AddF { .. } | SubF { .. } | MulF { .. }
        | PowF { .. } | CmpI { .. } | CmpF { .. } | Jmp { .. } | Loop { .. } | JzI { .. } | JnzI { .. }
        | BrI { .. } | BrF { .. }
        | LdE1 { .. } | StE1 { .. } | Gosub { .. } | Return => true,
        // _FLOAT through the jit_x* host functions (no register flush)
        MovX { .. } | XNeg { .. } | XBin { .. } | XCmp { .. } | XFromI { .. } | XFromF { .. } | XToF { .. } | XToI { .. } => true,
        // a BYREF parameter that refers to its argument, through `jit_ldr` / `jit_str`
        LdR { .. } | StR { .. } => true,
        // addressable memory (TYPE variables and arrays): numeric fields inline,
        // element addresses through `jit_aaddr1` / `jit_aaddr2`
        LdM { t, .. } | StM { t, .. } => mem_ty(*t).is_some(),
        PAddM { .. } => true,
        AAddrM { n, .. } => *n <= 2,
        LdE { n, .. } | StE { n, .. } => *n <= 2,
        Bound { .. } => true,
        // strings the VM keeps: a direct call (`Lower::string`), except for a string read
        // from memory, whose address the VM takes from a register
        Concat { a, b, .. } => kept(*a) && kept(*b),
        MovS { s, .. } | SetGS { s, .. } | StE1S { s, .. } | Asc { s, .. } => kept(*s),
        AppE1S { s, .. } => *s == bc::NONE || kept(*s),
        AppGS { a, b, .. } => kept(*a) && (*b == bc::NONE || kept(*b)),
        Left { s, .. } | Right { s, .. } | Mid { s, .. } => kept(*s),
        Instr { a, b, .. } => kept(*a) && kept(*b),
        TakeS { .. } | GetGS { .. } | Chr { .. } | LdE1S { .. } => true,
        // the emitter's FOR loop and accumulation shapes
        ForTestKI { .. } | ForTestKF { .. } => true,
        LoopForI { .. } | Acc { .. } => true,
        // float -> integer with qbr (CINT), wrapped: no error
        CvtFI { w, trunc: false, .. } => !matches!(w, W::U64),
        Un { .. } => true,
        // IEEE division; string compare through `jit_cmps` (no register flush)
        DivFI { .. } => true,
        // (a string read from memory goes by its address, see `Lower::str_arg`)
        CmpS { .. } | BrS { .. } => true,
        _ => false,
    }
}

/// Loop headers where native code would mostly call back into the VM
/// (string-heavy loops, calls of procedures `native` says no of): entering there is
/// slower than interpreting.
fn vm_bound_headers(m: &bc::Module, native: &[bool]) -> Vec<bool> {
    let mut v = vec![false; m.code.len()];
    for (pc, ins) in m.code.iter().enumerate() {
        let t = match *ins {
            Ins::Loop { t } => t,
            Ins::LoopForI { body, .. } => body,
            _ => continue,
        };
        if t as usize > pc {
            continue;
        }
        let body = &m.code[t as usize..=pc];
        let heavy = body.iter().filter(|i| !light(m, i) && !exits(i) && !matches!(i, Ins::Call { .. })).count();
        let calls = body.iter().filter(|i| matches!(i, Ins::Call { f, .. } if !native[*f as usize])).count();
        let lite = body.iter().filter(|i| light(m, i)).count();
        // Each VM callback costs about as much as interpreting several numeric instructions.
        if heavy * 4 + calls * 8 > lite {
            v[t as usize] = true;
        }
    }
    v
}

/// Straight-line VM instructions native code may hand to the VM one at a
/// time (`VmOp`): they only touch the current frame's banks and runtime
/// state, never frames, the GOSUB stack or the pc. Anything not listed
/// (including instructions added to the VM later) makes native code stop
/// and the VM continue at that pc.
fn vm_safe(ins: &Ins) -> bool {
    use Ins::*;
    matches!(
        ins,
        MovS { .. }
            | TakeS { .. }
            | GetGS { .. }
            | SetGS { .. }
            | AppGS { .. }
            | PutS { .. }
            | AppM { .. }
            | Concat { .. }
            | LenS { .. }
            | Chr { .. }
            | Asc { .. }
            | AscAt { .. }
            | Instr { .. }
            | Left { .. }
            | Right { .. }
            | Mid { .. }
            | CmpS { .. }
            | Dim { .. }
            | LdE { .. }
            | StE { .. }
            | LdES { .. }
            | StES { .. }
            | LdE1 { .. }
            | StE1 { .. }
            | LdE1S { .. }
            | StE1S { .. }
            | AppE1S { .. }
            | Bound { .. }
            | LdRS { .. }
            | StRS { .. }
            // addressable memory: strings, `_FLOAT` and `STRING * n` fields, copies of
            // TYPE values, more than two subscripts
            | LdM { .. }
            | StM { .. }
            | LdFs { .. }
            | StFs { .. }
            | CopyM { .. }
            | AAddrM { .. }
            | BoundM { .. }
            | Restore { .. }
            | Raise { .. }
            | Un { .. }
            | IToFU { .. }
            | CvtFI { .. }
            | ReadS { .. }
            | ReadN { .. }
            | Erase { .. }
            | EraseM { .. }
            | DimM { .. }
            | Call { .. }
            | XCall { .. }
            | Rt { .. }
    )
}

/// Control the VM owns: native code stops here and the VM continues at this pc.
fn exits(ins: &Ins) -> bool {
    use Ins::*;
    matches!(
        ins,
        Ret
            | End
            | OnError { .. }
            | Resume { .. }
    )
}

/// Jump targets inside the function (None for instructions without one).
fn targets(ins: &Ins) -> Vec<u32> {
    let mut v = Vec::new();
    ins.operands(&mut |o| {
        if let Opnd::T(t) = o {
            v.push(t)
        }
    });
    v
}

fn ends_block(ins: &Ins) -> bool {
    use Ins::*;
    exits(ins)
        || matches!(
            ins,
            Jmp { .. }
                | Loop { .. }
                | JzI { .. }
                | JnzI { .. }
                | BrI { .. }
                | BrF { .. }
                | BrU { .. }
                | BrS { .. }
                | ForTestKI { .. }
                | ForTestKF { .. }
                | LoopForI { .. }
                | Gosub { .. }
                | Return
        )
}

/// Numeric registers of the current frame an instruction may read or write
/// (for VmOp register flushing). `is_main`: module-level absolute operands
/// alias frame registers.
fn frame_regs(m: &bc::Module, ins: &Ins, n: u32, is_main: bool) -> Vec<u32> {
    let mut v = BTreeSet::new();
    let mut add = |r: u32| {
        if r < n {
            v.insert(r);
        }
    };
    // a _FLOAT value is a register pair
    let width = |t: bc::Ty| if t == bc::Ty::F80 { 2 } else { 1 };
    if let Ins::Call { f, desc } = ins {
        let c = &m.calls[*desc as usize];
        for a in &c.args {
            match *a {
                // (the next register too: the argument may be a _FLOAT pair)
                bc::Arg::N(r) => (r..r + 2).for_each(&mut add),
                bc::Arg::Ref(p) => match m.places[p as usize] {
                    bc::Place::N(r, t) => (r..r + width(t)).for_each(&mut add),
                    bc::Place::NG(g, _) if is_main => add(g),
                    bc::Place::E { i, n: k, .. } => (i..i + k).for_each(&mut add),
                    // (the register holds the reference, see `Slot::R`)
                    bc::Place::R(r, _) => add(r),
                    _ => {}
                },
                _ => {}
            }
        }
        if let (Some(d), Some((bc::Slot::N(_), t))) = (c.dest, m.funcs[*f as usize].ret) {
            (d..d + width(t)).for_each(&mut add);
        }
    }
    if let Ins::XCall { c } = ins {
        let c = &m.xcalls[*c as usize];
        let wide = |t: bc::XTy| if t == bc::XTy::F80 { 2 } else { 1 };
        for (&r, &t) in c.args.iter().zip(&c.tys) {
            if t != bc::XTy::Str {
                (r..r + wide(t)).for_each(&mut add);
            }
        }
        let ret = m.xfns[c.f as usize].ret;
        if let Some(d) = c.dest
            && ret != bc::XTy::Str
        {
            (d..d + wide(ret)).for_each(&mut add);
        }
    }
    ins.operands(&mut |o| match o {
        Opnd::Rt(b, d) => {
            if let Some(t) = m.rtfns[b as usize].1
                && t != bc::Ty::Str
            {
                (d..d + width(t)).for_each(&mut add)
            }
        }
        Opnd::N(r) => add(r),
        Opnd::NRun(r, k) => (r..r.saturating_add(k)).for_each(&mut add),
        Opnd::NG(g) if is_main => add(g),
        Opnd::BArgs(k) => {
            for &(r, t) in &m.bargs[k as usize] {
                if t != bc::Ty::Str {
                    (r..r + width(t)).for_each(&mut add)
                }
            }
        }
        Opnd::Place(p) => match m.places[p as usize] {
            bc::Place::N(r, t) => (r..r + width(t)).for_each(&mut add),
            bc::Place::NG(g, _) if is_main => add(g),
            bc::Place::E { i, n: k, .. } => (i..i + k).for_each(&mut add),
            bc::Place::R(r, _) => add(r),
            _ => {}
        },
        _ => {}
    });
    v.into_iter().collect()
}

/// Per-register class from the instructions that use it with a type.
fn classes(m: &bc::Module, f: &bc::Func) -> Vec<Class> {
    let n = f.n_num() as usize;
    let mut int = vec![false; n];
    let mut flt = vec![false; n];
    let code = &m.code[f.entry as usize..f.end as usize];
    let mark = |r: u32, v: &mut Vec<bool>| {
        if (r as usize) < n {
            v[r as usize] = true
        }
    };
    for ins in code {
        use Ins::*;
        let (iv, fv): (Vec<u32>, Vec<u32>) = match *ins {
            IToF { d, s } => (vec![s], vec![d]),
            Wrap { d, s, .. } => (vec![d, s], vec![]),
            RoundF32 { d, s } => (vec![], vec![d, s]),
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

 => (vec![d, a, b], vec![]),
            AddF { d, a, b } | SubF { d, a, b } | MulF { d, a, b } | PowF { d, a, b } | DivFI { d, a, b } => {
                (vec![], vec![d, a, b])
            }
            CmpI { d, a, b, .. } | CmpU { d, a, b, .. } | Shl { d, a, b, .. } | Shr { d, a, b, .. } => (vec![d, a, b], vec![]),
            CvtFI { d, s, .. } => (vec![d], vec![s]),
            IToFU { d, s } => (vec![s], vec![d]),
            LenS { d, .. } => (vec![d], vec![]),
            AscAt { d, i, .. } => (vec![d, i], vec![]),
            Rt { f, d, args } => {
                let (mut iv, mut fv) = (vec![], vec![]);
                let ret = m.rtfns[f as usize].1.filter(|_| d != bc::NONE).map(|t| (d, t));
                for &(r, t) in m.bargs[args as usize].iter().chain(&ret) {
                    match t {
                        bc::Ty::Str => {}
                        bc::Ty::F80 => iv.extend([r, r + 1]),
                        bc::Ty::F32 | bc::Ty::F64 => fv.push(r),
                        _ => iv.push(r),
                    }
                }
                (iv, fv)
            }
            CmpF { d, a, b, .. } => (vec![d], vec![a, b]),
            JzI { s, .. } | JnzI { s, .. } => (vec![s], vec![]),
            BrI { a, b, .. } | BrU { a, b, .. } => (vec![a, b], vec![]),
            BrF { a, b, .. } => (vec![], vec![a, b]),
            Un { op, d, s } => match op {
                bc::Un::NegI(_) | bc::Un::Not => (vec![d, s], vec![]),
                _ => (vec![], vec![d, s]),
            },
            // addresses are integers; a numeric field takes the class of its type
            LdM { t, d, p, .. } | StM { t, p, s: d, .. } => match mem_ty(t) {
                Some(mt) if mt.is_float() => (vec![p], vec![d]),
                Some(_) => (vec![d, p], vec![]),
                None => (vec![p], vec![]),
            },
            PAddM { d, p, o } => (vec![d, p, o], vec![]),
            // _FLOAT pairs are raw bits
            MovX { d, s } | XNeg { d, s } => (vec![d, d + 1, s, s + 1], vec![]),
            XBin { d, a, b, .. } => (vec![d, d + 1, a, a + 1, b, b + 1], vec![]),
            XCmp { d, a, b, .. } => (vec![d, a, a + 1, b, b + 1], vec![]),
            XFromI { d, s, .. } => (vec![d, d + 1, s], vec![]),
            XFromF { d, s } => (vec![d, d + 1], vec![s]),
            XToF { d, s, .. } => (vec![s, s + 1], vec![d]),
            XToI { d, s, .. } => (vec![d, s, s + 1], vec![]),
            AAddrM { d, a, i, n } => ([d, a].into_iter().chain(i..i + n).collect(), vec![]),
            _ => (vec![], vec![]),
        };
        for r in iv {
            mark(r, &mut int);
        }
        for r in fv {
            mark(r, &mut flt);
        }
    }
    // Registers only moved around take the class of what they meet.
    let mut cls: Vec<Option<Class>> = (0..n)
        .map(|r| match (int[r], flt[r]) {
            (_, false) if int[r] => Some(Class::Int),
            (false, true) => Some(Class::Float),
            (true, true) => Some(Class::Int), // conflicting: raw bits, bitcast at float uses
            _ => None,
        })
        .collect();
    for _ in 0..4 {
        for ins in code {
            if let Ins::Mov { d, s } = *ins {
                let (d, s) = (d as usize, s as usize);
                if d < n && s < n {
                    match (cls[d], cls[s]) {
                        (None, Some(c)) => cls[d] = Some(c),
                        (Some(c), None) => cls[s] = Some(c),
                        _ => {}
                    }
                }
            }
        }
    }
    cls.into_iter().map(|c| c.unwrap_or(Class::Int)).collect()
}

struct Lower<'a> {
    m: &'a bc::Module,
    fi: usize,
    cls: Vec<Class>,
    /// main module classes (types of global slots)
    gcls: &'a [Class],
    slots: Vec<Ty>,
    insts: Vec<Inst>,
    view_off: u32,
    strs: mir::StrLayout,
    plot: mir::PlotLayout,
    /// `_FLOAT` temporaries of this block that hold an integer: first register -> a
    /// copy of the integer (`PSET (x, y)` takes its coordinates this way)
    xints: std::collections::HashMap<u32, u32>,
    /// VM function -> MIR index of its native call version (None: VM calls it)
    natcall: &'a [Option<u32>],
    /// in a call version: the slot of array parameter 0 (see [`num_params`])
    arr_slots: Option<u32>,
    /// registers holding a constant (see [`constant_regs`])
    konst: Vec<bool>,
    /// see [`for_consts`]
    fors: std::collections::HashMap<u32, i64>,
    /// the current block of instructions
    block_start: u32,
    block_end: u32,
    /// see [`str_mentions`]
    s_named: Option<Vec<u32>>,
    /// register classes of every function (callees' parameters)
    all_cls: &'a [Vec<Class>],
    /// A broken assumption of the lowering (see [`Lower::fail`]): the module is not
    /// compiled and the VM runs everything, instead of the whole process aborting.
    fail: Option<String>,
}

fn ty_of(c: Class) -> Ty {
    match c {
        Class::Int => Ty::I64,
        Class::Float => Ty::F64,
    }
}

impl Lower<'_> {
    /// Records that `what` broke an assumption of the lowering (the first one wins).
    fn fail(&mut self, pc: u32, what: &str) {
        self.fail.get_or_insert_with(|| format!("pc {pc}: {what}"));
    }

    fn tmp(&mut self, c: Class) -> u32 {
        self.cls.push(c);
        self.slots.push(ty_of(c));
        (self.slots.len() - 1) as u32
    }

    fn is_main(&self) -> bool {
        self.fi == 0
    }

    /// Register `r` viewed as class `c` (bitcast into a temporary when it differs).
    fn get(&mut self, r: u32, c: Class) -> u32 {
        if self.konst.get(r as usize).copied().unwrap_or(false) {
            // A compile-time constant for Cranelift (folding, division by constants).
            let bits = self.m.funcs[self.fi].num_init[r as usize];
            let t = self.tmp(c);
            let imm = match c {
                Class::Int => Imm::I(bits as i64),
                Class::Float => Imm::F(f64::from_bits(bits)),
            };
            self.insts.push(Inst::Const { dst: t, imm });
            return t;
        }
        if self.cls[r as usize] == c {
            r
        } else {
            let t = self.tmp(c);
            self.insts.push(Inst::Bitcast { dst: t, src: r });
            t
        }
    }

    /// Destination of class `c` for register `r`; call `put` after writing it.
    fn dst(&mut self, r: u32, c: Class) -> u32 {
        if self.cls[r as usize] == c {
            r
        } else {
            self.tmp(c)
        }
    }

    fn put(&mut self, r: u32, d: u32) {
        if d != r {
            self.insts.push(Inst::Bitcast { dst: r, src: d });
        }
    }

    /// _FLOAT result of host `f` into the pair at d: the significand it
    /// returns, then the sign and exponent from jit_xhi.
    fn x_result(&mut self, d: u32, f: u32, args: Vec<u32>) {
        let dm = self.dst(d, Class::Int);
        self.insts.push(Inst::Host { f, args, dst: Some(dm) });
        self.put(d, dm);
        let de = self.dst(d + 1, Class::Int);
        self.insts.push(Inst::Host { f: H_XHI, args: vec![], dst: Some(de) });
        self.put(d + 1, de);
    }

    fn konst_i(&mut self, v: i64) -> u32 {
        let t = self.tmp(Class::Int);
        self.insts.push(Inst::Const { dst: t, imm: Imm::I(v) });
        t
    }

    fn konst_f(&mut self, v: f64) -> u32 {
        let t = self.tmp(Class::Float);
        self.insts.push(Inst::Const { dst: t, imm: Imm::F(v) });
        t
    }

    fn raw_const(&mut self, d: u32, bits: u64) {
        let imm = match self.cls[d as usize] {
            Class::Int => Imm::I(bits as i64),
            Class::Float => Imm::F(f64::from_bits(bits)),
        };
        self.insts.push(Inst::Const { dst: d, imm });
    }

    fn wrap(&mut self, d: u32, w: W) {
        let op = match w {
            W::W16 => MathOp::Wrap16,
            W::W32 => MathOp::Wrap32,
            W::W64 | W::U64 => return,
            // _BYTE and _UNSIGNED widths: keep the low bits, as `W::wrap`; _BYTE sign-extends ((v ^ 0x80) - 0x80)
            W::W8 | W::U8 | W::U16 | W::U32 => {
                let mask = self.konst_i(match w {
                    W::U16 => 0xFFFF,
                    W::U32 => 0xFFFF_FFFF,
                    _ => 0xFF,
                });
                self.insts.push(Inst::Bin { op: BinOp::And, dst: d, a: d, b: mask });
                if matches!(w, W::W8) {
                    let s = self.konst_i(0x80);
                    self.insts.push(Inst::Bin { op: BinOp::Xor, dst: d, a: d, b: s });
                    self.insts.push(Inst::Bin { op: BinOp::Sub, dst: d, a: d, b: s });
                }
                return;
            }
        };
        self.insts.push(Inst::Math { op, dst: d, src: d });
    }

    fn ibin(&mut self, op: BinOp, d: u32, a: u32, b: u32, w: W) {
        let (a, b) = (self.get(a, Class::Int), self.get(b, Class::Int));
        let dd = self.dst(d, Class::Int);
        self.int_op(op, dd, a, b, w);
        self.wrap(dd, w);
        self.put(d, dd);
    }

    /// `dst = a op b` on 64-bit slots holding values normalised to `w`.
    /// `\` and MOD of INTEGER/LONG values divide in 32 bits (the operands fit,
    /// and the 64-bit result the VM computes wraps to the same value).
    fn int_op(&mut self, op: BinOp, dst: u32, a: u32, b: u32, w: W) {
        let op = match op {
            BinOp::IDiv if w == W::U64 => BinOp::UDiv,
            BinOp::Mod if w == W::U64 => BinOp::UMod,
            op => op,
        };
        // (`_UNSIGNED LONG` values are not negative in their 64 bits: those divide as they are)
        if matches!(op, BinOp::IDiv | BinOp::Mod) && !matches!(w, W::W64 | W::U32) {
            let n = |lw: &mut Self| {
                lw.cls.push(Class::Int);
                lw.slots.push(Ty::I32);
                (lw.slots.len() - 1) as u32
            };
            let (x, y, r) = (n(self), n(self), n(self));
            self.insts.push(Inst::Conv { dst: x, src: a });
            self.insts.push(Inst::Conv { dst: y, src: b });
            self.insts.push(Inst::Bin { op, dst: r, a: x, b: y });
            self.insts.push(Inst::Conv { dst, src: r });
        } else {
            self.insts.push(Inst::Bin { op, dst, a, b });
        }
    }

    fn fbin(&mut self, op: BinOp, d: u32, a: u32, b: u32) {
        let (a, b) = (self.get(a, Class::Float), self.get(b, Class::Float));
        let dd = self.dst(d, Class::Float);
        self.insts.push(Inst::Bin { op, dst: dd, a, b });
        self.put(d, dd);
    }

    /// Condition register (int, non-zero = true) for `a c b`.
    fn cmp(&mut self, c: Cmp, a: u32, b: u32, cls: Class) -> u32 {
        self.cmp_as(cc(c), a, b, cls)
    }

    fn cmp_as(&mut self, cc: Cc, a: u32, b: u32, cls: Class) -> u32 {
        let (a, b) = (self.get(a, cls), self.get(b, cls));
        let t = self.tmp(Class::Int);
        self.insts.push(Inst::Cmp { cc, dst: t, a, b });
        t
    }

    fn math(&mut self, op: MathOp, s: u32) -> u32 {
        let t = self.tmp(self.cls[s as usize]);
        self.insts.push(Inst::Math { op, dst: t, src: s });
        t
    }

    fn bin(&mut self, op: BinOp, a: u32, b: u32) -> u32 {
        let t = self.tmp(self.cls[a as usize]);
        self.insts.push(Inst::Bin { op, dst: t, a, b });
        t
    }

    /// Result `v` of an instruction into register `d`.
    fn give(&mut self, d: u32, v: u32) {
        if self.cls[d as usize] == self.cls[v as usize] {
            self.insts.push(Inst::Mov { dst: d, src: v });
        } else {
            self.insts.push(Inst::Bitcast { dst: d, src: v });
        }
    }

    /// Host call with an integer result.
    fn host(&mut self, f: u32, args: Vec<u32>) -> u32 {
        let t = self.tmp(Class::Int);
        self.insts.push(Inst::Host { f, args, dst: Some(t) });
        t
    }

    /// A string operand for a host function: the operand, and the address of the
    /// string when it is read from memory (the register holding it is not in the
    /// VM's window).
    fn str_arg(&mut self, r: u32) -> [u32; 2] {
        let a = if r & bc::K == 0 && r & bc::M != 0 { self.get(r & !bc::M, Class::Int) } else { self.konst_i(0) };
        [self.konst_i(i64::from(r)), a]
    }

    /// String operand `r` as an entry of `ctx.strs`, when it is a string register.
    fn str_reg(&self, r: u32) -> Option<(u32, u32)> {
        if r & (bc::K | bc::M) != 0 {
            None
        } else if r & bc::GS != 0 {
            Some((1, r & !bc::GS))
        } else {
            Some((0, r))
        }
    }

    /// An instruction on strings the VM keeps (see `light`), as a call of its host function.
    fn string(&mut self, pc: u32, ins: &Ins) {
        use Ins::*;
        if self.elem_for_compare(pc) {
            return; // (the next instruction reads the element where it is)
        }
        self.insts.push(Inst::At { pc });
        let int = Class::Int;
        let k = |lw: &mut Self, r: u32| lw.konst_i(i64::from(r));
        let (f, args, dst) = match *ins {
            Concat { d, a, b } => (H_CONCAT, vec![k(self, d), k(self, a), k(self, b)], None),
            MovS { d, s } => (H_MOVS, vec![k(self, d), k(self, s)], None),
            GetGS { d, g } => (H_MOVS, vec![k(self, d), k(self, g | bc::GS)], None),
            TakeS { d, s } => (H_TAKES, vec![k(self, d), k(self, s)], None),
            SetGS { g, s } => (H_SETGS, vec![k(self, g), k(self, s)], None),
            AppGS { g, a, b } => (H_APPGS, vec![k(self, g), k(self, a), k(self, b)], None),
            Chr { d, s } => (H_CHR, vec![k(self, d), self.get(s, int)], None),
            Left { d, s, n } => (H_MIDS, vec![k(self, d), k(self, s), self.konst_i(1), self.get(n, int)], None),
            Right { d, s, n } => (H_RIGHTS, vec![k(self, d), k(self, s), self.get(n, int)], None),
            Mid { d, s, start, n } => {
                let n = if n == bc::NONE { self.konst_i(i64::MAX) } else { self.get(n, int) };
                (H_MIDS, vec![k(self, d), k(self, s), self.get(start, int), n], None)
            }
            LdE1S { d, a, i } => (H_LDE1S, vec![k(self, d), k(self, a), self.get(i, int)], None),
            StE1S { a, i, s } => (H_STE1S, vec![k(self, a), self.get(i, int), k(self, s)], None),
            AppE1S { a, i, s } => (H_APPE1S, vec![k(self, a), self.get(i, int), k(self, s)], None),
            Asc { d, s } => (H_ASC, vec![k(self, s)], Some(d)),
            Instr { d, start, a, b, rev } => {
                let passed = start != bc::NONE;
                let start = if passed { self.get(start, int) } else { self.konst_i(1) };
                let how = i64::from(passed) | i64::from(rev) << 1;
                (H_INSTR, vec![start, k(self, a), k(self, b), self.konst_i(how)], Some(d))
            }
            _ => return self.fail(pc, "string instruction"),
        };
        let dd = dst.map(|d| self.dst(d, int));
        self.insts.push(Inst::Host { f, args, dst: dd });
        if let (Some(d), Some(dd)) = (dst, dd) {
            self.put(d, dd);
        }
    }

    /// Is the instruction at `pc` the load of a string array element that only the
    /// comparison after it looks at? That one then compares with the element itself, without
    /// the copy.
    fn elem_for_compare(&mut self, pc: u32) -> bool {
        let Ins::LdE1S { d, .. } = self.m.code[pc as usize] else { return false };
        let (Some(Ins::BrS { a, b, .. } | Ins::CmpS { a, b, .. }), false) = (self.m.code.get(pc as usize + 1), pc + 1 >= self.block_end) else {
            return false;
        };
        (d == *a) != (d == *b) && self.named_twice(d)
    }

    /// Is string register `r` written by one instruction and read by one?
    fn named_twice(&mut self, r: u32) -> bool {
        let (m, fi) = (self.m, self.fi);
        self.s_named.get_or_insert_with(|| str_mentions(m, fi)).get(r as usize) == Some(&2)
    }

    /// `SWAP a(i), a(j)` of two elements of a string array at `pc`: the array operand and
    /// the registers of the subscripts.
    fn elem_swap(&mut self, pc: u32) -> Option<(u32, u32, u32)> {
        if pc + 3 >= self.block_end {
            return None;
        }
        let at = |k: u32| self.m.code[(pc + k) as usize];
        let (Ins::LdE1S { d: x, a, i }, Ins::LdE1S { d: y, a: a1, i: j }) = (at(0), at(1)) else { return None };
        let (Ins::StE1S { a: a2, i: i2, s: s0 }, Ins::StE1S { a: a3, i: j2, s: s1 }) = (at(2), at(3)) else { return None };
        let same = [a1, a2, a3] == [a; 3] && (i2, j2, s0, s1) == (i, j, y, x) && x != y;
        (same && self.named_twice(x) && self.named_twice(y)).then_some((a, i, j))
    }

    /// The register with argument `(r, t)` of a builtin as an integer, when it is one.
    fn whole_arg(&mut self, (r, t): (u32, bc::Ty)) -> Option<u32> {
        match t {
            bc::Ty::F32 | bc::Ty::F64 => None,
            bc::Ty::F80 => self.xints.get(&r).copied(),
            _ => Some(self.get(r, Class::Int)),
        }
    }

    /// Argument `(r, t)` of a builtin as a DOUBLE.
    fn arg_f(&mut self, (r, t): (u32, bc::Ty)) -> u32 {
        match t {
            bc::Ty::F32 | bc::Ty::F64 => self.get(r, Class::Float),
            bc::Ty::F80 => {
                if let Some(&i) = self.xints.get(&r) {
                    let d = self.tmp(Class::Float);
                    self.insts.push(Inst::Conv { dst: d, src: i });
                    return d;
                }
                let zero = self.konst_i(0);
                let args = vec![self.get(r, Class::Int), self.get(r + 1, Class::Int), zero];
                let v = self.host(H_XTOF, args);
                let d = self.tmp(Class::Float);
                self.insts.push(Inst::Bitcast { dst: d, src: v });
                d
            }
            _ => {
                let s = self.get(r, Class::Int);
                let d = self.tmp(Class::Float);
                self.insts.push(Inst::Conv { dst: d, src: s });
                d
            }
        }
    }

    /// A DOUBLE as its bits.
    fn bits(&mut self, v: u32) -> u32 {
        let t = self.tmp(Class::Int);
        self.insts.push(Inst::Bitcast { dst: t, src: v });
        t
    }

    /// `0xAARRGGBB` of components that are 0..=255 each.
    fn rgba(&mut self, r: u32, g: u32, b: u32, a: u32) -> u32 {
        let mut v = b;
        for (c, sh) in [(g, 8), (r, 16), (a, 24)] {
            let k = self.konst_i(sh);
            let c = self.bin(BinOp::Shl, c, k);
            v = self.bin(BinOp::Or, v, c);
        }
        v
    }

    /// Builtin call `n` at `pc` (see [`Nat`]).
    fn nat_call(&mut self, pc: u32, n: Nat, d: u32, args: &[(u32, bc::Ty)]) {
        self.insts.push(Inst::At { pc });
        let v = match n {
            Nat::AbsI => {
                let x = self.get(args[0].0, Class::Int);
                let k = self.konst_i(63);
                let s = self.bin(BinOp::Shr, x, k);
                let y = self.bin(BinOp::Xor, x, s);
                self.bin(BinOp::Sub, y, s)
            }
            Nat::SgnI | Nat::SgnF => {
                let c = if n == Nat::SgnI { Class::Int } else { Class::Float };
                let zero = if n == Nat::SgnI { self.konst_i(0) } else { self.konst_f(0.0) };
                let (lt, gt) = (self.cmp(Cmp::Lt, args[0].0, zero, c), self.cmp(Cmp::Gt, args[0].0, zero, c));
                // (a comparison gives -1 or 0)
                self.bin(BinOp::Sub, lt, gt)
            }
            Nat::AbsF | Nat::IntF32 | Nat::IntF64 | Nat::Fix | Nat::Sqr => {
                let mut x = self.get(args[0].0, Class::Float);
                let op = match n {
                    Nat::AbsF => MathOp::Abs,
                    Nat::Fix => MathOp::Trunc,
                    Nat::Sqr => MathOp::Sqrt,
                    _ => MathOp::Floor,
                };
                if n == Nat::IntF32 {
                    x = self.math(MathOp::RoundF32, x);
                }
                if n == Nat::Sqr {
                    let zero = self.konst_f(0.0);
                    let cond = self.cmp(Cmp::Lt, x, zero, Class::Float);
                    self.insts.push(Inst::Trap { cond, code: qb_runtime::error::code::ILLEGAL_FUNCTION_CALL });
                }
                self.math(op, x)
            }
            Nat::F(h) => {
                let x = self.get(args[0].0, Class::Int);
                self.host(h, vec![x])
            }
            Nat::Rnd => self.host(H_RND, vec![]),
            Nat::Rgb32 => {
                // overloads by argument count: (i) (i, a) (r, g, b) (r, g, b, a)
                let count = args[4].0 as usize;
                let count = self.konst[count].then(|| self.m.funcs[self.fi].num_init[count]);
                let mut c = [0; 4];
                for (c, a) in c.iter_mut().zip(args) {
                    let x = self.get(a.0, Class::Int);
                    *c = self.math(MathOp::Clamp255, x);
                }
                let full = self.konst_i(255);
                match count {
                    Some(1) => self.rgba(c[0], c[0], c[0], full),
                    Some(2) => self.rgba(c[0], c[0], c[0], c[1]),
                    Some(3) => self.rgba(c[0], c[1], c[2], full),
                    Some(4) => self.rgba(c[0], c[1], c[2], c[3]),
                    _ => {
                        let a = args.iter().map(|a| self.get(a.0, Class::Int)).collect();
                        self.host(H_RGB32, a)
                    }
                }
            }
            Nat::Rgba32 => {
                let mut c = [0; 4];
                for (c, a) in c.iter_mut().zip(args) {
                    let x = self.get(a.0, Class::Int);
                    *c = self.math(MathOp::Clamp255, x);
                }
                self.rgba(c[0], c[1], c[2], c[3])
            }
            Nat::Part(sh) => {
                let x = self.get(args[0].0, Class::Int);
                let (k, m) = (self.konst_i(i64::from(sh)), self.konst_i(255));
                let x = self.bin(BinOp::UShr, x, k);
                self.bin(BinOp::And, x, m)
            }
            Nat::Pset(preset) => {
                let at = [args[0], args[1]].map(|a| self.whole_arg(a));
                let (x, y) = (self.arg_f(args[0]), self.arg_f(args[1]));
                let (xb, yb) = (self.bits(x), self.bits(y));
                let (c, p) = (self.get(args[2].0, Class::Int), self.get(args[3].0, Class::Int));
                let k = self.konst_i(preset);
                let a = vec![k, xb, yb, c, p];
                let passed = args[3].0 as usize;
                // with a color and without STEP
                if self.konst[passed] && self.m.funcs[self.fi].num_init[passed] == 2 {
                    let (x, y) = (at[0].unwrap_or(x), at[1].unwrap_or(y));
                    self.insts.push(Inst::Plot { x, y, color: c, layout: self.plot, slow: H_PSET, args: a });
                } else {
                    self.insts.push(Inst::Host { f: H_PSET, args: a, dst: None });
                }
                return;
            }
            Nat::Point => {
                let (x, y, p) = (self.get(args[0].0, Class::Int), self.get(args[1].0, Class::Int), self.get(args[2].0, Class::Int));
                self.host(H_POINT, vec![x, y, p])
            }
            Nat::MemGetP => {
                let [m, o, n] = [0, 1, 2].map(|k| self.get(args[k].0, Class::Int));
                let dst = self.tmp(Class::Int);
                self.insts.push(Inst::MemAt { dst, m, o, n, slow: H_MEMGETP });
                dst
            }
        };
        self.give(d, v);
    }

    /// FOR exit condition: step < 0 ? v < lim : v > lim
    fn for_exit(&mut self, v: u32, lim: u32, step: u32, cls: Class) -> u32 {
        let up = self.fors.get(&step).map(|s| *s >= 0);
        let lim = self.for_const(lim);
        if let Some(up) = up {
            return self.cmp(if up { Cmp::Gt } else { Cmp::Lt }, v, lim, cls);
        }
        let zero = match cls {
            Class::Int => self.konst_i(0),
            Class::Float => self.konst_f(0.0),
        };
        // A select (a conditional move) rather than masks: the sign of STEP does not
        // change in the loop, so Cranelift can take its test out of the loop.
        let neg = self.cmp(Cmp::Lt, step, zero, cls);
        let below = self.cmp(Cmp::Lt, v, lim, cls);
        let above = self.cmp(Cmp::Gt, v, lim, cls);
        let r = self.tmp(Class::Int);
        self.insts.push(Inst::Select { dst: r, cond: neg, a: below, b: above });
        r
    }

    /// The limit or STEP of a FOR loop in `r`, as a constant when it is one.
    fn for_const(&mut self, r: u32) -> u32 {
        match self.fors.get(&r) {
            Some(&v) => self.konst_i(v),
            None => r,
        }
    }

    /// [`Lower::for_exit`] of an INTEGER or LONG counter, whose 64-bit counter and
    /// limit are both near the 32-bit range so `v - lim` cannot overflow: with
    /// `s` = -1 for a negative STEP and 0 otherwise, the loop is done when
    /// `(v - lim) XOR s > s`. `s` does not change in the loop, which leaves a
    /// subtract, an XOR and a compare per iteration.
    fn for_exit_narrow(&mut self, v: u32, lim: u32, step: u32) -> u32 {
        if self.fors.contains_key(&step) {
            return self.for_exit(v, lim, step, Class::Int);
        }
        let lim = self.for_const(lim);
        let zero = self.konst_i(0);
        let s = self.cmp(Cmp::Lt, step, zero, Class::Int);
        let (v, lim) = (self.get(v, Class::Int), self.get(lim, Class::Int));
        let d = self.tmp(Class::Int);
        self.insts.push(Inst::Bin { op: BinOp::Sub, dst: d, a: v, b: lim });
        let x = self.tmp(Class::Int);
        self.insts.push(Inst::Bin { op: BinOp::Xor, dst: x, a: d, b: s });
        let r = self.tmp(Class::Int);
        self.insts.push(Inst::Cmp { cc: cc(Cmp::Gt), dst: r, a: x, b: s });
        r
    }

    /// `a c b` on strings of the current frame (operands may be constants): -1 / 0.
    fn cmps(&mut self, c: Cmp, a: u32, b: u32) -> u32 {
        let code = self.konst_i(cmp_code(c));
        let ([x, xa], [y, ya]) = (self.str_arg(a), self.str_arg(b));
        self.host(H_CMPS, vec![code, x, xa, y, ya])
    }

    /// The same for the comparison at `pc`.
    fn cmps_at(&mut self, pc: u32, c: Cmp, a: u32, b: u32) -> u32 {
        if pc == self.block_start || !self.elem_for_compare(pc - 1) {
            return self.cmps(c, a, b);
        }
        let Ins::LdE1S { d, a: arr, i } = self.m.code[pc as usize - 1] else { return self.cmps(c, a, b) };
        // the element is the left operand
        let (c, s) = if d == a { (c, b) } else { (cmp_of([0, 1, 4, 5, 2, 3][cmp_code(c) as usize]), a) };
        self.insts.push(Inst::At { pc: pc - 1 });
        let (code, arr, i) = (self.konst_i(cmp_code(c)), self.konst_i(i64::from(arr)), self.get(i, Class::Int));
        let [s, sa] = self.str_arg(s);
        self.host(H_CMPES, vec![code, arr, i, s, sa])
    }

    /// CALL of a numeric-only function: arguments copied into the callee
    /// frame (BYREF copied back after a normal return), like `Vm::call`/`ret`.
    fn native_call(&mut self, pc: u32, f: u32, desc: u32) {
        let callee = &self.m.funcs[f as usize];
        let ccls = &self.all_cls[f as usize];
        let cd = &self.m.calls[desc as usize];
        let mut args = Vec::new();
        let mut back = Vec::new();
        let mut after = Vec::new();
        for (a, slot) in cd.args.iter().zip(&callee.params) {
            let ps = match *slot {
                bc::Slot::N(ps) => ps,
                bc::Slot::A(_) => {
                    let bc::Arg::Ref(p) = *a else { return self.fail(pc, "array argument of a native call") };
                    let bc::Place::A(a) = self.m.places[p as usize] else { return self.fail(pc, "array argument of a native call") };
                    args.push(match self.array(a) {
                        (mir::TABLE_PARAM, slot) => mir::Arg::Val(slot),
                        (table, index) => mir::Arg::Arr { table, index, view_off: self.view_off },
                    });
                    continue;
                }
                bc::Slot::R(_) => {
                    // a reference to SHARED variable g is the number g (`vm.rs` REF_TABLE);
                    // main keeps g in a register: it goes to memory for the call, and back
                    let g = match *a {
                        bc::Arg::Ref(p) => match self.m.places[p as usize] {
                            bc::Place::NG(g, _) => Some(g),
                            // (main's own registers are the module-level variables)
                            bc::Place::N(r, _) if self.is_main() => Some(r),
                            _ => None,
                        },
                        _ => None,
                    };
                    // `call_args_native` let only these through
                    let Some(g) = g else { return self.fail(pc, "BYREF argument of a native call") };
                    if self.is_main() {
                        self.insts.push(Inst::GStore { slot: g, src: g });
                        after.push(Inst::GLoad { dst: g, slot: g });
                    }
                    args.push(mir::Arg::Val(self.konst_i(i64::from(g))));
                    continue;
                }
                _ => return self.fail(pc, "parameter of a native callee"),
            };
            let pc_cls = ccls[ps as usize];
            match *a {
                bc::Arg::N(r) => args.push(mir::Arg::Val(self.get(r, pc_cls))),
                bc::Arg::Ref(p) => match self.m.places[p as usize] {
                    bc::Place::N(r, _) => {
                        args.push(mir::Arg::Val(self.get(r, pc_cls)));
                        let d = self.dst(r, pc_cls);
                        back.push((ps, d));
                        if d != r {
                            after.push(Inst::Bitcast { dst: r, src: d });
                        }
                    }
                    bc::Place::NG(g, _) if self.is_main() => {
                        args.push(mir::Arg::Val(self.get(g, pc_cls)));
                        let d = self.dst(g, pc_cls);
                        back.push((ps, d));
                        if d != g {
                            after.push(Inst::Bitcast { dst: g, src: d });
                        }
                    }
                    bc::Place::NG(g, _) => {
                        let gc = self.global(g);
                        let t = self.tmp(gc);
                        self.insts.push(Inst::GLoad { dst: t, slot: g });
                        args.push(mir::Arg::Val(self.get(t, pc_cls)));
                        let d = self.tmp(pc_cls);
                        back.push((ps, d));
                        let v = self.get(d, gc);
                        // `get` emitted its bitcast now; it must run after the call.
                        if v != d
                            && let Some(bc_inst) = self.insts.pop()
                        {
                            after.push(bc_inst);
                        }
                        after.push(Inst::GStore { slot: g, src: v });
                    }
                    _ => return self.fail(pc, "argument of a native call"),
                },
                _ => return self.fail(pc, "argument of a native call"),
            }
        }
        let dst = match (cd.dest, callee.ret) {
            (Some(d), Some((bc::Slot::N(r), _))) => {
                let c = ccls[r as usize];
                let dd = self.dst(d, c);
                if dd != d {
                    after.push(Inst::Bitcast { dst: d, src: dd });
                }
                Some(dd)
            }
            _ => None,
        };
        let Some(func) = self.natcall[f as usize] else { return self.fail(pc, "callee has no native version") };
        self.insts.push(Inst::Call { func, args, dst, pc, back });
        self.insts.extend(after);
    }

    /// Where native code finds array operand `a`: table and index of an `Inst::VAElem`.
    fn array(&self, a: u32) -> (u32, u32) {
        match (a & bc::G != 0, self.arr_slots) {
            (true, _) => (1, a & !bc::G),
            (false, Some(first)) => (mir::TABLE_PARAM, first + a),
            (false, None) => (0, a),
        }
    }

    /// Element type of numeric array operand `a` (None for string arrays).
    fn elem_ty(&self, a: u32) -> Option<mir::MemTy> {
        let (f, k) = if a & bc::G != 0 { (0, a & !bc::G) } else { (self.fi, a) };
        mem_ty(*self.m.funcs[f].arr_tys.get(k as usize)?)
    }

    fn global(&mut self, g: u32) -> Class {
        self.gcls.get(g as usize).copied().unwrap_or(Class::Int)
    }

    /// One straight-line instruction at `pc`.
    fn inst(&mut self, pc: u32, ins: &Ins) {
        self.inst_code(pc, ins);
        if !self.xints.is_empty() && !matches!(ins, Ins::XFromI { .. }) {
            if light(self.m, ins) {
                // (any mention counts as a write, except as an argument of a builtin)
                let x = &mut self.xints;
                ins.operands(&mut |o| {
                    if let Opnd::N(r) | Opnd::NRun(r, _) | Opnd::Rt(_, r) = o {
                        x.remove(&r);
                        x.remove(&r.wrapping_sub(1));
                    }
                });
            } else {
                self.xints.clear();
            }
        }
    }

    fn inst_code(&mut self, pc: u32, ins: &Ins) {
        use Ins::*;
        match *ins {
            Shl { d, a, b, w } | Shr { d, a, b, w } => {
                let (x, y) = (self.get(a, Class::Int), self.get(b, Class::Int));
                // the count modulo the width
                let m = self.konst_i(i64::from(w.bits() - 1));
                let k = self.bin(BinOp::And, y, m);
                let op = match ins {
                    Shl { .. } => BinOp::Shl,
                    _ if w == W::U64 => BinOp::UShr,
                    _ => BinOp::Shr,
                };
                let t = self.bin(op, x, k);
                self.wrap(t, w);
                self.give(d, t);
            }
            CmpU { c, d, a, b } => {
                let t = self.cmp_as(ucc(c), a, b, Class::Int);
                self.give(d, t);
            }
            LenS { d, s } => {
                let t = if let Some((table, index)) = self.str_reg(s) {
                    let t = self.tmp(Class::Int);
                    self.insts.push(Inst::SLen { dst: t, table, index, layout: self.strs });
                    t
                } else if s & bc::K != 0 {
                    self.konst_i(self.m.kstr[(s & !bc::K) as usize].len() as i64)
                } else {
                    let a = self.str_arg(s).to_vec();
                    self.host(H_SLEN, a)
                };
                self.give(d, t);
            }
            AscAt { d, s, i } => {
                self.insts.push(Inst::At { pc });
                let idx = self.get(i, Class::Int);
                let t = if let Some((table, index)) = self.str_reg(s) {
                    let t = self.tmp(Class::Int);
                    self.insts.push(Inst::SByte { dst: t, table, index, layout: self.strs, idx });
                    t
                } else {
                    let [r, a] = self.str_arg(s);
                    self.host(H_SBYTE, vec![r, a, idx])
                };
                self.give(d, t);
            }
            Rt { d, args, .. } if let Some(n) = nat(self.m, ins) => {
                let m = self.m;
                self.nat_call(pc, n, d, &m.bargs[args as usize]);
            }
            // an integer as a _FLOAT: its magnitude shifted up to the top bit
            XFromI { d, s, u: false } => {
                let s = self.get(s, Class::Int);
                let i = self.tmp(Class::Int);
                self.insts.push(Inst::Mov { dst: i, src: s });
                let zero = self.konst_i(0);
                let neg = self.cmp(Cmp::Lt, i, zero, Class::Int);
                let x = self.bin(BinOp::Xor, i, neg);
                let mag = self.bin(BinOp::Sub, x, neg);
                let lz = self.math(MathOp::Clz, mag);
                let (k63, top, sign) = (self.konst_i(63), self.konst_i(16383 + 63), self.konst_i(0x8000));
                let k = self.bin(BinOp::And, lz, k63);
                let mant = self.bin(BinOp::Shl, mag, k);
                let e = self.bin(BinOp::Sub, top, lz);
                let sg = self.bin(BinOp::And, neg, sign);
                let se = self.bin(BinOp::Or, e, sg);
                let hi = self.tmp(Class::Int);
                self.insts.push(Inst::Select { dst: hi, cond: i, a: se, b: zero });
                self.give(d, mant);
                self.give(d + 1, hi);
                for r in [d.wrapping_sub(1), d + 1] {
                    self.xints.remove(&r);
                }
                self.xints.insert(d, i);
            }
            // the integer itself is still there
            XToF { d, s, f32: false } if let Some(&i) = self.xints.get(&s) => {
                let t = self.tmp(Class::Float);
                self.insts.push(Inst::Conv { dst: t, src: i });
                self.give(d, t);
            }
            Ldi { d, v } => self.raw_const(d, v as i64 as u64),
            Ldk { d, k } => self.raw_const(d, self.m.nconst[k as usize]),
            Mov { d, s } if self.konst[s as usize] => {
                let v = self.get(s, self.cls[d as usize]);
                self.insts.push(Inst::Mov { dst: d, src: v });
            }
            Mov { d, s } => {
                if self.cls[d as usize] == self.cls[s as usize] {
                    self.insts.push(Inst::Mov { dst: d, src: s })
                } else {
                    self.insts.push(Inst::Bitcast { dst: d, src: s })
                }
            }
            GetG { d, g } => {
                if self.is_main() {
                    self.inst(pc, &Mov { d, s: g });
                } else {
                    let gc = self.global(g);
                    let t = self.dst(d, gc);
                    self.insts.push(Inst::GLoad { dst: t, slot: g });
                    if self.cls[d as usize] != gc {
                        self.insts.push(Inst::Bitcast { dst: d, src: t });
                    }
                }
            }
            SetG { g, s } => {
                if self.is_main() {
                    self.inst(pc, &Mov { d: g, s });
                } else {
                    let gc = self.global(g);
                    let v = self.get(s, gc);
                    self.insts.push(Inst::GStore { slot: g, src: v });
                }
            }
            IToF { d, s } => {
                let s = self.get(s, Class::Int);
                let dd = self.dst(d, Class::Float);
                self.insts.push(Inst::Conv { dst: dd, src: s });
                self.put(d, dd);
            }
            Wrap { d, s, w } => {
                let s = self.get(s, Class::Int);
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Mov { dst: dd, src: s });
                self.wrap(dd, w);
                self.put(d, dd);
            }
            RoundF32 { d, s } => {
                let s = self.get(s, Class::Float);
                let dd = self.dst(d, Class::Float);
                self.insts.push(Inst::Math { op: MathOp::RoundF32, dst: dd, src: s });
                self.put(d, dd);
            }
            AddI16 { d, a, b } => self.ibin(BinOp::Add, d, a, b, W::W16),
            AddI32 { d, a, b } => self.ibin(BinOp::Add, d, a, b, W::W32),
            AddI64 { d, a, b } => self.ibin(BinOp::Add, d, a, b, W::W64),
            SubI16 { d, a, b } => self.ibin(BinOp::Sub, d, a, b, W::W16),
            SubI32 { d, a, b } => self.ibin(BinOp::Sub, d, a, b, W::W32),
            SubI64 { d, a, b } => self.ibin(BinOp::Sub, d, a, b, W::W64),
            MulI16 { d, a, b } => self.ibin(BinOp::Mul, d, a, b, W::W16),
            MulI32 { d, a, b } => self.ibin(BinOp::Mul, d, a, b, W::W32),
            MulI64 { d, a, b } => self.ibin(BinOp::Mul, d, a, b, W::W64),
            IDiv { d, a, b, w } => {
                self.insts.push(Inst::At { pc });
                self.ibin(BinOp::IDiv, d, a, b, w)
            }
            Mod { d, a, b, w } => {
                self.insts.push(Inst::At { pc });
                self.ibin(BinOp::Mod, d, a, b, w)
            }
            Acc { op, d, a, b, wi, wo } => {
                let bop = match op {
                    bc::AccOp::Mul => BinOp::Mul,
                    bc::AccOp::IDiv => BinOp::IDiv,
                    bc::AccOp::Mod => BinOp::Mod,
                    bc::AccOp::And => BinOp::And,
                    bc::AccOp::Or => BinOp::Or,
                    bc::AccOp::Xor => BinOp::Xor,
                };
                if matches!(op, bc::AccOp::IDiv | bc::AccOp::Mod) {
                    self.insts.push(Inst::At { pc });
                }
                let (x, y) = (self.get(a, Class::Int), self.get(b, Class::Int));
                let t = self.tmp(Class::Int);
                self.int_op(bop, t, x, y, wi);
                self.wrap(t, wi);
                let acc = self.get(d, Class::Int);
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Bin { op: BinOp::Add, dst: dd, a: acc, b: t });
                self.wrap(dd, wo);
                self.put(d, dd);
            }
            // (toward 0, or to 64 bits without a sign: the VM's, see `light`)
            CvtFI { d, s, w, .. } if light(self.m, ins) => {
                let s = self.get(s, Class::Float);
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Conv { dst: dd, src: s });
                self.wrap(dd, w);
                self.put(d, dd);
            }
            And { d, a, b } => self.ibin(BinOp::And, d, a, b, W::W64),
            Or { d, a, b } => self.ibin(BinOp::Or, d, a, b, W::W64),
            Xor { d, a, b } => self.ibin(BinOp::Xor, d, a, b, W::W64),
            AddF { d, a, b } => self.fbin(BinOp::Add, d, a, b),
            DivFI { d, a, b } => self.fbin(BinOp::FDiv, d, a, b),
            SubF { d, a, b } => self.fbin(BinOp::Sub, d, a, b),
            MulF { d, a, b } => self.fbin(BinOp::Mul, d, a, b),
            PowF { d, a, b } => self.fbin(BinOp::Pow, d, a, b),
            CmpI { c, d, a, b } | CmpF { c, d, a, b } => {
                let cls = if matches!(ins, CmpI { .. }) { Class::Int } else { Class::Float };
                let t = self.cmp(c, a, b, cls);
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Mov { dst: dd, src: t });
                self.put(d, dd);
            }
            Un { op, d, s } => {
                let (sc, dc) = match op {
                    bc::Un::NegI(_) | bc::Un::Not => (Class::Int, Class::Int),
                    _ => (Class::Float, Class::Float),
                };
                let s = self.get(s, sc);
                let dd = self.dst(d, dc);
                match op {
                    bc::Un::NegI(w) => {
                        self.insts.push(Inst::Neg { dst: dd, src: s });
                        self.wrap(dd, w);
                    }
                    bc::Un::NegF => self.insts.push(Inst::Neg { dst: dd, src: s }),
                    bc::Un::Not => self.insts.push(Inst::Not { dst: dd, src: s }),
                }
                self.put(d, dd);
            }
            LdE1 { d, a, i } | StE1 { a, i, s: d } | LdE { d, a, i, n: 1 } | StE { a, i, n: 1, s: d }
                if let Some(et) = self.elem_ty(a) =>
            {
                let load = matches!(ins, LdE1 { .. } | LdE { .. });
                let c = if et.is_float() { Class::Float } else { Class::Int };
                self.insts.push(Inst::At { pc });
                let ir = self.get(i, Class::Int);
                let (table, index) = self.array(a);
                let view_off = self.view_off;
                let slow = match table {
                    0 => [H_STE1, H_LDE1],
                    1 => [H_STE1G, H_LDE1G],
                    _ => [H_STE1P, H_LDE1P],
                }[usize::from(load)];
                if load {
                    let dd = self.dst(d, c);
                    self.insts.push(Inst::VAElem { load, reg: dd, table, index, view_off, elem: et, idx: ir, idx2: None, slow });
                    self.put(d, dd);
                } else {
                    let sr = self.get(d, c);
                    self.insts.push(Inst::VAElem { load, reg: sr, table, index, view_off, elem: et, idx: ir, idx2: None, slow });
                }
            }
            LdM { t, d, p, off } if let Some(mem) = mem_ty(t) => {
                self.insts.push(Inst::At { pc });
                let pr = self.get(p, Class::Int);
                let dd = self.dst(d, if mem.is_float() { Class::Float } else { Class::Int });
                self.insts.push(Inst::MLoad { dst: dd, ptr: pr, off, mem });
                self.put(d, dd);
            }
            StM { t, p, off, s } if let Some(mem) = mem_ty(t) => {
                self.insts.push(Inst::At { pc });
                let pr = self.get(p, Class::Int);
                let sr = self.get(s, if mem.is_float() { Class::Float } else { Class::Int });
                self.insts.push(Inst::MStore { ptr: pr, off, mem, src: sr });
            }
            PAddM { d, p, o } => self.ibin(BinOp::Add, d, p, o, W::W64),
            AAddrM { d, a, i, n: n @ (1 | 2) } => {
                self.insts.push(Inst::At { pc });
                let desc = self.get(a, Class::Int);
                let idx = self.get(i, Class::Int);
                let idx2 = (n == 2).then(|| self.get(i + 1, Class::Int));
                let dd = self.dst(d, Class::Int);
                let slow = if n == 1 { H_AADDR1 } else { H_AADDR2 };
                self.insts.push(Inst::MAddr { dst: dd, desc, idx, idx2, slow });
                self.put(d, dd);
            }
            LdE { d, a, i, n: 2 } | StE { a, i, n: 2, s: d } if let Some(et) = self.elem_ty(a) => {
                let load = matches!(ins, LdE { .. });
                let c = if et.is_float() { Class::Float } else { Class::Int };
                self.insts.push(Inst::At { pc });
                let (ir, jr) = (self.get(i, Class::Int), self.get(i + 1, Class::Int));
                let (table, index) = self.array(a);
                let view_off = self.view_off;
                let slow = match table {
                    0 => [H_STE2, H_LDE2],
                    1 => [H_STE2G, H_LDE2G],
                    _ => [H_STE2P, H_LDE2P],
                }[usize::from(load)];
                let reg = if load { self.dst(d, c) } else { self.get(d, c) };
                self.insts.push(Inst::VAElem { load, reg, table, index, view_off, elem: et, idx: ir, idx2: Some(jr), slow });
                if load {
                    self.put(d, reg);
                }
            }
            Bound { d, a, dim, upper } => {
                self.insts.push(Inst::At { pc });
                let (f, ar) = match self.array(a) {
                    (mir::TABLE_PARAM, p) => (H_BOUNDP, p),
                    _ => (H_BOUND, self.konst_i(i64::from(a))),
                };
                let args = vec![ar, self.get(dim, Class::Int), self.konst_i(i64::from(upper))];
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Host { f, args, dst: Some(dd) });
                self.put(d, dd);
            }
            Concat { .. } | MovS { .. } | TakeS { .. } | GetGS { .. } | SetGS { .. } | AppGS { .. } | Chr { .. } | Left { .. }
            | Right { .. } | Mid { .. } | LdE1S { .. } | StE1S { .. } | AppE1S { .. } | Asc { .. } | Instr { .. }
                if light(self.m, ins) =>
            {
                self.string(pc, ins)
            }
            LdR { d, r } => {
                self.insts.push(Inst::At { pc });
                let t = self.get(r, Class::Int);
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Host { f: H_LDR, args: vec![t], dst: Some(dd) });
                self.put(d, dd);
            }
            StR { r, s } => {
                self.insts.push(Inst::At { pc });
                let (t, sr) = (self.get(r, Class::Int), self.get(s, Class::Int));
                self.insts.push(Inst::Host { f: H_STR, args: vec![t, sr], dst: None });
            }
            LdE1 { d, a, i } | LdE { d, a, i, n: 1 } => {
                self.insts.push(Inst::At { pc });
                let (ar, ir) = (self.konst_i(i64::from(a)), self.get(i, Class::Int));
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Host { f: H_LDE1, args: vec![ar, ir], dst: Some(dd) });
                self.put(d, dd);
            }
            StE1 { a, i, s } | StE { a, i, n: 1, s } => {
                self.insts.push(Inst::At { pc });
                let (ar, ir, sr) = (self.konst_i(i64::from(a)), self.get(i, Class::Int), self.get(s, Class::Int));
                self.insts.push(Inst::Host { f: H_STE1, args: vec![ar, ir, sr], dst: None });
            }
            LdE { d, a, i, n: 2 } => {
                self.insts.push(Inst::At { pc });
                let ar = self.konst_i(i64::from(a));
                let (i1, i2) = (self.get(i, Class::Int), self.get(i + 1, Class::Int));
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Host { f: H_LDE2, args: vec![ar, i1, i2], dst: Some(dd) });
                self.put(d, dd);
            }
            StE { a, i, n: 2, s } => {
                self.insts.push(Inst::At { pc });
                let ar = self.konst_i(i64::from(a));
                let (i1, i2, sr) = (self.get(i, Class::Int), self.get(i + 1, Class::Int), self.get(s, Class::Int));
                self.insts.push(Inst::Host { f: H_STE2, args: vec![ar, i1, i2, sr], dst: None });
            }
            CmpS { c, d, a, b } => {
                let r = self.cmps_at(pc, c, a, b);
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Mov { dst: dd, src: r });
                self.put(d, dd);
            }
            // _FLOAT: register pairs; arithmetic through the jit_x* host functions
            MovX { d, s } => {
                for k in 0..2 {
                    let v = self.get(s + k, Class::Int);
                    let dd = self.dst(d + k, Class::Int);
                    self.insts.push(Inst::Mov { dst: dd, src: v });
                    self.put(d + k, dd);
                }
            }
            XNeg { d, s } => {
                // `fchs`: the sign bit of any encoding
                let (m, se) = (self.get(s, Class::Int), self.get(s + 1, Class::Int));
                let sign = self.konst_i(0x8000);
                let dm = self.dst(d, Class::Int);
                self.insts.push(Inst::Mov { dst: dm, src: m });
                self.put(d, dm);
                let de = self.dst(d + 1, Class::Int);
                self.insts.push(Inst::Bin { op: BinOp::Xor, dst: de, a: se, b: sign });
                self.put(d + 1, de);
            }
            XBin { op, d, a, b } => {
                self.insts.push(Inst::At { pc });
                let code = match op {
                    bc::XOp::Add => 0,
                    bc::XOp::Sub => 1,
                    bc::XOp::Mul => 2,
                    bc::XOp::Div => 3,
                    bc::XOp::Pow => 4,
                };
                let opr = self.konst_i(code);
                let args = vec![opr, self.get(a, Class::Int), self.get(a + 1, Class::Int), self.get(b, Class::Int), self.get(b + 1, Class::Int)];
                self.x_result(d, H_XBIN, args);
            }
            XCmp { c, d, a, b } => {
                let (c, negated) = c.plain();
                let code = self.konst_i(cmp_code(c) + if negated { 8 } else { 0 });
                let args = vec![code, self.get(a, Class::Int), self.get(a + 1, Class::Int), self.get(b, Class::Int), self.get(b + 1, Class::Int)];
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Host { f: H_XCMP, args, dst: Some(dd) });
                self.put(d, dd);
            }
            XFromI { d, s, u } => {
                let uv = self.konst_i(i64::from(u));
                let args = vec![self.get(s, Class::Int), uv];
                self.x_result(d, H_XFROMI, args);
            }
            XFromF { d, s } => {
                let args = vec![self.get(s, Class::Int)];
                self.x_result(d, H_XFROMF, args);
            }
            XToF { d, s, f32 } => {
                let fv = self.konst_i(i64::from(f32));
                let args = vec![self.get(s, Class::Int), self.get(s + 1, Class::Int), fv];
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Host { f: H_XTOF, args, dst: Some(dd) });
                self.put(d, dd);
            }
            XToI { d, s, w, trunc } => {
                let (wv, tv) = (self.konst_i(x_width_code(w)), self.konst_i(i64::from(trunc)));
                let args = vec![self.get(s, Class::Int), self.get(s + 1, Class::Int), wv, tv];
                let dd = self.dst(d, Class::Int);
                self.insts.push(Inst::Host { f: H_XTOI, args, dst: Some(dd) });
                self.put(d, dd);
            }
            Call { f, desc } if self.natcall[f as usize].is_some() && call_args_native(self.m, self.fi, f, desc) => {
                self.native_call(pc, f, desc)
            }
            _ => {
                let regs = frame_regs(self.m, ins, self.m.funcs[self.fi].n_num(), self.is_main());
                self.insts.push(Inst::VmOp { op: pc, reads: regs.clone(), writes: regs });
            }
        }
    }
}

/// Main-module registers that code outside the main module's own native
/// code can change while main is in a VM call: SHARED variables (absolute
/// operands of other functions) and, when the program uses events, all of
/// them (handlers run main code at any safe point).
fn main_shared(m: &bc::Module) -> Vec<u32> {
    let n = m.funcs[0].n_num();
    // ON TIMER / ON KEY handlers are main code the VM may run inside any CALL
    // (its safe point), also one made from native main code.
    if m.code.iter().any(|i| matches!(i, Ins::OnTimer { .. } | Ins::OnKey { .. } | Ins::OnPlay { .. } | Ins::OnStrig { .. })) {
        return (0..n).collect();
    }
    let mut v = BTreeSet::new();
    for f in &m.funcs[1..] {
        for ins in &m.code[f.entry as usize..f.end as usize] {
            ins.operands(&mut |o| match o {
                Opnd::NG(g) if g < n => {
                    v.insert(g);
                }
                Opnd::Place(p) => {
                    if let bc::Place::NG(g, _) = m.places[p as usize] {
                        v.insert(g);
                    }
                }
                _ => {}
            });
            if let Ins::Call { desc, .. } = ins {
                for a in &m.calls[*desc as usize].args {
                    if let bc::Arg::Ref(p) = *a
                        && let bc::Place::NG(g, _) = m.places[p as usize] {
                            v.insert(g);
                        }
                }
            }
        }
    }
    v.into_iter().filter(|&g| g < n).collect()
}

/// MIR of the whole program with the VM's host table.
pub(crate) fn lower_full(m: &bc::Module, hosts: &Hosts) -> Result<mir::Module, String> {
    let plan = Plan::new(m);
    let mut mm = plan.empty(hosts);
    for (i, f) in mm.funcs.iter_mut().enumerate() {
        *f = plan.lower(m, i, hosts)?;
    }
    Ok(mm)
}

/// Native image of program `m` for this executable (AOT).
pub(crate) fn build_image(m: &bc::Module, hosts: &Hosts) -> Result<Vec<u8>, String> {
    if !qb_jit::host_supported() {
        return Err("no native code generator for this machine".into());
    }
    let mir = lower_full(m, hosts)?;
    let obj = qb_jit::aot::compile_object(&mir, qb_jit::Target::Host).map_err(|e| e.0)?;
    let img = qb_link::link(&obj).map_err(|e| e.to_string())?;
    let mut out = fingerprint(m, hosts).to_le_bytes().to_vec();
    out.extend_from_slice(&img.to_bytes());
    Ok(out)
}

/// Object file for a standard linker: the program's functions,
/// the QIR text `src` and the entry table (`qb_jit::aot::NativeEntry`).
pub(crate) fn build_object(m: &bc::Module, src: &[u8], hosts: &Hosts) -> Result<Vec<u8>, String> {
    if !qb_jit::host_supported() {
        return Err("no native code generator for this machine".into());
    }
    let mir = lower_full(m, hosts)?;
    let names: Vec<String> = qb_jit::symbols(&mir).into_iter().map(|(n, _)| n).collect();
    for n in &names {
        // (the math libcalls come from libm, not from qb-native)
        if !native_import(n) && !qb_jit::LIBCALL_SYMBOLS.contains(&n.as_str()) {
            return Err(format!("runtime symbol {n} is not exported by qb-native"));
        }
    }
    qb_jit::aot::compile_native_object(&mir, qb_jit::Target::Host, src, fingerprint(m, hosts)).map_err(|e| e.0)
}

/// Whether `name` is a runtime symbol native code may import; `native-syms`
/// exports each (qb-jit `ctx.rs`, `host_abi!`, `vm.rs`).
fn native_import(name: &str) -> bool {
    qb_jit::ctx::runtime_symbols().iter().any(|&(n, _)| n == name) || HOST_SYMBOLS.contains(&name) || name == qb_jit::ctx::SYM_VM_OP
}

/// Identifies the program and the runner layout an image was built for
/// (addresses are not part of it: they are resolved by name at load time).
fn fingerprint(m: &bc::Module, hosts: &Hosts) -> u64 {
    use std::hash::{Hash, Hasher};
    // FNV-1a over the module's data, fed straight from its fields (formatting the
    // whole program as text first cost time and memory at every native start)
    struct Fnv(u64);
    impl Hasher for Fnv {
        fn finish(&self) -> u64 {
            self.0
        }
        fn write(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    env!("CARGO_PKG_VERSION").hash(&mut h);
    hosts.view_off.hash(&mut h);
    hosts.strs.hash(&mut h);
    hosts.plot.hash(&mut h);
    // the context layout native code reads, and the host functions it calls by index
    qb_jit::ctx::LAYOUT.hash(&mut h);
    for f in host_rows() {
        (f.sig.name, f.sig.params.len(), f.sig.ret.is_some(), f.sig.may_error).hash(&mut h);
    }
    m.hash(&mut h);
    h.finish()
}

/// Arguments a native call can pass: numbers and BYREF numeric variables; a
/// reference parameter (`Slot::R`) only a module-level variable (which the registers of
/// the main module are, function 0). An array has the type of its parameter.
fn call_args_native(m: &bc::Module, caller: usize, f: u32, desc: u32) -> bool {
    let callee = &m.funcs[f as usize];
    let params = &callee.params;
    m.calls[desc as usize].args.iter().zip(params).all(|(a, s)| match (*a, s) {
        (bc::Arg::N(_), bc::Slot::N(_)) => true,
        (bc::Arg::Ref(p), bc::Slot::N(_)) => matches!(m.places[p as usize], bc::Place::N(..) | bc::Place::NG(..)),
        (bc::Arg::Ref(p), bc::Slot::R(_)) => match m.places[p as usize] {
            bc::Place::NG(..) => true,
            bc::Place::N(..) => caller == 0,
            _ => false,
        },
        (bc::Arg::Ref(p), bc::Slot::A(r)) => match m.places[p as usize] {
            bc::Place::A(a) => {
                let (o, k) = if a & bc::G != 0 { (0, a & !bc::G) } else { (caller, a) };
                m.funcs[o].arr_tys[k as usize] == callee.arr_tys[*r as usize]
            }
            _ => false,
        },
        _ => false,
    })
}

/// Functions that can run entirely as native code with their frame in the
/// JIT arena: numbers and numeric array parameters only (no string/array locals, not
/// STATIC), and every
/// instruction is native, a VM exit, or a call of another such function.
fn native_callees(m: &bc::Module) -> Vec<bool> {
    let mut ok: Vec<bool> = m
        .funcs
        .iter()
        .enumerate()
        .map(|(i, f)| {
            i != 0
                && f.n_str == 0
                && f.arr_tys.iter().all(|t| mem_ty(*t).is_some())
                // (every array is a parameter)
                && f.params.iter().filter(|p| matches!(p, bc::Slot::A(_))).count() == f.arr_tys.len()
                && !f.params.iter().any(|p| matches!(p, bc::Slot::S(_)))
                // (a _FLOAT result is two registers: native code hands back one)
                && f.ret.is_none_or(|(s, t)| matches!(s, bc::Slot::N(_)) && t != bc::Ty::F80)
        })
        .collect();
    loop {
        let mut changed = false;
        for (i, f) in m.funcs.iter().enumerate() {
            if !ok[i] {
                continue;
            }
            let good = m.code[f.entry as usize..f.end as usize].iter().all(|ins| match *ins {
                Ins::Call { f: g, desc } => ok[g as usize] && call_args_native(m, i, g, desc),
                Ins::Gosub { .. } | Ins::Return => true,
                ref x => light(m, x) || exits(x) || !vm_safe(x),
            });
            if !good {
                ok[i] = false;
                changed = true;
            }
        }
        if !changed {
            return ok;
        }
    }
}

/// Slots for the frames of native calls: the deepest chain allowed of the largest frame
/// (a call that does not fit goes through the VM).
fn arena_slots(m: &bc::Module) -> usize {
    let largest = m.funcs.iter().map(|f| f.n_num() as usize + 8).max().unwrap_or(0);
    (largest * 2000).clamp(1 << 14, 1 << 17)
}

/// Functions worth entering at their first instruction when the VM calls them: they
/// run natively to the end and call others that do, themselves above all (a
/// recursive function without a loop was never compiled).
fn call_entries(m: &bc::Module, ok: &[bool]) -> Vec<bool> {
    let calls = |f: &bc::Func| m.code[f.entry as usize..f.end as usize].iter().any(|i| matches!(i, Ins::Call { .. }));
    m.funcs.iter().zip(ok).map(|(f, ok)| *ok && calls(f)).collect()
}

/// Slots of the parameters of `f` in its call version: the registers of numbers (value or
/// BYREF); an array's address comes after the registers. None: `f` has string parameters.
fn num_params(f: &bc::Func) -> Option<Vec<u32>> {
    f.params
        .iter()
        .map(|p| match *p {
            bc::Slot::N(r) | bc::Slot::R(r) => Some(r),
            bc::Slot::A(a) => Some(f.n_num() + a),
            bc::Slot::S(_) => None,
        })
        .collect()
}

/// What the lowering of one function has to know of the whole program. The MIR module has a
/// function for each VM function, then the call versions (`callers`).
struct Plan {
    all_cls: Vec<Vec<Class>>,
    /// MIR index of the call version of each VM function that has one
    natcall: Vec<Option<u32>>,
    /// the VM function of each call version
    callers: Vec<u32>,
}

impl Plan {
    fn new(m: &bc::Module) -> Plan {
        let n = m.funcs.len() as u32;
        let callers: Vec<u32> = native_callees(m).iter().enumerate().filter(|(_, s)| **s).map(|(i, _)| i as u32).collect();
        let mut natcall = vec![None; m.funcs.len()];
        for (k, &f) in callers.iter().enumerate() {
            natcall[f as usize] = Some(n + k as u32);
        }
        Plan { all_cls: m.funcs.iter().map(|f| classes(m, f)).collect(), natcall, callers }
    }

    /// The VM function of MIR function `i`, and whether `i` is its call version.
    fn vm_func(&self, i: usize) -> (usize, bool) {
        match i.checked_sub(self.natcall.len()) {
            Some(k) => (self.callers[k] as usize, true),
            None => (i, false),
        }
    }

    /// The MIR module with nothing lowered yet.
    fn empty(&self, hosts: &Hosts) -> mir::Module {
        mir::Module {
            funcs: vec![mir::Func::default(); self.natcall.len() + self.callers.len()],
            hosts: host_rows(),
            globals: self.all_cls[0].iter().map(|c| ty_of(*c)).collect(),
            vm_op: hosts.vm_op as *const () as usize,
        }
    }

    /// MIR function `i` of `m`. `Err`: the lowering met something it cannot express.
    fn lower(&self, m: &bc::Module, i: usize, hosts: &Hosts) -> Result<mir::Func, String> {
        let (view_off, strs, plot) = (hosts.view_off, hosts.strs, hosts.plot);
        let Plan { all_cls, natcall, .. } = self;
        let (fi, callver) = self.vm_func(i);
        let f = &m.funcs[fi];
        let mut cls = all_cls[fi].clone();
        if callver {
            debug_assert_eq!(cls.len(), f.n_num() as usize);
            cls.resize(cls.len() + f.arr_tys.len(), Class::Int);
        }
        let (lo, hi) = (f.entry, f.end);
        let code = &m.code[lo as usize..hi as usize];
        // Block leaders.
        let mut leaders = BTreeSet::new();
        leaders.insert(lo);
        for (k, ins) in code.iter().enumerate() {
            let pc = lo + k as u32;
            for t in targets(ins) {
                if (lo..hi).contains(&t) {
                    leaders.insert(t);
                }
            }
            if let Ins::ForTestKI { skip, .. } | Ins::ForTestKF { skip, .. } = *ins {
                leaders.insert(pc + u32::from(skip));
            }
            if ends_block(ins) && pc + 1 < hi {
                leaders.insert(pc + 1);
            }
        }
        let leaders: Vec<u32> = leaders.into_iter().collect();
        // A call version starts with a prologue block (the frame's constants).
        let base = u32::from(callver);
        let bidx = |pc: u32| leaders.binary_search(&pc).ok().map(|i| i as u32 + base);
        let mut lw = Lower {
            m,
            fi,
            slots: cls.iter().map(|c| ty_of(*c)).collect(),
            cls,
            gcls: &all_cls[0],
            insts: vec![],
            view_off,
            strs,
            plot,
            xints: std::collections::HashMap::new(),
            natcall,
            arr_slots: callver.then(|| f.n_num()),
            konst: constant_regs(m, fi),
            fors: for_consts(m, fi),
            block_start: 0,
            block_end: 0,
            s_named: None,
            all_cls,
            fail: None,
        };
        let mut blocks = Vec::new();
        if callver {
            // (`native_callees` admits numbers and arrays of them only)
            let Some(params) = num_params(f) else { return Err(format!("{}: parameter of a native callee", f.name)) };
            for (r, &bits) in f.num_init.iter().enumerate() {
                if bits != 0 && !params.contains(&(r as u32)) {
                    lw.raw_const(r as u32, bits);
                    // (a frame rebuilt after an exit gets it from `Vm::push_native_frames`)
                    if lw.konst[r]
                        && let Some(Inst::Const { dst, imm }) = lw.insts.pop()
                    {
                        lw.insts.push(Inst::Known { dst, imm });
                    }
                }
            }
            blocks.push(Block { pc: None, insts: std::mem::take(&mut lw.insts), term: Term::Jmp(1) });
        }
        if fi == 0 && !callver {
            // Keep these registers in memory (an address-taken slot is never cached).
            for g in main_shared(m) {
                lw.slots.push(Ty::Ptr);
                lw.cls.push(Class::Int);
                let t = (lw.slots.len() - 1) as u32;
                lw.insts.push(Inst::AddrOf { dst: t, slot: g });
            }
        }
        for (bi, &start) in leaders.iter().enumerate() {
            let end = leaders.get(bi + 1).copied().unwrap_or(hi);
            lw.xints.clear();
            (lw.block_start, lw.block_end) = (start, end);
            let mut term = None;
            let mut done = start;
            for pc in start..end {
                if pc < done {
                    continue;
                }
                let ins = &m.code[pc as usize];
                if let Some((a, i, j)) = lw.elem_swap(pc) {
                    lw.insts.push(Inst::At { pc });
                    let args = vec![lw.konst_i(i64::from(a)), lw.get(i, Class::Int), lw.get(j, Class::Int)];
                    lw.insts.push(Inst::Host { f: H_SWAPES, args, dst: None });
                    done = pc + 4;
                    continue;
                }
                let next = pc + 1;
                // Target block or an exit when the target is outside the function.
                let blk = |t: u32| bidx(t);
                // Event safe points exactly where the VM polls (loop, loop_for, CALL).
                let branch = |_: &mut Lower, cond: u32, then_pc: u32, else_pc: u32| -> Term {
                    match (blk(then_pc), blk(else_pc)) {
                        (Some(t), Some(e)) => Term::BrNoPoll { cond, then: t, els: e },
                        _ => Term::Exit { pc },
                    }
                };
                let loop_branch = |_: &mut Lower, cond: u32, then_pc: u32, else_pc: u32| -> Term {
                    match (blk(then_pc), blk(else_pc)) {
                        (Some(t), Some(e)) => Term::Br { cond, then: t, els: e },
                        _ => Term::Exit { pc },
                    }
                };
                use Ins::*;
                let t: Option<Term> = if callver && matches!(ins, Ret) {
                    Some(Term::Ret)
                } else if callver && matches!(ins, Gosub { .. } | Return) {
                    // the VM's GOSUB stack belongs to VM frames
                    Some(Term::Exit { pc })
                } else if exits(ins) || !(light(m, ins) || vm_safe(ins) || matches!(ins, Gosub { .. } | Return)) {
                    Some(Term::Exit { pc })
                } else {
                    match *ins {
                        Jmp { t } => Some(match blk(t) {
                            Some(b) => Term::Goto(b),
                            None => Term::Exit { pc: t },
                        }),
                        Loop { t } => Some(match blk(t) {
                            Some(b) => Term::Jmp(b),
                            None => Term::Exit { pc: t },
                        }),
                        JzI { s, t } | JnzI { s, t } => {
                            let c = lw.get(s, Class::Int);
                            let (a, b) = if matches!(ins, JnzI { .. }) { (t, next) } else { (next, t) };
                            Some(branch(&mut lw, c, a, b))
                        }
                        BrI { c, a, b, t } | BrF { c, a, b, t } => {
                            let cls = if matches!(ins, BrI { .. }) { Class::Int } else { Class::Float };
                            // "not less than" branches where "less than" does not (NaN)
                            let (c, negated) = c.plain();
                            let r = lw.cmp(c, a, b, cls);
                            let (yes, no) = if negated { (next, t) } else { (t, next) };
                            Some(branch(&mut lw, r, yes, no))
                        }
                        BrU { c, a, b, t } => {
                            let r = lw.cmp_as(ucc(c), a, b, Class::Int);
                            Some(branch(&mut lw, r, t, next))
                        }
                        ForTestKI { v, lim, step, t, skip } | ForTestKF { v, lim, step, t, skip } => {
                            let cls = if matches!(ins, ForTestKI { .. }) { Class::Int } else { Class::Float };
                            let r = lw.for_exit(v, lim, step, cls);
                            Some(branch(&mut lw, r, t, pc + u32::from(skip)))
                        }
                        LoopForI { c, iv, lim, body, w } => {
                            // c = iv + step (64-bit counter); iv = w(c); continue while in range
                            let step = lw.for_const(lim + 1);
                            lw.ibin(BinOp::Add, c, iv, step, W::W64);
                            lw.inst(pc, &Wrap { d: iv, s: c, w });
                            let ex = if matches!(w, W::W16 | W::W32) {
                                lw.for_exit_narrow(c, lim, lim + 1)
                            } else {
                                lw.for_exit(c, lim, lim + 1, Class::Int)
                            };
                            Some(loop_branch(&mut lw, ex, next, body))
                        }
                        // GOSUB stack in the native context: the VM moves this frame's
                        // entries in at entry and back at every exit (see vm.rs).
                        Gosub { t } => Some(match (blk(t), blk(next)) {
                            (Some(b), Some(r)) => Term::Gosub { target: b, ret: r, ret_pc: next },
                            _ => Term::Exit { pc },
                        }),
                        Return => {
                            lw.insts.push(Inst::At { pc });
                            Some(Term::Return { pc })
                        }
                        BrS { c, a, b, t } => {
                            let r = lw.cmps_at(pc, c, a, b);
                            Some(branch(&mut lw, r, t, next))
                        }
                        _ => {
                            lw.inst(pc, ins);
                            None
                        }
                    }
                };
                if let Some(t) = t {
                    term = Some(t);
                    break;
                }
            }
            let term = term.unwrap_or_else(|| match bidx(end) {
                Some(b) => Term::Goto(b),
                None => Term::Exit { pc: end },
            });
            blocks.push(Block { pc: Some(start), insts: std::mem::take(&mut lw.insts), term });
        }
        let (params, ret) = if callver {
            (
                num_params(f).ok_or_else(|| format!("{}: parameter of a native callee", f.name))?,
                match f.ret {
                    Some((bc::Slot::N(r), _)) => Some(r),
                    _ => None,
                },
            )
        } else {
            (vec![], None)
        };
        // Temporaries stay in registers only where every exit to the VM is at a
        // statement start (see `mir::Func::temps_from`).
        // The function's entry and its RETURN / END / ON ERROR / RESUME instructions
        // are statement boundaries too.
        let stmt = |pc: u32| {
            pc == f.entry
                || m.stmts.binary_search_by_key(&pc, |s| s.0).is_ok()
                || m.code.get(pc as usize).is_some_and(exits)
        };
        if let Some(e) = lw.fail {
            return Err(format!("{}: {e}", f.name));
        }
        let temps_from = blocks.iter().all(|b| !matches!(b.term, Term::Exit { pc } if !stmt(pc))).then_some(f.n_vars);
        Ok(mir::Func {
            name: if callver { format!("{}.call", f.name) } else { f.name.clone() },
            slots: lw.slots,
            params,
            ret,
            blocks,
            frame_len: Some(f.n_num() + if callver { f.n_arr() } else { 0 }),
            temps_from,
            resumes: m.code.iter().any(resumes),
            // (the result variable starts at zero too)
            call_only: callver.then(|| f.n_vars.max(ret.map_or(0, |r| r + 1))),
            // (where the VM asks for native code: `Ins::Call`, `Loop`, `LoopForI`)
            entries: Some(
                core::iter::once(lo)
                    .chain(code.iter().filter_map(|i| match *i {
                        Ins::Loop { t } => Some(t),
                        Ins::LoopForI { body, .. } => Some(body),
                        _ => None,
                    }))
                    .collect(),
            ),
        })
    }
}

// ---------------------------------------------------------------- tier state

use qb_jit::tier::{Mode, Tick, Tiering};
use qb_jit::{status, Ctx};
use core::sync::atomic::AtomicU32;

pub(crate) type VmOpFn = extern "C" fn(*mut Ctx, *mut u64, u32) -> u32;

/// Native GOSUB stack capacity (deeper GOSUB nesting stays in the VM).
pub(crate) const GOSUB_CAP: u32 = 1 << 14;
/// Bottom marker: the VM still has GOSUB entries of this frame it must return through itself.
pub(crate) const GOSUB_VM_BELOW: u32 = u32::MAX - 1;

/// What native code needs from the VM besides the host functions of `host_abi!`.
pub(crate) struct Hosts {
    pub vm_op: VmOpFn,
    /// offset of the `ArrView` inside the VM's array object
    pub view_off: u32,
    /// the VM's string objects
    pub strs: mir::StrLayout,
    pub plot: mir::PlotLayout,
}

/// The host functions native code calls, written once. Each row gives the
/// function's index (its place in `mir::Module::hosts`, checked against the row's
/// position), the `H_` constant the lowering uses, the name, the `i64` parameters
/// after the context, whether it returns an `i64`, whether it can raise an error,
/// and the function. From the rows come the `H_` constants, `host_rows`, the
/// import names [`HOST_SYMBOLS`] and, with feature `native-syms`, an exported
/// `qb_host_<index>` for each, so the index, the import name and the export
/// cannot drift apart.
macro_rules! host_abi {
    ($($idx:literal $h:ident $name:literal ($($p:ident),*) $(-> $ret:ident)?, may_error: $err:literal => $f:path;)*) => {
        $(const $h: u32 = $idx;)*

        // a row moved without renumbering would miswire every call after it
        const _: () = {
            let mut i = 0;
            $(
                assert!($idx == i, "host_abi rows must be numbered 0, 1, 2, ... in order");
                i += 1;
            )*
            let _ = i;
        };

        /// `mir::Module::hosts` of every lowered module (index = host id).
        fn host_rows() -> Vec<mir::HostFn> {
            vec![$(mir::HostFn {
                sig: mir::HostSig {
                    name: $name.into(),
                    params: vec![Ty::I64; <[&str]>::len(&[$(stringify!($p)),*])],
                    ret: host_abi!(@ret $($ret)?),
                    may_error: $err,
                },
                addr: $f as *const () as usize,
            }),*]
        }

        /// Import name of every host function, by index.
        pub(crate) const HOST_SYMBOLS: &[&str] = &[$(qb_jit::host_symbol!($idx)),*];

        $(
            #[cfg(feature = "native-syms")]
            const _: () = {
                #[unsafe(export_name = qb_jit::host_symbol!($idx))]
                extern "C" fn host(ctx: *mut Ctx, $($p: i64),*) $(-> $ret)? {
                    $f(ctx, $($p),*)
                }
            };
        )*
    };
    (@ret i64) => { Some(Ty::I64) };
    (@ret) => { None };
}

host_abi! {
    0 H_LDE1 "lde1" (a, i) -> i64, may_error: true => crate::vm::jit_lde1;
    1 H_STE1 "ste1" (a, i, v), may_error: true => crate::vm::jit_ste1;
    2 H_LDE2 "lde2" (a, i, j) -> i64, may_error: true => crate::vm::jit_lde2;
    3 H_STE2 "ste2" (a, i, j, v), may_error: true => crate::vm::jit_ste2;
    4 H_LDE1G "lde1g" (a, i) -> i64, may_error: true => crate::vm::jit_lde1g;
    5 H_STE1G "ste1g" (a, i, v), may_error: true => crate::vm::jit_ste1g;
    6 H_CMPS "cmps" (c, a, aa, b, ba) -> i64, may_error: false => crate::vm::jit_cmps;
    7 H_LDR "ldr" (t) -> i64, may_error: true => crate::vm::jit_ldr;
    8 H_STR "str" (t, v), may_error: true => crate::vm::jit_str;
    9 H_AADDR1 "aaddr1" (a, i) -> i64, may_error: true => crate::vm::jit_aaddr1;
    10 H_AADDR2 "aaddr2" (a, i, j) -> i64, may_error: true => crate::vm::jit_aaddr2;
    11 H_LDE2G "lde2g" (a, i, j) -> i64, may_error: true => crate::vm::jit_lde2g;
    12 H_STE2G "ste2g" (a, i, j, v), may_error: true => crate::vm::jit_ste2g;
    // _FLOAT arithmetic: only `^` can fail
    13 H_XBIN "xbin" (op, am, ae, bm, be) -> i64, may_error: true => jit_xbin;
    14 H_XHI "xhi" () -> i64, may_error: false => jit_xhi;
    15 H_XCMP "xcmp" (code, am, ae, bm, be) -> i64, may_error: false => jit_xcmp;
    16 H_XFROMI "xfromi" (v, unsigned) -> i64, may_error: false => jit_xfromi;
    17 H_XFROMF "xfromf" (bits) -> i64, may_error: false => jit_xfromf;
    18 H_XTOF "xtof" (m, se, f32) -> i64, may_error: false => jit_xtof;
    19 H_XTOI "xtoi" (m, se, w, trunc) -> i64, may_error: false => jit_xtoi;
    // a string operand and its address in memory, if that is where it is
    20 H_SLEN "slen" (r, a) -> i64, may_error: false => crate::vm::jit_slen;
    21 H_SBYTE "sbyte" (r, a, i) -> i64, may_error: true => crate::vm::jit_sbyte;
    // DOUBLE functions: the bits of the argument and of the result
    22 H_SIN "sin" (x) -> i64, may_error: false => jit_sin;
    23 H_COS "cos" (x) -> i64, may_error: false => jit_cos;
    24 H_TAN "tan" (x) -> i64, may_error: false => jit_tan;
    25 H_ATN "atn" (x) -> i64, may_error: false => jit_atn;
    26 H_LOG "log" (x) -> i64, may_error: true => jit_log;
    27 H_EXP "exp" (x) -> i64, may_error: true => jit_exp;
    28 H_EXPS "exps" (x) -> i64, may_error: true => jit_exps;
    29 H_RND "rnd" () -> i64, may_error: false => crate::vm::jit_rnd;
    30 H_RGB32 "rgb32" (r, g, b, a, n) -> i64, may_error: false => jit_rgb32;
    31 H_PSET "pset" (preset, x, y, c, passed), may_error: true => crate::vm::jit_pset;
    32 H_POINT "point" (x, y, passed) -> i64, may_error: true => crate::vm::jit_point;
    33 H_MEMGETP "memgetp" (m, o, n) -> i64, may_error: true => crate::vm::jit_memgetp;
    // an array parameter of a native function, by its address
    34 H_LDE1P "lde1p" (p, i) -> i64, may_error: true => crate::vm::jit_lde1p;
    35 H_STE1P "ste1p" (p, i, v), may_error: true => crate::vm::jit_ste1p;
    36 H_LDE2P "lde2p" (p, i, j) -> i64, may_error: true => crate::vm::jit_lde2p;
    37 H_STE2P "ste2p" (p, i, j, v), may_error: true => crate::vm::jit_ste2p;
    38 H_BOUND "bound" (a, dim, upper) -> i64, may_error: true => crate::vm::jit_bound;
    39 H_BOUNDP "boundp" (p, dim, upper) -> i64, may_error: true => crate::vm::jit_boundp;
    // strings in the VM's registers: operands as in the instructions
    40 H_CONCAT "concat" (d, a, b), may_error: true => crate::vm::jit_concat;
    41 H_MOVS "movs" (d, s), may_error: false => crate::vm::jit_movs;
    42 H_TAKES "takes" (d, s), may_error: false => crate::vm::jit_takes;
    43 H_SETGS "setgs" (g, s), may_error: false => crate::vm::jit_setgs;
    44 H_APPGS "appgs" (g, a, b), may_error: true => crate::vm::jit_appgs;
    45 H_CHR "chr" (d, c), may_error: true => crate::vm::jit_chr;
    46 H_MIDS "mids" (d, s, start, n), may_error: false => crate::vm::jit_mids;
    47 H_RIGHTS "rights" (d, s, n), may_error: false => crate::vm::jit_rights;
    48 H_LDE1S "lde1s" (d, a, i), may_error: true => crate::vm::jit_lde1s;
    49 H_STE1S "ste1s" (a, i, s), may_error: true => crate::vm::jit_ste1s;
    50 H_ASC "asc" (s) -> i64, may_error: true => crate::vm::jit_asc;
    51 H_INSTR "instr" (start, a, b, how) -> i64, may_error: false => crate::vm::jit_instr;
    52 H_CMPES "cmpes" (c, a, i, s, sa) -> i64, may_error: true => crate::vm::jit_cmpes;
    53 H_SWAPES "swapes" (a, i, j), may_error: true => crate::vm::jit_swapes;
    54 H_APPE1S "appe1s" (a, i, s), may_error: true => crate::vm::jit_appe1s;
}

/// `Cmp` as the integer `jit_cmps` receives.
pub(crate) fn cmp_code(c: Cmp) -> i64 {
    match c {
        Cmp::Eq => 0,
        Cmp::Ne => 1,
        Cmp::Lt | Cmp::Nge => 2,
        Cmp::Le | Cmp::Ngt => 3,
        Cmp::Gt | Cmp::Nle => 4,
        Cmp::Ge | Cmp::Nlt => 5,
    }
}

pub(crate) fn cmp_of(code: i64) -> Cmp {
    match code {
        0 => Cmp::Eq,
        1 => Cmp::Ne,
        2 => Cmp::Lt,
        3 => Cmp::Le,
        4 => Cmp::Gt,
        _ => Cmp::Ge,
    }
}

// ---- _FLOAT for native code: a value is a register pair (significand, sign and
// exponent), as in the VM. A result's significand is returned; its sign and
// exponent are kept per thread for `jit_xhi`, which native code calls next.

thread_local! {
    static X_HI: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

fn x_of(m: i64, se: i64) -> qb_float80::F80 {
    qb_float80::F80 { mant: m as u64, se: se as u16 }
}

fn x_out(x: qb_float80::F80) -> i64 {
    X_HI.with(|c| c.set(u64::from(x.se)));
    x.mant as i64
}

const X_WIDTHS: [W; 8] = [W::W16, W::W32, W::W64, W::W8, W::U8, W::U16, W::U32, W::U64];

fn x_width_code(w: W) -> i64 {
    match w {
        W::W16 => 0,
        W::W32 => 1,
        W::W64 => 2,
        W::W8 => 3,
        W::U8 => 4,
        W::U16 => 5,
        W::U32 => 6,
        W::U64 => 7,
    }
}

/// `a op b` (op: Add, Sub, Mul, Div, Pow in that order); `^` can raise error 5.
extern "C" fn jit_xbin(ctx: *mut Ctx, op: i64, am: i64, ae: i64, bm: i64, be: i64) -> i64 {
    let (x, z) = (x_of(am, ae), x_of(bm, be));
    let v = match op {
        0 => x + z,
        1 => x - z,
        2 => x * z,
        3 => x / z,
        _ => match qb_float80::qb::pow2(x, z) {
            Ok(v) => v,
            Err(code) => {
                // SAFETY: native code passes its live context.
                unsafe { (*ctx).err = code };
                return 0;
            }
        },
    };
    x_out(v)
}

/// Sign and exponent of the last `_FLOAT` result.
extern "C" fn jit_xhi(_: *mut Ctx) -> i64 {
    X_HI.with(core::cell::Cell::get) as i64
}

/// `a c b` -> -1 / 0; `code` = `cmp_code` of the plain comparison, plus 8 when negated
/// (a negated comparison is true on NaN), as the VM's `XCmp`.
extern "C" fn jit_xcmp(_: *mut Ctx, code: i64, am: i64, ae: i64, bm: i64, be: i64) -> i64 {
    let o = x_of(am, ae).compare(x_of(bm, be));
    let v = (code & 8 != 0) ^ cmp_of(code & 7).test_ordering(o);
    if v { -1 } else { 0 }
}

extern "C" fn jit_xfromi(_: *mut Ctx, v: i64, unsigned: i64) -> i64 {
    x_out(if unsigned != 0 { qb_float80::F80::from_u64(v as u64) } else { qb_float80::F80::from_i64(v) })
}

extern "C" fn jit_xfromf(_: *mut Ctx, bits: i64) -> i64 {
    x_out(qb_float80::F80::from_f64(f64::from_bits(bits as u64)))
}

/// To DOUBLE bits (SINGLE precision when `f32` is non-zero).
extern "C" fn jit_xtof(_: *mut Ctx, m: i64, se: i64, f32: i64) -> i64 {
    let x = x_of(m, se);
    let v = if f32 != 0 { f64::from(x.to_f32()) } else { x.to_f64() };
    v.to_bits() as i64
}

/// To an integer of width `X_WIDTHS[w]`, rounded as QB (or toward zero), wrapped.
extern "C" fn jit_xtoi(_: *mut Ctx, m: i64, se: i64, w: i64, trunc: i64) -> i64 {
    X_WIDTHS[w as usize & 7].of_f80(x_of(m, se), trunc != 0)
}

/// The numeric builtins through the same function the VM calls.
fn num_fn(ctx: *mut Ctx, n: crate::rt::builtins::NumFn, x: i64) -> i64 {
    match crate::rt::builtins::num_f64(n, f64::from_bits(x as u64)) {
        Ok(v) => v.to_bits() as i64,
        Err(code) => {
            // SAFETY: native code passes its live context.
            unsafe { (*ctx).err = code };
            0
        }
    }
}

macro_rules! num_hosts {
    ($($f:ident $n:ident)*) => {
        $(extern "C" fn $f(ctx: *mut Ctx, x: i64) -> i64 {
            num_fn(ctx, crate::rt::builtins::NumFn::$n, x)
        })*
    };
}
num_hosts! { jit_sin Sin jit_cos Cos jit_tan Tan jit_atn Atn jit_log Log jit_exp Exp jit_exps ExpS }

/// `_RGB32` with a number of arguments only known at run time.
extern "C" fn jit_rgb32(_: *mut Ctx, r: i64, g: i64, b: i64, a: i64, n: i64) -> i64 {
    i64::from(crate::rt::display::rgb32([r, g, b, a].map(|c| c as i32), n as i32))
}

/// JIT state owned by a VM.
pub struct JitState {
    tier: Tiering,
    /// Lowered on first use (needs the VM callback address).
    mir: Option<mir::Module>,
    ctx: Box<Ctx>,
    /// function index of every pc
    func_at: Vec<u32>,
    pub entries: u64,
    bc: *const bc::Module,
    /// loop headers left to the interpreter (see [`vm_bound_headers`])
    skip: Vec<bool>,
    /// functions entered natively when the VM calls them (see [`JitState::wants_call`])
    calls: Vec<bool>,
    /// see [`Plan`]; made when the first function is hot, or with ready-made code
    plan: Option<Plan>,
}

impl JitState {
    pub(crate) fn new(m: &bc::Module, mode: Mode, threshold: u32) -> Option<Box<JitState>> {
        // no code generator for this machine: the interpreter runs everything
        if mode == Mode::Off || !qb_jit::host_supported() {
            return None;
        }
        let native = native_callees(m);
        Some(Box::new(JitState {
            tier: Tiering::new(mode, threshold),
            mir: None,
            plan: None,
            ctx: Ctx::with_capacity(core::ptr::null_mut(), GOSUB_CAP as usize, arena_slots(m)),
            func_at: {
                let mut v = vec![0u32; m.code.len()];
                for (i, f) in m.funcs.iter().enumerate() {
                    v[f.entry as usize..f.end as usize].fill(i as u32);
                }
                v
            },
            entries: 0,
            bc: m,
            skip: if mode == Mode::Eager { vec![false; m.code.len()] } else { vm_bound_headers(m, &native) },
            calls: call_entries(m, &native),
        }))
    }

    /// State running code compiled ahead of time (see [`build_image`]).
    pub(crate) fn from_image(m: &bc::Module, image: &[u8], hosts: &Hosts) -> Result<Box<JitState>, String> {
        let (fp, image) = image.split_at_checked(8).ok_or("truncated native image")?;
        let fp: [u8; 8] = fp.try_into().map_err(|_| "truncated native image")?;
        if u64::from_le_bytes(fp) != fingerprint(m, hosts) {
            return Err("native image was built for another program or runner".into());
        }
        let plan = Plan::new(m);
        let mir = plan.empty(hosts);
        let img = qb_link::Image::from_bytes(image).map_err(|e| e.to_string())?;
        let syms: std::collections::HashMap<String, usize> = qb_jit::symbols(&mir).into_iter().collect();
        let loaded = qb_link::load(&img, &|n| syms.get(n).copied()).map_err(|e| e.to_string())?;
        let mut fns = Vec::with_capacity(mir.funcs.len());
        for i in 0..mir.funcs.len() {
            let p = loaded.symbol(&qb_jit::func_symbol(i)).ok_or("native image does not match this program")?;
            // SAFETY: compiled from this program's MIR with the native entry signature.
            fns.push(unsafe { core::mem::transmute::<*const u8, qb_jit::NativeFn>(p) });
        }
        // SAFETY: as above; `loaded` owns the code memory.
        let code = unsafe { qb_jit::Compiled::from_loaded(fns, Box::new(loaded)) };
        let mut st = JitState::new(m, Mode::Hot, 1).ok_or("no native code generator for this machine")?;
        st.tier.preload(code);
        st.plan = Some(plan);
        Ok(st)
    }

    /// State running functions linked into this executable by a standard
    /// linker (qb-native, see [`build_object`]); `fingerprint` comes from
    /// the object's entry table.
    pub(crate) fn from_linked(
        m: &bc::Module,
        fns: &[qb_jit::NativeFn],
        fingerprint_of_object: u64,
        hosts: &Hosts,
    ) -> Result<Box<JitState>, String> {
        if fingerprint_of_object != fingerprint(m, hosts) {
            return Err("native code was built for another program or runtime".into());
        }
        let plan = Plan::new(m);
        if plan.natcall.len() + plan.callers.len() != fns.len() {
            return Err("native code does not match this program".into());
        }
        // SAFETY: the functions were compiled from this program's MIR (same
        // fingerprint) and are part of this executable's code.
        let code = unsafe { qb_jit::Compiled::from_loaded(fns.to_vec(), Box::new(())) };
        let mut st = JitState::new(m, Mode::Hot, 1).ok_or("no native code generator for this machine")?;
        st.tier.preload(code);
        st.plan = Some(plan);
        Ok(st)
    }

    /// The module to compile for a hot function `func`: it and the functions it calls
    /// natively, as far as they are not compiled yet (everything in [`Mode::Eager`]).
    fn part(&mut self, func: u32, hosts: &Hosts) -> Result<mir::Module, String> {
        // SAFETY: the bytecode module outlives the VM that owns this state.
        let m = unsafe { &*self.bc };
        let plan = self.plan.get_or_insert_with(|| Plan::new(m));
        // what is compiled already stays here without its body
        let done = self.mir.get_or_insert_with(|| plan.empty(hosts));
        let mut part = done.clone();
        let mut todo: Vec<u32> = if self.tier.mode == Mode::Eager { (0..part.funcs.len() as u32).collect() } else { vec![func] };
        while let Some(i) = todo.pop() {
            let i = i as usize;
            // (a lowered function has a name)
            if !done.funcs[i].name.is_empty() {
                continue;
            }
            let f = plan.lower(m, i, hosts)?;
            todo.extend(f.blocks.iter().flat_map(|b| &b.insts).filter_map(|x| if let Inst::Call { func, .. } = x { Some(*func) } else { None }));
            done.funcs[i] = f.signature();
            part.funcs[i] = f;
        }
        Ok(part)
    }

    pub(crate) fn from_env(m: &bc::Module) -> Option<Box<JitState>> {
        // `$JIT:OFF` in the program; QB_JIT set by hand still decides
        if m.jit_off && std::env::var_os("QB_JIT").is_none() {
            return None;
        }
        let t = Tiering::from_env();
        JitState::new(m, t.mode, t.threshold)
    }

    pub(crate) fn failure(&self) -> Option<String> {
        self.tier.failure().map(str::to_string)
    }

    /// Cheap pre-check at every back-edge: is this loop header ever entered natively?
    #[inline(always)]
    pub(crate) fn wants(&self, pc: u32) -> bool {
        // a program the compiler gave up on stays in the VM: asking again at every
        // loop edge made its loops slower than with the JIT off
        !self.skip[pc as usize] && self.tier.failure().is_none()
    }

    /// Is function `f` entered natively at a CALL from the VM? (Otherwise only its
    /// loops are.)
    #[inline(always)]
    pub(crate) fn wants_call(&self, f: u32) -> bool {
        self.calls[f as usize]
    }

    fn func_of(&self, pc: u32) -> u32 {
        self.func_at[pc as usize]
    }

    /// Enters native code at `pc` once it is compiled.
    ///
    /// # Safety
    /// `np` is the VM's current window of the function containing `pc`,
    /// `globals` its module frame, `user` the VM that `cb` expects.
    ///
    /// Takes the state as a raw pointer: native code calls back into the VM
    /// (`vm_op`), which reaches this state again (nested entries, the GOSUB
    /// stack), so no reference to it, to its context or to the compiled code
    /// is held while native code runs.
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn enter(
        this: *mut JitState,
        pc: u32,
        np: *mut u64,
        globals: *mut u64,
        ev: *const AtomicU32,
        mask: u32,
        user: *mut core::ffi::c_void,
        hosts: &Hosts,
        tables: [*mut u64; 2],
        mviews: &[qb_jit::ctx::MemView],
        strs: [*const u8; 2],
    ) -> Option<Result<(u32, bool), (i32, u32)>> {
        let (f, ctx): (qb_jit::NativeFn, *mut Ctx) = {
            // SAFETY: caller contract (`this` is the VM's live state); this borrow ends
            // before native code runs
            let st = unsafe { &mut *this };
            if st.skip[pc as usize] {
                return None;
            }
            let func = st.func_of(pc);
            // (the compiled code stays until the state is dropped)
            let f = match st.tier.tick(func, pc) {
                Tick::Run(f) => f,
                Tick::Cold => return None,
                Tick::Compile => match st.part(func, hosts) {
                    Ok(part) => st.tier.compile(part, func)?,
                    Err(e) => {
                        st.tier.give_up(e);
                        return None;
                    }
                },
            };
            let ctx = &mut *st.ctx;
            ctx.reset_exit();
            ctx.globals = globals;
            ctx.ev_ptr = ev;
            ctx.ev_mask = mask;
            ctx.user = user;
            ctx.tables = tables;
            ctx.strs = strs;
            ctx.mviews = mviews.as_ptr();
            ctx.mviews_len = mviews.len() as u64;
            st.entries += 1;
            (f, ctx)
        };
        // SAFETY: caller contract; the frame layout is the VM window.
        let st = unsafe { f(ctx, np, pc) };
        // SAFETY: native code has returned; the context lives in the state
        let ctx = unsafe { &*ctx };
        Some(match st {
            status::DEOPT => Ok((ctx.exit_pc, false)),
            status::EVENT => Ok((ctx.exit_pc, true)),
            status::ERROR => Err((ctx.err, ctx.exit_pc)),
            status::END => Ok((u32::MAX, false)),
            // no other status comes out of VM-lowered code; should a code generator bug
            // make one, the program stops with an error instead of the process aborting
            _ => Err((qb_runtime::error::code::INTERNAL_ERROR, ctx.exit_pc)),
        })
    }

    /// GOSUB return pcs on the native stack.
    pub(crate) fn gosub_len(&self) -> u32 {
        self.ctx.gosub_len
    }

    pub(crate) fn gosub_push(&mut self, ret: u32) -> bool {
        let c = &mut *self.ctx;
        if c.gosub_len >= c.gosub_cap {
            return false;
        }
        // SAFETY: below capacity.
        unsafe { *c.gosub.add(c.gosub_len as usize) = ret };
        c.gosub_len += 1;
        true
    }

    /// Removes and returns the entries above `base`, bottom first.
    pub(crate) fn gosub_take(&mut self, base: u32) -> Vec<u32> {
        let v = self.ctx.gosub_stack()[base as usize..].to_vec();
        self.ctx.gosub_len = base;
        v
    }

    pub(crate) fn set_gosub_base(&mut self, base: u32) {
        self.ctx.gosub_base = base;
    }

    /// Native call frames left behind by the last exit, outermost first:
    /// (VM function, its registers, pc of the CALL in the parent).
    pub(crate) fn take_frames(&mut self) -> Vec<(u32, Vec<u64>, u32)> {
        let ctx = &mut *self.ctx;
        if ctx.chain.is_empty() {
            return Vec::new();
        }
        // (native code ran, so there is a plan)
        let Some(plan) = self.plan.as_ref() else {
            ctx.chain.clear();
            return Vec::new();
        };
        // SAFETY: the bytecode module outlives the VM that owns this state.
        let m = unsafe { &*self.bc };
        let mut v: Vec<(u32, Vec<u64>, u32)> = ctx
            .chain
            .drain(..)
            .map(|c| {
                let (vf, callver) = plan.vm_func(c.func as usize);
                debug_assert!(callver, "call version");
                let n = m.funcs[vf].n_num() as usize;
                // SAFETY: the frame is in the context arena, untouched since the exit.
                let regs = unsafe { core::slice::from_raw_parts(c.frame, n) }.to_vec();
                let vf = vf as u32;
                (vf, regs, c.ret_pc)
            })
            .collect();
        v.reverse();
        v
    }
}
