//! When code is compiled, and what happens to a program whose code cannot be.

mod common;
use common::{module, Fb};
use qb_jit::mir::*;
use qb_jit::tier::{Mode, Tick, Tiering, BACKGROUND_INSTS};
use qb_jit::{status, Ctx, NativeFn, Target};

/// Function `n` of the module stores `10 + n` in its only slot.
fn two_functions() -> Module {
    let f = |v: i64| {
        let mut f = Fb::new("f");
        let r = f.slot(Ty::I64);
        f.ci(r, v);
        f.f
    };
    module(vec![f(10), f(11)], vec![])
}

/// `m` as a part that holds the body of function `keep` only.
fn part(m: &Module, keep: usize) -> Module {
    let mut m = m.clone();
    for (_, f) in m.funcs.iter_mut().enumerate().filter(|(i, _)| *i != keep) {
        *f = f.signature();
    }
    m
}

fn result_of(f: NativeFn) -> u64 {
    let mut ctx = Ctx::with_capacity(core::ptr::null_mut(), 64, 1 << 12);
    let mut frame = [0u64; 1];
    // SAFETY: the frame holds the one slot of the function, which uses no globals; the
    // `Tiering` that owns the code is alive in every test.
    let st = unsafe { f(&mut *ctx, frame.as_mut_ptr(), ENTRY_CALL) };
    assert_eq!(st, status::OK);
    frame[0]
}

fn cold(t: &mut Tiering, func: FuncId, pc: u32) -> bool {
    matches!(t.tick(func, pc), Tick::Cold)
}

fn wants_compile(t: &mut Tiering, func: FuncId, pc: u32) -> bool {
    matches!(t.tick(func, pc), Tick::Compile)
}

/// Every place counts for itself: two loops half as hot as the threshold are not hot.
#[test]
fn a_place_gets_hot_on_its_own() {
    let mut t = Tiering::new(Mode::Hot, 3);
    for pc in [ENTRY_CALL, 40] {
        assert!(cold(&mut t, 0, pc) && cold(&mut t, 0, pc));
    }
    assert!(cold(&mut t, 1, 40), "the same pc of another function");
    assert!(wants_compile(&mut t, 0, 40));
    // a threshold of 0 is the first arrival, not never
    assert!(wants_compile(&mut Tiering::new(Mode::Hot, 0), 0, 0));
}

#[test]
fn modes_at_both_ends() {
    let mut off = Tiering::new(Mode::Off, 1);
    assert!((0..10).all(|_| cold(&mut off, 0, 0)));
    assert!(wants_compile(&mut Tiering::new(Mode::Eager, 1000), 0, 0));
}

/// A function compiled later does not take the code of the ones before it away.
#[test]
fn compiled_functions_run_and_the_others_stay_cold() {
    let m = two_functions();
    let mut t = Tiering::new(Mode::Hot, 2);
    let f = t.compile(part(&m, 1), 1).expect("compiled at once");
    assert_eq!(result_of(f), 11);
    assert!(matches!(t.tick(1, 7), Tick::Run(g) if g as usize == f as usize), "at the first arrival");
    assert!(cold(&mut t, 0, ENTRY_CALL));
    assert!(wants_compile(&mut t, 0, ENTRY_CALL));
    assert_eq!(result_of(t.compile(part(&m, 0), 0).unwrap()), 10);
    assert!(matches!(t.tick(1, 7), Tick::Run(g) if result_of(g) == 11));
}

/// Code that came with the program runs even where nothing is to be compiled.
#[test]
fn code_compiled_ahead_of_time_runs_at_once() {
    let mut t = Tiering::new(Mode::Off, 1000);
    t.preload(qb_jit::compile(&two_functions(), Target::Host).unwrap());
    assert!(matches!(t.tick(0, ENTRY_CALL), Tick::Run(f) if result_of(f) == 10));
}

/// After a failure the program goes on in the VM: nothing more is compiled, and what is
/// native already stays so.
#[test]
fn a_failure_ends_compiling_and_keeps_what_there_is() {
    let m = two_functions();
    let mut t = Tiering::new(Mode::Hot, 1);
    t.compile(part(&m, 1), 1).unwrap();
    assert_eq!(t.failure(), None);
    let mut bad = part(&m, 0);
    bad.funcs[0].blocks[0].term = Term::Jmp(99);
    assert!(t.compile(bad, 0).is_none());
    let why = t.failure().expect("a reason").to_string();
    assert!(why.contains("bad target 99"), "{why}");
    assert!((0..5).all(|_| cold(&mut t, 0, 0)));
    assert!(matches!(t.tick(1, 0), Tick::Run(f) if result_of(f) == 11));
    t.give_up("later".into());
    assert_eq!(t.failure(), Some(why.as_str()), "the first reason is the one to report");
}

/// Waits for the compiler thread as the VM does: it goes on, and asks at the next arrival.
fn wait_for(t: &mut Tiering, func: FuncId) -> Option<NativeFn> {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        match t.tick(func, 0) {
            Tick::Run(f) => return Some(f),
            Tick::Compile => panic!("asked to compile it a second time"),
            Tick::Cold if t.failure().is_some() => return None,
            Tick::Cold => assert!(std::time::Instant::now() < end, "the compiler thread never finished"),
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn a_big_part_is_compiled_while_the_vm_goes_on() {
    let mut m = part(&two_functions(), 0);
    let insts = &mut m.funcs[0].blocks[0].insts;
    insts.extend((0..BACKGROUND_INSTS as u32).map(|pc| Inst::At { pc }));
    let mut t = Tiering::new(Mode::Hot, 1);
    assert!(wants_compile(&mut t, 0, 0));
    assert!(t.compile(m.clone(), 0).is_none(), "the VM does not wait");
    assert_eq!(result_of(wait_for(&mut t, 0).expect("native code")), 10);

    // a failure on the thread arrives the same way
    m.funcs[0].blocks[0].term = Term::Jmp(99);
    let mut t = Tiering::new(Mode::Hot, 1);
    assert!(t.compile(m, 0).is_none());
    assert_eq!(t.failure(), None);
    assert!(wait_for(&mut t, 0).is_none());
    assert!(t.failure().unwrap().contains("bad target 99"));
}
