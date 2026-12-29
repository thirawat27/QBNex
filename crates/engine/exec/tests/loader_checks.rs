//! Loader and validator checks: fusions over a register shared by a widening
//! conversion, malformed QIR the loader refuses, bytecode the validator refuses.

use qb_exec::bytecode::Ins;

fn run(src: &str) -> String {
    let mut out = Vec::new();
    qb_exec::run_ir(src, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

/// `%5` (a widening cvt of `%4`) reuses `%4`'s VM register. The branch on `%5`
/// is its only use, but `%4` is read again afterwards: the compare must not be
/// fused into the branch (that left `%4`'s register unwritten).
#[test]
fn fused_branch_keeps_a_compare_read_through_a_widening_alias() {
    let src = "QIR 1\nmeta console only\nglobal $X& i32\nglobal $Y& i32\nglobal $B& i32\nfunc main\nline 1\n\
const.i32 %0 3\nstore.i32 $X& %0\nconst.i32 %1 5\nstore.i32 $Y& %1\n\
load.i32 %2 $X&\nload.i32 %3 $Y&\nlt.i32 %4 %2 %3\ncvt.i64.i32 %5 %4\njz %5 L1\nlabel L1\nstore.i32 $B& %4\n\
load.i32 %6 $B&\ncvt.i64.i32 %7 %6\nconst.i32 %8 0\nrt PRINTN.i64 %8 %7\nrt PRINTNL %8\nend\nendfunc\n";
    assert_eq!(run(src).trim(), "-1");
}

#[test]
fn sparse_register_numbers_are_refused() {
    let src = "QIR 1\nmeta console only\nfunc main\nconst.i32 %16000000 1\nend\nendfunc\n";
    let e = qb_exec::compile(src).unwrap_err();
    assert!(format!("{e:?}").contains("far above"), "{e:?}");
}

#[test]
fn memory_variable_index_is_validated() {
    // a TYPE variable: memory mode, storage made by `newv`
    let src = "QIR 1\nmeta console only\ntype P 4\nfield X i32 0\nendtype\nfunc main\nlocal $V udt:P\nline 1\nend\nendfunc\nfunc F\nlocal $W udt:P\nret\nendfunc\n";
    let mut m = qb_exec::compile(src).unwrap();
    m.validate().unwrap();
    let k = m.code.iter().position(|i| matches!(i, Ins::NewV { .. })).expect("newv");
    if let Ins::NewV { v, .. } = &mut m.code[k] {
        *v = 9999;
    }
    assert!(m.validate().unwrap_err().contains("memory variable"));
}

const SUBS: &str = include_str!("fixtures/corpus/control_subs_functions.qir");

/// `take.s` swaps two frame registers: a module-level or memory string as its
/// source is refused before running, not a panic of the VM.
#[test]
fn take_s_needs_a_register_source() {
    use qb_exec::bytecode::{GS, M};
    let mut m = qb_exec::compile(SUBS).unwrap();
    assert!(m.funcs[0].n_str >= 1);
    let main = m.funcs[0].entry as usize;
    for s in [GS, M] {
        m.code[main] = Ins::TakeS { d: 0, s };
        assert!(m.validate().is_err(), "take.s with source {s:#x} accepted");
    }
}

/// The arguments of `put.s` (`MID$(s$, 2, 1) = "x"`) are checked like those of `rt`.
#[test]
fn put_s_arguments_are_validated() {
    use qb_exec::bytecode::Ty;
    let src = "QIR 1\nmeta console only\nfunc main\nlocal $S str\nconst.str %0 x6162\nstore.str $S %0\nload.str %1 $S\nconst.i32 %2 2\nconst.str %3 x78\nrt %4 MIDSET %1 %2 %3\nstore.str $S %4\nend\nendfunc\n";
    let mut m = qb_exec::compile(src).unwrap();
    m.validate().unwrap();
    let args = m.code.iter().find_map(|i| if let Ins::PutS { args, .. } = *i { Some(args) } else { None }).expect("put.s");
    m.bargs[args as usize] = vec![(9999, Ty::I32)];
    assert!(m.validate().is_err());
}

/// A BYVAL string argument is read as a register or a constant only.
#[test]
fn string_argument_needs_a_register_or_constant() {
    use qb_exec::bytecode::{Arg, M, Slot};
    let mut m = qb_exec::compile(SUBS).unwrap();
    let (c, j) = m
        .calls
        .iter()
        .enumerate()
        .find_map(|(c, d)| {
            let f = m.code.iter().find_map(|i| match *i {
                Ins::Call { f, desc } if desc as usize == c => Some(f),
                _ => None,
            })?;
            let j = m.funcs[f as usize].params.iter().position(|p| matches!(p, Slot::S(_)))?;
            (j < d.args.len()).then_some((c, j))
        })
        .expect("a call with a string parameter");
    m.calls[c].args[j] = Arg::S(M);
    assert!(m.validate().is_err());
}
