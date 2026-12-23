//! `qbnex-setup` — the QBNex installer.
//!
//! A release installer is this program with the release bundle (a zip of the folder
//! `.github/scripts/portable_bundle.*` stages) appended, followed by a 16-byte trailer:
//! the zip's length (u64, little endian) and the magic `QBNXSETP`. The same trick the
//! runner `qb-exec` uses for a program's QIR.
//!
//! ```text
//! qbnex-setup                      the setup wizard (a window; in a terminal without
//!                                  a display it asks there instead)
//! qbnex-setup --yes [--dir D]      install without questions
//! qbnex-setup --uninstall          remove an installation (run from the install folder)
//! qbnex-setup --pack DIR --out F   make an installer F that carries DIR
//! ```
//!
//! Per-user install, no administrator rights: Windows `%LOCALAPPDATA%\Programs\QBNex`
//! (user PATH, Start menu, "Apps & features" entry); Linux/macOS `~/.local/share/qbnex`
//! with `qb` and `qbnex` links in `~/.local/bin` and an entry in the applications menu.

mod engine;
#[cfg(feature = "gui")]
mod gui;
mod payload;
mod platform;
#[cfg(any(feature = "gui", test))]
mod text;
#[cfg(any(feature = "gui", test))]
mod wizard;

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use engine::{Bundle, Event, Options, Progress, VERSION};
// `\\?\C:\x` as `C:\x`: Windows shortcuts and PATH entries do not take the `\\?\` form
// that canonical paths have
use qb_net::place::plain_path;

#[derive(Default)]
struct Args {
    yes: bool,
    uninstall: bool,
    no_path: bool,
    no_menu: bool,
    desktop: bool,
    associate: bool,
    /// Ask in the terminal even where a window could be shown.
    console: bool,
    /// Show the window even when not started from a terminal or a file manager.
    gui: bool,
    dir: Option<PathBuf>,
    pack: Option<PathBuf>,
    out: Option<PathBuf>,
}

fn usage() -> &'static str {
    "QBNex setup\n\
     \n\
     qbnex-setup                      install QBNex for the current user\n\
     qbnex-setup --yes [--dir <dir>]  install without asking\n\
     qbnex-setup --no-path            do not add QBNex to PATH\n\
     qbnex-setup --no-menu            do not add QBNex to the applications menu\n\
     qbnex-setup --desktop            create a desktop shortcut\n\
     qbnex-setup --associate          add \"Compile with QBNex\" to the menu of .bas files\n\
     qbnex-setup --console | --gui    ask in the terminal | in the setup window\n\
     qbnex-setup --uninstall [--yes]  remove QBNex (run the copy in the install folder)\n\
     qbnex-setup --pack <dir> --out <file>   build an installer that carries <dir>\n\
     qbnex-setup --version | --help\n"
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let mut a = Args::default();
    while let Some(s) = it.next() {
        let mut value = |name: &str| it.next().map(PathBuf::from).ok_or(format!("{name} needs a value"));
        match s.as_str() {
            // the switches other Windows installers use for a silent install
            "-y" | "--yes" | "/S" | "/s" | "/SILENT" | "/VERYSILENT" => a.yes = true,
            "--uninstall" => a.uninstall = true,
            "--no-path" => a.no_path = true,
            "--no-menu" => a.no_menu = true,
            "--desktop" => a.desktop = true,
            "--associate" => a.associate = true,
            "--console" => a.console = true,
            "--gui" => a.gui = true,
            "--dir" => a.dir = Some(value("--dir")?),
            "--pack" => a.pack = Some(value("--pack")?),
            "--out" => a.out = Some(value("--out")?),
            "-h" | "--help" => {
                qb_paint::out!("{}", qb_paint::help(usage()));
                return Ok(None);
            }
            "-v" | "--version" => {
                qb_paint::outln!("{}", qb_paint::title("qbnex-setup", VERSION));
                return Ok(None);
            }
            other => match other.strip_prefix("/DIR=") {
                Some(dir) if !dir.is_empty() => a.dir = Some(PathBuf::from(dir.trim_matches('"'))),
                _ => return Err(format!("unknown argument: {other}\n\n{}", usage())),
            },
        }
    }
    Ok(Some(a))
}

impl Args {
    /// True when no switch says what to make reachable.
    fn no_task_switches(&self) -> bool {
        !(self.no_path || self.no_menu || self.desktop || self.associate)
    }

    /// What to install where, from the switches. An upgrade without switches (the one
    /// `qb update` runs) keeps what the user chose for the install it replaces.
    fn options(&self) -> Result<Options, String> {
        let dir = match &self.dir {
            Some(d) => d.clone(),
            None => platform::default_dir()?,
        };
        // PATH entries and links must not depend on the folder setup was started from
        let dir = std::path::absolute(&dir).map_err(|e| format!("bad install folder {}: {e}", dir.display()))?;
        let dir = plain_path(dir);
        let mut o = Options { dir, add_path: !self.no_path, menu: !self.no_menu, desktop: self.desktop, associate: self.associate };
        if self.no_task_switches()
            && let Some(saved) = engine::saved_options(&o.dir)
        {
            saved.apply(&mut o);
        }
        o.associate &= platform::can_associate();
        Ok(o)
    }

    /// True when the questions are asked in the setup window.
    fn wants_window(&self) -> bool {
        if !cfg!(feature = "gui") || self.yes || self.console || self.pack.is_some() || !platform::has_display() {
            return false;
        }
        let terminal = io::stdin().is_terminal();
        // Started from a file manager there is no terminal at all. A script that
        // pipes or redirects the installer gets no window: it could not answer it.
        let from_file_manager = cfg!(unix) && !terminal && !io::stdout().is_terminal() && !io::stderr().is_terminal();
        self.gui || terminal || from_file_manager
    }
}

fn main() -> ExitCode {
    let args = match qb_paint::args().and_then(|a| parse(a.into_iter())) {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            qb_paint::errln!("{e}");
            return ExitCode::from(2);
        }
    };
    if let Some(src) = &args.pack {
        // a build step: it never asks and never waits for Enter
        let result = match &args.out {
            Some(out) => payload::pack(src, out).map(|n| qb_paint::outln!("{} {} {}", qb_paint::c(qb_paint::GOOD, "wrote"), qb_paint::c(qb_paint::LINK, out.display()), qb_paint::c(qb_paint::NOTE, format!("({n} files)")))),
            None => Err("--pack needs --out <file>".into()),
        };
        return report(result);
    }
    #[cfg(feature = "gui")]
    if args.wants_window() {
        match window(&args) {
            Ok(result) => return report(result),
            // no window after all (no display server answers): the terminal it is
            Err(e) if io::stdin().is_terminal() => qb_paint::errln!("{} no setup window ({e}); asking here", qb_paint::e(qb_paint::WARN, "qbnex-setup:")),
            Err(e) => return report(Err(format!("cannot open the setup window: {e}"))),
        }
    }
    let interactive = !args.yes && io::stdin().is_terminal();
    let code = report(if args.uninstall { uninstall(&args, interactive) } else { install(&args, interactive) });
    // Started by double-clicking on Windows: keep the console open to show the result.
    if interactive && cfg!(windows) {
        pause();
    }
    code
}

fn report(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            qb_paint::errln!("{}", qb_paint::error_line("qbnex-setup", e));
            ExitCode::FAILURE
        }
    }
}

/// Runs the wizard; the outer error means no window could be opened.
#[cfg(feature = "gui")]
fn window(args: &Args) -> Result<Result<(), String>, String> {
    let (mode, options, bundle) = if args.uninstall {
        let dir = match engine::find_install(args.dir.as_deref()) {
            Ok(dir) => dir,
            Err(e) => return Ok(Err(e)),
        };
        (wizard::Mode::Uninstall, Options::new(dir), None)
    } else {
        let options = match args.options() {
            Ok(o) => o,
            Err(e) => return Ok(Err(e)),
        };
        // without a bundle the window still opens, to say so where it can be read
        (wizard::Mode::Install, options, Bundle::open().ok())
    };
    // a watchdog for the wizard that drives itself: a test must end
    if std::env::var_os(gui::SELF_DRIVE).is_some() {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(180));
            qb_paint::errln!("qbnex-setup: the self-driven wizard did not finish");
            std::process::exit(3);
        });
    }
    gui::run(gui::Start { mode, options, bundle })
}

fn ask(question: &str) -> bool {
    qb_paint::out!("{question} {} ", qb_paint::c(qb_paint::NOTE, "[Y/n]"));
    let _ = io::stdout().flush();
    answer(&mut io::stdin().lock())
}

/// The answer to `ask`: Enter is yes. Closed input (Ctrl+Z, Ctrl+D) is no answer at all,
/// so no.
fn answer(input: &mut impl BufRead) -> bool {
    let mut line = String::new();
    if input.read_line(&mut line).unwrap_or(0) == 0 {
        return false;
    }
    let t = line.trim();
    t.is_empty() || t.eq_ignore_ascii_case("y") || t.eq_ignore_ascii_case("yes")
}

fn pause() {
    qb_paint::out!("{}", qb_paint::c(qb_paint::NOTE, "Press Enter to close."));
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
}

/// The terminal shows results, not progress.
struct Quiet;

impl Progress for Quiet {
    fn event(&mut self, _: Event) {}
}

fn install(args: &Args, interactive: bool) -> Result<(), String> {
    let bundle = Bundle::open()?;
    let options = args.options()?;
    let dir = &options.dir;
    qb_paint::outln!("{}", qb_paint::title("QBNex setup", VERSION));
    qb_paint::outln!("{}{}", qb_paint::c(qb_paint::LABEL, "Install folder: "), qb_paint::c(qb_paint::LINK, dir.display()));
    let caution = platform::caution(dir);
    if let Some(c) = &caution {
        qb_paint::outln!("{} {}", qb_paint::c(qb_paint::WARN, "Warning:"), c.text);
    }
    // an install the compiler would not work in for the user goes ahead only on a yes
    let must_ask = caution.as_ref().is_some_and(|c| c.ask);
    if must_ask && !args.yes && !interactive {
        return Err("not installed (see the warning above); pass --yes to install anyway".into());
    }
    if interactive && !ask(if must_ask { "Install QBNex here anyway?" } else { "Install QBNex here?" }) {
        return Err("cancelled".into());
    }
    let report = engine::install(&options, &bundle, &mut Quiet)?;
    qb_paint::outln!("{} {}.", qb_paint::c(qb_paint::GOOD, format!("QBNex v{VERSION} is installed in")), qb_paint::c(qb_paint::LINK, dir.display()));
    qb_paint::outln!("{}", path_note(&options));
    for line in report.lines() {
        qb_paint::outln!("{line}");
    }
    Ok(())
}

/// How to run `qb` after this install.
fn path_note(options: &Options) -> String {
    if !options.add_path {
        return format!("PATH was not changed; run {} directly.", qb_paint::c(qb_paint::LABEL, options.dir.join(platform::compiler_name()).display()));
    }
    platform::path_hint(&options.dir)
}

fn uninstall(args: &Args, interactive: bool) -> Result<(), String> {
    let dir = engine::find_install(args.dir.as_deref())?;
    if interactive && !ask(&format!("Remove QBNex from {}?", dir.display())) {
        return Err("cancelled".into());
    }
    engine::uninstall(&dir, &mut Quiet)?;
    platform::remove_install_dir(&dir);
    qb_paint::outln!("{} {}.", qb_paint::c(qb_paint::GOOD, "QBNex was removed from"), qb_paint::c(qb_paint::LINK, dir.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Result<Option<Args>, String> {
        parse(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn closed_input_is_no_answer() {
        assert!(!answer(&mut &b""[..]));
        for (text, yes) in [("\n", true), ("\r\n", true), ("Y\n", true), ("yes", true), ("n\n", false), ("what\n", false)] {
            assert_eq!(answer(&mut text.as_bytes()), yes, "{text:?}");
        }
    }

    #[test]
    fn parses_flags() {
        let a = args(&["--yes", "--dir", "x", "--no-path"]).unwrap().unwrap();
        assert!(a.yes && a.no_path && !a.uninstall && !a.no_menu && !a.desktop && !a.associate);
        assert_eq!(a.dir, Some(PathBuf::from("x")));
        assert!(args(&["--dir"]).is_err());
        assert!(args(&["--bogus"]).is_err());
        assert!(args(&["--version"]).unwrap().is_none());

        let a = args(&["--no-menu", "--desktop", "--associate", "--console"]).unwrap().unwrap();
        assert!(a.no_menu && a.desktop && a.associate && a.console && !a.yes);
    }

    #[test]
    fn the_switches_of_other_installers_mean_a_silent_install() {
        for switch in ["/S", "/SILENT", "/VERYSILENT"] {
            assert!(args(&[switch]).unwrap().unwrap().yes, "{switch}");
        }
        let a = args(&["/VERYSILENT", r#"/DIR="C:\My QBNex""#]).unwrap().unwrap();
        assert_eq!(a.dir, Some(PathBuf::from(r"C:\My QBNex")));
        assert!(args(&["/DIR="]).is_err());
    }

    /// `qb update` 2.1.0 passes the canonical `\\?\` form; shortcuts refuse it.
    #[test]
    fn a_verbatim_install_folder_becomes_plain() {
        assert_eq!(plain_path(PathBuf::from(r"\\?\C:\Programs\QBNex")), PathBuf::from(r"C:\Programs\QBNex"));
        assert_eq!(plain_path(PathBuf::from(r"\\?\UNC\srv\share\QBNex")), PathBuf::from(r"\\srv\share\QBNex"));
        assert_eq!(plain_path(PathBuf::from(r"C:\QBNex")), PathBuf::from(r"C:\QBNex"));
    }

    #[test]
    fn the_switches_choose_what_is_installed_and_never_a_window_when_silent() {
        let a = args(&["--yes", "--dir", "x", "--no-path", "--no-menu", "--desktop"]).unwrap().unwrap();
        let o = a.options().unwrap();
        assert!(o.dir.is_absolute() && o.dir.ends_with("x"));
        assert!(!o.add_path && !o.menu && o.desktop && !o.associate);
        assert!(!a.wants_window());
        let defaults = args(&["--dir", "x"]).unwrap().unwrap().options().unwrap();
        assert!(defaults.add_path && defaults.menu && !defaults.desktop && !defaults.associate);
        for silent in [&["--console"][..], &["--gui", "--yes"], &["--pack", "d", "--out", "f", "--gui"]] {
            assert!(!args(silent).unwrap().unwrap().wants_window(), "{silent:?}");
        }
    }

    /// `qb update` runs the new installer with `--yes --dir` only: what the user turned
    /// down at the first install stays off. A switch given now wins.
    #[test]
    fn an_upgrade_without_switches_keeps_what_the_user_chose() {
        let dir = std::env::temp_dir().join(format!("qbnex-setup-args-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(engine::MANIFEST), "# QBNex 2.3.0\n# options desktop\nqb\n").unwrap();
        let d = dir.display().to_string();
        let o = args(&["--yes", "--dir", &d]).unwrap().unwrap().options().unwrap();
        assert!(!o.add_path && !o.menu && o.desktop && !o.associate, "{o:?}");
        assert!(path_note(&o).starts_with("PATH was not changed"), "{}", path_note(&o));
        let o = args(&["--yes", "--dir", &d, "--no-menu"]).unwrap().unwrap().options().unwrap();
        assert!(o.add_path && !o.menu && !o.desktop, "{o:?}");
        // an install whose setup did not note it gets the defaults, as before
        std::fs::write(dir.join(engine::MANIFEST), "# QBNex 2.0.1\nqb\n").unwrap();
        let o = args(&["--yes", "--dir", &d]).unwrap().unwrap().options().unwrap();
        assert!(o.add_path && o.menu && !o.desktop, "{o:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
