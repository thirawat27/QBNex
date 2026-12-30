//! Start and end of a process that runs one program: the runner `qb-exec` and the
//! executables linked with `qb-native` do the same here, so a program behaves the same
//! in both.

use crate::{RunError, Stdout};
use std::io::{BufWriter, Write};

/// Stack of the thread a window program runs on.
const PROGRAM_STACK: usize = 64 << 20;

/// What the program can ask about the terminal it was started from. Call it first in
/// `main`, before any thread exists.
///
/// - `QBNEX_OWN_CONSOLE=1`: the console window was opened for the program (started from
///   Explorer, not from a terminal) and closes when it ends; qb uses it to explain itself
///   instead of flashing its help.
/// - `QBNEX_STDOUT_TERMINAL=1`, `QBNEX_STDERR_TERMINAL=1`: the stream is a terminal, so
///   qb prints plain text (no color escape sequences) into a pipe, a file or a CI log.
///
/// Each is set or cleared, so a program started from such a program gets its own answer.
pub fn prepare() {
    use std::io::IsTerminal;
    let flag = |name: &str, on: bool| {
        // SAFETY: no other thread exists yet, so changing the environment cannot race.
        unsafe {
            if on {
                std::env::set_var(name, "1");
            } else {
                std::env::remove_var(name);
            }
        }
    };
    flag("QBNEX_OWN_CONSOLE", qb_runtime::console::stdio::console_opened_for_program());
    flag("QBNEX_STDOUT_TERMINAL", std::io::stdout().is_terminal());
    flag("QBNEX_STDERR_TERMINAL", std::io::stderr().is_terminal());
}

/// Runs a console program on this thread and ends the process. `who` names the
/// executable in messages.
pub fn run_console(who: &str, run: impl FnOnce(&mut dyn Write) -> Result<i32, RunError>) -> ! {
    finish(who, with_stdout(run))
}

/// Runs a window program (`src`, its QIR text, says how the window starts) and ends the
/// process: the window layer needs the main thread, the program gets a thread of its own.
pub fn run_window(who: &'static str, src: &str, run: impl FnOnce(&mut dyn Write) -> Result<i32, RunError> + Send + 'static) -> ! {
    let hidden = crate::screen_hidden(src);
    let resize = crate::window_resize(src);
    let program = std::thread::Builder::new()
        .name("qb-program".into())
        .stack_size(PROGRAM_STACK)
        .spawn(move || finish(who, with_stdout(run)))
        .unwrap_or_else(|e| {
            eprintln!("{who}: cannot start the program thread: {e}");
            std::process::exit(2)
        });
    crate::run_window_main("Untitled", hidden, resize);
    let _ = program.join();
    std::process::exit(1)
}

/// The program's standard output. It stays unlocked: the window thread writes `snapshot`
/// lines of input scripts, and after `_STDERR` points standard output at another handle,
/// what went through a lock held from before was lost on Windows. (The BufWriter still
/// sends the text in blocks.)
fn with_stdout(run: impl FnOnce(&mut dyn Write) -> Result<i32, RunError>) -> Result<i32, RunError> {
    crate::print_to_stdout();
    let mut out = Stdout(BufWriter::new(std::io::stdout()));
    let result = run(&mut out);
    let _ = out.flush();
    result
}

/// Ends the process with the exit status of a finished program (the error report goes to
/// stderr).
fn finish(who: &str, result: Result<i32, RunError>) -> ! {
    crate::finish_open();
    match result {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            if e.code < 0 {
                eprintln!("{who}: invalid program: {}", e.msg);
            } else if e.msg != "reported" {
                eprintln!("Unhandled error #{} on line {}", e.code, e.line);
            }
            std::process::exit(1)
        }
    }
}
