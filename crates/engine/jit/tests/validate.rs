//! What the code generator relies on is checked before it runs: a module that breaks a rule
//! is refused with a message, never compiled to code that reads the wrong bytes.

mod common;
use common::{module, Fb};
use qb_jit::mir::*;

/// One slot of every type, in the order of the constants below.
const SLOTS: [Ty; 6] = [Ty::I16, Ty::I32, Ty::I64, Ty::F32, Ty::F64, Ty::Ptr];
const I16: Reg = 0;
const I32: Reg = 1;
const I64: Reg = 2;
const F64: Reg = 4;
const PTR: Reg = 5;
/// A slot the function does not have.
const NONE: Reg = 6;

/// A callee `FUNCTION half#(n&)`.
fn callee() -> Func {
    let mut f = Fb::new("half");
    f.param(Ty::I32);
    let r = f.slot(Ty::F64);
    f.f.ret = Some(r);
    f.f
}

/// A module of `half` and a function with [`SLOTS`] that `build` fills in; one LONG global.
fn with(build: impl FnOnce(&mut Fb)) -> Module {
    let mut f = Fb::new("main");
    for t in SLOTS {
        f.slot(t);
    }
    build(&mut f);
    module(vec![f.f, callee()], vec![Ty::I32])
}

fn one(i: Inst) -> Module {
    with(|f| f.i(i))
}

fn refused(m: &Module, why: &str) {
    let e = m.validate().expect_err(why).0;
    assert!(e.contains(why), "{e:?} does not say {why:?}");
    assert!(e.contains("main"), "{e:?} does not name the function");
    // and the compiler asks before it generates anything
    assert!(qb_jit::compile(m, qb_jit::Target::Host).is_err(), "{why}");
}

fn call(args: Vec<Arg>, dst: Option<Reg>) -> Inst {
    Inst::Call { func: 1, args, dst, pc: 0, back: vec![] }
}

#[test]
fn a_correct_module_passes() {
    let m = with(|f| {
        f.ci(I32, 7);
        f.cf(F64, 0.5);
        f.bin(BinOp::Add, I32, I32, I32);
        f.bin(BinOp::FDiv, F64, F64, F64);
        f.bin(BinOp::Shl, I64, I64, I64);
        f.i(Inst::Cmp { cc: Cc::ULt, dst: I16, a: I64, b: I64 });
        f.i(Inst::GStore { slot: 0, src: I32 });
        f.i(Inst::AddrOf { dst: PTR, slot: I32 });
        f.i(call(vec![Arg::Val(I32)], Some(F64)));
        f.t(Term::Br { cond: I16, then: 0, els: 0 });
    });
    assert_eq!(m.validate(), Ok(()));
}

#[test]
fn slots_and_blocks_out_of_range() {
    refused(&one(Inst::Mov { dst: NONE, src: I32 }), "slot 6 out of range");
    refused(&one(Inst::GLoad { dst: I32, slot: 1 }), "global out of range");
    refused(&one(Inst::Host { f: u32::MAX, args: vec![], dst: None }), "host id");
    refused(&one(Inst::Call { func: 2, args: vec![], dst: None, pc: 0, back: vec![] }), "call target");
    for t in [
        Term::Jmp(1),
        Term::Goto(1),
        Term::Br { cond: I16, then: 0, els: 1 },
        Term::BrNoPoll { cond: I16, then: 1, els: 0 },
        Term::Gosub { target: 0, ret: 1, ret_pc: 0 },
    ] {
        refused(&with(|f| f.t(t)), "bad target 1");
    }
}

#[test]
fn operands_of_the_wrong_type() {
    refused(&one(Inst::Mov { dst: I32, src: I64 }), "Mov type mismatch");
    refused(&one(Inst::Const { dst: I32, imm: Imm::F(1.0) }), "float constant into int slot");
    refused(&one(Inst::Bitcast { dst: I32, src: F64 }), "Bitcast");
    refused(&one(Inst::Not { dst: F64, src: F64 }), "NOT on float");
    refused(&one(Inst::GLoad { dst: I64, slot: 0 }), "GLoad type");
    refused(&one(Inst::GStore { slot: 0, src: F64 }), "GStore type");
    refused(&one(Inst::AddrOf { dst: I64, slot: I32 }), "AddrOf");
    refused(&one(Inst::Cmp { cc: Cc::Lt, dst: F64, a: I32, b: I32 }), "Cmp types");
    refused(&one(Inst::Cmp { cc: Cc::ULt, dst: I16, a: F64, b: F64 }), "unsigned compare of floats");
    refused(&one(Inst::Math { op: MathOp::Sqrt, dst: I64, src: I64 }), "Math Sqrt");
    refused(&one(Inst::Trap { cond: F64, code: 5 }), "trap on float");
    refused(&one(Inst::MLoad { dst: I32, ptr: PTR, off: 0, mem: MemTy::I32 }), "memory access types");
    refused(&with(|f| f.t(Term::Br { cond: F64, then: 0, els: 0 })), "branch on float");
}

#[test]
fn operators_that_a_type_does_not_have() {
    let bin = |op, r: Reg| one(Inst::Bin { op, dst: r, a: r, b: r });
    for op in [BinOp::FDiv, BinOp::Pow] {
        refused(&bin(op, I64), &format!("{op:?} on I64"));
    }
    for op in [BinOp::IDiv, BinOp::Mod, BinOp::And, BinOp::Shl] {
        refused(&bin(op, F64), &format!("{op:?} on F64"));
    }
    // these are worked out in 64 bits only
    for op in [BinOp::UDiv, BinOp::UMod, BinOp::Shl, BinOp::Shr, BinOp::UShr] {
        refused(&bin(op, I32), &format!("{op:?} on I32"));
    }
    refused(&bin(BinOp::Add, PTR), "Bin operand types");
    refused(&one(Inst::Bin { op: BinOp::Add, dst: I64, a: I64, b: I32 }), "Bin operand types");
}

#[test]
fn calls_that_do_not_match_the_callee() {
    refused(&one(call(vec![], Some(F64))), "call half: arity");
    refused(&one(call(vec![Arg::Val(I64)], Some(F64))), "call arg type");
    refused(&one(call(vec![Arg::Ref(I32)], Some(F64))), "BYREF param must be Ptr");
    refused(&one(call(vec![Arg::Val(I32)], Some(I32))), "call result type");
    let mut m = one(call(vec![Arg::Val(I32)], Some(F64)));
    m.funcs[1].ret = None;
    refused(&m, "call result of a SUB");
    refused(&one(Inst::VmOp { op: 1, reads: vec![], writes: vec![] }), "VmOp without a VM callback");
}

/// A parameter or a result in a slot past the frame would never reach the caller.
#[test]
fn parameters_and_results_live_in_the_frame() {
    let short = |param: Option<Reg>, ret: Option<Reg>| {
        with(|f| {
            f.f.params.extend(param);
            f.f.ret = ret;
            f.f.frame_len = Some(2);
        })
    };
    assert_eq!(short(Some(I16), Some(I32)).validate(), Ok(()));
    refused(&short(Some(I64), None), "parameter slot 2 is a temporary");
    refused(&short(None, Some(I64)), "result slot 2 is a temporary");
}

/// A part may hold functions without a body (compiled before); a whole module may not.
#[test]
fn only_a_part_may_hold_functions_without_a_body() {
    let mut m = one(call(vec![Arg::Val(I32)], Some(F64)));
    m.funcs[1] = m.funcs[1].signature();
    assert_eq!(m.validate_part(), Ok(()));
    let e = m.validate().unwrap_err().0;
    assert!(e.contains("half") && e.contains("no blocks"), "{e}");
}
