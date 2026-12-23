//! SHELL family: `SHELL`, `SHELL(...)`, `_SHELLHIDE(...)`, `SHELL _HIDE`,
//! `SHELL _DONTWAIT`, `SHELL _DONTWAIT _HIDE`.
//!
//! The launching logic of QB64's `func_shell`, `func__shellhide`,
//! `sub_shell`, `sub_shell2`, `sub_shell3`, `sub_shell4`, `cmd_ok` and
//! `cmd_command`. The six functions ran the same steps and only differed in
//! window visibility and waiting, so they become one [`run`]. Leaving full
//! screen and the console checks belong to the caller.
//!
//! Windows steps (unchanged): with an active console, `system(cmd)`.
//! Otherwise, if `cmd.exe` works: ShellExecuteEx the whole text (unless it
//! starts with a cmd built-in); then split at the first unquoted space and
//! ShellExecuteEx file + parameters; then `cmd` with [`cmd_arguments`]. (Not as in
//! QB64: a text with a `>`, `<`, `|` or `&` for cmd to act on goes to `cmd` directly.
//! The program got them as arguments, and `SHELL _HIDE "prog > file"` made no file.)
//! Without `cmd.exe`: CreateProcess `command.com /c text`.

/// How to launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    /// Window shown (`SW_SHOW`) or hidden (`SW_HIDE`).
    pub show: bool,
    /// Wait for the process and return its exit code.
    pub wait: bool,
    /// The program's console is active: run through `system()`.
    pub use_console: bool,
}

/// cmd.exe built-ins that cannot be started with ShellExecuteEx.
const CMD_BUILTINS: [&str; 46] = [
    "ASSOC", "BREAK", "BCDBOOT", "BCDEDIT", "CALL", "CD", "CHDIR", "CLS", "COLOR", "COPY", "DATE", "DEFRAG", "DEL",
    "DIR", "ECHO", "ENDLOCAL", "ERASE", "FOR", "FTYPE", "GOTO", "GRAFTABL", "IF", "MD", "MKDIR", "MKLINK", "MOVE",
    "PATH", "PAUSE", "POPD", "PROMPT", "PUSHD", "RD", "REM", "REN", "RENAME", "RMDIR", "SET", "SETLOCAL", "SHIFT",
    "START", "TIME", "TITLE", "TYPE", "VER", "VERIFY", "VOL",
];

/// `cmd_command`: is the whole (upper-cased) text a cmd built-in name?
pub fn cmd_command(s: &[u8]) -> bool {
    let u = s.to_ascii_uppercase();
    CMD_BUILTINS.iter().any(|b| b.as_bytes() == u.as_slice())
}

/// Splits at the first space outside double quotes: (file, parameters).
pub fn split(s: &[u8]) -> (&[u8], &[u8]) {
    let mut quotes = false;
    for (x, &c) in s.iter().enumerate() {
        if c == b'"' {
            quotes.toggle();
        }
        if c == b' ' && !quotes {
            return (&s[..x], &s[x + 1..]);
        }
    }
    (s, &[])
}

/// The parameters of a program hold something only cmd can do: `<`, `>`, `|` or `&`
/// outside double quotes. An `&` with text on both sides is part of a word: programs
/// start `rundll32 url.dll,FileProtocolHandler https://host/?a=1&b=2` this way.
#[cfg_attr(not(windows), allow(dead_code))]
fn needs_cmd(params: &[u8]) -> bool {
    let mut quotes = false;
    let blank = |c: Option<&u8>| matches!(c, None | Some(b' ' | b'\t' | b'&' | b'"'));
    params.iter().enumerate().any(|(x, &c)| {
        if c == b'"' {
            quotes.toggle();
        }
        !quotes
            && (matches!(c, b'<' | b'>' | b'|')
                || (c == b'&' && (blank(x.checked_sub(1).and_then(|p| params.get(p))) || blank(params.get(x + 1)))))
    })
}

/// The arguments that make `cmd` run `line` as written.
///
/// cmd /c takes away the first and the last quote of a line that starts with one, so
/// `"C:\Program Files\7-Zip\7z.exe" x "my file.zip"` lost its quotes; /s with one more
/// pair around the line makes that pair the one cmd takes away. A line that already
/// starts with two quotes was wrapped by the program itself (as QB64 programs had to
/// do): it gets no second pair.
pub fn cmd_arguments(line: &[u8]) -> Vec<u8> {
    let pair: &[u8] = if line.starts_with(b"\"\"") { b"" } else { b"\"" };
    [b"/s /c ", pair, line, pair].concat()
}

#[cfg(all(not(windows), not(target_arch = "wasm32")))]
unsafe extern "C" {
    fn system(cmd: *const std::ffi::c_char) -> i32;
}

#[cfg(windows)]
unsafe extern "C" {
    fn _wsystem(cmd: *const u16) -> i32;
}

/// Browser build: there is no command processor; `system()`
/// fails (-1), so SHELL reports an error.
#[cfg(target_arch = "wasm32")]
fn c_system(_cmd: &[u8]) -> i32 {
    -1
}

/// `system()` with the command as UTF-16. The byte `system()` read the text in the
/// ANSI code page, so `SHELL "type ไทย.txt"` from a console program named a file
/// that does not exist; the other SHELL paths already pass UTF-16.
#[cfg(windows)]
fn c_system(cmd: &[u8]) -> i32 {
    let w = crate::win32::wide_name(cmd);
    // SAFETY: NUL-terminated UTF-16 command line.
    unsafe { _wsystem(w.as_ptr()) }
}

/// `system()` with a NUL-terminated copy of `cmd`.
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
fn c_system(cmd: &[u8]) -> i32 {
    let mut z = cmd.to_vec();
    z.push(0);
    // SAFETY: NUL-terminated command line.
    unsafe { system(z.as_ptr().cast()) }
}

/// Runs `cmd` (non-empty). Returns the exit code when waiting; 1 when every
/// launch attempt failed; 0 for started-but-not-waited processes.
pub fn run(cmd: &[u8], mode: Mode) -> i64 {
    // the other program may read files this one wrote through a file number,
    // and may change files this one has read ahead
    crate::gfs::flush_pending();
    let rc = run_os(cmd, mode);
    crate::gfs::invalidate_read_ahead();
    rc
}

#[cfg(windows)]
fn run_os(cmd: &[u8], mode: Mode) -> i64 {
    use crate::win32::*;
    use std::ptr::{null, null_mut};

    if mode.use_console {
        return i64::from(c_system(cmd));
    }
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
    const SEE_MASK_FLAG_NO_UI: u32 = 0x400;
    let show = if mode.show { 5 } else { 0 }; // SW_SHOW / SW_HIDE
    let mask = if mode.wait { SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI } else { SEE_MASK_FLAG_NO_UI };
    let exec = |file: &[u8], params: Option<&[u8]>| -> Option<i64> {
        // SAFETY: zeroed POD, NUL-terminated strings that outlive the call.
        let process = unsafe {
            // UTF-8 text (a Thai file name or argument) through ShellExecuteExW: the "A"
            // function reads it in the ANSI code page; other bytes keep the "A" function
            let wide_params = match params {
                None => Some(None),
                Some(p) => utf16z(p).map(Some),
            };
            if let Some((f, p)) = utf16z(file).zip(wide_params) {
                let mut shi: SHELLEXECUTEINFOW = std::mem::zeroed();
                shi.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
                shi.lpFile = f.as_ptr();
                shi.lpParameters = p.as_ref().map_or(null(), |p| p.as_ptr());
                shi.fMask = mask;
                shi.nShow = show;
                if ShellExecuteExW(&mut shi) == 0 {
                    return None;
                }
                shi.hProcess
            } else {
                let f = cstr(file);
                let p = params.map(cstr);
                let mut shi: SHELLEXECUTEINFOA = std::mem::zeroed();
                shi.cbSize = std::mem::size_of::<SHELLEXECUTEINFOA>() as u32;
                shi.lpFile = f.as_ptr();
                shi.lpParameters = p.as_ref().map_or(null(), |p| p.as_ptr());
                shi.fMask = mask;
                shi.nShow = show;
                if ShellExecuteExA(&mut shi) == 0 {
                    return None;
                }
                shi.hProcess
            }
        };
        // no process handle: the file was handed to a program that was already running
        // (a document opened through DDE), so there is nothing to wait for
        if !mode.wait || process.is_null() {
            return Some(0);
        }
        // SAFETY: the non-null process handle SEE_MASK_NOCLOSEPROCESS asked for.
        unsafe {
            WaitForSingleObject(process, INFINITE);
            let mut code: DWORD = 0;
            GetExitCodeProcess(process, &mut code);
            CloseHandle(process);
            Some(i64::from(code))
        }
    };

    if cmd_ok() {
        if !cmd_command(cmd)
            && let Some(rc) = exec(cmd, None) {
                return rc;
            }
        let (file, params) = split(cmd);
        if file.is_empty() {
            return 1;
        }
        if !params.is_empty() && !cmd_command(file) && !needs_cmd(params)
            && let Some(rc) = exec(file, Some(params)) {
                return rc;
            }
        return exec(b"cmd", Some(&cmd_arguments(cmd))).unwrap_or(1);
    }

    let mut line = cstr(&[b"command.com /c ".as_slice(), cmd].concat());
    // SAFETY: zeroed POD structs, writable command line buffer.
    unsafe {
        let mut si: STARTUPINFOA = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOA>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        if CreateProcessA(null(), line.as_mut_ptr(), null_mut(), null_mut(), 0, CREATE_NEW_CONSOLE, null_mut(), null(), &mut si, &mut pi) != 0 {
            if mode.wait {
                WaitForSingleObject(pi.hProcess, INFINITE);
            }
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
    }
    0
}

/// The exit code of a `wait` status, as a shell reports it: the program's own code, or
/// 128 + the signal number for a program a signal ended (`kill -9` gives 137), so a
/// crashed or killed program never reads as success.
#[cfg(unix)]
fn exit_code(status: i32) -> i64 {
    if libc::WIFEXITED(status) {
        i64::from(libc::WEXITSTATUS(status))
    } else if libc::WIFSIGNALED(status) {
        128 + i64::from(libc::WTERMSIG(status))
    } else {
        1
    }
}

/// Unix: `system()` (waiting: exit status) or a detached `sh -c`.
#[cfg(not(windows))]
fn run_os(cmd: &[u8], mode: Mode) -> i64 {
    // the other program gets the terminal in line mode, with echo
    crate::console::keys::key_mode_off();
    if mode.wait {
        let r = c_system(cmd);
        if r == -1 {
            return -1;
        }
        #[cfg(unix)]
        return exit_code(r);
        #[cfg(not(unix))]
        return i64::from(r);
    }
    // the command bytes as given (not re-encoded as UTF-8)
    #[cfg(unix)]
    let arg = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(cmd).to_os_string();
    #[cfg(not(unix))]
    let arg = std::ffi::OsString::from(String::from_utf8_lossy(cmd).into_owned());
    if let Ok(child) = std::process::Command::new("sh").arg("-c").arg(arg).spawn() {
        reap(child);
    }
    0
}

/// Waits for a `_DONTWAIT` child in the background so it does not stay a zombie. One
/// thread reaps every such child (a thread per child piled up in a program that starts
/// many).
#[cfg(not(windows))]
fn reap(child: std::process::Child) {
    use std::sync::OnceLock;
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::time::Duration;
    static REAPER: OnceLock<Option<Sender<std::process::Child>>> = OnceLock::new();
    let tx = REAPER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<std::process::Child>();
        let started = std::thread::Builder::new().name("qb-shell-reaper".into()).spawn(move || {
            let mut running: Vec<std::process::Child> = Vec::new();
            loop {
                // children still running are checked again every so often
                let next = if running.is_empty() {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(Duration::from_millis(100))
                };
                match next {
                    Ok(c) => running.push(c),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                running.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
            }
        });
        started.ok().map(|_| tx)
    });
    if let Some(tx) = tx {
        let _ = tx.send(child);
    }
}

/// `cmd_ok`: can `cmd.exe /c ver` be started? Checked once.
#[cfg(windows)]
pub fn cmd_ok() -> bool {
    use std::sync::OnceLock;
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        use crate::win32::*;
        use std::ptr::{null, null_mut};
        let mut line = cstr(b"cmd.exe /c ver");
        // SAFETY: zeroed POD structs, writable command line buffer.
        unsafe {
            let mut si: STARTUPINFOA = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOA>() as u32;
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            if CreateProcessA(null(), line.as_mut_ptr(), null_mut(), null_mut(), 0, CREATE_NO_WINDOW, null_mut(), null(), &mut si, &mut pi) == 0 {
                return false;
            }
            WaitForSingleObject(pi.hProcess, INFINITE);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
            true
        }
    })
}

/// `SHELL` without a command: an interactive `cmd` in the program's console
/// (allocated for the call when the program has none) on Windows; the user's
/// `$SHELL` (or `/bin/sh`) on the program's terminal on Linux and macOS.
pub fn interactive(use_console: bool) -> i64 {
    crate::gfs::flush_pending();
    let rc = interactive_os(use_console);
    // the user may have changed files this program has read ahead
    crate::gfs::invalidate_read_ahead();
    rc
}

fn interactive_os(use_console: bool) -> i64 {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn AllocConsole() -> i32;
            fn FreeConsole() -> i32;
        }
        // SAFETY: plain Win32 console calls.
        unsafe {
            if !use_console {
                AllocConsole();
            }
            let rc = c_system(b"cmd");
            if !use_console {
                FreeConsole();
            }
            i64::from(rc)
        }
    }
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    {
        let _ = use_console;
        interactive_unix(&user_shell(std::env::var_os("SHELL")))
    }
    #[cfg(target_arch = "wasm32")]
    {
        // a browser has no command processor: SHELL fails as SHELL "text" does
        let _ = use_console;
        -1
    }
}

/// The shell a bare `SHELL` opens on Linux and macOS: `$SHELL`, else `/bin/sh`.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn user_shell(var: Option<std::ffi::OsString>) -> std::ffi::OsString {
    var.filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into())
}

/// Runs `shell` in the foreground on the program's terminal and returns its exit code.
/// The terminal is put back in line mode with echo first; the next INKEY$ takes it out
/// of line mode again. As `system()` does, this program ignores Ctrl+C and Ctrl+\ while
/// the shell runs (they are meant for the shell and what it runs), and the shell gets
/// them back as this program found them.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn interactive_unix(shell: &std::ffi::OsStr) -> i64 {
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    crate::console::keys::key_mode_off();
    // SAFETY: signal() with constant dispositions.
    let (int, quit) = unsafe { (libc::signal(libc::SIGINT, libc::SIG_IGN), libc::signal(libc::SIGQUIT, libc::SIG_IGN)) };
    // a handler of this program does not survive exec: the shell gets the default
    let child_int = if int == libc::SIG_IGN { libc::SIG_IGN } else { libc::SIG_DFL };
    let child_quit = if quit == libc::SIG_IGN { libc::SIG_IGN } else { libc::SIG_DFL };
    let mut cmd = std::process::Command::new(shell);
    // SAFETY: only async-signal-safe signal() calls run between fork and exec.
    unsafe {
        cmd.pre_exec(move || {
            libc::signal(libc::SIGINT, child_int);
            libc::signal(libc::SIGQUIT, child_quit);
            Ok(())
        });
    }
    let status = cmd.status();
    // SAFETY: the dispositions saved above.
    unsafe {
        libc::signal(libc::SIGINT, int);
        libc::signal(libc::SIGQUIT, quit);
    }
    match status {
        Ok(s) => exit_code(s.into_raw()),
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_and_split() {
        assert!(cmd_command(b"dir"));
        assert!(cmd_command(b"Echo"));
        assert!(!cmd_command(b"echo hi"));
        assert!(!cmd_command(b"notepad"));
        assert_eq!(split(b"echo hi there"), (&b"echo"[..], &b"hi there"[..]));
        assert_eq!(split(b"\"a b\" c"), (&b"\"a b\""[..], &b"c"[..]));
        assert_eq!(split(b" lead"), (&b""[..], &b"lead"[..]));
        assert_eq!(split(b"single"), (&b"single"[..], &b""[..]));
    }

    #[test]
    fn what_only_cmd_can_do() {
        for s in ["> out.txt", "/all>out", "a | b", "a & b", "a && b", "a& b", "\"x\"&y", "<in", "2>&1"] {
            assert!(needs_cmd(s.as_bytes()), "{s}");
        }
        for s in ["", "a b", "\"a > b\" \"c & d\"", "url.dll,Open https://h/?a=1&b=2", "/x:\"a|b\""] {
            assert!(!needs_cmd(s.as_bytes()), "{s}");
        }
        assert_eq!(cmd_arguments(b"a \"b\""), b"/s /c \"a \"b\"\"");
        assert_eq!(cmd_arguments(b"\"\"a\" b\""), b"/s /c \"\"a\" b\"");
    }

    #[test]
    fn exit_codes() {
        let wait_hidden = Mode { show: false, wait: true, use_console: false };
        assert_eq!(run(b"exit 3", wait_hidden), 3);
        let nested: &[u8] = if cfg!(windows) { b"cmd /c exit 7" } else { b"sh -c 'exit 7'" };
        assert_eq!(run(nested, wait_hidden), 7);
        let console = Mode { show: true, wait: true, use_console: true };
        assert_eq!(run(b"exit 5", console), 5);
        assert_eq!(run(b"exit 0", Mode { show: false, wait: false, use_console: false }), 0);
    }

    #[cfg(windows)]
    #[test]
    fn runs_a_program_in_a_thai_folder() {
        // SHELL _HIDE started it through ShellExecuteExA, which read the UTF-8 name
        // in the ANSI code page and did not find the program
        let d = std::env::temp_dir().join(format!("qb_test_{}_shell_โฟลเดอร์", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("ทดสอบ.cmd");
        std::fs::write(&f, b"@exit /b 6\r\n").unwrap();
        let cmd = format!("\"{}\"", f.display());
        assert_eq!(run(cmd.as_bytes(), Mode { show: false, wait: true, use_console: false }), 6);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `SHELL _HIDE "program > file"` started the program with `> file` as its arguments:
    /// no file was made and no error raised.
    #[cfg(windows)]
    #[test]
    fn a_hidden_program_can_write_to_a_file() {
        let d = std::env::temp_dir().join(format!("qb_test_{}_shell redirect", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let hidden = |wait| Mode { show: false, wait, use_console: false };
        let program = format!("{}\\System32\\hostname.exe", std::env::var("SystemRoot").unwrap());
        let out = |name: &str| d.join(name);
        for (k, line) in [
            format!("hostname > \"{}\"", out("0").display()),
            format!("\"{program}\" > \"{}\"", out("1").display()),
            format!("hostname | findstr /r . > \"{}\"", out("2").display()),
            format!("hostname > \"{}\" && ver", out("3").display()),
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(run(line.as_bytes(), hidden(true)), 0, "{line}");
            assert!(std::fs::read(out(&k.to_string())).is_ok_and(|b| !b.is_empty()), "{line}");
        }
        let late = out("late");
        assert_eq!(run(format!("hostname > \"{}\"", late.display()).as_bytes(), hidden(false)), 0);
        let start = std::time::Instant::now();
        while !std::fs::read(&late).is_ok_and(|b| !b.is_empty()) {
            assert!(start.elapsed() < std::time::Duration::from_secs(20), "command did not run");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // a program with quoted arguments starts as before, `&` and `>` in them included
        let script = out("args.cmd");
        std::fs::write(&script, "@>\"%~dp0args.txt\" echo [%1][%2]\r\n").unwrap();
        assert_eq!(run(format!("\"{}\" \"p > q\" \"r&s\"", script.display()).as_bytes(), hidden(true)), 0);
        assert_eq!(std::fs::read(out("args.txt")).unwrap(), b"[\"p > q\"][\"r&s\"]\r\n");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn console_shell_reads_the_command_as_utf8() {
        // the console path went through the byte system(), which read the command
        // in the ANSI code page and wrote a file with a garbled name
        let d = std::env::temp_dir().join(format!("qb_test_{}_shell_console", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("ไทย.txt");
        let cmd = format!("echo x> \"{}\"", f.display());
        assert_eq!(run(cmd.as_bytes(), Mode { show: true, wait: true, use_console: true }), 0);
        assert!(f.exists(), "{:?}", std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn a_killed_program_is_no_success() {
        // the shell kills itself: system() reports a signal, not an exit code of 0
        let wait_hidden = Mode { show: false, wait: true, use_console: false };
        assert_eq!(run(b"kill -9 $$", wait_hidden), 128 + 9);
        assert_eq!(exit_code(0), 0);
    }

    #[cfg(all(unix, not(target_arch = "wasm32")))]
    #[test]
    fn bare_shell_runs_the_users_shell() {
        assert_eq!(user_shell(None), "/bin/sh");
        assert_eq!(user_shell(Some("".into())), "/bin/sh");
        assert_eq!(user_shell(Some("/bin/zsh".into())), "/bin/zsh");
        // `true` and `false` stand in for a shell the user leaves with `exit 0` / `exit 1`
        assert_eq!(interactive_unix("true".as_ref()), 0);
        assert_eq!(interactive_unix("false".as_ref()), 1);
        assert_eq!(interactive_unix("/no/such/shell".as_ref()), 1);
    }

    #[cfg(unix)]
    #[test]
    fn many_dontwait_children_share_one_reaper() {
        let quick = Mode { show: false, wait: false, use_console: false };
        for _ in 0..20 {
            assert_eq!(run(b"true", quick), 0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn dontwait_passes_the_command_bytes_unchanged() {
        let d = std::env::temp_dir().join(format!("qb_test_{}_shell_bytes", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let out = d.join("o.bin");
        let mut cmd = b"printf '%s' '".to_vec();
        cmd.push(0xFF); // not UTF-8: a lossy conversion would write EF BF BD
        cmd.extend_from_slice(b"' > '");
        cmd.extend_from_slice(out.to_string_lossy().as_bytes());
        cmd.extend_from_slice(b".tmp' && mv '");
        cmd.extend_from_slice(out.to_string_lossy().as_bytes());
        cmd.extend_from_slice(b".tmp' '");
        cmd.extend_from_slice(out.to_string_lossy().as_bytes());
        cmd.push(b'\'');
        assert_eq!(run(&cmd, Mode { show: false, wait: false, use_console: false }), 0);
        let start = std::time::Instant::now();
        while !out.exists() {
            assert!(start.elapsed() < std::time::Duration::from_secs(10), "command did not run");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(std::fs::read(&out).unwrap(), [0xFF]);
    }
}
