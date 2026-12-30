//! The colors of qb's own screens (compiler/utilities/cli.bas), for the Rust tools behind
//! `qb update`, `qb web`, `qb fmt`, `qb lsp`, `qb dap` and `qbnex-setup`: the product name
//! bold in sky blue, headings in the same sky blue, versions and good news in green, a
//! command line shaded as the logo is (`qb` green, its commands and switches periwinkle, its
//! files sky), paths and links in pale cyan, notes in gray, warnings in yellow and errors in
//! soft red. Only on a terminal, and not when NO_COLOR is set (as qb -m and NO_COLOR do for
//! qb).

use std::io::{IsTerminal, Write};
use std::sync::OnceLock;

pub const TITLE: u8 = 75;
pub const HEAD: u8 = 75;
pub const LABEL: u8 = 111;
pub const GOOD: u8 = 114;
pub const LINK: u8 = 152;
pub const QB: u8 = 114;
pub const CMD: u8 = 105;
pub const FILE: u8 = 117;
pub const NOTE: u8 = 248;
pub const WARN: u8 = 222;
pub const BAD: u8 = 210;

fn wanted(no_color: Option<std::ffi::OsString>, terminal: bool) -> bool {
    terminal && no_color.is_none_or(|v| v.is_empty())
}

fn paint(on: bool, code: u8, s: impl std::fmt::Display) -> String {
    if on { format!("\x1b[38;5;{code}m{s}\x1b[39m") } else { s.to_string() }
}

fn out_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| wanted(std::env::var_os("NO_COLOR"), std::io::stdout().is_terminal()) && vt::enable())
}

fn err_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| wanted(std::env::var_os("NO_COLOR"), std::io::stderr().is_terminal()) && vt::enable_err())
}

/// Whether standard error is a terminal that takes escape sequences, so a line on it can be
/// drawn again in place. NO_COLOR has no say in this.
pub fn err_redraws() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::io::stderr().is_terminal() && std::env::var_os("TERM").is_none_or(|t| t != "dumb") && vt::enable_err())
}

/// Writes to standard output. A reader that has gone (`qbit list | head`) is no error:
/// `print!` panics on it, which ended a command half way through its work.
pub fn write_out(s: std::fmt::Arguments<'_>) {
    let _ = std::io::stdout().write_fmt(s);
}

/// The same for standard error.
pub fn write_err(s: std::fmt::Arguments<'_>) {
    let _ = std::io::stderr().write_fmt(s);
}

/// `print!` through [`write_out`].
#[macro_export]
macro_rules! out {
    ($($a:tt)*) => { $crate::write_out(format_args!($($a)*)) };
}

/// `println!` through [`write_out`].
#[macro_export]
macro_rules! outln {
    () => { $crate::write_out(format_args!("\n")) };
    ($($a:tt)+) => { $crate::write_out(format_args!("{}\n", format_args!($($a)+))) };
}

/// `eprintln!` through [`write_err`].
#[macro_export]
macro_rules! errln {
    ($($a:tt)+) => { $crate::write_err(format_args!("{}\n", format_args!($($a)+))) };
}

/// Takes the name of the tool off the front of its arguments when it was started as
/// `qb <name> …`: qb.cmd and qbnex.cmd (QBNEX_SUBCOMMAND) pass the name on.
pub fn drop_subcommand<S: AsRef<std::ffi::OsStr>>(args: &mut Vec<S>, name: &str) {
    if std::env::var("QBNEX_SUBCOMMAND").is_ok_and(|s| s.eq_ignore_ascii_case(name)) && args.first().is_some_and(|a| a.as_ref().eq_ignore_ascii_case(name)) {
        args.remove(0);
    }
}

/// The command line without the program name, for a tool that takes text: an argument that
/// is not Unicode is an error to show, where `std::env::args` panics.
pub fn args() -> Result<Vec<String>, String> {
    std::env::args_os().skip(1).map(|a| a.into_string().map_err(|a| format!("the argument {} is not valid Unicode", a.display()))).collect()
}

/// `s` in the 256-color `code` for standard output, then the terminal's own color again.
pub fn c(code: u8, s: impl std::fmt::Display) -> String {
    paint(out_on(), code, s)
}

/// The same for standard error (messages and progress).
pub fn e(code: u8, s: impl std::fmt::Display) -> String {
    paint(err_on(), code, s)
}

/// `name` and its version as qb shows its own ("QBNex Compiler v2.1.0"), for standard output.
pub fn title(name: &str, version: &str) -> String {
    title_in(out_on(), name, version)
}

fn title_in(on: bool, name: &str, version: &str) -> String {
    if on { format!("\x1b[1m{}\x1b[22m {}", paint(true, TITLE, name), paint(true, GOOD, format!("v{version}"))) } else { format!("{name} v{version}") }
}

/// `tool: message` for an error on standard error, the tool's name in the error color. The
/// message may quote a file or a server: of its control characters only line ends stay.
pub fn error_line(tool: &str, message: impl std::fmt::Display) -> String {
    let message: String = message.to_string().chars().filter(|&c| c == '\n' || !c.is_control()).collect();
    format!("{} {message}", e(BAD, format!("{tool}:")))
}

/// A help text in the colors of `qb --help`, for standard output: `usage:` and headings
/// (a line ending in `:`) in the sky blue of the name, and the command line after `usage:`
/// and the switch or command that starts an indented line (up to two spaces) word by word, as
/// `command_in` does.
pub fn help(text: &str) -> String {
    help_in(out_on(), text)
}

fn help_in(on: bool, text: &str) -> String {
    if !on {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() * 2);
    for line in text.split_inclusive('\n') {
        let (body, end) = line.strip_suffix('\n').map_or((line, ""), |b| (b, "\n"));
        let trimmed = body.trim_start();
        let indent = &body[..body.len() - trimmed.len()];
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("usage:") {
            out += indent;
            out += &paint(true, HEAD, &trimmed[..6]);
            out += &command_in(&trimmed[6..]);
        } else if indent.is_empty() && trimmed.ends_with(':') && !trimmed.contains("  ") {
            out += &paint(true, HEAD, trimmed);
        } else if !indent.is_empty() && !trimmed.is_empty() {
            let cut = trimmed.find("  ").unwrap_or(trimmed.len());
            let (head, rest) = trimmed.split_at(cut);
            out += indent;
            // a switch or command line; a continuation (text only) stays as it is
            // a `(` or `<` head is one only with a description after it: a line that is all
            // `(text)` continues the description above
            let described = cut < trimmed.len();
            let switch = head.starts_with('-') || head.starts_with("qb ") || head.starts_with("qbit ") || (described && (head.starts_with('<') || head.starts_with('(')));
            if switch || (described && looks_like_switch(head)) {
                out += &command_in(head);
                out += rest;
            } else {
                out += trimmed;
            }
        } else {
            out += body;
        }
        out += end;
    }
    out
}

/// A command line word by word, as qb's help paints one: `qb` in green, its commands and
/// switches in periwinkle, and the files and values they take in sky, as cli.bas's `PaintCmd`; a
/// comma after a switch keeps the text color. A bare command first (`serve`) counts as one.
fn command_in(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    let mut first = true;
    // the words right after `qbit` are its command, which can be two (`qbit self check`)
    let mut qbit = false;
    for piece in text.split_inclusive(' ') {
        let word = piece.trim_end_matches(' ');
        let (word, comma) = word.strip_suffix(',').map_or((word, ""), |w| (w, ","));
        if !word.is_empty() {
            let code = match word {
                "qb" | "qbit" | "cargo" => QB,
                w if qbit && looks_like_switch(w) => CMD,
                "run" | "fmt" | "lsp" | "dap" | "web" | "update" | "build" => CMD,
                w if w.starts_with('-') || (first && looks_like_switch(w)) => CMD,
                _ => FILE,
            };
            out += &paint(true, code, word);
            qbit = word == "qbit" || (qbit && code == CMD);
            first = false;
        }
        out += comma;
        out += &piece[piece.trim_end_matches(' ').len()..];
    }
    out
}

fn looks_like_switch(head: &str) -> bool {
    // a bare command word of a subcommand list (`run`, `serve`), not the start of a sentence
    !head.contains(' ') && head.chars().all(|ch| ch.is_ascii_lowercase() || ch == '-' || ch == '|')
}

#[cfg(windows)]
mod vt {
    // A console takes escape sequences only with this mode on (Windows Terminal has it on).
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 4;
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
        fn GetConsoleMode(handle: *mut core::ffi::c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: *mut core::ffi::c_void, mode: u32) -> i32;
    }
    pub fn enable() -> bool {
        on(STD_OUTPUT_HANDLE)
    }
    pub fn enable_err() -> bool {
        on(STD_ERROR_HANDLE)
    }
    fn on(which: u32) -> bool {
        // SAFETY: plain calls on this process's standard handle with a valid out pointer
        unsafe {
            let out = GetStdHandle(which);
            let mut mode = 0u32;
            if GetConsoleMode(out, &mut mode) == 0 {
                return false;
            }
            mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0 || SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
        }
    }
}

#[cfg(not(windows))]
mod vt {
    pub fn enable() -> bool {
        true
    }
    pub fn enable_err() -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_only_on_a_terminal_without_no_color() {
        assert!(wanted(None, true));
        assert!(wanted(Some("".into()), true), "an empty NO_COLOR does not count");
        assert!(!wanted(Some("1".into()), true));
        assert!(!wanted(None, false), "a pipe or a file gets plain text");
    }

    /// An error may quote a file, an index or a server's answer: what is in it must not
    /// drive the terminal.
    #[test]
    fn an_error_line_carries_no_control_characters() {
        let line = error_line("qb", "bad name \"\x1b[2Jx\x07\r\u{9b}31m\"\nsecond line");
        assert!(line.ends_with(" bad name \"[2Jx31m\"\nsecond line"), "{line:?}");
    }

    #[test]
    fn a_help_text_in_the_colors_of_qb_help() {
        let text = "usage: qb fmt [options] [files]\n\noptions:\n  -w, --write   rewrite the files\n                continued text\n                (in qb fmt, -w is --write)\nplain line\n";
        let got = help_in(true, text);
        assert!(got.starts_with(
            "\x1b[38;5;75musage:\x1b[39m \x1b[38;5;114mqb\x1b[39m \x1b[38;5;105mfmt\x1b[39m \x1b[38;5;117m[options]\x1b[39m \x1b[38;5;117m[files]\x1b[39m\n"
        ));
        assert!(got.contains("\x1b[38;5;75moptions:\x1b[39m\n"));
        assert!(got.contains("  \x1b[38;5;105m-w\x1b[39m, \x1b[38;5;105m--write\x1b[39m   rewrite the files\n"));
        assert!(got.contains("                continued text\n"), "a continuation is not a switch");
        assert!(got.contains("                (in qb fmt, -w is --write)\n"), "nor one in parentheses");
        assert!(got.ends_with("plain line\n"));
        assert_eq!(help_in(false, text), text, "no colors: the text as it is");
        assert_eq!(
            help_in(true, "  qbit self check  see\n  qbit info <name>  show\n"),
            "  \x1b[38;5;114mqbit\x1b[39m \x1b[38;5;105mself\x1b[39m \x1b[38;5;105mcheck\x1b[39m  see\n  \x1b[38;5;114mqbit\x1b[39m \x1b[38;5;105minfo\x1b[39m \x1b[38;5;117m<name>\x1b[39m  show\n"
        );
    }

    #[test]
    fn the_title_as_qb_shows_it() {
        assert_eq!(title_in(false, "qb fmt", "2.1.0"), "qb fmt v2.1.0");
        assert_eq!(title_in(true, "qb fmt", "2.1.0"), "\x1b[1m\x1b[38;5;75mqb fmt\x1b[39m\x1b[22m \x1b[38;5;114mv2.1.0\x1b[39m");
    }
}
