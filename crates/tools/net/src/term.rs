//! The terminal side of a download: its progress line, and the yes/no question before it.

use std::io::{BufRead, IsTerminal, Write};

const MIB: f64 = 1024.0 * 1024.0;
/// Without a terminal, a line is printed each time this many percent more have arrived.
const PIPED_STEP: u64 = 10;

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / MIB)
}

/// The progress line of a download: rewritten in place on a terminal. Without a terminal
/// it prints nothing, or (with `piped_lines`) one line per 10 %.
pub struct Progress {
    label: String,
    total: Option<u64>,
    tty: bool,
    quiet: bool,
    piped_lines: bool,
    last: u64,
    drew: bool,
}

impl Progress {
    /// `total` is the expected size (`None` or 0 when unknown).
    pub fn new(label: &str, total: Option<u64>, quiet: bool) -> Progress {
        Progress { label: label.to_string(), total: total.filter(|t| *t > 0), tty: std::io::stderr().is_terminal(), quiet, piped_lines: false, last: u64::MAX, drew: false }
    }

    /// Also report progress when stderr is not a terminal, a line per 10 %.
    pub fn piped_lines(mut self, on: bool) -> Progress {
        self.piped_lines = on;
        self
    }

    /// `done` bytes have arrived; `announced` is the size the server gave, used when no
    /// size was known before.
    pub fn update(&mut self, done: u64, announced: Option<u64>) {
        if self.quiet {
            return;
        }
        let Some(total) = self.total.or(announced.filter(|t| *t > 0)) else {
            let step = done >> 20;
            if self.tty && step != self.last {
                self.last = step;
                eprint!("\rDownloading {} ... {} ", self.label, mib(done));
                self.drew = true;
            }
            return;
        };
        let pct = done.min(total) * 100 / total;
        let step = if self.tty { pct } else { pct / PIPED_STEP * PIPED_STEP };
        if step == self.last {
            return;
        }
        self.last = step;
        if self.tty {
            eprint!("\rDownloading {} ... {pct:3}% ({} of {})", self.label, mib(done), mib(total));
            self.drew = true;
        } else if self.piped_lines {
            eprintln!("Downloading {} ... {step}%", self.label);
        }
    }

    pub fn finish(&mut self) {
        if self.drew {
            eprintln!();
            self.drew = false;
        }
    }
}

/// The answer to a yes/no question: `y` or `yes` is yes, `n` or `no` is no, Enter alone
/// is `default_yes`; anything else is no.
pub fn is_yes(answer: &str, default_yes: bool) -> bool {
    match answer.trim().to_ascii_lowercase().as_str() {
        "" => default_yes,
        "y" | "yes" => true,
        _ => false,
    }
}

/// Asks `question` with `[Y/n]` (Enter is yes) or `[y/N]` (Enter is no); yes at once with
/// `yes` (--yes). An error when there is no terminal to answer. Closed input (Ctrl+Z,
/// Ctrl+D) is no answer at all, so no.
pub fn confirm(yes: bool, question: &str, default_yes: bool) -> Result<bool, String> {
    if yes {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        return Err(format!("nothing to answer \"{question}\": run it in a terminal, or add --yes"));
    }
    print!("{question} {} ", qb_paint::c(qb_paint::NOTE, if default_yes { "[Y/n]" } else { "[y/N]" }));
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line).unwrap_or(0);
    Ok(read > 0 && is_yes(&line, default_yes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        for yes in ["\n", "\r\n", "y\n", "Y", " yes \n"] {
            assert!(is_yes(yes, true), "{yes:?}");
        }
        for no in ["n\n", "N", "no", "nope", "q\n"] {
            assert!(!is_yes(no, true), "{no:?}");
        }
        assert!(!is_yes("\n", false), "Enter alone takes the default");
        assert!(is_yes("y", false));
    }

    #[test]
    fn sizes() {
        assert_eq!(mib(3 * 1024 * 1024 / 2), "1.5 MiB");
    }
}
