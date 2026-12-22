//! The terminal side of a download: its progress line, and the yes/no question before it.

use std::io::{BufRead, IsTerminal, Write};

const MIB: f64 = 1024.0 * 1024.0;
/// Without a terminal, a line is printed each time this many percent more have arrived.
const PIPED_STEP: u64 = 10;

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / MIB)
}

/// `text` drawn over the line the cursor is on. Wrapping is off while it is drawn: in a
/// window narrower than the text it is cut at the edge. Wrapped, the next one would start
/// on the row below, and every step would leave a row behind.
fn redrawn(text: &str) -> String {
    format!("\r\x1b[?7l{text}\x1b[K\x1b[?7h")
}

/// Short, with the number early, so a narrow window still shows how far it is.
fn downloading(label: &str, done: u64, total: Option<u64>) -> String {
    match total {
        Some(total) => format!("Downloading {label} {:3}% of {}", done.min(total) * 100 / total, mib(total)),
        None => format!("Downloading {label} {}", mib(done)),
    }
}

/// The progress line of a download: one line of a terminal, drawn again in place and gone
/// at the end, so what stays is the result. Without a terminal it prints nothing, or (with
/// `piped_lines`) one line per 10 %.
pub struct Progress {
    label: String,
    total: Option<u64>,
    tty: bool,
    /// A terminal that can draw a line again; one that cannot gets a single line.
    redraws: bool,
    quiet: bool,
    piped_lines: bool,
    last: u64,
    drew: bool,
}

impl Progress {
    /// `total` is the expected size (`None` or 0 when unknown).
    pub fn new(label: &str, total: Option<u64>, quiet: bool) -> Progress {
        let tty = std::io::stderr().is_terminal();
        Progress { label: label.to_string(), total: total.filter(|t| *t > 0), tty, redraws: tty && qb_paint::err_redraws(), quiet, piped_lines: false, last: u64::MAX, drew: false }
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
        let total = self.total.or(announced.filter(|t| *t > 0));
        let first = self.last == u64::MAX;
        let step = match total {
            Some(total) if self.tty => done.min(total) * 100 / total,
            Some(total) => done.min(total) * 100 / total / PIPED_STEP * PIPED_STEP,
            None => done >> 20,
        };
        if step == self.last {
            return;
        }
        self.last = step;
        if self.redraws {
            qb_paint::write_err(format_args!("{}", redrawn(&downloading(&self.label, done, total))));
            self.drew = true;
        } else if self.tty {
            if first {
                qb_paint::errln!("Downloading {}", self.label);
            }
        } else if self.piped_lines && total.is_some() {
            qb_paint::errln!("Downloading {} ... {step}%", self.label);
        }
    }

    /// Takes the line away again.
    pub fn finish(&mut self) {
        if self.drew {
            qb_paint::write_err(format_args!("{}", redrawn("")));
            self.drew = false;
        }
    }
}

/// A download that fails takes its line away too, before the error is printed.
impl Drop for Progress {
    fn drop(&mut self) {
        self.finish();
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
    qb_paint::out!("{question} {} ", qb_paint::c(qb_paint::NOTE, if default_yes { "[Y/n]" } else { "[y/N]" }));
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

    /// A line wider than the window must not wrap: each step would leave a row behind.
    #[test]
    fn the_progress_line_is_drawn_in_place_without_wrapping() {
        let line = redrawn(&downloading("mlkit 0.1.1", 1 << 20, Some(4 << 20)));
        assert_eq!(line, "\r\x1b[?7lDownloading mlkit 0.1.1  25% of 4.0 MiB\x1b[K\x1b[?7h");
        assert!(!line.contains('\n'));
        assert_eq!(downloading("a", 9 << 20, Some(4 << 20)), "Downloading a 100% of 4.0 MiB");
        assert_eq!(downloading("a", 3 << 20, None), "Downloading a 3.0 MiB");
    }

    #[test]
    fn sizes() {
        assert_eq!(mib(3 * 1024 * 1024 / 2), "1.5 MiB");
    }
}
