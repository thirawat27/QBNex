//! Programs of `fixtures/core/` (`qb --emit-ir` output of the `.bas` next to
//! each): string BYREF parameters that outlive a REDIM of their array, SHARED
//! variables seen by a callback, and LBOUND/UBOUND in both storage modes.

use qb_jit::tier::Mode;

fn run(src: &str, mode: Mode) -> String {
    let m = qb_exec::compile(src).unwrap_or_else(|e| panic!("load: {e:?}"));
    let mut out = Vec::new();
    let r = {
        let mut vm = qb_exec::Vm::new(&m, &mut out);
        vm.set_jit(mode, 1);
        vm.run_status()
    };
    let o = String::from_utf8_lossy(&out).replace("\r\n", "\n");
    match r {
        Ok(c) => format!("{o}<exit {c}>"),
        Err(e) => format!("{o}<error {} line {}>", e.code, e.line),
    }
}

fn both(src: &str, expected: &str) {
    assert_eq!(run(src, Mode::Off), expected);
    assert_eq!(run(src, Mode::Eager), expected);
}

/// A string parameter that refers to an element of a SHARED array keeps a
/// storage slot of its own after the SUB redimensions or erases the array:
/// strings created afterwards must not take over that slot's text.
#[test]
fn string_parameter_survives_redim_of_its_array() {
    both(
        include_str!("fixtures/core/redim_byref.qir"),
        "s: b=hello p=zz\nafter s: b=hello\nsp: b=hello p=zz\nafter sp: b=hello\nsq: b=hello p=zz a2=\nafter sq: b=hello a2=\nse: b=hello p=zz\nafter se: b=hello\n<exit 0>",
    );
}

/// A callback reached through a library call sees the SHARED variables the
/// suspended SUB has by reference, and its changes stay.
#[test]
fn callback_sees_shared_variables_passed_by_reference() {
    both(include_str!("fixtures/core/callback_shared.qir"), "cb: hi 10 \nrun: hi+ 11 \nmain: hi+! 11 \n<exit 0>");
}

/// LBOUND/UBOUND are LONG (the QIR result type is i32): both storage modes
/// give the same value for bounds past the LONG range.
#[test]
fn bounds_are_long_in_both_modes() {
    let expected = " 2147483640 -2147483646 \n<exit 0>";
    both(include_str!("fixtures/core/ubound_reg.qir"), expected);
    both(include_str!("fixtures/core/ubound_mem.qir"), expected);
}
