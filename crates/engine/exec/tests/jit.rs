//! The JIT tier must give exactly the VM's results. Every program in
//! `tests/fixtures/jit/` (BASIC source + the QIR `qb --ir` made of it) runs
//! interpreted only and with native code entered at the first loop back-edge
//! (hot and eager); output, exit status and error must match, and native code
//! must actually have run.

use std::path::Path;

use qb_exec::{compile, Vm};
use qb_jit::tier::Mode;

fn src(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/jit").join(format!("{name}.qir"));
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[derive(Debug, PartialEq)]
struct Run {
    out: String,
    result: Result<i32, (i32, u32)>,
    entries: u64,
}

fn run_mode(src: &str, mode: Mode) -> Run {
    let m = compile(src).unwrap_or_else(|e| panic!("load: {e:?}"));
    let mut out = Vec::new();
    let (result, entries, fail) = {
        let mut vm = Vm::new(&m, &mut out);
        vm.set_jit(mode, 1);
        let r = vm.run_status().map_err(|e| (e.code, e.line));
        (r, vm.jit_entries(), vm.jit_failure())
    };
    assert!(fail.is_none(), "JIT compile failed: {fail:?}");
    Run { out: String::from_utf8(out).unwrap(), result, entries }
}

/// Runs a fixture all three ways, checks equality and that native code ran.
fn same(name: &str) -> Run {
    same_src(name, &src(name))
}

fn same_src(name: &str, p: &str) -> Run {
    let vm = run_mode(p, Mode::Off);
    let hot = run_mode(p, Mode::Hot);
    let eager = run_mode(p, Mode::Eager);
    assert_eq!((&vm.out, &vm.result), (&hot.out, &hot.result), "VM vs JIT (hot): {name}");
    assert_eq!((&vm.out, &vm.result), (&eager.out, &eager.result), "VM vs JIT (eager): {name}");
    assert!(eager.entries > 0, "native code never entered: {name}");
    vm
}

#[test]
fn numeric_loop() {
    let expect: i64 = (1..=100000).map(|i| i % 7).sum();
    assert_eq!(same("numeric_loop").out, format!(" {expect} \n"));
}

#[test]
fn integer_wrap_and_negative_step() {
    same("integer_wrap_negative_step");
}

#[test]
fn single_and_double_loop() {
    same("single_double_loop");
}

#[test]
fn strings_in_a_loop_go_through_the_vm() {
    let out = same("strings_in_loop").out;
    assert!(out.starts_with("BCD"), "{out}");
}

#[test]
fn arrays_in_a_loop() {
    assert_eq!(same("arrays_in_loop").out, " 338350 \n");
}

#[test]
fn error_inside_native_loop_resumes_next() {
    same("error_resume_next_in_loop");
}

#[test]
fn float_to_integer_store_wraps_like_the_earlier_back_end() {
    same("unhandled_overflow_in_loop");
}

#[test]
fn sub_called_from_a_hot_loop() {
    assert_eq!(same("sub_from_hot_loop").out, " 2550 \n");
}

#[test]
fn print_inside_loop() {
    assert_eq!(same("print_in_loop").out, " 1 , 2 , 3 , 4 , 5 ,\n");
}

#[test]
fn array_bounds_errors_from_native_code() {
    same("array_bounds_errors");
}

#[test]
fn gosub_return_in_a_hot_loop() {
    let c: i64 = (1..=300).sum::<i64>() + (1..=300).filter(|i| i % 7 == 0).sum::<i64>();
    assert_eq!(same("gosub_return_in_loop").out, format!(" {c}  42 \n"));
}

#[test]
fn return_without_gosub_from_native_code() {
    assert_eq!(same("return_without_gosub").result.map_err(|e| e.0), Err(3));
}

#[test]
fn shared_variable_changed_by_sub_called_from_native_main() {
    same("shared_changed_by_sub");
}

#[test]
fn recursive_function_from_native_loop_and_end_inside_sub() {
    let out = same("recursion_and_end_in_sub").out;
    assert!(!out.contains("no"), "{out}");
}

#[test]
fn native_sub_with_byref_and_function_results() {
    let t: i64 = (1..=2000i64).map(|i| i * i % 1000).sum();
    assert_eq!(same("native_byref_and_function").out, format!(" 2000  {t} \n"));
}

#[test]
fn error_inside_native_callee_resumes_next_in_the_callee() {
    same("error_inside_callee");
}

#[test]
fn deep_native_recursion_hands_over_to_the_vm() {
    assert_eq!(same("deep_recursion").out, " 9000 \n");
}

#[test]
fn end_and_gosub_inside_native_callee() {
    let out = same("end_and_gosub_in_callee").out;
    assert!(!out.contains("no"), "{out}");
}

#[test]
fn byref_shared_variable_through_two_native_levels() {
    same("byref_shared_two_levels");
}

#[test]
fn return_from_native_code_to_a_gosub_the_vm_made() {
    assert_eq!(same("gosub_into_native_loop").out, " 500500  1 \n");
}

#[test]
fn gosub_entries_survive_a_vm_call_from_native_code() {
    same("gosub_calls_vm_sub");
}

#[test]
fn string_select_case_and_rt_builtins_in_native_code() {
    let b: i64 = (1..=3000i64).filter(|i| i % 3 == 1).sum();
    assert_eq!(same("select_string_in_loop").out, format!(" 1000  {b}  1000 \n"));
}

#[test]
fn float80_function_result_in_a_hot_loop() {
    assert_eq!(same("float_function_result").out, " 2250750 \n");
}

#[test]
fn variable_set_every_turn_is_right_after_an_error() {
    same("last_value_after_error");
}

/// A `_FLOAT` register that held an integer and then holds an unsigned one gives the second
/// (native code reads an integer back from where it came).
#[test]
fn float80_register_reused_for_an_unsigned_integer() {
    let src = "QIR 1
func main
local $I i32
local $S f64
const.i32 %0 0
store.i32 $I %0
const.f64 %20 0
store.f64 $S %20
label L
load.i32 %1 $I
const.i32 %2 1
add.i32 %3 %1 %2
store.i32 $I %3
cvt.f80.i32 %4 %3
cvt.u64.i32 %5 %3
mul.u64 %6 %5 %5
cvt.f80.u64 %4 %6
cvt.f64.f80 %7 %4
load.f64 %8 $S
add.f64 %9 %8 %7
store.f64 $S %9
load.i32 %10 $I
const.i32 %11 10
lt.i32 %12 %10 %11
jnz %12 L
load.f64 %13 $S
rt PRINTN.f64 %0 %13
rt PRINTNL %0
end
endfunc
";
    assert_eq!(same_src("float80_register_reused", src).out, " 385 \n");
}

#[test]
fn float_conversions_the_vm_keeps_for_itself() {
    assert_eq!(same("float_to_unsigned64_and_assert").out, "fails 500 \n 501  18446744073709551610 \n");
}

/// `FOR i = start TO limit STEP step`, left after six turns, as the compiler writes it;
/// prints the turns and `i`. `at_run_time`: the JIT does not know STEP; else the program
/// has an error handler, with which no limit or STEP counts as known.
fn for_left_early(ty: &str, start: i64, limit: i64, step: i64, at_run_time: bool) -> String {
    let (handler, set_step) = if at_run_time {
        let text: String = step.to_string().bytes().map(|b| format!("{b:02x}")).collect();
        ("", format!("const.str %4 x{text}\nrt %5 VAL.f80 %4\ncvt.i64.f80 %6 %5"))
    } else {
        ("onerror L_H\n", format!("const.i64 %6 {step}"))
    };
    format!(
        "QIR 1
meta console only
global $I {ty}
global $N i64
global $LIMIT i64
datalabel L_H
func main
local $~T1 i64
local $~T2 i64
local $~T3 i64
line 1
{handler}const.i64 %1 {limit}
store.i64 $LIMIT %1
{set_step}
store.i64 $~T3 %6
const.i64 %7 {start}
store.i64 $~T1 %7
load.i64 %8 $LIMIT
store.i64 $~T2 %8
jmp ~F1.E
label ~F1.T
load.{ty} %10 $I
cvt.i64.{ty} %11 %10
load.i64 %12 $~T3
add.i64 %13 %12 %11
store.i64 $~T1 %13
label ~F1.E
load.i64 %14 $~T1
cvt.{ty}.i64 %15 %14
store.{ty} $I %15
load.i64 %16 $~T3
const.i64 %17 0
lt.i64 %18 %16 %17
jz %18 ~F1.P
load.i64 %19 $~T2
lt.i64 %20 %14 %19
jnz %20 ~F1.X
jmp ~F1.B
label ~F1.P
load.i64 %21 $~T2
gt.i64 %22 %14 %21
jnz %22 ~F1.X
label ~F1.B
line 2
load.i64 %23 $N
const.i64 %24 1
add.i64 %25 %23 %24
store.i64 $N %25
load.i64 %26 $N
const.i64 %27 5
gt.i64 %28 %26 %27
jz %28 ~I1
jmp ~F1.X
label ~I1
jmp ~F1.T
label ~F1.X
line 3
const.i32 %30 0
load.i64 %31 $N
rt PRINTN.i64 %30 %31
load.{ty} %32 $I
cvt.i64.{ty} %33 %32
rt PRINTN.i64 %30 %33
rt PRINTNL %30
end
label L_H
resume next
end
endfunc
"
    )
}

/// `counter - limit` does not fit in 64 bits in the first four: the loop still goes on
/// until the program leaves it.
#[test]
fn for_limits_near_the_ends_of_integer64() {
    for (start, limit, step, left) in [
        (-10, i64::MAX, 1, -5),
        (10, i64::MIN, -1, 5),
        (-10, i64::MAX - 3, 1, -5),
        (10, i64::MIN + 5, -1, 5),
        (-10, 100, 1, -5),
        (10, -100, -1, 5),
    ] {
        for ty in ["i16", "i32"] {
            for at_run_time in [false, true] {
                let name = format!("{ty} {start} TO {limit} STEP {step}, at run time: {at_run_time}");
                let p = for_left_early(ty, start, limit, step, at_run_time);
                assert_eq!(same_src(&name, &p).out, format!(" 6 {left:2} \n"), "{name}");
            }
        }
    }
}
