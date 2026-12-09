//! A large QIR text is parsed on several threads: the module and the errors must be
//! the same as on one thread.

use qb_ir::{parse, parse_one_thread, validate};

/// A valid program of about `funcs` functions, well above the size where the
/// parse goes parallel, with module directives (DATA, labels, include files,
/// meta lines) spread through the functions.
fn big_program(funcs: usize) -> String {
    let mut s = String::from("QIR 1\nmeta console only\nsrcfile 0 x612E6269\ntype P 8\nfield X i32 0\nfield Y i32 4\nendtype\nglobal $G i32\n");
    s.push_str("func main\nline 1\n");
    for k in 0..funcs {
        s.push_str(&format!("call F{k}\n"));
    }
    s.push_str("end\nendfunc\n");
    for k in 0..funcs {
        s.push_str(&format!("func F{k}\nlocal $X i32\n"));
        if k % 50 == 7 {
            // directives inside functions: DATA indexes and srcfile numbers count
            // across the whole program
            s.push_str(&format!("datalabel D{k}\ndata x{:02X}\ndata x\nsrcfile {} x{:02X}\nmeta note {k}\n", k % 256, k / 50 + 1, k % 256));
        }
        for j in 0..40 {
            s.push_str(&format!("line {j}\nincline {j} 0\nconst.i32 %{j} {j}\nstore.i32 $X %{j}\nlabel L{j}\n"));
        }
        s.push_str("load.i32 %100 $X\nstore.i32 $G %100\nret\nendfunc\n");
    }
    s
}

#[test]
fn same_module_as_one_thread() {
    let src = big_program(800);
    assert!(src.len() > 1 << 20, "the test program must be large enough to be parsed in parts");
    let one = parse_one_thread(&src).expect("one thread");
    let par = parse(&src).expect("parallel");
    assert_eq!(par, one);
    assert_eq!(par.funcs.len(), 801);
    assert_eq!(par.srcfiles.len(), 801 / 50 + 1);
    // DATA labels point at the same items as in program order
    assert_eq!(par.data_labels, one.data_labels);
    validate(&par).expect("valid");
}

#[test]
fn same_error_as_one_thread() {
    let src = big_program(800);
    // inserted as the last line of function F699, deep in the text
    let at = src.find("func F700\n").expect("anchor");
    for (line, what) in [("bogus.i32 %1 %2", "an unknown instruction"), ("srcfile 99 x41", "a srcfile out of order"), ("endfunc", "an endfunc too many")] {
        let broken = format!("{}{line}\n{}", &src[..at], &src[at..]);
        let one = parse_one_thread(&broken).expect_err(what);
        let par = parse(&broken).expect_err(what);
        assert_eq!(par, one, "{what}");
    }
}

#[test]
fn text_that_is_not_ascii_parses_as_on_one_thread() {
    // notes in Thai between the functions: the equal shares of the text end inside
    // a character, where cutting the text panicked
    let src = big_program(800).replace("\nfunc F", &format!("\nmeta note {}\nfunc F", "ไทย".repeat(30)));
    let one = parse_one_thread(&src).expect("one thread");
    let par = parse(&src).expect("parallel");
    assert_eq!(par, one);
}
