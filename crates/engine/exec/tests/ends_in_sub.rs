//! A program that ends inside a SUB or FUNCTION with an array parameter: the parameter is
//! a second handle of the caller's array, which was freed once for each of them (heap
//! corruption when the program ended).

use std::process::{Command, Stdio};

/// `a(5) AS LONG` and `s(3) AS STRING` go to SUB Qs, `a()` from there to FUNCTION f, which
/// prints a(1) and runs `END`.
const PROG: &str = "QIR 1
meta console only
global $A array i32
global $S array str
func main
line 1
const.i64 %0 0
const.i32 %1 5
dims $A 1 %0 %1
const.i64 %2 0
const.i32 %3 3
dims $S 1 %2 %3
line 2
const.i32 %4 1
const.str %6 x74657874
aaddr %5 $S %4
st.str %5 0 %6
line 3
aref %7 $A
aref %8 $S
call QS %7 %8
end
endfunc
func QS
param $P array i32 byref
param $T array str byref
line 4
const.i32 %0 1
const.i32 %2 7
aaddr %1 $P %0
st.i32 %1 0 %2
aref %8 $P
call %9 F %8
ret
endfunc
func F -> i32
param $Q array i32 byref
line 5
const.i32 %0 1
aaddr %1 $Q %0
ld.i32 %2 %1 0
cvt.i64.i32 %3 %2
rt %4 STR$.i64 %3
const.i32 %7 0
rt PRINTS %7 %4
rt PRINTNL %7
line 6
const.i64 %9 3
END
ret %0
endfunc
";

fn run(name: &str, end: &str, jit: &str) -> (Option<i32>, String) {
    let qir = std::env::temp_dir().join(format!("qb_exec_ends_in_sub_{}_{name}_{jit}.qir", std::process::id()));
    std::fs::write(&qir, PROG.replace("END\n", end)).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_qb-exec"))
        .arg(&qir)
        .env("QB_JIT", jit)
        .env("QBNEX_NO_ERROR_DIALOG", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&qir);
    (o.status.code(), String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"))
}

#[test]
fn a_program_may_end_in_a_procedure_with_an_array_parameter() {
    // a(9): subscript out of range, with no ON ERROR
    let failing = "const.i32 %10 9\naaddr %11 $Q %10\nld.i32 %12 %11 0\n";
    for (name, end, code) in [("system", "system %9\n", 3), ("end", "end\n", 0), ("error", failing, 1), ("return", "", 0)] {
        for jit in ["off", "eager"] {
            assert_eq!(run(name, end, jit), (Some(code), " 7\n".to_string()), "{name}, QB_JIT={jit}");
        }
    }
}
