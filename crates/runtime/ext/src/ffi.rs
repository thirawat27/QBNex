//! `qb_ext_*` exported functions used by the BASIC wrappers
//! (`compiler/stdlib/{regex,hash,zip,http,ws,utf8,datetime}.bas`, which share the
//! result and error plumbing of `compiler/stdlib/ext.bas`).
//!
//! Conventions:
//! - Byte strings come in as (pointer, length); BASIC passes `_OFFSET(s$)`
//!   and `LEN(s$)`. A null pointer with length 0 is an empty string.
//! - A string result is kept in a per-thread result buffer; the function
//!   returns its length (or -1 on error) and BASIC copies it out with
//!   [`qb_ext_result_copy`]. List results (split parts, regex groups, zip
//!   member names) go to a per-thread parts list read with [`qb_ext_part`].
//! - On error the message is available through [`qb_ext_error_len`] /
//!   [`qb_ext_error_copy`]; a successful call clears it.
//! - Text arguments that must be UTF-8 (URLs, header lines, file paths,
//!   zip member names) are decoded lossily.

use crate::{chat, codec, datetime, hash, http, hub, re, utf8, ws, ziparc};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
struct State {
    result: Vec<u8>,
    error: Vec<u8>,
    parts: Vec<Vec<u8>>,
    http_headers: Vec<u8>,
    ws_binary: bool,
}

/// Archives being written, by handle, with the last handle given out. Kept for the
/// whole process rather than per thread, so [`finish_open_zips`] can reach them
/// from whichever thread ends the program.
static ZIPS: Mutex<(BTreeMap<i32, ziparc::Builder>, i32)> = Mutex::new((BTreeMap::new(), 0));


thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The `len` bytes at `p` that a program passed (a string's characters).
/// `len <= 0` or a null `p` give an empty slice, and so does a `len` this
/// system cannot address (over `isize::MAX`): those are checked here.
///
/// # Safety
/// When `len > 0` and `p` is not null:
/// - `p .. p + len` must be one live allocation, readable and initialised,
///   with `len <= isize::MAX` and not wrapping the address space;
/// - nothing may write those bytes while the returned slice is in use, and the
///   caller must not keep the slice (the lifetime `'a` is chosen by the caller,
///   so it ends with the call the bytes were passed to).
unsafe fn bytes<'a>(p: *const u8, len: i64) -> &'a [u8] {
    let Ok(n) = usize::try_from(len) else { return &[] };
    if n == 0 || p.is_null() || n > isize::MAX as usize || (p as usize).checked_add(n).is_none() {
        return &[];
    }
    // SAFETY: the caller guarantees `p` is readable for `n` bytes that nothing
    // writes meanwhile; `n` fits in isize and the range does not wrap (checked).
    unsafe { std::slice::from_raw_parts(p, n) }
}

/// The bytes at `p` as text (invalid UTF-8 replaced).
///
/// # Safety
/// As [`bytes`].
unsafe fn text(p: *const u8, len: i64) -> String {
    String::from_utf8_lossy(unsafe { bytes(p, len) }).into_owned()
}

/// How the runner reads a program's file name, given by [`set_user_path`]: the one
/// OPEN uses (`qb_runtime::gfs::user_path`), which also gives the system the bytes the
/// program wrote through a file number and has not flushed yet, so a zip it has just
/// written is read whole.
static USER_PATH: std::sync::OnceLock<fn(&[u8]) -> PathBuf> = std::sync::OnceLock::new();

/// Sets the reading of file names (the runner does it when a program first calls a
/// function of this library). This crate sits below the runtime and cannot call it.
pub fn set_user_path(f: fn(&[u8]) -> PathBuf) {
    let _ = USER_PATH.set(f);
}

/// A file name the program gave, as OPEN reads one. Without a runner (this crate's
/// own tests, or a call before the runner set it) the name still gets this system's
/// separators ("data\a.zip" must be found on Linux and macOS) and, on Unix, its bytes.
fn user_path(b: &[u8]) -> PathBuf {
    if let Some(f) = USER_PATH.get() {
        return f(b);
    }
    let v: Vec<u8> = b
        .iter()
        .map(|&c| match c {
            b'/' if cfg!(windows) => b'\\',
            b'\\' if !cfg!(windows) => b'/',
            c => c,
        })
        .collect();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(&v))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(&v).into_owned())
    }
}

/// # Safety
/// `p` readable for `len` bytes when `len > 0`.
unsafe fn path_arg(p: *const u8, len: i64) -> PathBuf {
    user_path(unsafe { bytes(p, len) })
}

fn ok_result(v: Vec<u8>) -> i64 {
    with(|s| {
        s.error.clear();
        s.result = v;
        s.result.len() as i64
    })
}

fn fail(msg: impl Into<String>) -> i64 {
    let m = msg.into();
    with(|s| s.error = m.into_bytes());
    -1
}

fn ok_parts(parts: Vec<Vec<u8>>) -> i32 {
    with(|s| {
        s.error.clear();
        let n = parts.len() as i32;
        s.parts = parts;
        n
    })
}

fn copy_out(src: &[u8], dst: *mut u8, cap: i64) -> i64 {
    let n = src.len().min(cap.max(0) as usize);
    if n > 0 && !dst.is_null() {
        // SAFETY: caller passes a buffer of at least `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), dst, n) };
    }
    n as i64
}

// ------------------------------------------------------------- buffers

/// Length of the current result.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_result_len() -> i64 {
    with(|s| s.result.len() as i64)
}

/// Copies up to `cap` bytes of the result to `dst`; returns the count.
///
/// # Safety
/// `dst` writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_result_copy(dst: *mut u8, cap: i64) -> i64 {
    with(|s| copy_out(&s.result, dst, cap))
}

/// Length of the last error message (0 = the last call succeeded).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_error_len() -> i64 {
    with(|s| s.error.len() as i64)
}

/// Copies the last error message.
///
/// # Safety
/// `dst` writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_error_copy(dst: *mut u8, cap: i64) -> i64 {
    with(|s| copy_out(&s.error, dst, cap))
}

/// Number of entries in the parts list.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_part_count() -> i32 {
    with(|s| s.parts.len() as i32)
}

/// Makes part `i` (0-based) the result; returns its length or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_part(i: i32) -> i64 {
    let p = with(|s| usize::try_from(i).ok().and_then(|i| s.parts.get(i).cloned()));
    match p {
        Some(v) => with(|s| {
            s.result = v;
            s.result.len() as i64
        }),
        None => -1,
    }
}

// ------------------------------------------------------------- regex

/// 1 match, 0 no match, -1 bad pattern.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_regex_match(p: *const u8, pl: i64, t: *const u8, tl: i64) -> i32 {
    match re::is_match(unsafe { bytes(p, pl) }, unsafe { bytes(t, tl) }) {
        Ok(m) => {
            with(|s| s.error.clear());
            i32::from(m)
        }
        Err(e) => fail(e) as i32,
    }
}

/// First match at or after the 1-based `start`: returns its 1-based
/// position (0 = none, -1 = bad pattern); result = the match, parts = the
/// groups (group 0 first; a group that did not match is empty).
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_regex_find(p: *const u8, pl: i64, t: *const u8, tl: i64, start: i64) -> i64 {
    match re::find(unsafe { bytes(p, pl) }, unsafe { bytes(t, tl) }, usize::try_from(start.max(1)).unwrap_or(usize::MAX)) {
        Ok(Some(f)) => {
            let groups: Vec<Vec<u8>> = f.groups.into_iter().map(Option::unwrap_or_default).collect();
            let whole = groups.first().cloned().unwrap_or_default();
            ok_parts(groups);
            ok_result(whole);
            f.start as i64
        }
        Ok(None) => {
            ok_parts(Vec::new());
            ok_result(Vec::new());
            0
        }
        Err(e) => fail(e),
    }
}

/// Replaces the first (`all` = 0) or every match; returns the result length.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_regex_replace(
    p: *const u8,
    pl: i64,
    t: *const u8,
    tl: i64,
    r: *const u8,
    rl: i64,
    all: i32,
) -> i64 {
    match re::replace(unsafe { bytes(p, pl) }, unsafe { bytes(t, tl) }, unsafe { bytes(r, rl) }, all != 0) {
        Ok(v) => ok_result(v),
        Err(e) => fail(e),
    }
}

/// Splits at every match; returns the number of parts (-1 = bad pattern).
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_regex_split(p: *const u8, pl: i64, t: *const u8, tl: i64) -> i32 {
    match re::split(unsafe { bytes(p, pl) }, unsafe { bytes(t, tl) }) {
        Ok(v) => ok_parts(v),
        Err(e) => fail(e) as i32,
    }
}

// ------------------------------------------------------------- hashing, codecs

/// Lower-case hex digest (`kind`: 1 CRC32, 2 MD5, 3 SHA-1, 4 SHA-256,
/// 5 SHA-512); returns its length, -1 for an unknown kind.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_hash(kind: i32, d: *const u8, dl: i64) -> i64 {
    match hash::Algorithm::from_code(kind) {
        Some(a) => ok_result(hash::hex_digest(a, unsafe { bytes(d, dl) }).into_bytes()),
        None => fail(format!("unknown hash kind {kind}")),
    }
}

/// CRC32 as a number.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_crc32(d: *const u8, dl: i64) -> u32 {
    hash::crc32(unsafe { bytes(d, dl) })
}

/// Encodings (`op`: 1 Base64 encode, 2 Base64 decode (standard or URL-safe),
/// 3 Base64url encode, 4 hex encode, 5 hex decode). Returns the result
/// length, -1 on invalid input.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_codec(op: i32, d: *const u8, dl: i64) -> i64 {
    let data = unsafe { bytes(d, dl) };
    let r = match op {
        1 => Some(codec::base64_encode(data).into_bytes()),
        2 => codec::base64_decode(data),
        3 => Some(codec::base64url_encode(data).into_bytes()),
        4 => Some(codec::hex_encode(data).into_bytes()),
        5 => codec::hex_decode(data),
        _ => return fail(format!("unknown codec {op}")),
    };
    match r {
        Some(v) => ok_result(v),
        None => fail("invalid encoded text"),
    }
}

// ------------------------------------------------------------- zip

/// Lists an archive: returns the member count (-1 on error); parts = names.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_zip_list(path: *const u8, pl: i64) -> i32 {
    match ziparc::list(&unsafe { path_arg(path, pl) }) {
        Ok(entries) => ok_parts(entries.into_iter().map(|e| e.name.into_bytes()).collect()),
        Err(e) => fail(e) as i32,
    }
}

/// Reads one member; returns its length (-1 on error).
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_zip_read(path: *const u8, pl: i64, name: *const u8, nl: i64) -> i64 {
    match ziparc::read(&unsafe { path_arg(path, pl) }, &unsafe { text(name, nl) }) {
        Ok(v) => ok_result(v),
        Err(e) => fail(e),
    }
}

/// Extracts every member below `dest`; returns the number of files (-1 on error).
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_zip_extract(path: *const u8, pl: i64, dest: *const u8, dl: i64) -> i32 {
    match ziparc::extract(&unsafe { path_arg(path, pl) }, &unsafe { path_arg(dest, dl) }) {
        Ok(n) => {
            with(|s| s.error.clear());
            n as i32
        }
        Err(e) => fail(e) as i32,
    }
}

/// Starts a new archive; returns a handle (> 0) or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_zip_create(path: *const u8, pl: i64) -> i32 {
    match ziparc::Builder::create(&unsafe { path_arg(path, pl) }) {
        Ok(b) => {
            let h = {
                let mut z = lock(&ZIPS);
                z.1 += 1;
                let h = z.1;
                z.0.insert(h, b);
                h
            };
            with(|s| s.error.clear());
            h
        }
        Err(e) => fail(e) as i32,
    }
}

/// Adds a member to archive `h`: `kind` 0 = `data` holds the bytes,
/// 1 = `data` is the path of a file to add, 2 = a folder (data ignored).
/// Returns 0 or -1.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_zip_add(h: i32, name: *const u8, nl: i64, data: *const u8, dl: i64, kind: i32) -> i32 {
    let name = unsafe { text(name, nl) };
    let data = unsafe { bytes(data, dl) };
    let file = (kind == 1).then(|| user_path(data));
    let r = match lock(&ZIPS).0.get_mut(&h) {
        None => Err(format!("no open zip handle {h}")),
        Some(b) => match (kind, &file) {
            (0, _) => b.add_data(&name, data),
            (1, Some(f)) => b.add_file(&name, f),
            (2, _) => b.add_dir(&name),
            _ => Err(format!("unknown member kind {kind}")),
        },
    };
    match r {
        Ok(()) => {
            with(|s| s.error.clear());
            0
        }
        Err(e) => fail(e) as i32,
    }
}

/// Finishes archive `h`; returns 0 or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_zip_close(h: i32) -> i32 {
    let taken = lock(&ZIPS).0.remove(&h);
    match taken {
        None => fail(format!("no open zip handle {h}")) as i32,
        Some(b) => match b.finish() {
            Ok(()) => {
                with(|s| s.error.clear());
                0
            }
            Err(e) => fail(e) as i32,
        },
    }
}

/// Finishes every archive the program left open and returns how many there were.
/// The runner calls it when the program ends: it leaves through `process::exit`,
/// which runs no destructors, so an archive never closed would otherwise lack its
/// central directory and no tool could open it.
pub fn finish_open_zips() -> usize {
    let open = std::mem::take(&mut lock(&ZIPS).0);
    let n = open.len();
    for b in open.into_values() {
        // nobody is left to report a failure to
        let _ = b.finish();
    }
    n
}

// ------------------------------------------------------------- http

/// Sends an HTTP(S) request; returns the status code (-1 on a transport
/// error). Result = response body; [`qb_ext_http_headers`] gives the headers.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn qb_ext_http(
    method: *const u8,
    ml: i64,
    url: *const u8,
    ul: i64,
    headers: *const u8,
    hl: i64,
    body: *const u8,
    bl: i64,
    timeout_ms: i32,
) -> i32 {
    let m = unsafe { text(method, ml) };
    let m = if m.trim().is_empty() { "GET".to_string() } else { m };
    match http::request(&m, &unsafe { text(url, ul) }, &unsafe { text(headers, hl) }, unsafe { bytes(body, bl) }, i64::from(timeout_ms)) {
        Ok(r) => {
            with(|s| s.http_headers = r.headers);
            ok_result(r.body);
            i32::from(r.status)
        }
        Err(e) => {
            with(|s| s.http_headers.clear());
            fail(e) as i32
        }
    }
}

/// Makes the headers of the last response the result; returns their length.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_http_headers() -> i64 {
    with(|s| {
        s.result = s.http_headers.clone();
        s.result.len() as i64
    })
}

// ------------------------------------------------------------- websocket

/// Open WebSockets by handle, with the last handle given out. Process-wide, like
/// the zip builders, so a program may use one from any thread.
static SOCKETS: Mutex<(BTreeMap<i32, ws::Conn>, i32)> = Mutex::new((BTreeMap::new(), 0));

fn sockets() -> MutexGuard<'static, (BTreeMap<i32, ws::Conn>, i32)> {
    lock(&SOCKETS)
}

/// Opens a WebSocket (`ws://` or `wss://`); returns its handle (> 0), or -1
/// with the error. `headers`: "Name: value" lines.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_ws_open(url: *const u8, ul: i64, headers: *const u8, hl: i64, timeout_ms: i32) -> i32 {
    match ws::connect(&unsafe { text(url, ul) }, &unsafe { text(headers, hl) }, i64::from(timeout_ms)) {
        Ok(c) => {
            let mut g = sockets();
            let mut h = g.1;
            loop {
                h = if h >= i32::MAX - 1 { 1 } else { h + 1 };
                if !g.0.contains_key(&h) {
                    break;
                }
            }
            g.1 = h;
            g.0.insert(h, c);
            ok_result(Vec::new());
            h
        }
        Err(e) => fail(e) as i32,
    }
}

/// Queues a text (binary = 0) or binary message; 0, or -1 with the error.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_ws_send(h: i32, data: *const u8, dl: i64, binary: i32) -> i32 {
    let r = match sockets().0.get_mut(&h) {
        Some(c) => c.send(binary != 0, unsafe { bytes(data, dl) }),
        None => Err(format!("{h} is not an open WebSocket")),
    };
    match r {
        Ok(()) => ok_result(Vec::new()) as i32,
        Err(e) => fail(e) as i32,
    }
}

/// Takes the next message into the result: returns its length, with
/// [`qb_ext_ws_binary`] telling its kind; -1 when none has come (not an error).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_ws_receive(h: i32) -> i64 {
    let m = match sockets().0.get_mut(&h) {
        Some(c) => c.receive(),
        None => return fail(format!("{h} is not an open WebSocket")),
    };
    match m {
        Some(m) => {
            with(|s| s.ws_binary = m.binary);
            ok_result(m.data)
        }
        None => {
            with(|s| s.error.clear());
            -1
        }
    }
}

/// 1 when the message [`qb_ext_ws_receive`] last took was binary, else 0.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_ws_binary() -> i32 {
    with(|s| i32::from(s.ws_binary))
}

/// Waits up to `ms` milliseconds for a message; 1 when one is there, else 0.
/// The lock is not held while waiting (other handles stay usable).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_ws_wait(h: i32, ms: i32) -> i32 {
    let ms = ms.max(0) as u64;
    let start = std::time::Instant::now();
    loop {
        let left = ms.saturating_sub(start.elapsed().as_millis() as u64);
        let step = left.min(20);
        let got = match sockets().0.get_mut(&h) {
            Some(c) => {
                if c.wait(0) {
                    true
                } else if c.is_closed() {
                    return 0;
                } else {
                    false
                }
            }
            None => return 0,
        };
        if got {
            return 1;
        }
        if left == 0 {
            return 0;
        }
        std::thread::sleep(std::time::Duration::from_millis(step.max(1)));
    }
}

/// Messages waiting to be taken.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_ws_pending(h: i32) -> i32 {
    sockets().0.get_mut(&h).map_or(0, |c| c.pending().min(i32::MAX as usize) as i32)
}

/// 1 while the connection is up, 0 once it has ended (or for no such handle).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_ws_connected(h: i32) -> i32 {
    sockets().0.get(&h).map_or(0, |c| i32::from(!c.is_closed()))
}

/// The close code (0 while open, -1 for no such handle); the reason (or the
/// error that ended the connection) becomes the result.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_ws_close_info(h: i32) -> i32 {
    match sockets().0.get(&h).map(ws::Conn::close_info) {
        Some((code, reason)) => {
            ok_result(reason.into_bytes());
            i32::from(code)
        }
        None => {
            ok_result(Vec::new());
            -1
        }
    }
}

/// Closes with `code` and `reason` and forgets the handle.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_ws_close(h: i32, code: i32, reason: *const u8, rl: i64) -> i32 {
    let code = if (1000..=4999).contains(&code) && !matches!(code, 1004..=1006 | 1015) { code as u16 } else { 1000 };
    match sockets().0.remove(&h) {
        Some(mut c) => {
            c.close(code, &unsafe { text(reason, rl) });
            ok_result(Vec::new()) as i32
        }
        None => fail(format!("{h} is not an open WebSocket")) as i32,
    }
}

/// Closes every WebSocket the program left open and waits until what it sent is out (see
/// [`ws::finish_all`]). The runner calls it when the program ends, like
/// [`finish_open_zips`]: the threads that send end with the process.
pub fn finish_open_sockets() {
    // dropping a connection closes it
    drop(std::mem::take(&mut sockets().0));
    ws::finish_all();
}

// ------------------------------------------------------------- chat

/// A conversation behind a handle, with the error of its last call ("" = none).
struct ChatSlot {
    chat: chat::Chat,
    error: String,
}

/// Conversations by handle - 1. Shared by all threads (a stream is filled from
/// its own thread); a freed slot stays empty so an old handle never reaches a
/// newer conversation. Each conversation has its own lock, so a question that
/// waits on the network holds up no other conversation.
static CHATS: Mutex<Vec<Option<Arc<Mutex<ChatSlot>>>>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn chat_slot(h: i64) -> Result<Arc<Mutex<ChatSlot>>, String> {
    usize::try_from(h)
        .ok()
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| lock(&CHATS).get(i).cloned().flatten())
        .ok_or_else(|| format!("no chat handle {h}"))
}

/// Runs `f` on conversation `h`. Its error (without the key) becomes the error of the
/// conversation and the last error; success clears both.
fn on_chat<R>(h: i64, f: impl FnOnce(&mut chat::Chat) -> Result<R, String>) -> Result<R, ()> {
    let slot = match chat_slot(h) {
        Ok(s) => s,
        Err(e) => {
            fail(e);
            return Err(());
        }
    };
    let mut s = lock(&slot);
    match f(&mut s.chat) {
        Ok(r) => {
            s.error.clear();
            with(|st| st.error.clear());
            Ok(r)
        }
        Err(e) => {
            let e = s.chat.clean(e);
            s.error.clone_from(&e);
            fail(e);
            Err(())
        }
    }
}

/// 0 on success, -1 on an error.
fn status(r: Result<(), ()>) -> i32 {
    if r.is_ok() { 0 } else { -1 }
}

/// The text as the result; its length, or -1 on an error.
fn text_result(r: Result<String, ()>) -> i64 {
    match r {
        Ok(t) => ok_result(t.into_bytes()),
        Err(()) => -1,
    }
}

/// Opens a conversation. `spec` is "service" or "service:model", split at the
/// first ':' (so "ollama:llama3.2:3b" is model "llama3.2:3b"). Returns a handle
/// (> 0) or -1. Nothing is sent until the first question.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_new(spec: *const u8, sl: i64) -> i64 {
    let spec = unsafe { text(spec, sl) };
    let (service, model) = spec.split_once(':').unwrap_or((&spec, ""));
    match chat::Chat::new(service, model) {
        Ok(c) => {
            let mut chats = lock(&CHATS);
            chats.push(Some(Arc::new(Mutex::new(ChatSlot { chat: c, error: String::new() }))));
            with(|s| s.error.clear());
            chats.len() as i64
        }
        Err(e) => fail(e),
    }
}

/// Changes a setting of conversation `h` (see [`chat::Chat::set`]); 0 or -1.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_set(h: i64, name: *const u8, nl: i64, value: *const u8, vl: i64) -> i32 {
    let (name, value) = unsafe { (text(name, nl), text(value, vl)) };
    status(on_chat(h, |c| c.set(&name, &value)))
}

/// Sets the system prompt ("" = none); 0 or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_system(h: i64, t: *const u8, tl: i64) -> i32 {
    let t = unsafe { text(t, tl) };
    status(on_chat(h, |c| {
        c.system = t;
        Ok(())
    }))
}

/// Attaches an image file (or an http(s) URL) to the next question; 0 or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_image(h: i64, p: *const u8, pl: i64) -> i32 {
    let raw = unsafe { bytes(p, pl) };
    let given = String::from_utf8_lossy(raw);
    let trimmed = given.trim();
    // a file name is read as OPEN reads one ("pics\cat.png" on Linux and macOS
    // too); a URL is passed on as it is
    let p = if trimmed.is_empty() || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        user_path(raw.trim_ascii()).to_string_lossy().into_owned()
    };
    status(on_chat(h, |c| c.image(&p)))
}

/// Offers a tool with every later question: its name, what it does, and its
/// arguments (names separated by commas, or a whole JSON schema). 0 or -1.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_tool(h: i64, name: *const u8, nl: i64, desc: *const u8, dl: i64, params: *const u8, pl: i64) -> i32 {
    let (name, desc, params) = unsafe { (text(name, nl), text(desc, dl), text(params, pl)) };
    status(on_chat(h, |c| c.tool(&name, &desc, &params)))
}

/// 1 when the last answer asked for a tool that has no result yet, 0 when
/// not, -1 on a bad handle.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_tool_called(h: i64) -> i32 {
    on_chat(h, |c| Ok(i32::from(c.tool_waiting().is_some()))).unwrap_or(-1)
}

/// Makes the name of the tool waiting for a result the result ("" when none); its length or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_tool_name(h: i64) -> i64 {
    text_result(on_chat(h, |c| Ok(c.tool_waiting().map(|t| t.name.clone()).unwrap_or_default())))
}

/// Makes one argument of the tool waiting for a result the result (a string
/// as it is, anything else as JSON, "" when missing); its length or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_tool_arg(h: i64, name: *const u8, nl: i64) -> i64 {
    let name = unsafe { text(name, nl) };
    text_result(on_chat(h, |c| Ok(c.tool_waiting().map(|t| chat::tool_arg(&t.args, &name)).unwrap_or_default())))
}

/// Makes all the arguments of the tool waiting for a result (JSON) the result; its length or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_tool_args(h: i64) -> i64 {
    text_result(on_chat(h, |c| Ok(c.tool_waiting().map(|t| t.args.clone()).unwrap_or_default())))
}

/// Gives the result of the tool waiting for one; 0 or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_tool_result(h: i64, t: *const u8, tl: i64) -> i32 {
    let t = unsafe { text(t, tl) };
    status(on_chat(h, |c| c.tool_result(&t)))
}

/// Sends the tool results and waits for the next answer, which becomes the
/// result. 0 or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_continue(h: i64) -> i32 {
    match on_chat(h, chat::Chat::resume) {
        Ok(r) => {
            ok_result(r.text.into_bytes());
            0
        }
        Err(()) => -1,
    }
}

/// Adds a line to the history without sending it: role "user", or "ai" /
/// "assistant" for an answer. 0 or -1.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_add(h: i64, role: *const u8, rl: i64, t: *const u8, tl: i64) -> i32 {
    let (role, t) = unsafe { (text(role, rl), text(t, tl)) };
    status(on_chat(h, |c| {
        let role = match role.trim().to_ascii_lowercase().as_str() {
            "user" => chat::Role::User,
            "ai" | "assistant" => chat::Role::Assistant,
            other => return Err(format!("unknown role \"{other}\"; known: user, ai, assistant")),
        };
        c.settle();
        c.history.push((role, t));
        Ok(())
    }))
}

/// Asks and waits for the whole answer, which becomes the result. 0 or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_ask(h: i64, t: *const u8, tl: i64) -> i32 {
    let t = unsafe { text(t, tl) };
    match on_chat(h, |c| c.ask(&t)) {
        Ok(r) => {
            ok_result(r.text.into_bytes());
            0
        }
        Err(()) => -1,
    }
}

/// Asks and returns at once; read the answer with [`qb_ext_chat_more`] and
/// [`qb_ext_chat_piece`]. 0 or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_start(h: i64, t: *const u8, tl: i64) -> i32 {
    let t = unsafe { text(t, tl) };
    status(on_chat(h, |c| c.start(&t).map(drop)))
}

/// Waits (asleep) for the next piece of a started answer: 1 = a piece is
/// waiting for [`qb_ext_chat_piece`], 0 = the answer is over (it then joins the
/// history; an answer cut short sets the error), -1 = bad handle.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_more(h: i64) -> i32 {
    let slot = match chat_slot(h) {
        Ok(s) => s,
        Err(e) => return fail(e) as i32,
    };
    // the conversation is not locked while waiting
    let stream = lock(&slot).chat.running().cloned();
    let Some(stream) = stream else { return 0 };
    if stream.wait() {
        return 1;
    }
    // an answer cut short still ends the loop; its error is left for the program
    let _ = on_chat(h, |c| {
        let e = stream.error();
        c.settle();
        e.map_or(Ok(()), Err)
    });
    0
}

/// Makes the next piece of a started answer the result (empty when none is
/// waiting); returns its length or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_piece(h: i64) -> i64 {
    match chat_slot(h) {
        Ok(s) => ok_result(lock(&s).chat.running().and_then(chat::Stream::next).unwrap_or_default().into_bytes()),
        Err(e) => fail(e),
    }
}

/// Makes the last complete answer the result; its length or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_last(h: i64) -> i64 {
    text_result(on_chat(h, |c| {
        c.catch_up();
        Ok(c.last.text.clone())
    }))
}

/// Tokens of the last complete answer: `which` 0 = the question (input),
/// 1 = the answer (output), 2 = both. -1 on a bad handle or `which`.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_tokens(h: i64, which: i32) -> i64 {
    on_chat(h, |c| {
        c.catch_up();
        let (i, o) = (c.last.input_tokens, c.last.output_tokens);
        match which {
            0 => Ok(i),
            1 => Ok(o),
            2 => Ok(i + o),
            _ => Err(format!("tokens: which must be 0 (input), 1 (output) or 2 (both), not {which}")),
        }
    })
    .map_or(-1, |n| i64::try_from(n).unwrap_or(i64::MAX))
}

/// Starts the conversation over (system prompt and settings stay); 0 or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_forget(h: i64) -> i32 {
    status(on_chat(h, |c| {
        c.forget();
        Ok(())
    }))
}

/// Makes the conversation (JSON array of {"role", "content"}) the result.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_history(h: i64) -> i64 {
    text_result(on_chat(h, |c| Ok(c.history_json())))
}

/// Replaces the conversation with JSON from [`qb_ext_chat_history`]; 0 or -1.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_chat_restore(h: i64, json: *const u8, jl: i64) -> i32 {
    let json = unsafe { text(json, jl) };
    status(on_chat(h, |c| c.restore(&json)))
}

/// Makes the error of the last call on conversation `h` the result ("" = it
/// succeeded); its length, or -1 on a bad handle.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_error(h: i64) -> i64 {
    match chat_slot(h) {
        Ok(s) => {
            let e = lock(&s).error.clone();
            with(|st| {
                st.error.clear();
                st.result = e.into_bytes();
                st.result.len() as i64
            })
        }
        Err(e) => fail(e),
    }
}

/// Makes "service model" the result (never the key); its length or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_info(h: i64) -> i64 {
    match chat_slot(h) {
        Ok(s) => ok_result(lock(&s).chat.info().into_bytes()),
        Err(e) => fail(e),
    }
}

/// Closes conversation `h` (a running answer is abandoned); 0 or -1.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_free(h: i64) -> i32 {
    let taken = usize::try_from(h).ok().and_then(|i| i.checked_sub(1)).and_then(|i| lock(&CHATS).get_mut(i).and_then(Option::take));
    match taken {
        Some(s) => {
            lock(&s).chat.settle();
            with(|st| st.error.clear());
            0
        }
        None => fail(format!("no chat handle {h}")) as i32,
    }
}

/// Makes the names of the known services, one per line, the result.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_chat_services() -> i64 {
    let names: Vec<&str> = chat::PRESETS.iter().map(|p| p.name).collect();
    ok_result(names.join("\n").into_bytes())
}

// ------------------------------------------------------------- model downloads

/// One model download. The counters are read without a lock; `end` is written
/// once, when the download thread is done.
struct HubJob {
    /// What is being fetched: starting the same model again follows this job.
    r: hub::HubRef,
    progress: std::sync::atomic::AtomicU64,
    total: std::sync::atomic::AtomicU64,
    end: Mutex<Option<Result<PathBuf, String>>>,
}

/// The latest download; locked only to swap or clone it, never during I/O.
static HUB_JOB: Mutex<Option<Arc<HubJob>>> = Mutex::new(None);

fn hub_job() -> Option<Arc<HubJob>> {
    lock(&HUB_JOB).clone()
}

/// The hf reference for a short name; anything else trimmed as it is.
fn hub_resolve(name: &str) -> String {
    hub::alias(name).map_or_else(|| name.trim().to_string(), str::to_string)
}

/// Starts getting a model: an `hf:` reference or a short name (see
/// [`qb_ext_hub_aliases`]). A model complete in the cache is done at once with
/// no network; otherwise it downloads in its own thread, followed with
/// [`qb_ext_hub_progress`]. 0, or -1 for a reference that cannot be used.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_hub_start(r: *const u8, rl: i64) -> i32 {
    use std::sync::atomic::{AtomicU64, Ordering};
    let name = hub_resolve(&unsafe { text(r, rl) });
    let parsed = match hub::parse_ref(&name) {
        Ok(p) => p,
        Err(e) => return fail(e) as i32,
    };
    // the same model still downloading: follow that download. A new job would fail at
    // once (the running thread holds the file) and hide the real progress.
    if hub_job().is_some_and(|j| j.r == parsed && lock(&j.end).is_none()) {
        with(|s| s.error.clear());
        return 0;
    }
    let job = Arc::new(HubJob { r: parsed.clone(), progress: AtomicU64::new(0), total: AtomicU64::new(0), end: Mutex::new(None) });
    if let Some(p) = hub::cached(&parsed) {
        let size = std::fs::metadata(&p).ok().filter(|m| m.is_file()).map_or(0, |m| m.len());
        job.total.store(size, Ordering::Relaxed);
        job.progress.store(size, Ordering::Relaxed);
        *lock(&job.end) = Some(Ok(p));
        *lock(&HUB_JOB) = Some(job);
    } else {
        *lock(&HUB_JOB) = Some(job.clone());
        let worker = job.clone();
        let spawned = std::thread::Builder::new().name("qb-hub".into()).spawn(move || {
            let r = hub::fetch(&worker.r, &worker.progress, &worker.total);
            *lock(&worker.end) = Some(r);
        });
        if let Err(e) = spawned {
            // the job ends here, or a program waiting on its progress would wait forever
            let msg = format!("cannot start the download: {e}");
            *lock(&job.end) = Some(Err(msg.clone()));
            return fail(msg) as i32;
        }
    }
    with(|s| s.error.clear());
    0
}

/// How far the started download is: 0..1, 1 = done (the path is ready),
/// -1 = failed or nothing started (the message comes from [`qb_ext_hub_path`]).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_hub_progress() -> f64 {
    use std::sync::atomic::Ordering;
    let Some(job) = hub_job() else { return -1.0 };
    match &*lock(&job.end) {
        Some(Ok(_)) => return 1.0,
        Some(Err(_)) => return -1.0,
        None => {}
    }
    let (p, t) = (job.progress.load(Ordering::Relaxed), job.total.load(Ordering::Relaxed));
    // 1 means the file is ready, so a download still finishing stays below it
    if t == 0 { 0.0 } else { (p as f64 / t as f64).min(0.999) }
}

/// Bytes the started download fetches in all (0 while unknown or nothing started).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_hub_total() -> i64 {
    hub_job().map_or(0, |j| i64::try_from(j.total.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(i64::MAX))
}

/// Makes the local path of the finished model (a file, or a folder for a
/// whole repository) the result; "" while it is still downloading. -1 with the
/// error set when the download failed or none was started.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_hub_path() -> i64 {
    let Some(job) = hub_job() else { return fail("no model download was started") };
    let end = lock(&job.end).clone();
    match end {
        Some(Ok(p)) => ok_result(p.to_string_lossy().into_owned().into_bytes()),
        Some(Err(e)) => fail(e),
        None => ok_result(Vec::new()),
    }
}

/// Makes the hf reference of a short name the result (anything else as given);
/// returns its length.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_hub_resolve(name: *const u8, nl: i64) -> i64 {
    ok_result(hub_resolve(&unsafe { text(name, nl) }).into_bytes())
}

/// Makes the short model names the result, one "name - description" per line.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_hub_aliases() -> i64 {
    let lines: Vec<String> = hub::aliases().iter().map(|(n, _, d)| format!("{n} - {d}")).collect();
    ok_result(lines.join("\n").into_bytes())
}

// ------------------------------------------------------------- UTF-8, CP437

/// Number of characters (invalid bytes count one each).
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_utf8_len(p: *const u8, l: i64) -> i64 {
    utf8::len(unsafe { bytes(p, l) }) as i64
}

/// Slices by character: `op` 1 = MID$(s, a, b) (b < 0: to the end),
/// 2 = LEFT$(s, a), 3 = RIGHT$(s, a). Returns the result length.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_utf8_slice(op: i32, p: *const u8, l: i64, a: i64, b: i64) -> i64 {
    let s = unsafe { bytes(p, l) };
    match op {
        1 => ok_result(utf8::mid(s, a, b)),
        2 => ok_result(utf8::left(s, a)),
        3 => ok_result(utf8::right(s, a)),
        _ => fail(format!("unknown slice op {op}")),
    }
}

/// `op` 1 = upper case, 2 = lower case, 11..14 = normalize to NFC, NFD,
/// NFKC, NFKD. Returns the result length (-1 for an unknown op).
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_utf8_transform(op: i32, p: *const u8, l: i64) -> i64 {
    let s = unsafe { bytes(p, l) };
    match op {
        1 => ok_result(utf8::upper(s)),
        2 => ok_result(utf8::lower(s)),
        11..=14 => match utf8::Form::from_code(op - 10) {
            Some(f) => ok_result(utf8::normalize(s, f)),
            None => fail("bad form"),
        },
        _ => fail(format!("unknown transform {op}")),
    }
}

/// 1 when the bytes are valid UTF-8, else 0.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_utf8_valid(p: *const u8, l: i64) -> i32 {
    i32::from(utf8::is_valid(unsafe { bytes(p, l) }))
}

/// Code point of character `index` (1-based); -1 if there is none.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_utf8_codepoint(p: *const u8, l: i64, index: i64) -> i64 {
    utf8::codepoint(unsafe { bytes(p, l) }, index)
}

/// UTF-8 encoding of a code point; returns its length (0 if invalid).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_utf8_chr(cp: i64) -> i64 {
    ok_result(utf8::from_codepoint(cp))
}

/// `op` 1 = CP437 to UTF-8 (control bytes stay ASCII), 2 = CP437 to UTF-8
/// with the PC symbols for 0x01-0x1F/0x7F, 3 = UTF-8 to CP437 (`?` for
/// characters without a CP437 form). Returns the result length.
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_cp437(op: i32, p: *const u8, l: i64) -> i64 {
    let s = unsafe { bytes(p, l) };
    match op {
        1 => ok_result(utf8::cp437_to_utf8(s, false)),
        2 => ok_result(utf8::cp437_to_utf8(s, true)),
        3 => ok_result(utf8::utf8_to_cp437(s, b'?')),
        _ => fail(format!("unknown CP437 op {op}")),
    }
}

// ------------------------------------------------------------- date and time

/// Current time, milliseconds since 1970-01-01 UTC.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_dt_now() -> f64 {
    datetime::now_ms()
}

/// Local time zone offset at `ms`, in seconds east of UTC.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_dt_offset(ms: f64) -> i32 {
    match datetime::local_offset_seconds(ms) {
        Some(v) => {
            with(|s| s.error.clear());
            v
        }
        None => {
            fail("time out of range");
            0
        }
    }
}

/// ISO 8601 text of `ms` (UTC with `Z`, or local with its offset).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_dt_iso(ms: f64, local: i32) -> i64 {
    match datetime::iso(ms, local != 0) {
        Some(s) => ok_result(s.into_bytes()),
        None => fail("time out of range"),
    }
}

/// strftime-like formatting; returns the length (-1 on a bad format).
///
/// # Safety
/// Pointer/length pair valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_dt_format(ms: f64, f: *const u8, fl: i64, local: i32) -> i64 {
    match datetime::format(ms, &unsafe { text(f, fl) }, local != 0) {
        Ok(s) => ok_result(s.into_bytes()),
        Err(e) => fail(e),
    }
}

/// Parses text (empty format: ISO 8601); NaN on error.
///
/// # Safety
/// Pointer/length pairs valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_dt_parse(t: *const u8, tl: i64, f: *const u8, fl: i64, local: i32) -> f64 {
    match datetime::parse(&unsafe { text(t, tl) }, &unsafe { text(f, fl) }, local != 0) {
        Ok(v) => {
            with(|s| s.error.clear());
            v
        }
        Err(e) => {
            fail(e);
            f64::NAN
        }
    }
}

/// Time from calendar parts (month 1-12); NaN for an invalid date.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn qb_ext_dt_make(year: i32, month: i32, day: i32, hour: i32, minute: i32, second: i32, millis: i32, local: i32) -> f64 {
    let u = |v: i32| u32::try_from(v).unwrap_or(u32::MAX);
    match datetime::make(year, u(month), u(day), u(hour), u(minute), u(second), u(millis), local != 0) {
        Ok(v) => {
            with(|s| s.error.clear());
            v
        }
        Err(e) => {
            fail(e);
            f64::NAN
        }
    }
}

/// A calendar part of `ms` (1 year, 2 month, 3 day, 4 hour, 5 minute,
/// 6 second, 7 millisecond, 8 weekday 0=Sunday, 9 day of year, 10 ISO
/// week). Returns 0 and sets the error for a bad part or time.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_dt_part(ms: f64, part: i32, local: i32) -> i64 {
    match datetime::Part::from_code(part).and_then(|p| datetime::part(ms, p, local != 0)) {
        Some(v) => {
            with(|s| s.error.clear());
            v
        }
        None => {
            fail("bad part or time");
            0
        }
    }
}

/// True when the test runner asks for the test hooks (`QBNEX_TEST_HOOKS=1`).
fn test_hooks_on() -> bool {
    std::env::var_os("QBNEX_TEST_HOOKS").is_some_and(|v| v == "1")
}

/// Test hook: starts the in-process HTTP test server for `count` requests
/// on 127.0.0.1 and returns its port (conformance tests, no internet). Every
/// `qb_ext_*` function is part of every compiled program, so the hook answers only
/// when the test runner asks for it (`QBNEX_TEST_HOOKS=1`); otherwise -1.
#[doc(hidden)]
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_test_http_server(count: i32) -> i32 {
    if !test_hooks_on() {
        return -1;
    }
    let base = http::testserver::start(count.max(1) as usize);
    base.rsplit(':').next().and_then(|p| p.parse().ok()).unwrap_or(-1)
}

/// Test hook: starts the in-process WebSocket echo server for `count`
/// connections on 127.0.0.1 and returns its port; -1 unless
/// `QBNEX_TEST_HOOKS=1` (see [`qb_ext_test_http_server`]).
#[doc(hidden)]
#[unsafe(no_mangle)]
pub extern "C" fn qb_ext_test_ws_server(count: i32) -> i32 {
    if !test_hooks_on() {
        return -1;
    }
    match ws::testserver::start(count.max(1) as usize) {
        0 => -1,
        p => i32::from(p),
    }
}

/// Test hook: starts an in-process chat service speaking `api` (0 = Anthropic,
/// 1 = OpenAI-compatible, 2 = Gemini) for 64 requests, whole or streamed as
/// each request asks. Every answer is `reply` with "{count}" replaced by the
/// number of messages the request carried. The base URL becomes the result;
/// returns its length, or -1 unless `QBNEX_TEST_HOOKS=1`.
///
/// # Safety
/// Pointer/length pair valid.
#[doc(hidden)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ext_test_chat_server(api: i32, reply: *const u8, rl: i64) -> i64 {
    if !test_hooks_on() {
        return -1;
    }
    let api = match api {
        0 => chat::Api::Anthropic,
        1 => chat::Api::OpenAi,
        2 => chat::Api::Gemini,
        _ => return fail(format!("test chat server: api must be 0, 1 or 2, not {api}")),
    };
    let base = chat::testserver::start(api, &unsafe { text(reply, rl) }, std::time::Duration::ZERO, 64);
    if base.is_empty() {
        return fail("test chat server: no port to listen on");
    }
    ok_result(base.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result() -> Vec<u8> {
        let n = qb_ext_result_len();
        let mut v = vec![0u8; n as usize];
        unsafe { qb_ext_result_copy(v.as_mut_ptr(), n) };
        v
    }
    fn error() -> String {
        let n = qb_ext_error_len();
        let mut v = vec![0u8; n as usize];
        unsafe { qb_ext_error_copy(v.as_mut_ptr(), n) };
        String::from_utf8(v).unwrap()
    }
    fn part(i: i32) -> Vec<u8> {
        assert!(qb_ext_part(i) >= 0);
        result()
    }

    /// Lengths that cannot describe memory give an empty slice, not UB.
    #[test]
    fn bytes_rejects_impossible_lengths() {
        let b = b"abc";
        // SAFETY: each call either reads the 3 bytes of `b` or nothing.
        unsafe {
            assert_eq!(bytes(b.as_ptr(), 3), b"abc");
            assert!(bytes(b.as_ptr(), 0).is_empty());
            assert!(bytes(b.as_ptr(), -5).is_empty());
            assert!(bytes(std::ptr::null(), 3).is_empty());
            assert!(bytes(usize::MAX as *const u8, 2).is_empty());
        }
    }

    #[test]
    fn regex_through_the_c_abi() {
        let (p, t) = (br"(\d+)-(\d+)", b"tel 12-345 x");
        unsafe {
            assert_eq!(qb_ext_regex_match(p.as_ptr(), p.len() as i64, t.as_ptr(), t.len() as i64), 1);
            assert_eq!(qb_ext_regex_find(p.as_ptr(), p.len() as i64, t.as_ptr(), t.len() as i64, 1), 5);
        }
        assert_eq!(result(), b"12-345");
        assert_eq!(qb_ext_part_count(), 3);
        assert_eq!(part(2), b"345");
        assert_eq!(qb_ext_part(3), -1);
        let bad = b"(";
        unsafe { assert_eq!(qb_ext_regex_match(bad.as_ptr(), 1, t.as_ptr(), 0), -1) };
        assert!(error().contains("unclosed group"), "{}", error());
        let sp = b",";
        unsafe { assert_eq!(qb_ext_regex_split(sp.as_ptr(), 1, b"a,,b".as_ptr(), 4), 3) };
        assert_eq!(qb_ext_error_len(), 0);
        assert_eq!(part(1), b"");
        let rp = b"<$1>";
        unsafe { assert_eq!(qb_ext_regex_replace(p.as_ptr(), p.len() as i64, t.as_ptr(), t.len() as i64, rp.as_ptr(), 4, 1), 10) };
        assert_eq!(result(), b"tel <12> x");
    }

    #[test]
    fn hash_and_codec_through_the_c_abi() {
        unsafe {
            assert_eq!(qb_ext_hash(2, b"abc".as_ptr(), 3), 32);
            assert_eq!(result(), b"900150983cd24fb0d6963f7d28e17f72");
            assert_eq!(qb_ext_hash(7, std::ptr::null(), 0), -1);
            assert_eq!(qb_ext_crc32(b"123456789".as_ptr(), 9), 0xCBF4_3926);
            assert_eq!(qb_ext_codec(1, b"foobar".as_ptr(), 6), 8);
            assert_eq!(result(), b"Zm9vYmFy");
            assert_eq!(qb_ext_codec(2, b"Zm9vYmFy".as_ptr(), 8), 6);
            assert_eq!(result(), b"foobar");
            assert_eq!(qb_ext_codec(5, b"xyz".as_ptr(), 3), -1);
            assert_eq!(qb_ext_codec(4, std::ptr::null(), 0), 0);
        }
    }

    /// Serializes the tests that open archives: [`finish_open_zips`] takes every one.
    static ZIP_TESTS: Mutex<()> = Mutex::new(());

    #[test]
    fn unclosed_zip_is_finished_at_the_end() {
        let _g = lock(&ZIP_TESTS);
        let dir = std::env::temp_dir().join(format!("qb_ext_ffi_end_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let zp = dir.join("left.zip").to_string_lossy().into_owned();
        unsafe {
            let h = qb_ext_zip_create(zp.as_ptr(), zp.len() as i64);
            assert!(h > 0, "{}", error());
            assert_eq!(qb_ext_zip_add(h, b"a.txt".as_ptr(), 5, b"AAA".as_ptr(), 3, 0), 0);
            // another thread ends the program, as a window program's does
            assert_eq!(std::thread::spawn(finish_open_zips).join().unwrap(), 1);
            assert_eq!(qb_ext_zip_close(h), -1);
            assert_eq!(qb_ext_zip_list(zp.as_ptr(), zp.len() as i64), 1, "{}", error());
        }
        assert_eq!(finish_open_zips(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a program sends right before it ends still reaches the server, whether it
    /// closed the socket or not.
    #[test]
    fn unsent_websocket_messages_go_out_at_the_end() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://127.0.0.1:{}/", l.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            let mut ends = Vec::new();
            for _ in 0..2 {
                let (mut s, _) = l.accept().unwrap();
                ends.push(std::thread::spawn(move || {
                    let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
                    while !buf.ends_with(b"\r\n\r\n") {
                        let n = s.read(&mut chunk).unwrap();
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    let head = String::from_utf8(std::mem::take(&mut buf)).unwrap();
                    let key = head.lines().find_map(|l| l.strip_prefix("Sec-WebSocket-Key: ")).unwrap();
                    write!(s, "HTTP/1.1 101 X\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", ws::accept_key(key)).unwrap();
                    let mut got = 0;
                    loop {
                        while let Ok(Some((_, op, p, used))) = ws::parse_frame(&buf) {
                            buf.drain(..used);
                            if op == 8 {
                                s.write_all(&[0x88, 2, p[0], p[1]]).unwrap();
                                return got;
                            }
                            got += 1;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        let n = s.read(&mut chunk).unwrap();
                        assert!(n > 0, "the client went away");
                        buf.extend_from_slice(&chunk[..n]);
                    }
                }));
            }
            ends.into_iter().map(|t| t.join().unwrap()).collect::<Vec<i32>>()
        });
        unsafe {
            for closes in [false, true] {
                let h = qb_ext_ws_open(url.as_ptr(), url.len() as i64, std::ptr::null(), 0, 5000);
                assert!(h > 0, "{}", error());
                for _ in 0..3 {
                    assert_eq!(qb_ext_ws_send(h, [b'x'; 5000].as_ptr(), 5000, 0), 0);
                }
                if closes {
                    assert_eq!(qb_ext_ws_close(h, 1000, std::ptr::null(), 0), 0);
                }
            }
        }
        finish_open_sockets();
        // nothing is left to do: the server has it all
        let start = std::time::Instant::now();
        while !server.is_finished() && start.elapsed() < std::time::Duration::from_millis(50) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(server.is_finished(), "the program ended before its messages were sent");
        assert_eq!(server.join().unwrap(), [3, 3]);
    }

    /// A calendar part of no valid time sets the error, and so does its zone offset.
    #[test]
    fn parts_of_a_bad_time_set_the_error() {
        assert_eq!(qb_ext_dt_offset(1e300), 0);
        assert_eq!(error(), "time out of range");
        qb_ext_dt_offset(0.0);
        assert_eq!(error(), "");
    }

    #[test]
    fn chat_image_path_is_read_as_open_reads_it() {
        let dir = std::env::temp_dir().join(format!("qb_ext_ffi_img_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pics")).unwrap();
        std::fs::write(dir.join("pics").join("cat.png"), b"\x89PNG\r\n\x1a\n0000").unwrap();
        // a DOS-style name works on every system, as it does for OPEN
        let p = format!(" {}\\pics\\cat.png ", dir.display());
        let h = new_chat("anthropic");
        unsafe { assert_eq!(qb_ext_chat_image(h, p.as_ptr(), p.len() as i64), 0, "{}", error()) };
        let url = "https://example.com/a/b.png";
        unsafe { assert_eq!(qb_ext_chat_image(h, url.as_ptr(), url.len() as i64), 0, "{}", error()) };
        assert_eq!(qb_ext_chat_free(h), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn starting_the_same_model_again_follows_the_running_download() {
        let _g = hub::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = hub::test_env("http://127.0.0.1:1", "again");
        let r = "hf:o/r/again.gguf";
        let running = Arc::new(HubJob {
            r: hub::parse_ref(r).unwrap(),
            progress: std::sync::atomic::AtomicU64::new(5),
            total: std::sync::atomic::AtomicU64::new(10),
            end: Mutex::new(None),
        });
        *lock(&HUB_JOB) = Some(running.clone());
        assert_eq!(unsafe { qb_ext_hub_start(r.as_ptr(), r.len() as i64) }, 0, "{}", error());
        assert!(Arc::ptr_eq(&hub_job().unwrap(), &running));
        assert_eq!(qb_ext_hub_progress(), 0.5);
        // a finished job is not followed: the model is fetched anew
        *lock(&running.end) = Some(Err("old".into()));
        assert_eq!(unsafe { qb_ext_hub_start(r.as_ptr(), r.len() as i64) }, 0);
        assert!(!Arc::ptr_eq(&hub_job().unwrap(), &running));
        let t0 = std::time::Instant::now();
        while qb_ext_hub_progress() != -1.0 && t0.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        *lock(&HUB_JOB) = None;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn zip_and_http_through_the_c_abi() {
        let _g = lock(&ZIP_TESTS);
        let dir = std::env::temp_dir().join(format!("qb_ext_ffi_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let zp = dir.join("t.zip").to_string_lossy().into_owned();
        unsafe {
            let h = qb_ext_zip_create(zp.as_ptr(), zp.len() as i64);
            assert!(h > 0);
            assert_eq!(qb_ext_zip_add(h, b"a.txt".as_ptr(), 5, b"AAA".as_ptr(), 3, 0), 0);
            assert_eq!(qb_ext_zip_add(h, b"d/".as_ptr(), 2, std::ptr::null(), 0, 2), 0);
            assert_eq!(qb_ext_zip_add(99, b"x".as_ptr(), 1, std::ptr::null(), 0, 0), -1);
            assert_eq!(qb_ext_zip_close(h), 0);
            assert_eq!(qb_ext_zip_close(h), -1);
            assert_eq!(qb_ext_zip_list(zp.as_ptr(), zp.len() as i64), 2);
            assert_eq!(part(0), b"a.txt");
            assert_eq!(qb_ext_zip_read(zp.as_ptr(), zp.len() as i64, b"a.txt".as_ptr(), 5), 3);
            assert_eq!(result(), b"AAA");
        }
        let _ = std::fs::remove_dir_all(&dir);

        let base = http::testserver::start(1);
        let url = format!("{base}/ffi");
        let hdr = b"X-Test: 1";
        unsafe {
            let st = qb_ext_http(b"POST".as_ptr(), 4, url.as_ptr(), url.len() as i64, hdr.as_ptr(), 9, b"hi".as_ptr(), 2, 5000);
            assert_eq!(st, 200);
        }
        assert_eq!(result(), b"POST /ffi x-test=1 body=hi");
        assert!(qb_ext_http_headers() > 0);
        assert!(String::from_utf8(result()).unwrap().contains("x-server: qb-test"));
    }

    fn new_chat(spec: &str) -> i64 {
        unsafe { qb_ext_chat_new(spec.as_ptr(), spec.len() as i64) }
    }
    fn chat_set(h: i64, name: &str, value: &str) -> i32 {
        unsafe { qb_ext_chat_set(h, name.as_ptr(), name.len() as i64, value.as_ptr(), value.len() as i64) }
    }
    fn text_of(n: i64) -> String {
        assert!(n >= 0, "{}", error());
        String::from_utf8(result()).unwrap()
    }

    #[test]
    fn chat_ffi_round_trip() {
        for (code, api, spec) in [(0, chat::Api::Anthropic, "anthropic"), (1, chat::Api::OpenAi, "openai:gpt-x"), (2, chat::Api::Gemini, "gemini:gem-1")] {
            // the hook only answers when the test runner turns it on
            let reply = b"seen {count}";
            let hooked = unsafe { qb_ext_test_chat_server(code, reply.as_ptr(), reply.len() as i64) };
            let base = if hooked >= 0 { String::from_utf8(result()).unwrap() } else { chat::testserver::start(api, "seen {count}", std::time::Duration::ZERO, 8) };
            let h = new_chat(spec);
            assert!(h > 0, "{}", error());
            assert_eq!(chat_set(h, "base_url", &base), 0, "{}", error());
            assert_eq!(chat_set(h, "key", "k-1"), 0);
            let sys = "be brief";
            unsafe {
                assert_eq!(qb_ext_chat_system(h, sys.as_ptr(), sys.len() as i64), 0);
                assert_eq!(qb_ext_chat_ask(h, b"hi".as_ptr(), 2), 0, "{spec}: {}", error());
                assert_eq!(result(), b"seen 1");
                assert_eq!(qb_ext_chat_ask(h, b"again".as_ptr(), 5), 0, "{}", error());
                // the second question carries the first exchange: three messages
                assert_eq!(result(), b"seen 3");
                assert_eq!(qb_ext_chat_start(h, b"more".as_ptr(), 4), 0, "{}", error());
            }
            let mut streamed = String::new();
            while qb_ext_chat_more(h) == 1 {
                streamed += &text_of(qb_ext_chat_piece(h));
            }
            assert_eq!(streamed, "seen 5", "{spec}");
            assert_eq!(text_of(qb_ext_chat_error(h)), "");
            assert_eq!(text_of(qb_ext_chat_last(h)), "seen 5");
            assert!(qb_ext_chat_tokens(h, 0) > 0 && qb_ext_chat_tokens(h, 1) > 0, "{spec}");
            assert_eq!(qb_ext_chat_tokens(h, 2), qb_ext_chat_tokens(h, 0) + qb_ext_chat_tokens(h, 1));
            let hist = text_of(qb_ext_chat_history(h));
            let v: serde_json::Value = serde_json::from_str(&hist).unwrap();
            assert_eq!(v.as_array().unwrap().len(), 7, "{hist}");
            assert_eq!(v[0], serde_json::json!({"role": "system", "content": "be brief"}));
            assert_eq!(v[6], serde_json::json!({"role": "assistant", "content": "seen 5"}));
            assert_eq!(qb_ext_chat_forget(h), 0);
            let left: serde_json::Value = serde_json::from_str(&text_of(qb_ext_chat_history(h))).unwrap();
            assert_eq!(left, serde_json::json!([{"role": "system", "content": "be brief"}]));
            unsafe {
                assert_eq!(qb_ext_chat_restore(h, hist.as_ptr(), hist.len() as i64), 0, "{}", error());
                assert_eq!(qb_ext_chat_restore(h, b"{".as_ptr(), 1), -1);
                assert_eq!(qb_ext_chat_add(h, b"ai".as_ptr(), 2, b"ok".as_ptr(), 2), 0);
                assert_eq!(qb_ext_chat_add(h, b"bot".as_ptr(), 3, b"x".as_ptr(), 1), -1);
            }
            assert!(text_of(qb_ext_chat_error(h)).contains("unknown role"));
            assert_eq!(serde_json::from_str::<serde_json::Value>(&text_of(qb_ext_chat_history(h))).unwrap().as_array().unwrap().len(), 8);
            assert_eq!(qb_ext_chat_free(h), 0);
            assert_eq!(qb_ext_chat_free(h), -1);
            assert_eq!(qb_ext_chat_info(h), -1);
            assert!(error().contains(&format!("no chat handle {h}")), "{}", error());
            assert_eq!(qb_ext_chat_more(h), -1);
        }
        assert_eq!(text_of(qb_ext_chat_services()).lines().collect::<Vec<_>>()[..3], ["anthropic", "openai", "gemini"]);
    }

    #[test]
    fn chat_more_blocks_without_spinning() {
        let base = chat::testserver::start(chat::Api::OpenAi, "one two three", std::time::Duration::from_millis(200), 1);
        let h = new_chat("ollama:m");
        assert_eq!(chat_set(h, "base_url", &base), 0);
        let t = std::time::Instant::now();
        unsafe { assert_eq!(qb_ext_chat_start(h, b"hi".as_ptr(), 2), 0, "{}", error()) };
        // the start returns before the answer: it does no network work itself
        assert!(t.elapsed() < std::time::Duration::from_millis(150), "{:?}", t.elapsed());
        let mut calls = Vec::new();
        let mut text = String::new();
        loop {
            let r = qb_ext_chat_more(h);
            calls.push(r);
            if r != 1 {
                break;
            }
            text += &text_of(qb_ext_chat_piece(h));
        }
        // every call waited for a piece instead of coming back empty-handed;
        // thread CPU time cannot be read portably, so the count is the check
        assert_eq!(calls, [1, 1, 1, 0]);
        assert_eq!(text, "one two three");
        assert!(t.elapsed() >= std::time::Duration::from_millis(400), "{:?}", t.elapsed());
        assert_eq!(qb_ext_chat_free(h), 0);
    }

    #[test]
    fn chat_spec_parsing() {
        let h = new_chat("anthropic");
        assert_eq!(text_of(qb_ext_chat_info(h)), "anthropic claude-opus-5-5");
        let o = new_chat("ollama:llama3.2:3b");
        assert_eq!(text_of(qb_ext_chat_info(o)), "ollama llama3.2:3b");
        assert_eq!(new_chat("nope"), -1);
        assert!(error().starts_with("unknown chat service \"nope\"; known: anthropic, openai, gemini"), "{}", error());
        assert_eq!(new_chat("openai"), -1);
        assert!(error().contains("model is required for openai"), "{}", error());
        assert_eq!(new_chat("openai:"), -1);
        assert_eq!(chat_set(h, "colour", "red"), -1);
        assert!(text_of(qb_ext_chat_error(h)).contains("unknown chat setting"));
        assert_eq!(chat_set(h, "max_tokens", "100"), 0);
        assert_eq!(text_of(qb_ext_chat_error(h)), "");
        assert_eq!(unsafe { qb_ext_chat_new(std::ptr::null(), 0) }, -1);
        assert_eq!(qb_ext_chat_info(0), -1);
        assert_eq!(qb_ext_chat_free(h), 0);
        assert_eq!(qb_ext_chat_free(o), 0);
    }

    #[test]
    fn info_never_shows_the_key() {
        let h = new_chat("anthropic");
        assert_eq!(chat_set(h, "key", "sk-secret-123"), 0);
        let info = text_of(qb_ext_chat_info(h));
        assert_eq!(info, "anthropic claude-opus-5-5");
        // a model name that happens to hold the key still does not show it
        assert_eq!(chat_set(h, "model", "m-sk-secret-123"), 0);
        assert_eq!(text_of(qb_ext_chat_info(h)), "anthropic m-***");
        // nor does a failed question, a bad setting or the history
        assert_eq!(chat_set(h, "base_url", "http://127.0.0.1:1"), 0);
        assert_eq!(chat_set(h, "timeout", "2"), 0);
        unsafe { assert_eq!(qb_ext_chat_ask(h, b"sk-secret-123".as_ptr(), 13), -1) };
        assert!(!error().contains("sk-secret-123"), "{}", error());
        assert!(!text_of(qb_ext_chat_error(h)).contains("sk-secret-123"));
        assert!(!text_of(qb_ext_chat_history(h)).contains("sk-secret"));
        assert_eq!(qb_ext_chat_free(h), 0);
    }

    #[test]
    fn hub_download_through_the_c_abi() {
        let _g = hub::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let resolve = |s: &str| text_of(unsafe { qb_ext_hub_resolve(s.as_ptr(), s.len() as i64) });
        assert_eq!(resolve("QWEN-0.5B"), hub::alias("qwen-0.5b").unwrap());
        assert_eq!(resolve("hf:o/r/x.gguf"), "hf:o/r/x.gguf");
        let list = text_of(qb_ext_hub_aliases());
        assert_eq!(list.lines().count(), hub::aliases().len());
        assert!(list.lines().all(|l| l.contains(" - ")), "{list}");
        let bad = "hf:onlyowner";
        assert_eq!(unsafe { qb_ext_hub_start(bad.as_ptr(), bad.len() as i64) }, -1);

        let (url, rx) = http::testserver::start_scripted(vec![(200, "application/octet-stream".into(), vec![b"model!".to_vec()], false)]);
        let dir = hub::test_env(&url, "ffi");
        let r = "hf:o/r/m.gguf";
        let start = || unsafe { qb_ext_hub_start(r.as_ptr(), r.len() as i64) };
        let wait = || {
            let t0 = std::time::Instant::now();
            loop {
                let p = qb_ext_hub_progress();
                if p == 1.0 || p == -1.0 || t0.elapsed() > std::time::Duration::from_secs(10) {
                    return p;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        assert_eq!(start(), 0);
        assert_eq!(wait(), 1.0, "{}", error());
        assert_eq!(qb_ext_hub_total(), 6);
        let path = text_of(qb_ext_hub_path());
        assert_eq!(std::fs::read(&path).unwrap(), b"model!");
        assert!(rx.recv().is_ok());
        // already in the cache: done at once, no request
        assert_eq!(start(), 0);
        assert_eq!(qb_ext_hub_progress(), 1.0);
        assert_eq!(text_of(qb_ext_hub_path()), path);
        assert!(rx.try_recv().is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
