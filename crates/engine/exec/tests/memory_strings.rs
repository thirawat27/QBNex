//! Strings kept in memory (array elements, STATIC strings) and global strings:
//! loads and stores reuse buffers (a performance optimization), so appending to an
//! element, copying one element to another, assigning a string to itself and
//! comparing elements must keep QBasic's values, interpreted and with the JIT.
//! `memory_strings.qir` is the compiler's output for `memory_strings.bas`.

use qb_exec::{compile, Vm};
use qb_jit::tier::Mode;

const PROG: &str = include_str!("fixtures/memstr/memory_strings.qir");
const EXPECTED: &str = " 80 -1  2 \nzzz 3 \nzzzzzz 6 \nxyxy\n";

fn run(mode: Mode) -> (String, Result<i32, (i32, u32)>) {
    let m = compile(PROG).unwrap_or_else(|e| panic!("load: {e:?}"));
    let mut out = Vec::new();
    let r = {
        let mut vm = Vm::new(&m, &mut out);
        vm.set_jit(mode, 1);
        vm.run_status().map_err(|e| (e.code, e.line))
    };
    (String::from_utf8_lossy(&out).replace("\r\n", "\n"), r)
}

#[test]
fn memory_and_global_strings_keep_their_values() {
    assert_eq!(run(Mode::Off), (EXPECTED.to_string(), Ok(0)));
}

#[test]
fn memory_and_global_strings_keep_their_values_jit() {
    assert_eq!(run(Mode::Eager), (EXPECTED.to_string(), Ok(0)));
}

/// The STRING fields of TYPE variables and arrays were never given back: a SUB with a
/// `DIM r AS Rec` of its own used more memory at every call. `type_strings.bas` also has
/// what must not be given back twice: SWAP, copies, bytes copied with `_MEM`, a field
/// passed to a SUB that REDIMs its array (after REDIM _PRESERVE the parameter read "").
#[test]
fn type_strings_go_with_their_variables() {
    const EXPECTED: &str = "seven 201  seven 7  one one\nli 1|ls 1|li 2|ls 2\nalpha ta beta tb d543210\nbeta tb alpha ta\nbeta tb alpha ta new 0new 50\n";
    let m = compile(include_str!("fixtures/memstr/type_strings.qir")).unwrap_or_else(|e| panic!("load: {e:?}"));
    for mode in [Mode::Off, Mode::Eager] {
        let mut out = Vec::new();
        let mut vm = Vm::new(&m, &mut out);
        vm.set_jit(mode, 1);
        let r = vm.run_status().map_err(|e| (e.code, e.line));
        let live: Vec<String> = vm.live_strings().iter().map(|s| String::from_utf8_lossy(s).into_owned()).collect();
        drop(vm);
        assert_eq!((String::from_utf8_lossy(&out).replace("\r\n", "\n").as_str(), r), (EXPECTED, Ok(0)), "{mode:?}");
        // the string that two variables name after `_MEMCOPY`, and the argument of `Deep$`
        // in the main program
        assert_eq!(live, ["raw", "d"], "{mode:?}: strings left in memory");
    }
}
