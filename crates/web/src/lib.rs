//! `qb-web` — QBNex programs in a browser.
//!
//! The same pipeline as `qb-exec` (QIR → bytecode → VM), compiled to
//! `wasm32-unknown-unknown`, without the JIT (wasm cannot run Cranelift
//! output). The page (`www/qbnex.js`) loads the `.wasm`, hands it a `.qir`
//! program and stdin text, and draws the screen:
//!
//! - **Screen.** The program runs on the SCREEN 0 page from its first
//!   statement, as in a window: PRINT, CLS, LOCATE, COLOR, SCREEN 13 and the
//!   other graphics statements draw on qb-runtime surfaces; [`screen`] turns
//!   the visible page into RGBA for a canvas (and text, for tests).
//! - **Host imports** (module `qbnex`, see `qb_runtime::systime::web`): the
//!   page supplies the clock (TIMER, `_DELAY`, `_LIMIT`), sleeping, and is
//!   told when `_DISPLAY` finished a frame.
//! - **INPUT** reads the stdin text given to [`qb_web_run`] and echoes what it
//!   consumed on the screen, unless the page gives live keys and mouse events
//!   (`qb_web_run`'s host imports, on a cross-origin isolated page).
//! - **Files** live in an in-memory tree (`qb_runtime::vfs`), one per run:
//!   OPEN, GET/PUT, INPUT #, KILL, NAME, MKDIR, FILES, ... work on it with the
//!   desktop's error numbers. The page seeds it before the run
//!   ([`qb_web_fs_put`]) and reads back what the program wrote
//!   ([`qb_web_fs_changed`], [`qb_web_fs_get`]) to keep it.
//! - **Unsupported** host services return QBasic errors, never a trap:
//!   TCP/HTTP, SHELL, the clipboard (page-private). Any other import the
//!   module needs is stubbed by the page with an error.
//!
//! Export interface: every export is `qb_web_*`; strings and buffers are
//! (pointer, length) pairs in wasm memory, allocated with [`qb_web_alloc`].

pub mod screen;

use std::io::Write;
use std::sync::Mutex;

/// Console output of the program (`$CONSOLE` / `_DEST _CONSOLE`, and what
/// PRINT writes before the screen exists).
static OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// Buffer the last text/frame query returned.
static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static LAST: Mutex<Outcome> = Mutex::new(Outcome::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// 0 = finished (END/SYSTEM), 1 = runtime error, 2 = the program did not load
    pub status: i32,
    /// `SYSTEM n`
    pub exit_code: i32,
    /// QBasic error number and source line (status 1); message (1 and 2)
    pub error: i32,
    pub line: u32,
    pub message: String,
    /// console output
    pub stdout: Vec<u8>,
    /// the visible page when the program stopped
    pub screen: Option<screen::Frame>,
}

impl Outcome {
    const fn new() -> Outcome {
        Outcome { status: 0, exit_code: 0, error: 0, line: 0, message: String::new(), stdout: Vec::new(), screen: None }
    }
}

struct WebOut;

impl Write for WebOut {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        lock(&OUT).extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Console output collected so far (the program's writer and qb-runtime's
/// stdout path); drained.
fn take_stdout() -> Vec<u8> {
    let mut v = std::mem::take(&mut *lock(&OUT));
    #[cfg(target_arch = "wasm32")]
    v.extend_from_slice(&qb_runtime::console::stdio::take_stdout());
    v.shrink_to_fit();
    v
}

/// Runs a QIR program to its end with `stdin` as the keyboard text.
pub fn run(src: &str, stdin: &[u8]) -> Outcome {
    lock(&OUT).clear();
    let m = match qb_exec::compile(src) {
        Ok(m) => m,
        Err(e) => {
            return Outcome { status: 2, error: e.code, message: e.msg, stdout: take_stdout(), ..Outcome::new() };
        }
    };
    let mut out = WebOut;
    let mut vm = qb_exec::Vm::new(&m, &mut out);
    vm.set_web_console(stdin);
    let r = vm.run_status();
    let screen = vm.screen_record().as_deref().and_then(screen::parse).map(|p| screen::render(&p));
    drop(vm);
    let stdout = take_stdout();
    match r {
        Ok(code) => Outcome { exit_code: code, stdout, screen, ..Outcome::new() },
        Err(e) => Outcome { status: 1, error: e.code, line: e.line, message: e.msg, stdout, screen, ..Outcome::new() },
    }
}

// --- exports (www/qbnex.js) --------------------------------------------------

/// Allocates `n` bytes for the page to write into (freed by [`qb_web_free`]).
#[unsafe(no_mangle)]
pub extern "C" fn qb_web_alloc(n: usize) -> *mut u8 {
    // A boxed slice has exactly `n` bytes, which `qb_web_free` relies on
    // (Vec::from_raw_parts needs the original capacity).
    Box::into_raw(vec![0u8; n.max(1)].into_boxed_slice()).cast()
}

/// # Safety
/// `p`/`n` from [`qb_web_alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_web_free(p: *mut u8, n: usize) {
    if !p.is_null() {
        // SAFETY: allocated by qb_web_alloc with this length.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n.max(1))) });
    }
}

/// # Safety
/// `p` readable for `n` bytes (or null with 0).
unsafe fn bytes<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if p.is_null() || n == 0 {
        &[]
    } else {
        // SAFETY: caller contract.
        unsafe { std::slice::from_raw_parts(p, n) }
    }
}

/// Runs a program (QIR text) with `stdin`; returns [`Outcome::status`].
/// Details: [`qb_web_exit_code`], [`qb_web_error`], [`qb_web_error_line`],
/// [`qb_web_text`], [`qb_web_frame`].
///
/// # Safety
/// Both buffers readable for their lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_web_run(src: *const u8, src_len: usize, stdin: *const u8, stdin_len: usize) -> i32 {
    // SAFETY: caller contract.
    let (src, stdin) = unsafe { (bytes(src, src_len), bytes(stdin, stdin_len)) };
    let o = run(&String::from_utf8_lossy(src), stdin);
    let s = o.status;
    *lock(&LAST) = o;
    s
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_web_exit_code() -> i32 {
    lock(&LAST).exit_code
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_web_error() -> i32 {
    lock(&LAST).error
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_web_error_line() -> u32 {
    lock(&LAST).line
}

fn publish(v: Vec<u8>) -> usize {
    let mut b = lock(&BUF);
    *b = v;
    b.len()
}

/// Copies a text of the last run into the result buffer and returns its
/// length ([`qb_web_buf`] = its address): 0 console output, 1 error message,
/// 2 the characters of the final text screen (rows joined by LF).
#[unsafe(no_mangle)]
pub extern "C" fn qb_web_text(kind: i32) -> usize {
    let o = lock(&LAST);
    let v = match kind {
        0 => o.stdout.clone(),
        1 => o.message.clone().into_bytes(),
        2 => o.screen.as_ref().map(|f| f.text.clone().into_bytes()).unwrap_or_default(),
        _ => Vec::new(),
    };
    drop(o);
    publish(v)
}

/// Address of the result buffer (valid until the next query).
#[unsafe(no_mangle)]
pub extern "C" fn qb_web_buf() -> *const u8 {
    lock(&BUF).as_ptr()
}

static FRAME_SIZE: Mutex<(u32, u32)> = Mutex::new((0, 0));

/// The screen record [`qb_web_frame`] 0 last rendered: a frame that shows the
/// same is not rendered and sent again (a program waiting in an INKEY$ loop
/// presents the same screen many times a second).
#[cfg(target_arch = "wasm32")]
static SHOWN: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Renders a screen into the result buffer as RGBA (`qb_web_buf`, width
/// [`qb_web_frame_width`], height [`qb_web_frame_height`]); returns 1, or 0
/// when there is none. `which`: 0 = the frame `_DISPLAY` just finished (call
/// it from the `qb_web_present` import, also while the program runs; 2 when
/// it shows the same as the last one, which is then not rendered), 1 = the
/// screen when the last run stopped.
#[unsafe(no_mangle)]
pub extern "C" fn qb_web_frame(which: i32) -> i32 {
    let f = match which {
        #[cfg(target_arch = "wasm32")]
        0 => {
            let rec = lock(&qb_runtime::gfx::capture::WEB_FRAME);
            let mut shown = lock(&SHOWN);
            if *rec == *shown {
                return 2;
            }
            shown.clone_from(&rec);
            screen::parse(&rec).map(|p| screen::render(&p))
        }
        1 => lock(&LAST).screen.clone(),
        _ => None,
    };
    let Some(f) = f else { return 0 };
    *lock(&FRAME_SIZE) = (f.width, f.height);
    publish(f.rgba);
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_web_frame_width() -> u32 {
    lock(&FRAME_SIZE).0
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_web_frame_height() -> u32 {
    lock(&FRAME_SIZE).1
}

/// Console output written since byte `from` while the program runs (for a live
/// console pane; the final text is in [`qb_web_text`] 0). The page passes the
/// total it has taken so far, so each poll copies only what is new instead of
/// everything from the start. A character whose UTF-8 bytes are not all
/// written yet is held back for the next poll, so every piece decodes on its own.
#[unsafe(no_mangle)]
pub extern "C" fn qb_web_poll_stdout(from: usize) -> usize {
    let v = stdout_since(&lock(&OUT), from);
    publish(v)
}

fn stdout_since(out: &[u8], from: usize) -> Vec<u8> {
    let Some(new) = out.get(from..) else { return Vec::new() };
    new[..new.len() - incomplete_utf8_tail(new)].to_vec()
}

/// Length of a UTF-8 sequence cut off at the end of `b` (0 when the end is whole).
fn incomplete_utf8_tail(b: &[u8]) -> usize {
    for back in 1..=b.len().min(3) {
        let c = b[b.len() - back];
        if c & 0xC0 == 0x80 {
            continue; // a continuation byte: look further back for its lead
        }
        let need = match c {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => return 0, // ASCII or a byte that is not UTF-8 at all (shown as CP437)
        };
        return if need > back { back } else { 0 };
    }
    0
}

// --- file system (the run's in-memory tree) ------------------------------------

/// Puts a file into the file system before the run (a bundle file, or one the
/// page kept from an earlier visit): `path` is UTF-8, relative to the folder
/// the program starts in, with `/` or `\`; the folders on the way are made. A
/// path that ends with `/` makes an empty folder. Returns 0, or -1 for a name
/// the file system does not take (a folder of that name, `*`, ...). Seeded
/// files are not reported by [`qb_web_fs_changed`].
///
/// # Safety
/// Both buffers readable for their lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_web_fs_put(path: *const u8, path_len: usize, data: *const u8, data_len: usize) -> i32 {
    // SAFETY: caller contract.
    let (path, data) = unsafe { (bytes(path, path_len), bytes(data, data_len)) };
    match qb_runtime::vfs::fs().put(&String::from_utf8_lossy(path), data) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

/// Paths the program wrote, made, renamed or removed since the last call,
/// one per line (LF) in the result buffer; returns its length. A folder ends
/// with `/`. [`qb_web_fs_get`] tells which of them still exist.
#[unsafe(no_mangle)]
pub extern "C" fn qb_web_fs_changed() -> usize {
    let list = qb_runtime::vfs::fs().changed();
    publish(list.join("\n").into_bytes())
}

/// Copies a file into the result buffer and returns its length; -1 when there
/// is no such file. A folder path (ending with `/`) gives 0 when the folder is
/// there.
///
/// # Safety
/// `path` readable for `path_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_web_fs_get(path: *const u8, path_len: usize) -> i32 {
    // SAFETY: caller contract.
    let path = unsafe { bytes(path, path_len) };
    let Some(v) = qb_runtime::vfs::fs().get(&String::from_utf8_lossy(path)) else { return -1 };
    // files over 2 GiB do not fit wasm32 memory anyway
    i32::try_from(publish(v)).unwrap_or(-1)
}

/// Mixes the next `frames` stereo frames of the program's sound (SOUND,
/// PLAY, BEEP, `_SND*`) into the result buffer as f32 pairs; returns the
/// mixer rate, or 0 while no sound has been started (nothing to play).
/// `frames` 0 only asks for the rate.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn qb_web_audio(frames: usize) -> u32 {
    if !qb_audio::device::web_active() {
        return 0;
    }
    let mut pcm = vec![0f32; frames.min(1 << 16) * 2];
    if !qb_audio::device::web_render(&mut pcm) {
        return 0;
    }
    publish(pcm.iter().flat_map(|x| x.to_le_bytes()).collect());
    qb_audio::device::WEB_RATE
}

#[cfg(test)]
mod tests {
    use super::{incomplete_utf8_tail, stdout_since};

    #[test]
    fn poll_returns_only_new_bytes() {
        assert_eq!(stdout_since(b"hello", 0), b"hello");
        assert_eq!(stdout_since(b"hello", 3), b"lo");
        assert_eq!(stdout_since(b"hello", 5), b"");
        assert_eq!(stdout_since(b"hello", 9), b"");
    }

    #[test]
    fn a_cut_character_waits_for_its_last_byte() {
        let thai = "ก".as_bytes(); // three bytes
        let mut out = b"ab".to_vec();
        out.extend_from_slice(&thai[..2]);
        assert_eq!(stdout_since(&out, 0), b"ab");
        out.push(thai[2]);
        assert_eq!(stdout_since(&out, 2), thai);
        assert_eq!(incomplete_utf8_tail("😀".as_bytes().split_last().unwrap().1), 3);
        assert_eq!(incomplete_utf8_tail("😀".as_bytes()), 0);
        // a CP437 byte that cannot start UTF-8 is never held
        assert_eq!(incomplete_utf8_tail(&[b'x', 0xB0]), 0);
        assert_eq!(incomplete_utf8_tail(&[0xFF]), 0);
    }
}
