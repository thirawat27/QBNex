//! The runner `qb-exec` as a library. On Windows the launcher `qb-stub` loads it into
//! the program's own process and calls [`qbnex_main`]: a program then starts one
//! process, not the launcher and a runner beside it. The code is qb-exec's `main`.

#[path = "../../exec/src/main.rs"]
mod cli;

/// Runs the program the current executable carries, with its command line, as
/// qb-exec does; ends the process.
#[unsafe(no_mangle)]
pub extern "C" fn qbnex_main() {
    cli::main();
}
