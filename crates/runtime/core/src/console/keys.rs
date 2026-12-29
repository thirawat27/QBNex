//! The console of a program without a window: keys typed there for INKEY$ and
//! INPUT$, and the text PRINT sends to a terminal.
//!
//! Keys come back as INKEY$ gives them: a character's bytes (UTF-8 past ASCII,
//! Enter is CHR$(13), Backspace CHR$(8)), or CHR$(0) + the scan code for a key
//! without a character (arrows, F1-F12, Home, End, Insert, Delete, Page Up/Down).

use super::utf8;

/// `b` with each byte from 128 up taken as code page 437 and written as UTF-8.
pub fn cp437_text(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    for &c in b {
        if c < 0x80 {
            out.push(c);
        } else {
            utf8::push_utf8(&mut out, utf8::cp437(c));
        }
    }
    out
}

/// Whether `s`, which is valid UTF-8, is still code page 437 box drawing: every character
/// past ASCII is two bytes that are two box-drawing characters and, read as UTF-8, a letter
/// no language is written with (`─┐` C4 BF is "Ŀ", `═╗` CD BB is "ͻ", `╔╗` C9 BB is "ɻ").
/// Russian, accented Latin letters, `°`, three-byte text (Thai) and any of these letters next
/// to an ASCII letter or digit are never taken for it.
pub fn box_pairs(s: &[u8]) -> bool {
    let mut any = false;
    let mut i = 0;
    while i < s.len() {
        let a = s[i];
        if a < 0x80 {
            i += 1;
            continue;
        }
        let Some(&b) = s.get(i + 1) else { return false };
        // leads ╚ ╔ ╦ ╠ ═ (Latin Extended-B, IPA, modifier letters, combining marks, archaic
        // Greek), and ─ only before ┤ ╕ ┐; seconds ░ to ┐
        let pair = (0xB0..=0xBF).contains(&b) && (matches!(a, 0xC8 | 0xC9 | 0xCB | 0xCC | 0xCD) || (a == 0xC4 && matches!(b, 0xB4 | 0xB8 | 0xBF)));
        // a letter of a word has letters beside it; box drawing has spaces and lines
        let word = |k: Option<usize>| k.and_then(|k| s.get(k)).is_some_and(u8::is_ascii_alphanumeric);
        if !pair || word(i.checked_sub(1)) || word(Some(i + 2)) {
            return false;
        }
        any = true;
        i += 2;
    }
    any
}

/// Valid UTF-8 as it is, unless it is box drawing ([`box_pairs`]).
fn utf8_or_box(data: Vec<u8>) -> Vec<u8> {
    if box_pairs(&data) { cp437_text(&data) } else { data }
}

/// Text for a terminal from the bytes one PRINT item wrote. It is UTF-8 when all of it
/// is, as on a window page; else its bytes are code page 437 (box drawing). A character of
/// three or four bytes split over writes (Thai printed a byte at a time with MID$) waits in
/// `carry` for its other bytes; a two-byte start is not kept back, as a box drawn a
/// character at a time (`PRINT CHR$(205);` in a loop, then `CHR$(187)`) would join its
/// last two into one letter. Nothing invalid reaches the terminal: on a Windows console
/// that is not in code page 65001 one invalid byte made Rust's stdout drop all later output.
pub fn terminal_text(carry: &mut Vec<u8>, b: &[u8]) -> Vec<u8> {
    let mut data = std::mem::take(carry);
    data.extend_from_slice(b);
    match std::str::from_utf8(&data) {
        Ok(_) => utf8_or_box(data),
        Err(e) if e.error_len().is_none() => {
            let v = e.valid_up_to();
            let tail = data.split_off(v);
            let mut out = utf8_or_box(data);
            if tail[0] >= 0xE0 {
                // ends inside a long character: the rest may come with the next write
                carry.extend_from_slice(&tail);
            } else {
                out.extend(cp437_text(&tail));
            }
            out
        }
        Err(_) => cp437_text(&data),
    }
}

/// What [`terminal_text`] kept back, when no more bytes come for it (the program waits or ends).
pub fn terminal_text_end(carry: &mut Vec<u8>) -> Vec<u8> {
    let d = std::mem::take(carry);
    cp437_text(&d)
}

/// The INKEY$ value of a Windows key event: `ch` its character (0 for none), `vk` its
/// virtual key, `scan` its scan code. None for a key that gives nothing (Shift, Ctrl, Alt,
/// the lock keys, the Windows keys).
pub fn windows_key(ch: u32, vk: u16, scan: u16) -> Option<Vec<u8>> {
    if ch != 0 {
        let mut out = Vec::new();
        utf8::push_utf8(&mut out, ch);
        return Some(out);
    }
    match vk {
        0x10..=0x12 | 0x14 | 0x5B..=0x5D | 0x90 | 0x91 | 0xA0..=0xA5 => None,
        _ if scan == 0 || scan > 0xFF => None,
        _ => Some(vec![0, scan as u8]),
    }
}

/// One key from the bytes a terminal sent: (bytes used, INKEY$ value). The value is empty
/// for a sequence that is no key here; (0, empty) when `b` is empty.
pub fn terminal_key(b: &[u8]) -> (usize, Vec<u8>) {
    let ext = |n: usize, code: u8| (n, vec![0, code]);
    match b {
        [] => (0, Vec::new()),
        [27, b'[', rest @ ..] => {
            // CSI: parameters, then a final byte from @ to ~
            let Some(end) = rest.iter().position(|c| (0x40..=0x7E).contains(c)) else {
                return (b.len(), Vec::new());
            };
            let used = end + 3;
            let param: u32 = rest[..end]
                .split(|&c| c == b';')
                .next()
                .and_then(|p| std::str::from_utf8(p).ok())
                .and_then(|p| p.parse().ok())
                .unwrap_or(0);
            let code = match rest[end] {
                b'A' => 72,
                b'B' => 80,
                b'C' => 77,
                b'D' => 75,
                b'H' => 71,
                b'F' => 79,
                b'P' => 59,
                b'Q' => 60,
                b'R' => 61,
                b'S' => 62,
                b'~' => match param {
                    1 | 7 => 71,
                    2 => 82,
                    3 => 83,
                    4 | 8 => 79,
                    5 => 73,
                    6 => 81,
                    11..=15 => 48 + param as u8,
                    17..=21 => 47 + param as u8,
                    23 => 133,
                    24 => 134,
                    _ => return (used, Vec::new()),
                },
                _ => return (used, Vec::new()),
            };
            ext(used, code)
        }
        [27, b'O', c, ..] => match c {
            b'P'..=b'S' => ext(3, 59 + (c - b'P')),
            b'A' => ext(3, 72),
            b'B' => ext(3, 80),
            b'C' => ext(3, 77),
            b'D' => ext(3, 75),
            b'H' => ext(3, 71),
            b'F' => ext(3, 79),
            _ => (3, Vec::new()),
        },
        [0x7F, ..] => (1, vec![8]),
        [b'\n', ..] => (1, vec![13]),
        [c, ..] if *c < 0x80 => (1, vec![*c]),
        _ => {
            let (used, _) = utf8::decode(b);
            let used = used.max(1);
            (used, b[..used].to_vec())
        }
    }
}

/// True when `b` is the start of a longer key whose other bytes may still be on the
/// way: terminal input is read in chunks, so a pasted character or an arrow-key
/// sequence can be cut in two. Taken as it stands, half a Thai letter turned into
/// code page 437 bytes and the tail of a cut sequence arrived as letter keys.
pub fn terminal_key_incomplete(b: &[u8]) -> bool {
    // no terminal sends a longer sequence; past this it is taken as it stands
    const LONGEST: usize = 16;
    match b {
        [27] | [27, b'O'] => true,
        [27, b'[', rest @ ..] => b.len() < LONGEST && !rest.iter().any(|c| (0x40..=0x7E).contains(c)),
        [lead @ 0xC2..=0xF4, rest @ ..] => {
            let need = match lead {
                0xC2..=0xDF => 2,
                0xE0..=0xEF => 3,
                _ => 4,
            };
            b.len() < need && rest.iter().all(|c| c & 0xC0 == 0x80)
        }
        _ => false,
    }
}

/// The next key typed on the console, or None when none waits (`wait` false) or stdin is
/// no console or terminal (redirected from a file or pipe).
pub fn read_key(wait: bool) -> Option<Vec<u8>> {
    #[cfg(windows)]
    return win::read_key(wait);
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    return unix::read_key(wait);
    #[cfg(not(any(windows, all(unix, not(target_arch = "wasm32")))))]
    {
        let _ = wait;
        None
    }
}

/// Puts the terminal back in line mode after [`read_key`] (before INPUT reads a line, before
/// another program starts, at the end). Nothing to do on Windows, where reading keys does not
/// change the console mode.
pub fn key_mode_off() {
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    unix::off();
}

/// Waits until a key is typed (true) or `deadline` passes (false); keys typed before do
/// not count. `None` when stdin is no terminal, or is one no longer: no key can come.
/// The terminal keeps its own Ctrl+C meanwhile, and is in line mode again afterwards.
#[cfg(all(unix, not(target_arch = "wasm32")))]
pub fn wait_for_key(deadline: Option<std::time::Instant>) -> Option<bool> {
    unix::wait_for_key(deadline)
}

/// Asks the terminal on stdin and stdout for its cursor position (1-based row, column).
/// Keys typed meanwhile stay for [`read_key`].
#[cfg(all(unix, not(target_arch = "wasm32")))]
pub fn terminal_cursor() -> Option<(i32, i32)> {
    unix::cursor()
}

/// Takes the first answer to a cursor position request, `ESC [ row ; column R`, out of
/// what the terminal sent; the keys around it stay.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
fn take_cursor_answer(sent: &mut Vec<u8>) -> Option<(i32, i32)> {
    let answer = |from: usize| {
        let body = sent[from..].strip_prefix(b"\x1b[")?;
        let body = &body[..body.iter().position(|b| !b.is_ascii_digit() && *b != b';')?];
        let (row, column) = std::str::from_utf8(body).ok()?.split_once(';')?;
        let end = from + 2 + body.len();
        (sent[end] == b'R').then_some((end + 1, (row.parse().ok()?, column.parse().ok()?)))
    };
    let (from, (end, at)) = (0..sent.len()).find_map(|i| Some((i, answer(i)?)))?;
    sent.drain(from..end);
    Some(at)
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::*;
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};

    /// The first half of a character outside the BMP, until its second half comes.
    static HIGH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    pub fn read_key(wait: bool) -> Option<Vec<u8>> {
        use std::sync::atomic::Ordering;
        // SAFETY: Win32 calls on the console input handle with valid buffers.
        unsafe {
            let h = GetStdHandle(STD_INPUT_HANDLE);
            let mut mode = 0;
            if h.is_null() || h == INVALID_HANDLE_VALUE || GetConsoleMode(h, &mut mode) == 0 {
                return None;
            }
            loop {
                let mut n = 0u32;
                if GetNumberOfConsoleInputEvents(h, &mut n) == 0 {
                    return None;
                }
                if n == 0 {
                    if !wait {
                        return None;
                    }
                    WaitForSingleObject(h, INFINITE);
                    continue;
                }
                let mut rec: INPUT_RECORD = core::mem::zeroed();
                let mut got = 0u32;
                if ReadConsoleInputW(h, &mut rec, 1, &mut got) == 0 || got == 0 {
                    return None;
                }
                if rec.EventType as u32 != KEY_EVENT {
                    continue;
                }
                let k = rec.Event.KeyEvent;
                if k.bKeyDown == 0 {
                    continue;
                }
                let mut ch = u32::from(k.uChar.UnicodeChar);
                if (0xD800..0xDC00).contains(&ch) {
                    HIGH.store(ch, Ordering::Relaxed);
                    continue;
                }
                if (0xDC00..0xE000).contains(&ch) {
                    let high = HIGH.swap(0, Ordering::Relaxed);
                    if high == 0 {
                        continue;
                    }
                    ch = 0x10000 + ((high - 0xD800) << 10) + (ch - 0xDC00);
                }
                if let Some(key) = super::windows_key(ch, k.wVirtualKeyCode, k.wVirtualScanCode) {
                    return Some(key);
                }
            }
        }
    }
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
mod unix {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// The terminal's line-mode settings while keys are read one at a time. A plain
    /// static, not a lock: the signal handlers read it.
    static mut SAVED: core::mem::MaybeUninit<libc::termios> = core::mem::MaybeUninit::uninit();
    /// The key-at-a-time settings, put back when the program is resumed after Ctrl+Z.
    static mut RAW: core::mem::MaybeUninit<libc::termios> = core::mem::MaybeUninit::uninit();
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    /// The terminal hung up (its window was closed): no key comes any more.
    static GONE: AtomicBool = AtomicBool::new(false);
    /// Bytes read from the terminal and not yet given out as keys.
    static PENDING: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    extern "C" fn at_exit() {
        off();
    }

    /// Ctrl+C or a kill while keys are read: the terminal gets its echo back first.
    extern "C" fn on_signal(sig: libc::c_int) {
        off();
        // SAFETY: async-signal-safe calls.
        unsafe {
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
    }

    /// Ctrl+Z while keys are read: the shell gets the terminal back with echo, and when
    /// the program is resumed (`fg`) keys are read one at a time again.
    extern "C" fn on_stop(_sig: libc::c_int) {
        let was = ACTIVE.load(Ordering::Acquire);
        off();
        // SAFETY: async-signal-safe calls; RAW was written before ACTIVE was set.
        unsafe {
            libc::signal(libc::SIGTSTP, libc::SIG_DFL);
            let mut set: libc::sigset_t = core::mem::zeroed();
            libc::sigemptyset(&mut set);
            libc::sigaddset(&mut set, libc::SIGTSTP);
            // the handler runs with SIGTSTP blocked; the stop must reach the process now
            libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, core::ptr::null_mut());
            libc::raise(libc::SIGTSTP);
            // stopped here until SIGCONT
            libc::signal(libc::SIGTSTP, on_stop as extern "C" fn(libc::c_int) as libc::sighandler_t);
            // resumed with `bg`: a terminal change from the background would stop the
            // program again (SIGTTOU); the next key read switches the mode back instead
            if was && foreground() && libc::tcsetattr(0, libc::TCSANOW, (*core::ptr::addr_of!(RAW)).as_ptr()) == 0 {
                ACTIVE.store(true, Ordering::Release);
            }
        }
    }

    /// Resumed after a stop this program did not see coming (SIGSTOP): the shell had the
    /// terminal meanwhile and may have put it back in line mode, so the key-at-a-time
    /// settings are applied again.
    extern "C" fn on_cont(_sig: libc::c_int) {
        if ACTIVE.load(Ordering::Acquire) && foreground() {
            // SAFETY: async-signal-safe; RAW was written before ACTIVE was set.
            unsafe { libc::tcsetattr(0, libc::TCSANOW, (*core::ptr::addr_of!(RAW)).as_ptr()) };
        }
    }

    /// This program's process group owns the terminal (async-signal-safe).
    fn foreground() -> bool {
        // SAFETY: plain calls without pointers.
        unsafe { libc::tcgetpgrp(0) == libc::getpgrp() }
    }

    /// Keys without Enter and without echo; output and Ctrl+C stay as they were.
    fn on() -> bool {
        if ACTIVE.load(Ordering::Acquire) {
            return true;
        }
        // SAFETY: termios calls on fd 0 with valid buffers; SAVED is written before ACTIVE is set.
        unsafe {
            if libc::isatty(0) == 0 {
                return false;
            }
            let mut t: libc::termios = core::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 {
                return false;
            }
            (*core::ptr::addr_of_mut!(SAVED)).write(t);
            t.c_lflag &= !(libc::ICANON | libc::ECHO);
            t.c_cc[libc::VMIN] = 0;
            t.c_cc[libc::VTIME] = 0;
            (*core::ptr::addr_of_mut!(RAW)).write(t);
            if libc::tcsetattr(0, libc::TCSANOW, &t) != 0 {
                return false;
            }
            ACTIVE.store(true, Ordering::Release);
            static HOOKS: std::sync::Once = std::sync::Once::new();
            HOOKS.call_once(|| {
                libc::atexit(at_exit);
                let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                let stop = on_stop as extern "C" fn(libc::c_int) as libc::sighandler_t;
                let cont = on_cont as extern "C" fn(libc::c_int) as libc::sighandler_t;
                for (sig, h) in [
                    (libc::SIGINT, handler),
                    (libc::SIGTERM, handler),
                    (libc::SIGHUP, handler),
                    (libc::SIGQUIT, handler),
                    (libc::SIGTSTP, stop),
                    (libc::SIGCONT, cont),
                ] {
                    let before = libc::signal(sig, h);
                    if before != libc::SIG_DFL {
                        // ignored (nohup) or handled by someone else: left as it was
                        libc::signal(sig, before);
                    }
                }
            });
        }
        true
    }

    pub fn off() {
        if ACTIVE.swap(false, Ordering::AcqRel) {
            // SAFETY: SAVED was written before ACTIVE was set.
            unsafe { libc::tcsetattr(0, libc::TCSANOW, (*core::ptr::addr_of!(SAVED)).as_ptr()) };
        }
    }

    /// What one [`fill`] got.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Fill {
        /// Bytes were added.
        Bytes,
        /// Interrupted by a signal: wait again.
        Again,
        /// Nothing typed in time, or an error that may pass.
        Empty,
        /// The other end hung up: nothing will ever come.
        Gone,
    }

    /// Milliseconds poll waits: for ever, or not at all.
    pub(super) const FOREVER: libc::c_int = -1;
    pub(super) const NO_WAIT: libc::c_int = 0;

    /// The time to `deadline` for poll, rounded up so a wait never ends before it.
    fn ms_until(deadline: Instant) -> libc::c_int {
        let left = deadline.saturating_duration_since(Instant::now());
        libc::c_int::try_from(left.as_micros().div_ceil(1000)).unwrap_or(libc::c_int::MAX)
    }

    /// Reads what `fd` has into `pending`, first waiting `wait_ms` for it. After a hang-up
    /// poll reports the descriptor ready and read gives 0 bytes at once, every time: taken
    /// as "nothing typed yet", INKEY$ in a loop and INPUT$ used a whole core forever.
    pub(super) fn fill(fd: libc::c_int, pending: &mut Vec<u8>, wait_ms: libc::c_int) -> Fill {
        let wait = wait_ms != NO_WAIT;
        let interrupted = || std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted;
        if wait {
            let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            // SAFETY: one valid pollfd.
            match unsafe { libc::poll(&mut p, 1, wait_ms) } {
                0 => return Fill::Empty,
                1.. => {}
                _ => return if interrupted() { Fill::Again } else { Fill::Empty },
            }
            if p.revents & libc::POLLIN == 0 && p.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
                return Fill::Gone;
            }
        }
        let mut buf = [0u8; 64];
        // SAFETY: `buf` holds 64 bytes.
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        match n {
            1.. => {
                pending.extend_from_slice(&buf[..n as usize]);
                Fill::Bytes
            }
            // ready but empty: end of input
            0 if wait => Fill::Gone,
            0 => Fill::Empty,
            _ if interrupted() => {
                if wait { Fill::Again } else { Fill::Empty }
            }
            // EIO: the terminal is no longer this program's
            _ if wait => Fill::Gone,
            _ => Fill::Empty,
        }
    }

    pub fn read_key(wait: bool) -> Option<Vec<u8>> {
        if GONE.load(Ordering::Relaxed) || !on() {
            return None;
        }
        next_key(&mut PENDING.lock().unwrap_or_else(|e| e.into_inner()), || if wait { FOREVER } else { NO_WAIT })
    }

    pub fn wait_for_key(deadline: Option<Instant>) -> Option<bool> {
        if GONE.load(Ordering::Relaxed) || !on() {
            return None;
        }
        // the terminal goes back to line mode on every way out
        let _line_mode = core::mem::DropGuard::new((), |()| off());
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        pending.clear();
        // SAFETY: a plain call on fd 0, a terminal.
        unsafe { libc::tcflush(0, libc::TCIFLUSH) };
        let key = next_key(&mut pending, || deadline.map_or(FOREVER, ms_until));
        if key.is_none() && GONE.load(Ordering::Relaxed) { None } else { Some(key.is_some()) }
    }

    pub fn cursor() -> Option<(i32, i32)> {
        /// A terminal that has not answered after this long does not know the request.
        const ANSWER: Duration = Duration::from_secs(2);
        let reading_keys = ACTIVE.load(Ordering::Acquire);
        if GONE.load(Ordering::Relaxed) || !on() {
            return None;
        }
        let _mode = core::mem::DropGuard::new((), |()| {
            if !reading_keys {
                off();
            }
        });
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let ask = b"\x1b[6n";
        // SAFETY: four bytes of a valid buffer.
        if unsafe { libc::write(1, ask.as_ptr().cast(), ask.len()) } != ask.len() as isize {
            return None;
        }
        let deadline = Instant::now() + ANSWER;
        loop {
            if let Some(at) = super::take_cursor_answer(&mut pending) {
                return Some(at);
            }
            match fill(0, &mut pending, ms_until(deadline)) {
                Fill::Bytes | Fill::Again => {}
                Fill::Empty | Fill::Gone => return None,
            }
        }
    }

    /// The next key, waiting for each piece of it as long as `wait_ms` says at that time.
    fn next_key(pending: &mut Vec<u8>, wait_ms: impl Fn() -> libc::c_int) -> Option<Vec<u8>> {
        // the rest of a cut key follows within a few milliseconds; a lone Esc waits this long
        const REST_MS: libc::c_int = 30;
        loop {
            if super::terminal_key_incomplete(pending) {
                let mut p = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
                let mut buf = [0u8; 64];
                // SAFETY: one valid pollfd; `buf` holds 64 bytes.
                let n = unsafe {
                    if libc::poll(&mut p, 1, REST_MS) > 0 { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) } else { 0 }
                };
                if n > 0 {
                    pending.extend_from_slice(&buf[..n as usize]);
                    continue;
                }
            }
            let (used, key) = super::terminal_key(pending);
            if used > 0 {
                pending.drain(..used);
                if !key.is_empty() {
                    return Some(key);
                }
                continue;
            }
            match fill(0, pending, wait_ms()) {
                Fill::Bytes | Fill::Again => {}
                Fill::Empty => return None,
                Fill::Gone => {
                    GONE.store(true, Ordering::Relaxed);
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_items_reach_a_terminal_as_utf8() {
        let mut carry = Vec::new();
        let mut out = Vec::new();
        // PRINT CHR$(201); STRING$(5, 205); CHR$(187): one byte waits, then the box
        for item in [&[201u8][..], &[205; 5], &[187], b"\n"] {
            out.extend(terminal_text(&mut carry, item));
        }
        out.extend(terminal_text_end(&mut carry));
        assert_eq!(String::from_utf8(out).unwrap(), "╔═════╗\n");
        // Thai a byte at a time: the character comes out whole
        let thai = "ไทย".as_bytes();
        let mut out = Vec::new();
        for b in thai {
            out.extend(terminal_text(&mut carry, &[*b]));
        }
        assert_eq!(out, thai);
        assert!(carry.is_empty());
        // a lone byte: shown at once
        assert_eq!(String::from_utf8(terminal_text(&mut carry, &[219])).unwrap(), "█");
        assert!(carry.is_empty());
        // a box line a character at a time ends with its corner, not with "ͻ"
        let mut out = Vec::new();
        for _ in 0..5 {
            out.extend(terminal_text(&mut carry, &[205]));
        }
        out.extend(terminal_text(&mut carry, &[187]));
        assert_eq!(String::from_utf8(out).unwrap(), "═════╗");
        // the first byte of a long character the program ends on
        assert_eq!(terminal_text(&mut carry, &[0xE0]), b"");
        assert_eq!(String::from_utf8(terminal_text_end(&mut carry)).unwrap(), "α");
        // two box characters that read as one letter
        assert_eq!(String::from_utf8(terminal_text(&mut carry, &[196, 191])).unwrap(), "─┐");
        assert_eq!(String::from_utf8(terminal_text(&mut carry, &[205, 187])).unwrap(), "═╗");
        // text stays text
        assert_eq!(String::from_utf8(terminal_text(&mut carry, &[b' ', 205, 187, b' '])).unwrap(), " ═╗ ");
        assert!(!box_pairs(&[b'A', 196, 191]), "next to a letter");
        for s in ["дом", "25°C", "año", "ไทย", "Ĵurnalo", "oʻzbek", "xȳz"] {
            assert_eq!(terminal_text(&mut carry, s.as_bytes()), s.as_bytes(), "{s}");
        }
        // "x"; CHR$(224); "y"
        let mut out = Vec::new();
        for item in [&b"x"[..], &[224], b"y"] {
            out.extend(terminal_text(&mut carry, item));
        }
        assert_eq!(String::from_utf8(out).unwrap(), "xαy");
    }

    #[test]
    fn windows_keys() {
        assert_eq!(windows_key('a' as u32, 0x41, 0x1E), Some(b"a".to_vec()));
        assert_eq!(windows_key(13, 0x0D, 0x1C), Some(vec![13]));
        assert_eq!(windows_key('ก' as u32, 0x44, 0x20), Some("ก".as_bytes().to_vec()));
        assert_eq!(windows_key(0, 0x26, 72), Some(vec![0, 72]));
        assert_eq!(windows_key(0, 0x70, 59), Some(vec![0, 59]));
        assert_eq!(windows_key(0, 0x10, 0x2A), None);
        assert_eq!(windows_key(0, 0x14, 0x3A), None);
    }

    #[test]
    fn terminal_keys() {
        assert_eq!(terminal_key(b""), (0, vec![]));
        assert_eq!(terminal_key(b"ab"), (1, b"a".to_vec()));
        assert_eq!(terminal_key(b"\n"), (1, vec![13]));
        assert_eq!(terminal_key(&[0x7F]), (1, vec![8]));
        assert_eq!(terminal_key(b"\x1b[A"), (3, vec![0, 72]));
        assert_eq!(terminal_key(b"\x1b[1;5D"), (6, vec![0, 75]));
        assert_eq!(terminal_key(b"\x1b[3~x"), (4, vec![0, 83]));
        assert_eq!(terminal_key(b"\x1bOP"), (3, vec![0, 59]));
        assert_eq!(terminal_key(b"\x1b[15~"), (5, vec![0, 63]));
        assert_eq!(terminal_key(b"\x1b[21~"), (5, vec![0, 68]));
        assert_eq!(terminal_key(b"\x1b[24~"), (5, vec![0, 134]));
        assert_eq!(terminal_key(b"\x1b"), (1, vec![27]));
        assert_eq!(terminal_key("ไ!".as_bytes()), (3, "ไ".as_bytes().to_vec()));
    }

    #[cfg(all(unix, not(target_arch = "wasm32")))]
    #[test]
    fn a_hung_up_input_is_gone_not_empty() {
        use super::unix::{fill, Fill, FOREVER, NO_WAIT};
        let mut fds = [0; 2];
        // SAFETY: a two-element buffer for pipe().
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        // SAFETY: the write end just made; one byte from a valid buffer.
        unsafe {
            assert_eq!(libc::write(fds[1], b"a".as_ptr().cast(), 1), 1);
            libc::close(fds[1]);
        }
        let mut pending = Vec::new();
        assert_eq!(fill(fds[0], &mut pending, FOREVER), Fill::Bytes);
        assert_eq!(pending, b"a");
        // the other end is closed: waiting must not spin on empty reads
        assert_eq!(fill(fds[0], &mut pending, FOREVER), Fill::Gone);
        assert_eq!(fill(fds[0], &mut pending, NO_WAIT), Fill::Empty);
        // SAFETY: the read end made above.
        unsafe { libc::close(fds[0]) };
    }

    /// Runs `child` in a process of its own on a new terminal, where `typed` is typed again
    /// and again once keys are read one at a time; how the process ended, as waitpid tells.
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    fn on_a_terminal(typed: &[u8], child: impl FnOnce() -> bool) -> libc::c_int {
        let mut tty = 0;
        let none = core::ptr::null_mut();
        // SAFETY: a valid place for the descriptor; the child only runs `child` and ends.
        unsafe {
            let pid = libc::forkpty(&mut tty, none, none.cast(), none.cast());
            assert!(pid >= 0);
            if pid == 0 {
                libc::_exit(i32::from(child()));
            }
            let mut status = 0;
            for _ in 0..500 {
                let mut mode: libc::termios = core::mem::zeroed();
                if libc::tcgetattr(tty, &mut mode) == 0 && mode.c_lflag & libc::ICANON == 0 {
                    libc::write(tty, typed.as_ptr().cast(), typed.len());
                }
                libc::usleep(20_000);
                if libc::waitpid(pid, &mut status, libc::WNOHANG) == pid {
                    libc::close(tty);
                    return status;
                }
            }
            libc::kill(pid, libc::SIGKILL);
            panic!("the process did not end");
        }
    }

    #[cfg(all(unix, not(target_arch = "wasm32")))]
    #[test]
    fn a_wait_for_a_key_ends_with_a_key_the_time_or_ctrl_c() {
        use std::time::{Duration, Instant};
        let soon = || Some(Instant::now() + Duration::from_millis(100));
        let exit = |yes: bool| i32::from(yes) << 8;
        assert_eq!(on_a_terminal(b"a", || wait_for_key(None) == Some(true)), exit(true));
        assert_eq!(on_a_terminal(b"", || wait_for_key(soon()) == Some(false)), exit(true));
        let ended = on_a_terminal(b"\x03", || wait_for_key(None).is_some());
        assert!(libc::WIFSIGNALED(ended) && libc::WTERMSIG(ended) == libc::SIGINT, "{ended:#x}");
    }

    #[cfg(all(unix, not(target_arch = "wasm32")))]
    #[test]
    fn asking_for_the_cursor_keeps_the_keys_typed() {
        let child = || terminal_cursor() == Some((3, 9)) && read_key(true) == Some(b"x".to_vec()) && read_key(true) == Some(b"y".to_vec());
        assert_eq!(on_a_terminal(b"x\x1b[3;9Ry", child), 1 << 8);
    }

    #[test]
    fn cursor_answers_leave_the_keys_around_them() {
        let mut sent = b"ab\x1b[A\x1b[12;80Rc".to_vec();
        assert_eq!(take_cursor_answer(&mut sent), Some((12, 80)));
        assert_eq!(sent, b"ab\x1b[Ac");
        assert_eq!(take_cursor_answer(&mut sent), None);
        for half in [&b"\x1b"[..], b"\x1b[", b"\x1b[12", b"\x1b[12;8", b"\x1b[;R", b"\x1b[1;2H"] {
            let mut sent = half.to_vec();
            assert_eq!(take_cursor_answer(&mut sent), None);
            assert_eq!(sent, half);
        }
    }

    #[test]
    fn cut_terminal_keys_wait_for_their_rest() {
        let thai = "ไ".as_bytes();
        assert!(terminal_key_incomplete(&thai[..1]));
        assert!(terminal_key_incomplete(&thai[..2]));
        assert!(!terminal_key_incomplete(thai));
        assert!(terminal_key_incomplete(b"\x1b[1;5"));
        assert!(terminal_key_incomplete(b"\x1bO"));
        assert!(terminal_key_incomplete(b"\x1b"));
        assert!(!terminal_key_incomplete(b"\x1b[A"));
        assert!(!terminal_key_incomplete(b"a"));
        assert!(!terminal_key_incomplete(&[0xE0, b'a']));
        assert!(!terminal_key_incomplete(&[0x80]));
        assert!(!terminal_key_incomplete(&[&b"\x1b["[..], &[b'1'; 20]].concat()));
        // joined, the halves read as one key
        let mut both = b"\x1b[1;5".to_vec();
        both.push(b'D');
        assert_eq!(terminal_key(&both), (6, vec![0, 75]));
    }
}
