//! `_MEMFILL` from a source address: the pattern length comes from the
//! program, so a negative one is error 301 (as for the destination length),
//! not a slice of `usize::MAX` bytes read from the source.

fn run(src: &str) -> String {
    let mut b = Vec::new();
    let r = qb_exec::run_ir_status(src, &mut b);
    let o = String::from_utf8_lossy(&b).into_owned();
    match r {
        Ok(c) => format!("{o}<exit {c}>"),
        Err(e) => format!("{o}<error {} line {}>", e.code, e.line),
    }
}

fn prog(pattern_len: i64) -> String {
    format!(
        r#"QIR 1
meta console only
type T__MEM 56
field OFFSET i64 0
field SIZE i64 8
field __LOCK_ID i64 16
field __LOCK_OFFSET i64 24
field TYPE i64 32
field ELEMENTSIZE i64 40
field IMAGE i32 48
field SOUND i32 52
endtype
global $M udt:T__MEM
func main
local $~T1 u8
line 2
addr %0 $M
const.i64 %1 4
rt _MEMNEW %0 %1
line 3
ld.i64 %2 %0 0
const.i64 %3 4
const.i32 %4 65
cvt.u8.i32 %5 %4
store.u8 $~T1 %5
addr %6 $~T1
const.i64 %7 {pattern_len}
rt _MEMFILLP %0 %2 %3 %6 %7
line 4
end
endfunc
"#
    )
}

#[test]
fn negative_pattern_length_is_error_301() {
    assert_eq!(run(&prog(-1)), "<error 301 line 3>");
}

#[test]
fn one_byte_pattern_fills() {
    assert_eq!(run(&prog(1)), "<exit 0>");
}
