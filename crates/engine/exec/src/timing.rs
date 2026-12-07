//! `QB_EXEC_TIMING=1`: one stderr line per start-up step (reading the program,
//! parsing, lowering, ...) with the milliseconds it took. Off, a step costs one
//! relaxed atomic load.

use std::sync::atomic::{AtomicU8, Ordering};

/// 0 = not looked up yet, 1 = off, 2 = on
static STATE: AtomicU8 = AtomicU8::new(0);

/// True when `QB_EXEC_TIMING` is set to something other than empty or `0`.
pub fn enabled() -> bool {
    match STATE.load(Ordering::Relaxed) {
        0 => {
            let on = cfg!(not(target_arch = "wasm32"))
                && std::env::var_os("QB_EXEC_TIMING").is_some_and(|v| !v.is_empty() && v != "0");
            STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
            on
        }
        s => s == 2,
    }
}

/// Start of a step: `None` when timing is off (wasm has no clock).
pub fn now() -> Option<std::time::Instant> {
    enabled().then(std::time::Instant::now)
}

/// Prints `qb-exec: <step> <ms> ms` for a step started with [`now`].
pub fn mark(step: &str, start: Option<std::time::Instant>) {
    if let Some(t) = start {
        eprintln!("qb-exec: {step} {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    }
}
