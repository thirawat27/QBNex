//! ON TIMER, ON KEY, ON STRIG and ON PLAY traps when their handler does not end with
//! RETURN, and when the program starts over. The keys and the buttons of the game
//! controller come from an input script, the notes play on the silent audio device.
//!
//! `fixtures/traps/*.qir` are `qb --emit-ir` output of the `.bas` next to them.

use std::process::{Command, Stdio};

/// Runs fixture `name` with the input script `script` and `QB_JIT=jit`; returns its stdout.
fn run(name: &str, jit: &str, script: &str) -> String {
    let dir = std::env::temp_dir().join(format!("qb_exec_traps_{name}_{jit}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("keys.input"), script).unwrap();
    let qir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/traps").join(format!("{name}.qir"));
    let o = Command::new(env!("CARGO_BIN_EXE_qb-exec"))
        .arg(&qir)
        .current_dir(&dir)
        .env("QB_JIT", jit)
        .env("QB_AUDIO_DEVICE", "null")
        .env("QBNEX_HEADLESS", "1")
        .env("QBNEX_INPUT_SCRIPT", dir.join("keys.input"))
        .env("QBNEX_NO_ERROR_DIALOG", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    text(&o.stdout) + &text(&o.stderr)
}

const PRESS: &str = "pad 0 0 1\nwait 60\npad 0 0 0\n";

/// A handler left by RESUME label had its trap "in progress" for the rest of the run.
#[test]
fn a_trap_left_by_resume_label_fires_again() {
    let script = format!("waitfile go2a\nkey f1\nwaitfile go2b\nkey f1\nwaitfile go3a\n{PRESS}waitfile go3b\n{PRESS}");
    for jit in ["off", "eager"] {
        assert_eq!(run("resume_label", jit, &script), " 1 -1 \n 2 -1 \n 3 -1 \n 4 -1 \n", "QB_JIT={jit}");
    }
}

/// A note that ended while one statement held the program was no event: the queue is
/// looked at every 10 ms, and between two looks it was empty, full and empty again.
#[test]
fn a_note_shorter_than_a_statement_is_an_event() {
    for jit in ["off", "eager"] {
        assert_eq!(run("short_note", jit, ""), " 1 \n 0 \n", "QB_JIT={jit}");
    }
}

/// Notes that ended while the handler of `ON PLAY` was still running were no event: music
/// that a slow handler refills stopped for good.
#[test]
fn notes_that_end_in_the_handler_are_an_event() {
    for jit in ["off", "eager"] {
        assert_eq!(run("slow_handler", jit, ""), " 4 \n 11 \n", "QB_JIT={jit}");
    }
}

/// The program RUN starts over has said none of its ON ... GOSUB statements yet.
#[test]
fn run_switches_every_trap_off() {
    let script = format!("waitfile go\nkey f1\n{PRESS}");
    for jit in ["off", "eager"] {
        assert_eq!(run("run", jit, &script), "timer 0 key 0 strig 0 play 0 \n", "QB_JIT={jit}");
    }
}
