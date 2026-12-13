//! The `$CONSOLE` paths: PRINT/INPUT through stdout/stdin and the Windows
//! console API behind LOCATE, CSRLIN, POS, COLOR, CLS, WIDTH, SCREEN(),
//! `_CONSOLECURSOR`, `_CONSOLEINPUT` and `_CINP` when `_DEST`/`_SOURCE` is
//! `_CONSOLE`.
//!
//! stdout/stdin go through the system runtime's stdio `FILE` streams, as in QB64
//! (text-mode newline translation and the system runtime's buffering).

use super::Host;
use core::ffi::c_void;

#[cfg(not(target_arch = "wasm32"))]
unsafe extern "C" {
    fn fwrite(p: *const c_void, size: usize, n: usize, f: *mut c_void) -> usize;
    fn fflush(f: *mut c_void) -> i32;
    fn fgetc(f: *mut c_void) -> i32;
}

/// Browser build: no system runtime. Console output collects in a
/// buffer the page drains ([`take_stdout`]); stdin is always at its end.
#[cfg(target_arch = "wasm32")]
static WASM_STDOUT: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// Console output written since the last call (browser build).
#[cfg(target_arch = "wasm32")]
pub fn take_stdout() -> Vec<u8> {
    std::mem::take(&mut *WASM_STDOUT.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(target_arch = "wasm32")]
unsafe fn fwrite(p: *const c_void, size: usize, n: usize, _f: *mut c_void) -> usize {
    // SAFETY: callers pass a buffer of `size * n` bytes.
    let s = unsafe { std::slice::from_raw_parts(p.cast::<u8>(), size * n) };
    WASM_STDOUT.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(s);
    n
}
#[cfg(target_arch = "wasm32")]
unsafe fn fflush(_f: *mut c_void) -> i32 {
    0
}
#[cfg(target_arch = "wasm32")]
unsafe fn fgetc(_f: *mut c_void) -> i32 {
    -1
}
#[cfg(target_arch = "wasm32")]
unsafe fn c_stdout() -> *mut c_void {
    core::ptr::null_mut()
}
#[cfg(target_arch = "wasm32")]
unsafe fn c_stdin() -> *mut c_void {
    core::ptr::null_mut()
}

#[cfg(windows)]
unsafe extern "C" {
    fn __acrt_iob_func(index: u32) -> *mut c_void;
}
#[cfg(windows)]
unsafe fn c_stdout() -> *mut c_void {
    __acrt_iob_func(1)
}
#[cfg(windows)]
unsafe fn c_stdin() -> *mut c_void {
    __acrt_iob_func(0)
}
#[cfg(all(unix, not(target_os = "macos")))]
unsafe extern "C" {
    static stdout: *mut c_void;
    static stdin: *mut c_void;
}
#[cfg(all(unix, not(target_os = "macos")))]
unsafe fn c_stdout() -> *mut c_void {
    stdout
}
#[cfg(all(unix, not(target_os = "macos")))]
unsafe fn c_stdin() -> *mut c_void {
    stdin
}
#[cfg(target_os = "macos")]
unsafe extern "C" {
    static __stdoutp: *mut c_void;
    static __stdinp: *mut c_void;
}
#[cfg(target_os = "macos")]
unsafe fn c_stdout() -> *mut c_void {
    __stdoutp
}
#[cfg(target_os = "macos")]
unsafe fn c_stdin() -> *mut c_void {
    __stdinp
}

/// Column (1-based) of stdout as written by this program, for output that is
/// not a console (redirected to a file or pipe), where the console cursor
/// cannot be asked.
static COLUMN: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);

/// Column after writing `s` from column `col`: line breaks (LF, CR) return
/// to 1; UTF-8 continuation bytes do not move the column.
pub fn advance_column(mut col: i32, s: &[u8]) -> i32 {
    for &b in s {
        match b {
            b'\n' | b'\r' => col = 1,
            0x80..=0xBF => {}
            _ => col += 1,
        }
    }
    col
}

fn track(s: &[u8]) {
    use std::sync::atomic::Ordering;
    let c = COLUMN.load(Ordering::Relaxed);
    COLUMN.store(advance_column(c, s), Ordering::Relaxed);
}

/// Column tracked for non-console stdout (see [`advance_column`]).
pub fn tracked_column() -> i32 {
    COLUMN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Text is waiting in the system runtime's stdout buffer (see [`flush_pending`]).
static C_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// stdout is a terminal (or console): PRINT text is flushed at once, so that it
/// shows while the program goes on. Into a file or a pipe it is flushed at the
/// points where order or timing matter (input, SLEEP, SHELL, errors, the end).
fn stdout_is_terminal() -> bool {
    static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *T.get_or_init(|| std::io::IsTerminal::is_terminal(&std::io::stdout()))
}

/// Flushes the console text the system runtime holds, if any. The runner calls it
/// before it writes stdout itself, before input and waits, and at the end.
pub fn flush_pending() {
    if C_PENDING.swap(false, std::sync::atomic::Ordering::Relaxed) {
        // SAFETY: stdio stream.
        unsafe { fflush(c_stdout()) };
    }
}

/// Console text waits in the system runtime's stdout buffer.
pub fn pending() -> bool {
    C_PENDING.load(std::sync::atomic::Ordering::Relaxed)
}

/// `printf`-style write to stdout without flushing.
pub fn write_raw(s: &[u8]) {
    if s.is_empty() {
        return;
    }
    track(s);
    // SAFETY: valid buffer; the stdio stream is process-global.
    unsafe {
        fwrite(s.as_ptr().cast(), 1, s.len(), c_stdout());
    }
    C_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// `_STDERR ON` (`on`) points the process's standard output at its standard error, so that
/// everything written there (PRINT through Rust or the system runtime, COLOR, LOCATE, and the
/// programs SHELL starts) goes to stderr; `_STDERR OFF` gives standard output back. The caller
/// flushes what it holds first. The browser build has one output only.
pub fn stdout_to_stderr(on: bool) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicI32, Ordering};
        use fd::{close, dup, dup2};
        /// The real standard output while it points at stderr.
        static SAVED: AtomicI32 = AtomicI32::new(-1);
        // SAFETY: descriptor calls on 1 and 2 and on the saved copy, which this function owns.
        unsafe {
            fflush(c_stdout());
            if on {
                if SAVED.load(Ordering::Relaxed) >= 0 {
                    return;
                }
                let saved = dup(1);
                if saved < 0 || dup2(2, 1) < 0 {
                    if saved >= 0 {
                        close(saved);
                    }
                    return;
                }
                SAVED.store(saved, Ordering::Relaxed);
            } else {
                let saved = SAVED.swap(-1, Ordering::Relaxed);
                if saved < 0 {
                    return;
                }
                dup2(saved, 1);
                close(saved);
            }
            // the Win32 standard handle too: Rust's stdout, the console calls of COLOR and
            // LOCATE and the programs SHELL starts take that one
            #[cfg(windows)]
            win::SetStdHandle(win::STD_OUTPUT_HANDLE, fd::_get_osfhandle(1) as _);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = on;
}

/// File descriptors of the system runtime (`_STDERR`).
#[cfg(windows)]
mod fd {
    unsafe extern "C" {
        #[link_name = "_dup"]
        pub fn dup(fd: i32) -> i32;
        #[link_name = "_dup2"]
        pub fn dup2(from: i32, to: i32) -> i32;
        #[link_name = "_close"]
        pub fn close(fd: i32) -> i32;
        pub fn _get_osfhandle(fd: i32) -> isize;
    }
}
#[cfg(all(unix, not(target_arch = "wasm32")))]
mod fd {
    pub use libc::{close, dup, dup2};
}

/// One byte of stdin (`fgetc`), None at end of input.
pub fn getc() -> Option<u8> {
    // SAFETY: stdio stream.
    let c = unsafe { fgetc(c_stdin()) };
    if c < 0 {
        None
    } else {
        Some(c as u8)
    }
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_UTF8, MB_ERR_INVALID_CHARS};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{CreateFileA, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    pub use windows_sys::Win32::System::Console::*;

    /// The console was switched to UTF-8 (once per program).
    static UTF8_INITIALIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn std(h: STD_HANDLE) -> HANDLE {
        // SAFETY: no preconditions.
        unsafe { GetStdHandle(h) }
    }

    pub fn is_console(h: HANDLE) -> bool {
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut mode = 0;
        // SAFETY: valid out pointer.
        unsafe { GetConsoleMode(h, &mut mode) != 0 }
    }

    /// `qb_init_windows_console_utf8`.
    ///
    /// # Safety
    /// Plain console calls; no preconditions beyond running on Windows.
    pub unsafe fn init_utf8() {
        if UTF8_INITIALIZED.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return;
        }
        let out = std(STD_OUTPUT_HANDLE);
        if is_console(out) {
            SetConsoleOutputCP(CP_UTF8);
            let mut mode = 0;
            if GetConsoleMode(out, &mut mode) != 0 {
                SetConsoleMode(out, mode | ENABLE_PROCESSED_OUTPUT);
            }
        }
        let inp = std(STD_INPUT_HANDLE);
        if is_console(inp) {
            SetConsoleCP(CP_UTF8);
        }
    }

    pub unsafe fn to_wide(text: &[u8], cp: u32, flags: u32) -> Option<Vec<u16>> {
        if text.is_empty() {
            return Some(Vec::new());
        }
        let n = MultiByteToWideChar(cp, flags, text.as_ptr(), text.len() as i32, core::ptr::null_mut(), 0);
        if n <= 0 {
            return None;
        }
        let mut v = vec![0u16; n as usize];
        if MultiByteToWideChar(cp, flags, text.as_ptr(), text.len() as i32, v.as_mut_ptr(), n) > 0 {
            Some(v)
        } else {
            None
        }
    }

    pub fn utf8_strict() -> u32 {
        MB_ERR_INVALID_CHARS
    }

    /// `CreateFileA("CONOUT$")` + `GetConsoleScreenBufferInfo`. Legacy left
    /// the structure uninitialised when there is no console; here it is zero.
    pub unsafe fn conout_info() -> CONSOLE_SCREEN_BUFFER_INFO {
        let sa = SECURITY_ATTRIBUTES {
            nLength: core::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: core::ptr::null_mut(),
            bInheritHandle: 1,
        };
        let h = CreateFileA(
            c"CONOUT$".as_ptr().cast(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            &sa,
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        );
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
        GetConsoleScreenBufferInfo(h, &mut info);
        if h != INVALID_HANDLE_VALUE {
            CloseHandle(h);
        }
        info
    }

    pub unsafe fn conout() -> HANDLE {
        let sa = SECURITY_ATTRIBUTES {
            nLength: core::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: core::ptr::null_mut(),
            bInheritHandle: 1,
        };
        CreateFileA(
            c"CONOUT$".as_ptr().cast(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            &sa,
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        )
    }
    pub unsafe fn close(h: HANDLE) {
        if h != INVALID_HANDLE_VALUE {
            CloseHandle(h);
        }
    }
}

/// `qb_write_utf8`: PRINT to the console. On a Windows console the UTF-8 text
/// is written as UTF-16 (falling back to the original code page for invalid
/// UTF-8); otherwise the bytes go to stdout.
pub fn write_utf8(text: &[u8], finish_on_new_line: bool) {
    #[cfg(windows)]
    // SAFETY: Win32 calls with valid buffers.
    unsafe {
        let out = win::std(win::STD_OUTPUT_HANDLE);
        if win::is_console(out) {
            win::init_utf8();
            // spaces of a PRINT , zone written through the system runtime come first
            flush_pending();
            if !text.is_empty() {
                // not UTF-8: code page 437, as on a window page (the console's own code page
                // turned box drawing into Thai letters on a code page 874 console)
                let utf8 = windows_sys::Win32::Globalization::CP_UTF8;
                let text_is_utf8 = !super::keys::box_pairs(text);
                let wide = (if text_is_utf8 { win::to_wide(text, utf8, win::utf8_strict()) } else { None })
                    .or_else(|| win::to_wide(&super::keys::cp437_text(text), utf8, 0))
                    .unwrap_or_default();
                if !wide.is_empty() {
                    let mut written = 0;
                    win::WriteConsoleW(out, wide.as_ptr().cast(), wide.len() as u32, &mut written, core::ptr::null());
                }
            }
            if finish_on_new_line {
                let nl = [13u16, 10];
                let mut written = 0;
                win::WriteConsoleW(out, nl.as_ptr().cast(), 2, &mut written, core::ptr::null());
            }
            return;
        }
    }
    track(text);
    if finish_on_new_line {
        track(b"\n");
    }
    // SAFETY: stdio stream.
    unsafe {
        let f = c_stdout();
        if !text.is_empty() {
            fwrite(text.as_ptr().cast(), 1, text.len(), f);
        }
        if finish_on_new_line {
            fwrite(b"\n".as_ptr().cast(), 1, 1, f);
        }
        // into a file or pipe: no flush per PRINT item (a system call each)
        if stdout_is_terminal() {
            fflush(f);
            C_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
        } else {
            C_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// POS(0) of the console (column of the console cursor).
#[cfg(windows)]
pub fn pos() -> i32 {
    // SAFETY: Win32 queries.
    unsafe {
        if !win::is_console(win::std(win::STD_OUTPUT_HANDLE)) {
            return tracked_column(); // redirected: no console cursor to ask
        }
        win::conout_info().dwCursorPosition.X as i32 + 1
    }
}

/// CSRLIN of the console.
#[cfg(windows)]
pub fn csrlin() -> i32 {
    // SAFETY: Win32 query.
    unsafe { win::conout_info().dwCursorPosition.Y as i32 + 1 }
}

/// LOCATE on the console.
pub fn locate(row: i32, column: i32, passed: i32) {
    #[cfg(windows)]
    {
        let _ = passed;
        let (mut row, mut column) = (row, column);
        // SAFETY: Win32 calls.
        unsafe {
            let info = win::conout_info();
            if column == 0 {
                column = info.dwCursorPosition.X as i32 + 1;
            }
            if row == 0 {
                row = info.dwCursorPosition.Y as i32 + 1;
            }
            // clamped as on the other systems (`as i16` would wrap 70001 to another row)
            let at = |v: i32| (v - 1).clamp(0, i32::from(i16::MAX)) as i16;
            let pos = win::COORD { X: at(column), Y: at(row) };
            win::SetConsoleCursorPosition(win::std(win::STD_OUTPUT_HANDLE), pos);
        }
    }
    #[cfg(all(not(windows), not(target_arch = "wasm32")))]
    {
        use crossterm::cursor::{MoveTo, MoveToColumn, MoveToRow};
        let at = |v: i32| (v - 1).clamp(0, i32::from(u16::MAX)) as u16;
        match (passed & 1 != 0, passed & 2 != 0) {
            (true, true) => term(MoveTo(at(column), at(row))),
            (true, false) => term(MoveToRow(at(row))),
            (false, true) => term(MoveToColumn(at(column))),
            (false, false) => {}
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        if passed & 1 != 0 && passed & 2 != 0 {
            write_raw(format!("\x1b[{row};{column}H").as_bytes());
        } else if passed & 1 != 0 {
            write_raw(format!("\x1b[{row}d").as_bytes());
        } else if passed & 2 != 0 {
            write_raw(format!("\x1b[{column}G").as_bytes());
        }
    }
}

/// COLOR on the console. Returns an error number (non-Windows range check).
pub fn color(col1: u32, col2: u32, passed: i32) -> i32 {
    // the same range on every system: a color above 255 (or a negative one, which
    // arrives here wrapped) is Illegal function call
    if (passed & 1 != 0 && col1 > 255) || (passed & 2 != 0 && col2 > 255) {
        return 5;
    }
    #[cfg(windows)]
    {
        let (fg, bg) = (passed & 1 != 0, passed & 2 != 0);
        if (fg && col1 > 15) || (bg && col2 > 15) {
            // the console's own attributes have 16 colors: colors 16 to 255 go as a VT
            // sequence (Windows 10 and later consoles); without VT support nothing changes
            // SAFETY: Win32 calls with valid buffers.
            unsafe {
                let out = win::std(win::STD_OUTPUT_HANDLE);
                let mut mode = 0;
                if win::GetConsoleMode(out, &mut mode) != 0
                    && win::SetConsoleMode(out, mode | win::ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
                {
                    let mut s = String::new();
                    if fg {
                        s += &format!("\x1b[38;5;{}m", ansi_color(col1));
                    }
                    if bg {
                        s += &format!("\x1b[48;5;{}m", ansi_color(col2));
                    }
                    let w: Vec<u16> = s.encode_utf16().collect();
                    let mut written = 0;
                    win::WriteConsoleW(out, w.as_ptr().cast(), w.len() as u32, &mut written, core::ptr::null());
                }
            }
            return 0;
        }
        // SAFETY: Win32 calls with an owned struct.
        unsafe {
            let out = win::std(win::STD_OUTPUT_HANDLE);
            // COLOR f or COLOR , b changes one color only: the other comes from the
            // console's current attributes
            let mut info: win::CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
            let cur = if win::GetConsoleScreenBufferInfo(out, &mut info) != 0 { u32::from(info.wAttributes) } else { 7 };
            let f = if fg { col1 } else { cur & 15 };
            let b = if bg { col2 } else { (cur >> 4) & 15 };
            win::SetConsoleTextAttribute(out, b.wrapping_mul(16).wrapping_add(f) as i32 as u16);
        }
        0
    }
    #[cfg(all(not(windows), not(target_arch = "wasm32")))]
    {
        use crossterm::style::{Color, SetBackgroundColor, SetForegroundColor};
        if passed & 1 != 0 {
            term(SetForegroundColor(Color::AnsiValue(ansi_color(col1))));
        }
        if passed & 2 != 0 {
            term(SetBackgroundColor(Color::AnsiValue(ansi_color(col2))));
        }
        0
    }
    #[cfg(target_arch = "wasm32")]
    {
        if passed & 1 != 0 {
            write_raw(format!("\x1b[38;5;{col1}m").as_bytes());
        }
        if passed & 2 != 0 {
            write_raw(format!("\x1b[48;5;{col2}m").as_bytes());
        }
        0
    }
}

/// Terminal index of QBasic color `c`. The 16 QBasic colors are in CGA order
/// (1 blue, 4 red, 6 brown); a terminal's first 16 are in ANSI order (1 red,
/// 4 blue, 3 yellow). Colors 16 to 255 are the terminal's own.
pub fn ansi_color(c: u32) -> u8 {
    const CGA_TO_ANSI: [u8; 16] = [0, 4, 2, 6, 1, 5, 3, 7, 8, 12, 10, 14, 9, 13, 11, 15];
    CGA_TO_ANSI.get(c as usize).copied().unwrap_or(c.min(255) as u8)
}

/// Sends one terminal command (Linux, macOS). Text the system runtime still holds
/// is written first, so PRINT text and cursor moves reach the terminal in the
/// order the program made them.
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
fn term(cmd: impl crossterm::Command) {
    use std::io::Write;
    // SAFETY: stdio stream.
    unsafe { fflush(c_stdout()) };
    let mut o = std::io::stdout();
    let _ = crossterm::queue!(o, cmd);
    let _ = o.flush();
}

/// Cursor position (1-based row, column) of the terminal on stdout, when
/// stdout and stdin are a terminal that answers the position request.
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
pub fn cursor() -> Option<(i32, i32)> {
    use std::io::{IsTerminal, Write};
    if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
        return None;
    }
    // SAFETY: stdio stream.
    unsafe { fflush(c_stdout()) };
    let _ = std::io::stdout().flush();
    crossterm::cursor::position().ok().map(|(c, r)| (i32::from(r) + 1, i32::from(c) + 1))
}

/// CLS on the console.
pub fn cls(h: &mut dyn Host, use_color: u32, passed: i32) {
    #[cfg(windows)]
    {
        if passed & 2 != 0 {
            let e = color(0, use_color, 2);
            if e != 0 {
                h.error(e);
            }
        }
        // the console is cleared in place: `cmd /c cls`, as legacy did, started a
        // process for every CLS (tens of milliseconds, so a loop that clears ran at
        // 20 to 60 frames a second) and failed without cmd on the PATH
        // SAFETY: stdio flush, then Win32 calls on the console with valid buffers.
        unsafe {
            fflush(c_stdout());
            let out = win::std(win::STD_OUTPUT_HANDLE);
            if win::is_console(out) {
                let info = win::conout_info();
                let cells = info.dwSize.X.max(0) as u32 * info.dwSize.Y.max(0) as u32;
                let home = win::COORD { X: 0, Y: 0 };
                let mut done = 0;
                win::FillConsoleOutputCharacterW(out, u16::from(b' '), cells, home, &mut done);
                win::FillConsoleOutputAttribute(out, info.wAttributes, cells, home, &mut done);
            } else {
                // what `cls` writes when the output goes to a file or a pipe
                write_raw(b"\x0c");
            }
        }
        locate(1, 1, 3);
    }
    #[cfg(not(windows))]
    {
        if passed & 2 != 0 {
            let e = color(0, use_color, 2);
            if e != 0 {
                h.error(e);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        term(crossterm::terminal::Clear(crossterm::terminal::ClearType::All));
        #[cfg(target_arch = "wasm32")]
        write_raw(b"\x1b[2J");
        locate(1, 1, 3);
    }
}

/// WIDTH [w][, h][, buffer w][, buffer h] on the Windows console.
#[cfg(windows)]
pub fn width(value1: i32, value2: i32, mut value3: i32, mut value4: i32) {
    // SAFETY: Win32 calls.
    unsafe {
        let info = win::conout_info();
        let out = win::std(win::STD_OUTPUT_HANDLE);
        let mut w = value1;
        let mut hh = value2;
        if w <= 0 {
            w = info.srWindow.Right as i32 - info.srWindow.Left as i32 + 1;
        }
        if hh <= 0 {
            hh = info.srWindow.Bottom as i32 - info.srWindow.Top as i32 + 1;
        }
        if value3 <= 0 {
            value3 = info.dwSize.X as i32;
        }
        if value4 <= 0 {
            value4 = info.dwSize.Y as i32;
        }
        if value3 < value1 {
            value3 = value1;
        }
        if value4 < value2 {
            value4 = value2;
        }
        let rect = win::SMALL_RECT { Left: 0, Top: 0, Right: (w - 1) as i16, Bottom: (hh - 1) as i16 };
        let size = win::COORD { X: value3 as i16, Y: value4 as i16 };
        win::SetConsoleScreenBufferSize(out, size);
        win::SetConsoleWindowInfo(out, 1, &rect);
    }
}

/// SCREEN(y, x[, 1]) on the Windows console.
#[cfg(windows)]
pub fn screen_read(y: i32, x: i32, returncol: bool) -> u32 {
    // SAFETY: Win32 calls with valid buffers.
    unsafe {
        let h = win::conout();
        let at = win::COORD { X: (x - 1) as i16, Y: (y - 1) as i16 };
        let mut n = 0u32;
        let mut a: u16 = 0;
        let r = if returncol {
            win::ReadConsoleOutputAttribute(h, &mut a, 1, at, &mut n);
            a as u32
        } else {
            win::ReadConsoleOutputCharacterA(h, (&mut a as *mut u16).cast(), 1, at, &mut n);
            (a & 0xff) as u32
        };
        win::close(h);
        r
    }
}

/// `_KEYCLEAR`: the Windows console input buffer.
pub fn flush_input() {
    #[cfg(windows)]
    // SAFETY: Win32 call.
    unsafe {
        win::FlushConsoleInputBuffer(win::std(win::STD_INPUT_HANDLE));
    }
}

/// `_CONSOLETITLE`: the title of the Windows console window, or of the terminal
/// window on Linux and macOS (bytes up to the first NUL). Output that is no console
/// or terminal is left alone.
pub fn console_title(title: &[u8]) {
    #[cfg(windows)]
    {
        // UTF-8 as the runtime reads text (the "A" call read it in the console's code
        // page, which is UTF-8 only when stdin is a console): _CONSOLETITLE "ทดสอบ"
        // showed mojibake with input from a file
        let w = crate::win32::wide_name(title);
        // SAFETY: NUL-terminated UTF-16 string.
        unsafe { win::SetConsoleTitleW(w.as_ptr()) };
    }
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    terminal_escape(&title_sequence(title));
    #[cfg(target_arch = "wasm32")]
    let _ = title;
}

/// The terminal's "set window title" sequence (OSC 0) for `_CONSOLETITLE`. Control
/// characters are dropped: one of them would end the sequence early and let the
/// rest of the title act as terminal commands.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
fn title_sequence(title: &[u8]) -> Vec<u8> {
    let title = title.split(|&b| b == 0).next().unwrap_or_default();
    let mut s = b"\x1b]0;".to_vec();
    s.extend(title.iter().filter(|&&b| b >= 0x20 && b != 0x7F));
    s.push(0x07);
    s
}

/// The terminal sequences of `_CONSOLECURSOR`: show (DECTCEM `?25h`) or hide (`?25l`),
/// and the shape for a size given in percent of the cell, as the Windows console
/// takes it: half a cell or more is a block (DECSCUSR 2), less an underline (4).
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
fn cursor_sequence(visible: i32, size: i32, passed: i32) -> Vec<u8> {
    let mut s = Vec::new();
    match visible {
        1 => s.extend_from_slice(b"\x1b[?25h"),
        2 => s.extend_from_slice(b"\x1b[?25l"),
        _ => {}
    }
    if passed != 0 && (1..=100).contains(&size) {
        s.extend_from_slice(if size >= 50 { b"\x1b[2 q" } else { b"\x1b[4 q" });
    }
    s
}

/// Writes a terminal control sequence when standard output is a terminal (not a
/// file or pipe, which would get the bytes as text).
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn terminal_escape(seq: &[u8]) {
    use std::io::{IsTerminal, Write};
    let out = std::io::stdout();
    if seq.is_empty() || !out.is_terminal() {
        return;
    }
    let mut out = out.lock();
    let _ = out.write_all(seq);
    let _ = out.flush();
}

/// `_CONSOLEFONT` can be carried out: a Windows console can change its font, a Linux
/// or macOS terminal cannot (the terminal program sets it). The caller raises
/// "Feature unavailable" when this is false.
pub fn console_font_available() -> bool {
    cfg!(windows)
}

/// `_CONSOLEFONT name$, size`: font of the Windows console window; an empty
/// name keeps the face and changes only the size.
pub fn console_font(name: &[u8], size: i32) {
    #[cfg(windows)]
    // SAFETY: Win32 calls with a zeroed, sized structure.
    unsafe {
        let h = win::std(win::STD_OUTPUT_HANDLE);
        let mut info: win::CONSOLE_FONT_INFOEX = core::mem::zeroed();
        info.cbSize = core::mem::size_of::<win::CONSOLE_FONT_INFOEX>() as u32;
        info.dwFontSize.Y = size.clamp(0, i32::from(i16::MAX)) as i16;
        info.FontWeight = FONT_WEIGHT_NORMAL;
        // the face name keeps its terminating zero
        let room = info.FaceName.len() - 1;
        for (d, s) in info.FaceName.iter_mut().zip(String::from_utf8_lossy(name).encode_utf16().take(room)) {
            *d = s;
        }
        win::SetCurrentConsoleFontEx(h, 0, &info);
    }
    #[cfg(not(windows))]
    let _ = (name, size);
}

/// `FW_NORMAL` of the Win32 font mapper.
#[cfg(windows)]
const FONT_WEIGHT_NORMAL: u32 = 400;

/// Handle of the Windows console window (`_WINDOWHANDLE` of a console program); 0 without one.
pub fn console_window() -> isize {
    #[cfg(windows)]
    // SAFETY: no preconditions.
    return unsafe { win::GetConsoleWindow() } as isize;
    #[cfg(not(windows))]
    0
}

static STARTED_BY_LAUNCHER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The runner was started by the launcher qb-stub, which stays attached to the
/// console until the program ends.
pub fn set_started_by_launcher() {
    STARTED_BY_LAUNCHER.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// True when this process (with the launcher that started it) is the only one
/// attached to its console: the console window was opened for the program (started
/// from Explorer), not by a shell.
pub fn console_is_own() -> bool {
    #[cfg(windows)]
    {
        let mut ids = [0u32; 3];
        let own = 1 + u32::from(STARTED_BY_LAUNCHER.load(std::sync::atomic::Ordering::Relaxed));
        // SAFETY: a buffer of the stated length.
        unsafe { win::GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) == own }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// True when the console is the program's own (see [`console_is_own`]) and its window
/// can be seen: started from Explorer. A tool that starts a program with a hidden
/// console (CREATE_NO_WINDOW: editors, build scripts, test runners) also leaves it
/// alone on its console, but nobody reads that window or presses a key in it.
pub fn console_opened_for_program() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        let w = console_window();
        // SAFETY: a window handle of this process's console, checked for 0 first.
        console_is_own() && w != 0 && unsafe { IsWindowVisible(w as _) } != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// `_CONSOLE ON|OFF`: shows or hides the program's own console window. A
/// console that belongs to a shell is left alone; on Linux and macOS the terminal
/// always belongs to the shell or desktop that opened it, so it is left alone too.
pub fn console_show(show: bool) {
    #[cfg(windows)]
    if console_is_own() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};
        // SAFETY: a window handle of this process's console (or null, which ShowWindow rejects).
        unsafe { ShowWindow(win::GetConsoleWindow(), if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }
    #[cfg(not(windows))]
    let _ = show;
}

/// `_CONSOLECURSOR [_SHOW|_HIDE][, size]` (1 = show, 2 = hide; size in percent of the
/// cell), on the Windows console or a Linux or macOS terminal.
pub fn console_cursor(visible: i32, size: i32, passed: i32) {
    #[cfg(windows)]
    // SAFETY: Win32 calls.
    unsafe {
        let h = win::std(win::STD_OUTPUT_HANDLE);
        let mut info: win::CONSOLE_CURSOR_INFO = core::mem::zeroed();
        win::GetConsoleCursorInfo(h, &mut info);
        if visible == 1 {
            info.bVisible = 1;
        }
        if visible == 2 {
            info.bVisible = 0;
        }
        if passed != 0 && (0..=100).contains(&size) {
            info.dwSize = size as u32;
        }
        win::SetConsoleCursorInfo(h, &info);
    }
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    terminal_escape(&cursor_sequence(visible, size, passed));
    #[cfg(target_arch = "wasm32")]
    let _ = (visible, size, passed);
}

/// Last console key event (`_CINP`): scan code, negative when released.
static CONSOLE_KEY: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// `SLEEP` of a console program: waits `timeout_ms` (forever when `None`) or until a
/// key is pressed, whichever comes first; true when a key ended the wait. Keys
/// pressed before the call do not count. Without a keyboard (stdin redirected)
/// only the time passes: `SLEEP` without a time then returns at once.
pub fn wait_key(timeout_ms: Option<u64>) -> bool {
    use std::time::{Duration, Instant};
    let deadline = timeout_ms.map(|ms| Instant::now() + Duration::from_millis(ms));
    let left = |d: Instant| d.saturating_duration_since(Instant::now());
    let sleep_out = || {
        if let Some(d) = deadline {
            std::thread::sleep(left(d));
        }
        false
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
        let h = win::std(win::STD_INPUT_HANDLE);
        if !win::is_console(h) {
            return sleep_out();
        }
        // SAFETY: Win32 calls on the console input handle with valid buffers.
        unsafe {
            win::FlushConsoleInputBuffer(h);
            loop {
                let wait = match deadline {
                    None => INFINITE,
                    Some(d) => match left(d).as_millis() {
                        0 => return false,
                        ms => ms.min(u128::from(INFINITE - 1)) as u32,
                    },
                };
                if WaitForSingleObject(h, wait) != WAIT_OBJECT_0 {
                    return false;
                }
                let mut rec: win::INPUT_RECORD = core::mem::zeroed();
                let mut n = 0u32;
                if win::ReadConsoleInputW(h, &mut rec, 1, &mut n) == 0 {
                    return sleep_out();
                }
                if n == 1 && rec.EventType as u32 == win::KEY_EVENT && rec.Event.KeyEvent.bKeyDown != 0 {
                    return true;
                }
            }
        }
    }
    #[cfg(all(not(windows), not(target_arch = "wasm32")))]
    {
        use crossterm::event::{self, Event, KeyEventKind};
        use std::io::IsTerminal;
        super::keys::key_mode_off();
        if !std::io::stdin().is_terminal() || crossterm::terminal::enable_raw_mode().is_err() {
            return sleep_out();
        }
        // the terminal goes back to line mode on every way out of the loop
        let _cooked = core::mem::DropGuard::new((), |()| {
            let _ = crossterm::terminal::disable_raw_mode();
        });
        while event::poll(Duration::ZERO).unwrap_or(false) {
            let _ = event::read(); // keys typed before SLEEP
        }
        loop {
            let wait = match deadline {
                None => Duration::from_secs(3600),
                Some(d) => match left(d) {
                    Duration::ZERO => return false,
                    w => w,
                },
            };
            match event::poll(wait) {
                Ok(true) => {
                    if let Ok(Event::Key(k)) = event::read()
                        && k.kind == KeyEventKind::Press
                    {
                        return true;
                    }
                }
                Ok(false) => {}
                Err(_) => return sleep_out(),
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = left;
        sleep_out()
    }
}

/// `_CONSOLEINPUT`: waits for one console input event; 1 = key, 2 = mouse, 0 = other.
/// On Linux and macOS the event is a key typed in the terminal (a terminal reports no
/// key releases, and no mouse unless asked to); without a terminal, 1 at once, as on
/// Windows without a console, so `DO: LOOP UNTIL _CONSOLEINPUT = 1` ends.
pub fn console_input() -> i32 {
    #[cfg(windows)]
    return console_input_on(win::std(win::STD_INPUT_HANDLE));
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    {
        if let Some(key) = super::keys::read_key(true) {
            CONSOLE_KEY.store(key_scan_code(&key), std::sync::atomic::Ordering::Relaxed);
        }
        1
    }
    #[cfg(not(any(windows, all(unix, not(target_arch = "wasm32")))))]
    0
}

/// PC scan code of an INKEY$ value (US layout) for `_CINP`: `CHR$(0) + code` is the code
/// itself; a character that no US key types gives 0.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
fn key_scan_code(key: &[u8]) -> i32 {
    const ROWS: [(&[u8], &[u8], u8); 4] = [
        (b"1234567890-=", b"!@#$%^&*()_+", 2),
        (b"qwertyuiop[]", b"QWERTYUIOP{}", 16),
        (b"asdfghjkl;'`", b"ASDFGHJKL:\"~", 30),
        (b"\\zxcvbnm,./", b"|ZXCVBNM<>?", 43),
    ];
    let c = match key {
        [0, code] => return i32::from(*code),
        [c] => *c,
        _ => return 0,
    };
    let c = match c {
        27 => return 1,
        8 => return 14,
        9 => return 15,
        13 => return 28,
        b' ' => return 57,
        1..=26 => b'a' + c - 1, // Ctrl + letter
        _ => c,
    };
    ROWS.iter()
        .find_map(|(plain, shifted, first)| {
            plain.iter().chain(shifted.iter()).position(|&k| k == c).map(|i| i32::from(*first) + (i % plain.len()) as i32)
        })
        .unwrap_or(0)
}

/// [`console_input`] on handle `h`. When `h` is not a console (stdin redirected from a file
/// or pipe, no console attached) there is no keyboard to wait for: report a key event at once
/// so END's "Press any key to continue" and SLEEP do not spin forever (the legacy loop never
/// ended, as ReadConsoleInputA fails and the zeroed record reads as "no event").
#[cfg(windows)]
#[allow(clippy::not_unsafe_ptr_arg_deref)] // a HANDLE is an opaque OS value; only Win32 reads it
pub fn console_input_on(h: windows_sys::Win32::Foundation::HANDLE) -> i32 {
    if !win::is_console(h) {
        return 1;
    }
    // SAFETY: Win32 calls with valid buffers.
    unsafe {
        let mut mode = 0u32;
        win::GetConsoleMode(h, &mut mode);
        win::SetConsoleMode(h, win::ENABLE_EXTENDED_FLAGS);
        win::SetConsoleMode(h, mode | win::ENABLE_WINDOW_INPUT | win::ENABLE_MOUSE_INPUT);
        let mut rec: win::INPUT_RECORD = core::mem::zeroed();
        let mut n = 0u32;
        win::ReadConsoleInputA(h, &mut rec, 1, &mut n);
        match rec.EventType as u32 {
            win::KEY_EVENT => {
                let k = rec.Event.KeyEvent;
                let code = k.wVirtualScanCode as i32;
                CONSOLE_KEY.store(if k.bKeyDown == 0 { -code } else { code }, std::sync::atomic::Ordering::Relaxed);
                return 1;
            }
            win::MOUSE_EVENT => return 2,
            _ => {}
        }
    }
    0
}

/// `_CINP[(toggle)]`: last console key scan code (negative = released), then 0.
pub fn cinp(mut toggle: i32, passed: i32) -> i32 {
    let temp = CONSOLE_KEY.swap(0, std::sync::atomic::Ordering::Relaxed);
    if passed == 0 {
        toggle = 1;
    }
    if toggle != 0 || temp >= 0 {
        temp
    } else {
        -temp + 128
    }
}

#[cfg(test)]
#[test]
fn terminal_title_and_cursor_sequences() {
    assert_eq!(title_sequence(b"My game"), b"\x1b]0;My game\x07");
    // up to the first NUL; control characters cannot end the sequence early
    assert_eq!(title_sequence("ไทย\x07\x1b[2J\0rest".as_bytes()), "\x1b]0;ไทย[2J\x07".as_bytes());
    assert_eq!(cursor_sequence(1, 0, 0), b"\x1b[?25h");
    assert_eq!(cursor_sequence(2, 0, 0), b"\x1b[?25l");
    assert_eq!(cursor_sequence(0, 100, 1), b"\x1b[2 q");
    assert_eq!(cursor_sequence(1, 25, 1), b"\x1b[?25h\x1b[4 q");
    assert_eq!(cursor_sequence(0, 101, 1), b"");
    assert_eq!(console_font_available(), cfg!(windows));
}

#[cfg(test)]
#[test]
fn terminal_keys_give_pc_scan_codes() {
    assert_eq!(key_scan_code(b"a"), 0x1E);
    assert_eq!(key_scan_code(b"A"), 0x1E);
    assert_eq!(key_scan_code(b"1"), 2);
    assert_eq!(key_scan_code(b"!"), 2);
    assert_eq!(key_scan_code(b"/"), 53);
    assert_eq!(key_scan_code(&[13]), 28);
    assert_eq!(key_scan_code(&[27]), 1);
    assert_eq!(key_scan_code(&[3]), 0x2E); // Ctrl+C
    assert_eq!(key_scan_code(&[0, 72]), 72);
    assert_eq!(key_scan_code("ก".as_bytes()), 0);
}

#[cfg(all(test, windows))]
mod console_input_tests {
    use std::os::windows::io::AsRawHandle;

    // END ("Press any key to continue") and SLEEP wait for console_input() == 1. With stdin
    // redirected from a file or pipe there is no console to read: the wait used to spin forever
    // (ReadConsoleInputA fails, the zeroed record reads as "no event").
    #[test]
    fn non_console_input_handle_ends_the_wait() {
        let path = std::env::temp_dir().join(format!("qb_console_input_{}.txt", std::process::id()));
        std::fs::write(&path, b"x").unwrap();
        let f = std::fs::File::open(&path).unwrap();
        assert_eq!(super::console_input_on(f.as_raw_handle() as _), 1);
        drop(f);
        let _ = std::fs::remove_file(&path);
        assert_eq!(super::console_input_on(windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE), 1);
    }
}
