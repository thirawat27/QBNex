//! Runtime builtins whose module depends on their arguments or state, and other
//! runtime checks, run as programs. `fixtures/rt/*.qir` are `qb --emit-ir`
//! output of the `.bas` next to them.
//!
//! The VM keeps, per builtin, the module of the runtime that answered it, and
//! skips the modules before it at the next call. A builtin that one module takes
//! only for some arguments (a file number, a TCP/IP handle, a VARPTR mirror) must
//! still reach that module after a later one answered it once.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rt").join(name);
    std::fs::read_to_string(p).unwrap()
}

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("qb_exec_rt_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Runs fixture `name` headless in a folder of its own with `stdin` (and the
/// window input script `script`); returns stdout + stderr and the exit code.
/// Panics after 30 s.
fn run(name: &str, stdin: &[u8], script: &str) -> String {
    let dir = tmpdir(name);
    std::fs::write(dir.join("prog.qir"), fixture(&format!("{name}.qir"))).unwrap();
    std::fs::write(dir.join("keys.input"), script).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_qb-exec"))
        .arg(dir.join("prog.qir"))
        .current_dir(&dir)
        .env("QBNEX_HEADLESS", "1")
        .env("QBNEX_INPUT_SCRIPT", dir.join("keys.input"))
        .env("QBNEX_NO_ERROR_DIALOG", "1")
        .env_remove("QBNEX_FB_CAPTURE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let mut out = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let mut err = child.stderr.take().unwrap();
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{name} did not end within 30 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = format!("{}{}<exit {}>", reader.join().unwrap(), err_reader.join().unwrap(), status.code().unwrap_or(-1));
    let _ = std::fs::remove_dir_all(&dir);
    text.replace("\r\n", "\n")
}

/// INPUT, LINE INPUT and INPUT$ from the console first, then from a file: the
/// file reads still read the file.
#[test]
fn file_input_after_console_input_reads_the_file() {
    let out = run("files_after_console", b"kbd\nkbd2\nk", "");
    assert_eq!(out, "[fromfile][line2][x]\n<exit 0>");
}

/// PEEK before the first VARPTR, then PEEK of a VARPTR mirror: the value the
/// variable has now.
#[test]
fn peek_before_varptr_still_sees_the_mirror() {
    let out = run("peek_before_varptr", b"", "");
    assert_eq!(out, " 7 \n 9 \n<exit 0>");
}

/// CLOSE #1 of a file, then CLOSE h& of a TCP/IP host: the host is closed, so
/// the same port opens again.
#[test]
fn close_of_a_tcp_handle_after_close_of_a_file() {
    let out = run("close_net_after_file", b"", "");
    if out.starts_with(" 0") {
        eprintln!("port 47321 is not free here, skipped: {out}");
        return;
    }
    assert_eq!(out, "-1 \n-1 \n<exit 0>");
}

/// ENVIRON$(0): "Illegal function call", as in QB64.
#[test]
fn environ_zero_is_an_illegal_function_call() {
    let out = run("environ_zero", b"", "");
    assert_eq!(out, "err 5 []\n<exit 0>");
}

/// SCREEN h& with h& one of the screen's own pages (SCREEN 7, , 1, 0: page 1)
/// is an error: the mode change would free that page and make it the screen.
#[test]
fn screen_with_a_handle_of_its_own_page_is_an_error() {
    let out = run("screen_own_page", b"", "wait 100\n");
    assert_eq!(out, "err 5 same 0 \n<exit 0>");
}

/// WAIT on a port that never matches ends when the window is closed.
#[test]
fn wait_ends_when_the_window_is_closed() {
    let t = Instant::now();
    let out = run("wait_close", b"", "wait 300\nclose\n");
    assert_eq!(out, "<exit 0>");
    assert!(t.elapsed() < Duration::from_secs(10));
}
