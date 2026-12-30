//! `rt` builtins (table: `qb_ir::builtins`), called by the VM through [`Host`].

use qb_runtime::error::code;
use super::{cvt, e, Stop, R, V};
use qb_ir::Ty;
use std::collections::HashMap;
use qb_runtime::mem::MemLock;
use qb_runtime::numfmt;
use std::io::{Read, Write};

/// Sequential text input (INPUT #, LINE INPUT #, stdin).
#[derive(Default)]
pub(crate) struct Reader {
    rbuf: Vec<u8>,
    rpos: usize,
    eof: bool,
}

/// What the builtins need from the executor that runs them (the reference
/// interpreter or the typed VM).
pub(crate) trait Host<'a> {
    fn rt(&mut self) -> &mut RtState<'a>;
    fn err(&self) -> i32;
    /// ERL: last numeric line label executed before the error
    fn erl(&self) -> u32;
    /// _ERRORLINE: source line of the error
    fn errline(&self) -> u32;
    /// _INCLERRORLINE, _INCLERRORFILE$: line and file of the error inside an `$INCLUDE` file
    /// (0 and "" in the main module)
    fn inclerr(&self) -> (u32, Vec<u8>);
    /// LASTLINE builtin: a numeric line label was passed
    fn set_last_line(&mut self, n: u32);
    /// TRYPUSH: the body of TRY statement `id` begins; the current ON ERROR handler is kept.
    fn try_enter(&mut self, _id: u32) {}
    /// TRYPOP: the innermost TRY body of this procedure is left; its kept handler is back.
    fn try_leave(&mut self) {}
    /// The error being handled was caught by the innermost TRY body: the RESUME NEXT that
    /// follows leaves what was called from the body.
    fn try_catch(&mut self) {}
    /// ENDCODE: exit code of the END statement that follows.
    fn set_end_code(&mut self, _code: i32) {}
    /// `len` bytes of memory at the address `p` (GET/PUT, _MEM, TCP buffers).
    fn bytes(&mut self, p: u64, len: usize) -> R<&mut [u8]>;
    /// (address of the first element, total bytes) of the array whose descriptor `p` references.
    fn array_extent(&mut self, p: u64) -> R<(u64, u64)>;
    /// Bounds of that array (empty: not dimensioned) and whether it is static.
    fn array_dims(&mut self, p: u64) -> R<(Vec<(i64, i64)>, bool)>;
    /// REDIM of that array to `dims` (values cleared).
    fn array_redim(&mut self, p: u64, dims: Vec<(i64, i64)>) -> R<()>;
    /// Value of the string variable whose storage is at `p`.
    fn load_str(&mut self, p: u64) -> R<Vec<u8>>;
    /// Address of the characters of the string variable at `p` (`_OFFSET(s$)`),
    /// valid until the variable is assigned again; 0 for "".
    fn str_data(&mut self, p: u64) -> R<u64>;
    /// The lock of the `_MEM` blocks over the variable or array element at `p`, which ends
    /// with its storage; None when `p` is not the address of one.
    fn var_lock(&mut self, p: u64) -> Option<*mut MemLock>;
    /// The lock of the `_MEM` blocks over the characters of the string variable at `p`, which
    /// ends when it is assigned again; None for "".
    fn str_lock(&mut self, p: u64) -> R<Option<*mut MemLock>>;
    /// Assigns the string variable whose storage is at `p` (runs `str_store_hook`).
    fn store_str(&mut self, p: u64, s: &[u8]) -> R<()>;
}

/// Bookkeeping every executor runs before a string is stored into memory at
/// `p`: a plain assignment breaks a FIELD link, and a string whose descriptor
/// was exposed with VARPTR/SADD gets its length updated in DBLOCK.
pub(crate) fn str_store_hook(rt: &mut RtState<'_>, p: u64, len: usize) {
    if !rt.field_vars.is_empty() && !rt.field_store {
        rt.field_vars.retain(|f| f.0 != p);
    }
    if let Some(&d) = rt.cmem_strs.get(&p) {
        let l = (len as u16).to_le_bytes();
        rt.cmem[DBLOCK + d..DBLOCK + d + 2].copy_from_slice(&l);
    }
}

/// Byte offset of the DBLOCK segment (0x1000) in conventional memory.
pub(crate) const DBLOCK: usize = 0x1000 * 16;
/// First DBLOCK offset handed out for SADD/VARPTR data (the start stays free, so no
/// program address is 0).
pub(crate) const CMEM_FIRST: usize = 16;

pub(crate) struct RtState<'a> {
    out: &'a mut dyn Write,
    /// stdout is a terminal: PRINT text is flushed at once (into a file or a
    /// pipe it goes out in blocks, see [`RtState::flush`]).
    out_tty: bool,
    /// `out` may hold text not yet flushed.
    out_dirty: bool,
    /// When `out` was last flushed (ms), so that redirected output reaches its file while
    /// the program runs and is not lost when it is stopped with Ctrl+C.
    out_flushed_at: i64,
    /// `out` is the process stdout on a terminal: text goes out as UTF-8 (see
    /// [`qb_runtime::console::keys::terminal_text`]); `tty_carry` holds a character's first bytes.
    tty_text: bool,
    tty_carry: Vec<u8>,
    col: usize,
    pub(crate) rnd: qb_runtime::rnd::RndState,
    pub(crate) using: Option<super::using::Using>,
    stdin: Reader,
    /// the stdin line the console INPUT statement being run takes its values
    /// from (read by its first item; INPUTPROMPT starts a new statement)
    input_line: Option<Reader>,
    /// prompt of the console INPUT statement being run (printed again after
    /// "Redo from start")
    input_prompt: Vec<u8>,
    /// storage types of its variables ("i16 f64 str"; QIR of older compilers
    /// has none: the answer is then not checked)
    input_types: Option<Vec<Vec<u8>>>,
    /// conventional memory (VARPTR/SADD/PEEK/POKE)
    pub(crate) cmem: Vec<u8>,
    pub(crate) cmem_next: usize,
    /// string variable address -> DBLOCK offset of its descriptor
    pub(crate) cmem_strs: HashMap<u64, usize>,
    /// DEF SEG base (bytes); None = DBLOCK
    pub(crate) def_seg: Option<usize>,
    /// set while LSETVAR/GETFIELD store into FIELD variables
    pub(crate) field_store: bool,
    /// RANDOM record length per open file number (FIELD buffers)
    pub(crate) reclen: HashMap<i32, usize>,
    /// FIELD buffer per file number and the variables linked to it (address, offset, size)
    pub(crate) field_buf: HashMap<i32, Vec<u8>>,
    pub(crate) field_vars: Vec<(u64, i32, usize, usize)>,
    /// FIELD statement in progress: (file number, bytes used)
    pub(crate) field_cur: (i32, usize),
    /// TCP/IP handles
    pub(crate) net: super::netx::Net,
    /// LPRINT's page (sent when full, on CHR$(12) and when the program ends)
    pub(crate) lprint: super::lprint::Lprint,
    pub(crate) net_pending_error: i32,
    /// keyboard and mouse (INKEY$, _KEYHIT, _MOUSEINPUT, ...)
    pub(crate) input: super::input::Input,
    /// _LIMIT: time of the previous frame
    pub(crate) limit_last: Option<f64>,
    /// empty keyboard polls (INKEY$, _KEYHIT) in the millisecond `idle_ms` (see `idle_poll`)
    pub(crate) idle_polls: u32,
    pub(crate) idle_ms: i64,
    /// VARPTR$ value slots in DBLOCK (offset, next slot)
    pub(crate) varptr_slots: usize,
    pub(crate) varptr_next: usize,
    /// SADD character areas in DBLOCK: string variable -> (offset, capacity)
    pub(crate) cmem_sdata: HashMap<u64, (usize, usize)>,
    /// CALL ABSOLUTE argument offsets being collected (ABSARG.*)
    pub(crate) abs_args: Vec<u16>,
    /// a key INT 16h function 1 looked at and left for the next read
    pub(crate) bios_key: Option<u16>,
    /// `cmem_next` before the first argument of the CALL ABSOLUTE being collected
    pub(crate) abs_mark: Option<usize>,
    /// error of the last numeric READ, raised by READCHK after the store
    pub(crate) read_err: i32,
    /// screen pages and images (SCREEN, graphics, `_NEWIMAGE`, ...)
    pub(crate) display: super::display::Display,
    /// `$CONSOLE` / `$CONSOLE:ONLY`
    pub(crate) console_on: bool,
    pub(crate) console_only: bool,
    /// qb-audio started (snd_init)
    pub(crate) snd_started: bool,
    /// browser runner (qb-web): INPUT prompts and the consumed stdin text are
    /// drawn on the screen page, as if typed; `_DELAY`, `_LIMIT` and `SLEEP n`
    /// show the frame drawn so far, and `SLEEP n` waits
    pub(crate) web: bool,
    /// GUI program with a window (rt/window.rs): PRINT draws on the screen page,
    /// INPUT reads typed keys (drawn as typed), SLEEP waits for a key
    pub(crate) window: bool,
    /// browser runner: ticks of the last frame shown while polling input
    pub(crate) web_frame_at: i64,
    /// pointer shape of the last `_MOUSESHOW` (`qb_runtime::window::cursor`)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) mouse_cursor: i32,
    /// browser runner: stdin bytes before this offset were typed (and drawn) live
    pub(crate) web_typed_end: usize,
    /// OUT/INP/WAIT ports, BLOAD/BSAVE, VARPTR mirrors, RUN/CLEAR/CHAIN requests
    pub(crate) dos: super::dosx::Dos,
}

impl<'a> RtState<'a> {
    /// DBLOCK is in use up to `end`, for as long as the program runs. Between the arguments
    /// of a CALL ABSOLUTE the space given back after the call starts there: the
    /// characters of `SADD(s$)` went with the argument slots before them.
    pub(crate) fn cmem_taken(&mut self, end: usize) {
        self.cmem_next = end;
        if self.abs_mark.is_some() {
            self.abs_mark = Some(end);
        }
    }

    pub(crate) fn new(out: &'a mut dyn Write) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let out_tty = std::io::IsTerminal::is_terminal(&std::io::stdout());
        #[cfg(target_arch = "wasm32")]
        let out_tty = false;
        let tty_text = out_tty && STDOUT_TEXT.load(std::sync::atomic::Ordering::Relaxed);
        RtState { out, out_tty, out_dirty: false, out_flushed_at: 0, tty_text, tty_carry: Vec::new(), col: 1, rnd: Default::default(), using: None, stdin: Reader::default(),
            input_line: None,
            input_prompt: Vec::new(),
            input_types: None,
            // 1 MB + 64 KB of conventional memory (SS:SP of CALL ABSOLUTE is FFFF:FFFE)
            cmem: vec![0; 0x110000],
            cmem_next: CMEM_FIRST,
            cmem_strs: HashMap::new(),
            def_seg: None,
            field_store: false,
            reclen: HashMap::new(),
            field_buf: HashMap::new(),
            field_vars: Vec::new(),
            field_cur: (0, 0),
            net: super::netx::Net::default(),
            lprint: super::lprint::Lprint::default(),
            net_pending_error: 0,
            snd_started: false,
            read_err: 0,
            cmem_sdata: HashMap::new(),
            abs_args: Vec::new(),
            bios_key: None,
            abs_mark: None,
            input: super::input::Input::default(),
            limit_last: None,
            idle_polls: 0,
            idle_ms: 0,
            varptr_slots: 0,
            varptr_next: 0,
            display: super::display::Display::default(),
            console_on: false,
            console_only: false,
            web: false,
            window: false,
            web_frame_at: 0,
            mouse_cursor: 1,
            web_typed_end: 0,
            dos: Default::default(),
        }
    }
    /// PRINT and INPUT happen on the screen page (browser runner or window).
    pub(crate) fn screen_console(&self) -> bool {
        self.web || self.window
    }
    /// Text INPUT reads instead of the process stdin (browser runner).
    pub(crate) fn set_stdin(&mut self, b: &[u8]) {
        self.stdin = Reader { rbuf: b.to_vec(), rpos: 0, eof: true };
    }
    /// Sends what PRINT wrote: before the program waits (INPUT, INKEY$, SLEEP),
    /// starts another program (SHELL, RUN, CHAIN), reports an error on stderr,
    /// and at the end, so that stdout keeps its order with them.
    pub(crate) fn flush(&mut self) {
        if !self.tty_carry.is_empty() {
            let t = qb_runtime::console::keys::terminal_text_end(&mut self.tty_carry);
            let _ = self.out.write_all(&t);
            self.out_dirty = true;
        }
        if self.out_dirty {
            let _ = self.out.flush();
            self.out_dirty = false;
            self.out_flushed_at = qb_runtime::systime::ticks();
        }
        // console text in the system runtime's stdio buffer (`_DEST _CONSOLE` of a window program) is newer
        qb_runtime::console::stdio::flush_pending();
    }
    /// Standard output now goes elsewhere (`_STDERR`): whether it is a terminal is asked again.
    pub(crate) fn stdout_changed(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.out_tty = std::io::IsTerminal::is_terminal(&std::io::stdout());
        }
        self.tty_text = self.out_tty && STDOUT_TEXT.load(std::sync::atomic::Ordering::Relaxed);
    }
    /// Console output, or file output through qb-runtime (SCRN: falls back to the console).
    pub(crate) fn write(&mut self, ch: i32, b: &[u8]) -> R<()> {
        if ch == super::lprint::CHANNEL {
            self.lprint.write(b);
            return Ok(());
        }
        if ch != 0 && super::files::print(ch, b, false, false)? {
            return Ok(());
        }
        // console text the system runtime's stdio buffer holds came after what `out` holds: both go
        // out first, in that order
        if qb_runtime::console::stdio::pending() {
            self.flush();
        }
        if self.tty_text {
            let t = qb_runtime::console::keys::terminal_text(&mut self.tty_carry, b);
            let _ = self.out.write_all(&t);
        } else {
            let _ = self.out.write_all(b);
        }
        if self.out_tty {
            let _ = self.out.flush();
        } else {
            self.out_dirty = true;
            // into a file or pipe: in blocks, and at least every quarter second
            let now = qb_runtime::systime::ticks();
            if now - self.out_flushed_at >= 250 {
                self.flush();
            }
        }
        // CR returns to column 1 like LF (a line redrawn in place)
        let line = match b.iter().rposition(|c| matches!(c, b'\n' | b'\r')) {
            Some(end) => {
                self.col = 1;
                &b[end + 1..]
            }
            None => b,
        };
        self.col += qb_runtime::console::utf8::cells(line);
        Ok(())
    }
    fn nl(&mut self, ch: i32) -> R<()> {
        if ch == super::lprint::CHANNEL {
            self.lprint.newline();
            return Ok(());
        }
        if ch != 0 && super::files::print(ch, b"", false, true)? {
            return Ok(());
        }
        self.write(0, b"\n")
    }
}

/// True when PRINT to the screen must draw on a page instead of writing stdout.
pub(crate) fn screen_out(vm: &mut dyn Host<'_>) -> bool {
    let rt = vm.rt();
    if !rt.display.started {
        // PRINT alone starts the screen only in a `$CONSOLE` program (its window page);
        // without the meta (hand-written QIR, no window here) it stays on stdout
        if rt.console_only || !rt.console_on {
            return false;
        }
        let cmem = rt.cmem.as_mut_ptr();
        let (on, only) = (rt.console_on, rt.console_only);
        rt.display.start(cmem, on, only);
    }
    rt.display.write_is_screen()
}

pub(crate) fn val(s: &[u8]) -> f64 {
    qb_runtime::val::val_f64(s).unwrap_or(0.0)
}

fn str_num(t: Ty, v: &V) -> Vec<u8> {
    match t {
        Ty::U64 => numfmt::str_u64(v.i() as u64),
        Ty::F32 => numfmt::str_f32(v.f() as f32),
        Ty::F64 => numfmt::str_f64(v.f()),
        Ty::F80 => numfmt::str_f80(v.x().to_bytes()),
        _ => numfmt::str_i64(v.i()),
    }
}

/// Argument of SPC / TAB: past the line width QB takes it MOD the width
/// (stdout: 80 columns, as PRINTZONE); a file has no width: at most 32767
/// (QBasic's INTEGER argument). Negative = 0.
pub(crate) fn print_count(ch: i32, n: i64) -> usize {
    let n = n.max(0);
    let n = if ch != 0 {
        n.min(32767)
    } else if n > 80 {
        n % 80
    } else {
        n
    };
    n as usize
}

pub(crate) fn suffix_ty(name: &str) -> Ty {
    name.rsplit('.').next().and_then(Ty::from_name).unwrap_or(Ty::I64)
}

fn count(v: &V) -> R<usize> {
    usize::try_from(v.i()).or_else(|_| e(code::ILLEGAL_FUNCTION_CALL))
}

/// `n` copies of byte `c` (SPACE$, STRING$): error 14 (out of string space) past the
/// longest string or when the system has not the room, instead of ending the process.
fn repeat(c: u8, n: usize) -> R<Vec<u8>> {
    if n > crate::vm::MAX_STR {
        return e(code::OUT_OF_STRING_SPACE);
    }
    let mut v = Vec::new();
    v.try_reserve_exact(n).or_else(|_| e(code::OUT_OF_STRING_SPACE))?;
    v.resize(n, c);
    Ok(v)
}

fn float1(a: &V, f: impl Fn(f64) -> f64) -> V {
    V::F(f(a.f()))
}

fn mid(s: &[u8], start: i64, len: Option<i64>) -> Vec<u8> {
    let (a, b) = mid_range(s.len(), start, len);
    s[a..b].to_vec()
}

/// Byte range of `MID$(s, start[, l])` exactly as `qb_func_mid` (no errors:
/// start < 1 shortens the length, out-of-range parts are empty).
pub(crate) fn mid_range(len: usize, start: i64, l: Option<i64>) -> (usize, usize) {
    let len64 = len as i64;
    let mut start = start;
    let l = match l {
        Some(mut l) => {
            if start < 1 {
                l = l - 1 + start;
                start = 1;
            }
            if l >= 1 && start <= len64 {
                if start + l > len64 {
                    l = len64 - start + 1;
                }
                l
            } else {
                start = 1;
                0
            }
        }
        None => {
            if start < 1 {
                start = 1;
            }
            let l = len64 - start + 1;
            if l < 1 {
                start = 1;
                0
            } else {
                l
            }
        }
    };
    let a = (start - 1) as usize;
    (a, a + l as usize)
}

fn midset(t: &[u8], start: i64, len: Option<i64>, r: &[u8]) -> R<Vec<u8>> {
    let mut out = Vec::new();
    midset_into(t, start, len, r, &mut out).map_err(Stop::Err)?;
    Ok(out)
}

/// `MID$(t, start[, len]) = r`: the new string into `dst`, reusing its buffer.
pub(crate) fn midset_into(t: &[u8], start: i64, len: Option<i64>, r: &[u8], dst: &mut Vec<u8>) -> Result<(), i32> {
    if start < 1 || start as usize > t.len() {
        return Err(code::ILLEGAL_FUNCTION_CALL);
    }
    let st = (start - 1) as usize;
    let mut n = r.len().min(t.len() - st);
    if let Some(l) = len {
        if l < 0 {
            return Err(code::ILLEGAL_FUNCTION_CALL);
        }
        n = n.min(l as usize);
    }
    dst.clear();
    dst.extend_from_slice(t);
    dst[st..st + n].copy_from_slice(&r[..n]);
    Ok(())
}

fn trim_l(s: &[u8]) -> Vec<u8> {
    let i = s.iter().position(|c| *c != b' ').unwrap_or(s.len());
    s[i..].to_vec()
}

fn trim_r(s: &[u8]) -> Vec<u8> {
    s[..trimmed_end(s)].to_vec()
}

/// Length of `s` without its trailing spaces. Fixed-length strings end in long runs of
/// them (RTRIM$ of a 256-byte field): eight bytes a step over the run, then byte by byte.
fn trimmed_end(s: &[u8]) -> usize {
    const SPACES: u64 = u64::from_ne_bytes([b' '; 8]);
    let word = |k: usize| u64::from_ne_bytes(s[k..k + 8].try_into().unwrap());
    let mut end = s.len();
    while end >= 32 && (word(end - 32) ^ SPACES) | (word(end - 24) ^ SPACES) | (word(end - 16) ^ SPACES) | (word(end - 8) ^ SPACES) == 0 {
        end -= 32;
    }
    while end >= 8 && word(end - 8) == SPACES {
        end -= 8;
    }
    s[..end].iter().rposition(|c| *c != b' ').map_or(0, |p| p + 1)
}

fn fixed<const N: usize>(s: &[u8]) -> R<[u8; N]> {
    match s.get(..N).and_then(|b| b.try_into().ok()) {
        Some(b) => Ok(b),
        None => e(code::ILLEGAL_FUNCTION_CALL),
    }
}

fn write_num(t: Ty, v: &V) -> Vec<u8> {
    let s = str_num(t, v);
    if s.first() == Some(&b' ') {
        s[1..].to_vec()
    } else {
        s
    }
}

/// Builtins without runtime state. The VM resolves them once per program and
/// runs them through [`pure_call`], without the name dispatch of [`call`] (a chain
/// of string matches) or the argument vector: string-heavy programs, the compiler
/// above all, call them constantly.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pure {
    UCase,
    LCase,
    LTrim,
    RTrim,
    Trim,
    StrNum(Ty),
    Space,
    MkI,
    MkL,
    Cvi,
    Cvl,
    Val,
    ValF80,
    /// one-argument numeric function of `call_main` (SQR, SIN, INT.f64, ...)
    Num(NumFn),
}

/// The numeric builtins of [`Pure::Num`]: hot in loops, so they skip the
/// argument vector and the modules' name dispatch like the string builtins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NumFn {
    AbsI,
    AbsF,
    SgnI,
    SgnF,
    IntF32,
    IntF64,
    Fix,
    Sqr,
    Sin,
    Cos,
    Tan,
    Atn,
    Log,
    ExpS,
    Exp,
}

/// The [`Pure`] builtin `name` stands for, if any (same names and results as [`call`]).
pub(crate) fn pure(name: &str) -> Option<Pure> {
    Some(match name {
        "UCASE$" => Pure::UCase,
        "LCASE$" => Pure::LCase,
        "LTRIM$" => Pure::LTrim,
        "RTRIM$" => Pure::RTrim,
        "_TRIM$" => Pure::Trim,
        n if n.starts_with("STR$.") => Pure::StrNum(suffix_ty(n)),
        "SPACE$" => Pure::Space,
        "MKI$" => Pure::MkI,
        "MKL$" => Pure::MkL,
        "CVI" => Pure::Cvi,
        "CVL" => Pure::Cvl,
        "VAL" => Pure::Val,
        "VAL.f80" => Pure::ValF80,
        "ABS.f32" | "ABS.f64" => Pure::Num(NumFn::AbsF),
        "ABS.i64" => Pure::Num(NumFn::AbsI),
        "SGN.i64" => Pure::Num(NumFn::SgnI),
        "SGN.f64" => Pure::Num(NumFn::SgnF),
        "INT.f32" => Pure::Num(NumFn::IntF32),
        "INT.f64" => Pure::Num(NumFn::IntF64),
        "FIX.f32" | "FIX.f64" => Pure::Num(NumFn::Fix),
        "SQR" => Pure::Num(NumFn::Sqr),
        "SIN" => Pure::Num(NumFn::Sin),
        "COS" => Pure::Num(NumFn::Cos),
        "TAN" => Pure::Num(NumFn::Tan),
        "ATN" => Pure::Num(NumFn::Atn),
        "LOG" => Pure::Num(NumFn::Log),
        "EXP.s" => Pure::Num(NumFn::ExpS),
        "EXP" => Pure::Num(NumFn::Exp),
        _ => return None,
    })
}

/// The part of `s` that a string [`Pure`] builtin of one string argument keeps
/// (UCASE$ / LCASE$ keep all of it, the TRIMs cut spaces), `None` for the others.
fn pure_str_range(p: Pure, s: &[u8]) -> Option<(usize, usize)> {
    let left = |s: &[u8], end: usize| s[..end].iter().position(|c| *c != b' ').unwrap_or(end);
    let right = trimmed_end;
    Some(match p {
        Pure::UCase | Pure::LCase => (0, s.len()),
        Pure::LTrim => (left(s, s.len()), s.len()),
        Pure::RTrim => (0, right(s)),
        Pure::Trim => {
            let r = right(s);
            (left(s, r), r)
        }
        _ => return None,
    })
}

fn pure_str_case(p: Pure, v: &mut [u8]) {
    match p {
        Pure::UCase => v.make_ascii_uppercase(),
        Pure::LCase => v.make_ascii_lowercase(),
        _ => {}
    }
}

/// UCASE$, LCASE$, LTRIM$, RTRIM$, _TRIM$ of `s` into `dst`, reusing its buffer (the
/// result `pure_call` gives); false (nothing written) for the other builtins.
pub(crate) fn pure_str_into(p: Pure, s: &[u8], dst: &mut Vec<u8>) -> bool {
    let Some((a, b)) = pure_str_range(p, s) else { return false };
    dst.clear();
    dst.extend_from_slice(&s[a..b]);
    pure_str_case(p, dst);
    true
}

/// STR$ of an integer `v`, SPACE$, MKI$ or MKL$ into `dst`, reusing its buffer; false
/// (nothing written) for the other builtins and for floating-point STR$.
pub(crate) fn pure_num_into(p: Pure, v: &V, dst: &mut Vec<u8>) -> bool {
    match p {
        Pure::StrNum(Ty::U64) => numfmt::str_u64_into(v.i() as u64, dst),
        Pure::StrNum(Ty::F32 | Ty::F64 | Ty::F80) => return false,
        Pure::StrNum(_) => numfmt::str_i64_into(v.i(), dst),
        Pure::MkI => {
            dst.clear();
            dst.extend_from_slice(&(v.i() as i16).to_le_bytes());
        }
        Pure::MkL => {
            dst.clear();
            dst.extend_from_slice(&(v.i() as i32).to_le_bytes());
        }
        // SPACE$ of a short length; a long or bad one goes the general way, with its errors
        Pure::Space => match count(v) {
            Ok(n) if n <= 1 << 16 => {
                dst.clear();
                dst.resize(n, b' ');
            }
            _ => return false,
        },
        _ => return false,
    }
    true
}

/// As [`pure_str_into`], the argument being `v` itself.
pub(crate) fn pure_str_in_place(p: Pure, v: &mut Vec<u8>) -> bool {
    let Some((a, b)) = pure_str_range(p, v) else { return false };
    v.truncate(b);
    v.drain(..a);
    pure_str_case(p, v);
    true
}

/// Runs the [`Pure`] builtin `p`; `s` is its string argument (or empty), `v` its
/// other argument.
pub(crate) fn pure_call(p: Pure, s: &[u8], v: &V) -> R<V> {
    Ok(match p {
        Pure::UCase => V::S(s.to_ascii_uppercase()),
        Pure::LCase => V::S(s.to_ascii_lowercase()),
        Pure::LTrim => V::S(trim_l(s)),
        Pure::RTrim => V::S(trim_r(s)),
        Pure::Trim => V::S(trim_l(&trim_r(s))),
        Pure::StrNum(t) => V::S(str_num(t, v)),
        Pure::Space => V::S(repeat(b' ', count(v)?)?),
        Pure::MkI => V::S((v.i() as i16).to_le_bytes().to_vec()),
        Pure::MkL => V::S((v.i() as i32).to_le_bytes().to_vec()),
        Pure::Cvi => V::I(i16::from_le_bytes(fixed(s)?).into()),
        Pure::Cvl => V::I(i32::from_le_bytes(fixed(s)?).into()),
        Pure::Val => V::F(val(s)),
        Pure::ValF80 => V::X(qb_float80::F80::from_bytes(qb_runtime::val::val(s).map_err(Stop::Err)?)),
        Pure::Num(n) => num_call(n, v)?,
    })
}

/// [`NumFn`] `n` (DOUBLE to DOUBLE) for native code: the value or the error.
pub(crate) fn num_f64(n: NumFn, x: f64) -> Result<f64, i32> {
    num_call(n, &V::F(x)).map(|v| v.f()).map_err(|Stop::Err(c)| c)
}

/// [`NumFn`] `n` of `v`: the same results and errors as its case in `call_main`.
fn num_call(n: NumFn, v: &V) -> R<V> {
    let x = v.f();
    Ok(match n {
        NumFn::AbsI => V::I(v.i().wrapping_abs()),
        NumFn::AbsF => V::F(x.abs()),
        NumFn::SgnI => V::I(v.i().signum()),
        NumFn::SgnF => V::I(if x > 0.0 { 1 } else if x < 0.0 { -1 } else { 0 }),
        NumFn::IntF32 => V::F(f64::from((x as f32).floor())),
        NumFn::IntF64 => V::F(x.floor()),
        NumFn::Fix => V::F(x.trunc()),
        NumFn::Sqr if x < 0.0 => return Err(Stop::Err(code::ILLEGAL_FUNCTION_CALL)),
        NumFn::Sqr => V::F(x.sqrt()),
        NumFn::Sin => V::F(x.sin()),
        NumFn::Cos => V::F(x.cos()),
        NumFn::Tan => V::F(x.tan()),
        NumFn::Atn => V::F(x.atan()),
        NumFn::Log if x <= 0.0 => return Err(Stop::Err(code::ILLEGAL_FUNCTION_CALL)),
        NumFn::Log => V::F(x.ln()),
        NumFn::ExpS => V::F(qb_runtime::mathfn::exp_single(x).map_err(Stop::Err)?),
        NumFn::Exp => {
            let r = x.exp();
            if r.is_infinite() {
                return Err(Stop::Err(code::OVERFLOW));
            }
            V::F(r)
        }
    })
}

/// Builtins that only the [`call_main`] part of [`call`] knows (no module of
/// `rt` handles them, whatever the arguments): the VM resolves them once when
/// it loads the program ([`route`]) and calls [`call_direct`], which goes past
/// every module's name dispatch. `rt_names_are_not_handled_by_modules` checks
/// the list against the modules' sources.
const DIRECT: &[&str] = &[
    "PRINTS", "PRINTZONE", "PRINTNL", "PRINTTAB", "PRINTSPC", "PRINTN.i64", "PRINTN.u64", "PRINTN.f32", "PRINTN.f64",
    "PRINTN.f80", "MID$", "LEFT$", "RIGHT$", "INSTR", "CHR$", "ASC", "STRING$", "HEX$", "OCT$", "LEN", "RND", "RND.n",
    "TIMER", "TIMER.n", "INPUTPROMPT", "INPUTPROMPT.t",
];

/// How the VM calls builtin `name`: `true` = through [`call_direct`].
pub(crate) fn route(name: &str) -> bool {
    DIRECT.contains(&name)
}

/// Arguments of a builtin call: most builtins take a few, which then need no allocation.
pub(crate) type Args = smallvec::SmallVec<[V; 8]>;

/// [`call`] of a builtin in [`DIRECT`]: the same result without the modules' name dispatch.
pub(crate) fn call_direct<'a>(vm: &mut dyn Host<'a>, name: &'static str, id: super::ids::Id, a: Args) -> R<Option<V>> {
    flush_triangles(name);
    if let Some(r) = print_on_screen(vm, name, id, &a) {
        return r;
    }
    call_main_id(vm, name, id, &a)
}

/// Draws the 3D `_MAPTRIANGLE`s queued for the GPU before builtin `name`
/// runs, unless it cannot see or change an image: another `_MAPTRIANGLE`, or
/// a function of its arguments only (math, strings, RND, TIMER). So a program
/// that only computes between its triangles gets them drawn in one batch.
#[inline]
fn flush_triangles(name: &str) {
    if qb_runtime::maptri3d::pending()
        && !matches!(name, "sub__maptriangle" | "RND" | "RND.n" | "TIMER" | "TIMER.n" | "MID$" | "LEFT$" | "RIGHT$" | "INSTR" | "CHR$" | "ASC" | "STRING$" | "HEX$" | "OCT$" | "LEN")
        && pure(name).is_none()
    {
        qb_runtime::maptri3d::flush();
    }
}

/// Whether builtin `id` is one of the PRINT statements (its output depends on
/// where output goes, see [`print_on_screen`]).
fn is_print(id: super::ids::Id) -> bool {
    use super::ids::*;
    matches!(id, PRINTS | PRINTZONE | PRINTNL | PRINTTAB | PRINTSPC | PRINTN_I64 | PRINTN_U64 | PRINTN_F32 | PRINTN_F64 | PRINTN_F80)
}

/// PRINT to the console while a screen page is the destination: drawn on it.
/// By number only: PRINT is the hottest builtin, and its screen form reaches the
/// display's case for it without a name lookup.
fn print_on_screen<'a>(vm: &mut dyn Host<'a>, name: &str, id: super::ids::Id, a: &[V]) -> Option<R<Option<V>>> {
    use super::display::call_id;
    use super::ids::*;
    if !is_print(id) || a.first().is_none_or(|c| c.i() != 0) || !screen_out(vm) {
        return None;
    }
    match id {
        PRINTS => call_id(vm, "SCREENPRINT", SCREENPRINT, &a[1..]),
        PRINTZONE => call_id(vm, "SCREENZONE", SCREENZONE, &[]),
        PRINTNL => call_id(vm, "SCREENNL", SCREENNL, &[]),
        PRINTTAB => call_id(vm, "SCREENTAB", SCREENTAB, &a[1..]),
        PRINTSPC => call_id(vm, "SCREENSPC", SCREENSPC, &a[1..]),
        _ => {
            let mut b = str_num(suffix_ty(name), &a[1]);
            b.push(b' ');
            call_id(vm, "SCREENPRINT", SCREENPRINT, &[V::S(b)])
        }
    }
}

pub(crate) fn call<'a>(vm: &mut dyn Host<'a>, name: &'static str, a: Vec<V>) -> R<Option<V>> {
    call_from(vm, name, super::ids::of(name), a.into(), &mut 0)
}

/// Stage of [`call_from`] after the modules: `call_main` and the cases before it.
const STAGE_MAIN: u8 = 9;

/// The first module of [`call_from`] that takes builtin `name` for some arguments
/// or states only and leaves it to a later module otherwise: a file number or the
/// console (INPUT, LINE INPUT, INPUT$), a TCP/IP handle or a file number (CLOSE,
/// PUT, GET, EOF), PEEK/POKE once a VARPTR mirror exists. A later module that
/// answered such a name once must not make the VM skip this one at the next call.
fn guarded_stage(name: &str) -> Option<u8> {
    match name {
        "PEEK" | "POKE" => Some(1),
        "CLOSE" | "PUTSTR" | "PUTREC" | "GETSTR" | "GETREC" | "PUTARR" | "GETARR" | "PUTSTRARR" | "GETSTRARR" | "EOF" => Some(6),
        "LINEINPUT" | "INPUTITEM.s" | "INPUTITEM.x" | "INPUTITEM.i" | "INPUTITEM.n" | "INPUT$" => Some(7),
        _ => None,
    }
}

/// Bytes of a CALL ABSOLUTE argument of the IR type `ty`.
fn abs_size(ty: &str) -> usize {
    match ty {
        "i16" => 2,
        "i32" | "f32" => 4,
        _ => 8,
    }
}

/// [`call`] that starts at module `stage` of the chain and sets it to the module that
/// answered. Most modules take or leave a builtin by its name alone, so the modules
/// before the one that answered once never answer it: the VM keeps the stage per
/// builtin and skips their string matches (hundreds of names) at every later call.
/// The PRINT cases depend on where output goes, so they are never skipped; the
/// names of [`guarded_stage`] keep their first guarded module.
pub(crate) fn call_from<'a>(vm: &mut dyn Host<'a>, name: &'static str, id: super::ids::Id, a: Args, stage: &mut u8) -> R<Option<V>> {
    flush_triangles(name);
    let from = *stage;
    let keep = !is_print(id);
    let cap = guarded_stage(name).unwrap_or(STAGE_MAIN);
    macro_rules! stage {
        ($k:expr, $e:expr) => {
            if from <= $k
                && let Some(r) = $e
            {
                if keep {
                    *stage = cap.min($k);
                }
                return r;
            }
        };
    }
    stage!(0, super::display::call_id(vm, name, id, &a));
    stage!(1, super::dosx::call(vm, name, &a));
    stage!(2, super::winx::call(vm, name, &a));
    stage!(3, print_on_screen(vm, name, id, &a));
    stage!(4, super::audiox::call(vm, name, &a));
    stage!(5, super::scene3d::call(vm, name, &a));
    stage!(6, super::netx::call(vm, name, &a));
    stage!(7, super::files::call(vm, name, &a));
    stage!(8, super::memx::call(vm, name, &a));
    if keep {
        *stage = cap;
    }
    if (name == "POS" || name == "CSRLIN") && screen_out(vm) {
        let (n, id) = if name == "POS" { ("func_pos", super::ids::FUNC_POS) } else { ("func_csrlin", super::ids::FUNC_CSRLIN) };
        return super::display::call_id(vm, n, id, &[]).unwrap();
    }
    if let Some(r) = input_call(vm, name, &a) {
        return r;
    }
    if name == "VARPTR$" {
        // VARPTR$ of a numeric variable for DRAW/PLAY "=": the value goes to one of
        // 16 rotating DBLOCK slots (the program reads it in the same statement)
        let (ty, v) = (a[0].i() as i32, a[1].f());
        let rt = vm.rt();
        if rt.varptr_slots == 0 {
            if rt.cmem_next + 16 * 16 > 0x1_0000 {
                return e(code::OUT_OF_MEMORY);
            }
            rt.varptr_slots = rt.cmem_next;
            rt.cmem_taken(rt.cmem_next + 16 * 16);
        }
        let off = rt.varptr_slots + 16 * (rt.varptr_next % 16);
        rt.varptr_next += 1;
        let b = DBLOCK + off;
        let m = &mut rt.cmem[b..b + 16];
        match ty {
            1 | 129 => m[0] = v as i64 as u8,
            2 | 130 => m[..2].copy_from_slice(&(v as i64 as u16).to_le_bytes()),
            20 | 148 => m[..4].copy_from_slice(&(v as i64 as u32).to_le_bytes()),
            5 => m[..8].copy_from_slice(&(v as i64).to_le_bytes()),
            133 => m[..8].copy_from_slice(&(v as u64).to_le_bytes()),
            4 => m[..4].copy_from_slice(&(v as f32).to_le_bytes()),
            6 => m[..10].copy_from_slice(&qb_float80::F80::from_f64(v).to_bytes()),
            _ => m[..8].copy_from_slice(&v.to_le_bytes()),
        }
        return Ok(Some(V::S(vec![ty as u8, off as u8, (off >> 8) as u8])));
    }
    if name == "_OFFSET.p" {
        return Ok(Some(V::I(a[0].p() as i64)));
    }
    if name == "_OFFSET.s" {
        let p = vm.str_data(a[0].p())?;
        return Ok(Some(V::I(p as i64)));
    }
    if name == "getpid" {
        return Ok(Some(V::I(i64::from(std::process::id()))));
    }
    if name == "_COMMANDCOUNT" {
        return Ok(Some(V::I(program_args().len().saturating_sub(1) as i64)));
    }
    if name == "_OS$" {
        // func__os
        let bits = if cfg!(target_pointer_width = "32") { "[32BIT]" } else { "[64BIT]" };
        let os = if cfg!(windows) {
            format!("[WINDOWS]{bits}")
        } else if cfg!(target_os = "macos") {
            format!("[MACOSX]{bits}[LINUX]")
        } else if cfg!(target_os = "linux") {
            format!("[LINUX]{bits}")
        } else {
            bits.to_string()
        };
        return Ok(Some(V::S(os.into_bytes())));
    }
    if let Some(t) = name.strip_prefix("_MK$.") {
        // little-endian bytes; _FLOAT = the 80-bit value in 32 bytes (f2string)
        let b: Vec<u8> = match t {
            "i64" => a[0].i().to_le_bytes().to_vec(),
            "i8" | "u8" => vec![a[0].i() as u8],
            "u16" => (a[0].i() as u16).to_le_bytes().to_vec(),
            "u32" => (a[0].i() as u32).to_le_bytes().to_vec(),
            "u64" => (a[0].i() as u64).to_le_bytes().to_vec(),
            _ => {
                let mut v = a[0].x().to_bytes().to_vec();
                v.resize(32, 0);
                v
            }
        };
        return Ok(Some(V::S(b)));
    }
    if let Some(t) = name.strip_prefix("_CV.") {
        let s = a[0].s();
        let need = match t {
            "i8" | "u8" => 1,
            "u16" => 2,
            "u32" => 4,
            "u64" | "i64" => 8,
            _ => 32,
        };
        if s.len() < need {
            return e(code::ILLEGAL_FUNCTION_CALL);
        }
        let v = match t {
            "i8" => V::I(i64::from(s[0] as i8)),
            "u8" => V::I(i64::from(s[0])),
            "u16" => V::I(i64::from(u16::from_le_bytes([s[0], s[1]]))),
            "u32" => V::I(i64::from(u32::from_le_bytes(s[..4].try_into().unwrap()))),
            "u64" => V::I(u64::from_le_bytes(s[..8].try_into().unwrap()) as i64),
            "i64" => V::I(i64::from_le_bytes(s[..8].try_into().unwrap())),
            _ => V::X(qb_float80::F80::from_bytes(s[..10].try_into().unwrap())),
        };
        return Ok(Some(v));
    }
    if let Some(r) = math_call(name, &a) {
        return r;
    }
    if name == "READCHK" {
        let c = std::mem::take(&mut vm.rt().read_err);
        return if c != 0 { e(c) } else { Ok(None) };
    }
    if name == "func__errormessage" {
        // _ERRORMESSAGE$[(code)]: without the argument, the current error
        let code = if a[1].i() != 0 { a[0].i() as i32 } else { vm.err() };
        return Ok(Some(V::S(qb_runtime::error::human_error(code).as_bytes().to_vec())));
    }
    if name == "LASTLINE" {
        vm.set_last_line(a[0].i() as u32);
        return Ok(None);
    }
    if name == "TRYPUSH" {
        vm.try_enter(a[0].i() as u32);
        return Ok(None);
    }
    if name == "TRYCATCH" {
        vm.try_catch();
        return Ok(None);
    }
    if name == "ENDCODE" {
        vm.set_end_code(a[0].i() as i32);
        return Ok(None);
    }
    if name == "TRYPOP" {
        vm.try_leave();
        return Ok(None);
    }
    if name == "VARPTR.s" || name == "SADD" || name == "VARPTR$.s" {
        let p = a[0].p();
        let known = vm.rt().cmem_strs.get(&p).copied();
        let d = match known {
            Some(d) => d,
            None => {
                let len = vm.load_str(p)?.len() as u16;
                let rt = vm.rt();
                let d = rt.cmem_next;
                // descriptors are near pointers into DBLOCK (one 64 KB segment)
                if d + 4 > 0x1_0000 {
                    return e(code::OUT_OF_MEMORY);
                }
                rt.cmem_taken(d + 4);
                rt.cmem_strs.insert(p, d);
                let base = DBLOCK + d;
                rt.cmem[base..base + 2].copy_from_slice(&len.to_le_bytes());
                d
            }
        };
        if name == "SADD" || name == "VARPTR$.s" {
            // the characters are copied into DBLOCK too (CALL ABSOLUTE runs code from there,
            // DRAW "X" reads them through the descriptor)
            let s = vm.load_str(p)?;
            let rt = vm.rt();
            let (off, cap) = rt.cmem_sdata.get(&p).copied().unwrap_or((0, 0));
            let off = if s.len() <= cap && off != 0 {
                off
            } else {
                // a string that grows: its area gets longer where it is when it is the last
                // one, else it moves with room for as much again (every length taking an
                // area of its own used the segment up)
                let need = s.len().max(1);
                let last = cap > 0 && off + cap == rt.cmem_next;
                let o = if last { off } else { rt.cmem_next };
                // out of string space before anything is reserved: the descriptor holds a
                // 16-bit offset, and a failed SADD must not use up the segment for later ones
                if o + need > 0x1_0000 {
                    return e(code::OUT_OF_MEMORY);
                }
                let room = if cap == 0 || last { need } else { (2 * need).min(0x1_0000 - o) };
                rt.cmem_taken(o + room);
                rt.cmem_sdata.insert(p, (o, room));
                o
            };
            if DBLOCK + off + s.len() > rt.cmem.len() {
                return e(code::OUT_OF_MEMORY);
            }
            rt.cmem[DBLOCK + off..DBLOCK + off + s.len()].copy_from_slice(&s);
            rt.cmem[DBLOCK + d..DBLOCK + d + 2].copy_from_slice(&(s.len() as u16).to_le_bytes());
            rt.cmem[DBLOCK + d + 2..DBLOCK + d + 4].copy_from_slice(&(off as u16).to_le_bytes());
            if name == "VARPTR$.s" {
                return Ok(Some(V::S(vec![3, d as u8, (d >> 8) as u8])));
            }
            return Ok(Some(V::I(off as i64)));
        }
        return Ok(Some(V::I(d as i64)));
    }
    if let Some(ty) = name.strip_prefix("ABSARG.") {
        // CALL ABSOLUTE argument: the value in a DBLOCK slot (copied back by ABSGET)
        let v = a[0].clone();
        let rt = vm.rt();
        let size = abs_size(ty);
        let off = rt.cmem_next;
        // the arguments are near pointers into DBLOCK (one 64 KB segment)
        if off + size > 0x1_0000 || DBLOCK + off + size > rt.cmem.len() {
            return e(code::OUT_OF_MEMORY);
        }
        if rt.abs_args.is_empty() {
            rt.abs_mark = Some(off);
        }
        rt.cmem_next += size;
        let b = DBLOCK + off;
        match ty {
            "i16" => rt.cmem[b..b + 2].copy_from_slice(&(v.i() as i16).to_le_bytes()),
            "i32" => rt.cmem[b..b + 4].copy_from_slice(&(v.i() as i32).to_le_bytes()),
            "f32" => rt.cmem[b..b + 4].copy_from_slice(&(v.f() as f32).to_le_bytes()),
            "f64" => rt.cmem[b..b + 8].copy_from_slice(&v.f().to_le_bytes()),
            _ => rt.cmem[b..b + 8].copy_from_slice(&v.i().to_le_bytes()),
        }
        rt.abs_args.push(off as u16);
        return Ok(Some(V::I(off as i64)));
    }
    if let Some(ty) = name.strip_prefix("ABSGET.") {
        let off = a[0].i() as usize;
        let rt = vm.rt();
        let b = DBLOCK + off;
        let size = abs_size(ty);
        if b + size > rt.cmem.len() {
            return e(code::OUT_OF_MEMORY);
        }
        let m = &rt.cmem;
        let v = match ty {
            "i16" => V::I(i64::from(i16::from_le_bytes([m[b], m[b + 1]]))),
            "i32" => V::I(i64::from(i32::from_le_bytes(m[b..b + 4].try_into().unwrap()))),
            "f32" => V::F(f64::from(f32::from_le_bytes(m[b..b + 4].try_into().unwrap()))),
            "f64" => V::F(f64::from_le_bytes(m[b..b + 8].try_into().unwrap())),
            _ => V::I(i64::from_le_bytes(m[b..b + 8].try_into().unwrap())),
        };
        return Ok(Some(v));
    }
    if name == "INTERRUPT" {
        // CALL INTERRUPT[X]: the INTEGER registers ax, bx, cx, dx, bp, si, di, flags
        // (INTERRUPTX: + ds, es; -1 = the program's data segment); outregs gets them
        // as the interrupt leaves them
        let x = a[3].i() != 0;
        let size = if x { 20 } else { 16 };
        let mut regs = vm.bytes(a[1].p(), size)?.to_vec();
        let w = |k: usize| u16::from_le_bytes([regs[2 * k], regs[2 * k + 1]]);
        let data = (DBLOCK >> 4) as u16;
        let mut c = super::cpu::Machine::absolute(&mut [], 0, data, 0, &[]);
        c.r = [w(0), w(2), w(3), w(1), 0, w(4), w(5), w(6)].map(u32::from);
        c.flags = w(7);
        if x {
            let seg = |v: u16| if v == 0xFFFF { data } else { v };
            (c.s[super::cpu::DS], c.s[super::cpu::ES]) = (seg(w(8)), seg(w(9)));
        }
        bios_int(vm, (a[0].i() & 0xFF) as u8, &mut c)?;
        let mut out = vec![c.r[0], c.r[3], c.r[1], c.r[2], c.r[5], c.r[6], c.r[7], u32::from(c.flags)];
        if x {
            out.extend([u32::from(c.s[super::cpu::DS]), u32::from(c.s[super::cpu::ES])]);
        }
        for (k, v) in out.into_iter().enumerate() {
            regs[2 * k..2 * k + 2].copy_from_slice(&(v as u16).to_le_bytes());
        }
        vm.bytes(a[2].p(), size)?.copy_from_slice(&regs);
        return Ok(None);
    }
    if name == "ABSCALL" {
        // call_absolute: code at DEF SEG:offset, data segment = DBLOCK
        let rt = vm.rt();
        let args = std::mem::take(&mut rt.abs_args);
        let seg = rt.def_seg.unwrap_or(DBLOCK);
        let mut c = super::cpu::Machine::absolute(&mut rt.cmem, seg, (DBLOCK >> 4) as u16, a[0].i() as u16, &args);
        let r = run_machine(vm, &mut c);
        // the argument slots are free again, whether the call worked or not (ABSGET reads them next)
        let rt = vm.rt();
        if let Some(m) = rt.abs_mark.take() {
            rt.cmem_next = m;
        }
        r?;
        return Ok(None);
    }
    call_main_id(vm, name, id, &a)
}

/// The builtins of this file (after the modules' dispatch of [`call`]).
/// The builtins no module of `rt` takes; `id` is the number of `name` (`super::ids`),
/// which the VM keeps per builtin.
fn call_main_id<'a>(vm: &mut dyn Host<'a>, name: &'static str, id: super::ids::Id, a: &[V]) -> R<Option<V>> {
    use super::ids;
    // the name of the cases matched by prefix
    let n = name;
    let s = |i: usize| a[i].s();
    let i = |k: usize| a[k].i();
    let f = |k: usize| a[k].f();
    let ok = |v: V| Ok(Some(v));
    let (err, erl, errline) = (vm.err(), vm.erl(), vm.errline());
    let rt = vm.rt();
    match id {
        ids::PRINTS => rt.write(i(0) as i32, s(1))?,
        ids::PRINTN_I64 | ids::PRINTN_U64 | ids::PRINTN_F32 | ids::PRINTN_F64 | ids::PRINTN_F80 => {
            let mut b = str_num(suffix_ty(n), &a[1]);
            b.push(b' ');
            rt.write(i(0) as i32, &b)?
        }
        ids::PRINTZONE => {
            let ch = i(0) as i32;
            if ch == super::lprint::CHANNEL {
                rt.lprint.zone();
                return Ok(None);
            }
            if ch != 0 && super::files::print(ch, b"", true, false)? {
                return Ok(None);
            }
            let col = rt.col;
            if ch == 0 {
                // screen/stdout: QBasic's 14-column zones in 80 columns, a new line
                // when no whole zone is left (same rule as qb-runtime's console)
                match qb_runtime::console::text::zone_spaces(col as i32, 80) {
                    Some(n) => rt.write(ch, &vec![b' '; n as usize])?,
                    None => rt.nl(ch)?,
                }
            } else {
                let next = ((col - 1) / 14 + 1) * 14 + 1;
                rt.write(ch, &vec![b' '; next - col])?
            }
        }
        ids::PRINTNL => rt.nl(i(0) as i32)?,
        ids::PRINTTAB => {
            let ch = i(0) as i32;
            let n = print_count(ch, i(1)).max(1);
            // a file has a column too (it was taken as 1: TAB padded from the line start)
            let col = if ch == 0 {
                rt.col
            } else if ch == super::lprint::CHANNEL {
                rt.lprint.pos()
            } else {
                qb_runtime::fileio::column(ch)
            };
            if col > n {
                rt.nl(ch)?;
                rt.write(ch, &vec![b' '; n - 1])?
            } else {
                rt.write(ch, &vec![b' '; n - col])?
            }
        }
        ids::PRINTSPC => {
            let ch = i(0) as i32;
            rt.write(ch, &vec![b' '; print_count(ch, i(1))])?
        }
        ids::WRITES => {
            let mut b = vec![b'"'];
            b.extend_from_slice(s(1));
            b.push(b'"');
            rt.write(i(0) as i32, &b)?
        }
        // (names without a number: the integer test spares the others the string test)
        _ if id == ids::NONE && name.starts_with("WRITEN.") => rt.write(i(0) as i32, &write_num(suffix_ty(n), &a[1]))?,
        ids::WRITESEP => rt.write(i(0) as i32, b",")?,
        ids::USINGBEGIN => {
            if s(1).is_empty() {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            rt.using = Some(super::using::Using { ch: i(0) as i32, fmt: s(1).to_vec(), pos: 0, used: false })
        }
        ids::USINGS | ids::USINGEND => return super::using::using(vm, name, a),
        _ if id == ids::NONE && name.starts_with("USINGN.") => return super::using::using(vm, name, a),
        _ if id == ids::NONE && name.starts_with("STR$.") => return ok(V::S(str_num(suffix_ty(n), &a[0]))),
        ids::VAL => return ok(V::F(val(s(0)))),
        ids::VAL_F80 => {
            let b = qb_runtime::val::val(s(0)).map_err(Stop::Err)?;
            return ok(V::X(qb_float80::F80::from_bytes(b)));
        }
        ids::HEX_S | ids::OCT_S | ids::BIN_S => {
            let v = i(0) as u64;
            let t = match name {
                "HEX$" => format!("{v:X}"),
                "OCT$" => format!("{v:o}"),
                _ => format!("{v:b}"),
            };
            return ok(V::S(t.into_bytes()));
        }
        ids::MKI_S => return ok(V::S((i(0) as i16).to_le_bytes().to_vec())),
        ids::MKL_S => return ok(V::S((i(0) as i32).to_le_bytes().to_vec())),
        ids::MKS_S => return ok(V::S((f(0) as f32).to_le_bytes().to_vec())),
        ids::MKD_S => return ok(V::S(f(0).to_le_bytes().to_vec())),
        ids::CVI => return ok(V::I(i16::from_le_bytes(fixed(s(0))?).into())),
        ids::CVL => return ok(V::I(i32::from_le_bytes(fixed(s(0))?).into())),
        ids::CVS => return ok(V::F(f32::from_le_bytes(fixed(s(0))?).into())),
        ids::CVD => return ok(V::F(f64::from_le_bytes(fixed(s(0))?))),
        ids::MKSMBF_S => {
            let b = qb_runtime::mbf::fieee_to_msbin((f(0) as f32).to_le_bytes()).map_err(|_| Stop::Err(code::ILLEGAL_FUNCTION_CALL))?;
            return ok(V::S(b.to_vec()));
        }
        ids::MKDMBF_S => {
            let b = qb_runtime::mbf::dieee_to_msbin(f(0).to_le_bytes()).map_err(|_| Stop::Err(code::ILLEGAL_FUNCTION_CALL))?;
            return ok(V::S(b.to_vec()));
        }
        ids::CVSMBF => {
            let b = qb_runtime::mbf::fmsbin_to_ieee(fixed(s(0))?).map_err(|_| Stop::Err(code::ILLEGAL_FUNCTION_CALL))?;
            return ok(V::F(f32::from_le_bytes(b).into()));
        }
        ids::CVDMBF => {
            let b = qb_runtime::mbf::dmsbin_to_ieee(fixed(s(0))?).map_err(|_| Stop::Err(code::ILLEGAL_FUNCTION_CALL))?;
            return ok(V::F(f64::from_le_bytes(b)));
        }
        ids::LEN => return ok(V::I(s(0).len() as i64)),
        // qbs_left / qbs_right: the count is clamped to 0..LEN
        ids::LEFT_S => {
            let n = i(1).clamp(0, s(0).len() as i64) as usize;
            return ok(V::S(s(0)[..n].to_vec()));
        }
        ids::RIGHT_S => {
            let t = s(0);
            let n = i(1).clamp(0, t.len() as i64) as usize;
            return ok(V::S(t[t.len() - n..].to_vec()));
        }
        ids::MID_S => return ok(V::S(mid(s(0), i(1), None))),
        ids::MID_S_N => return ok(V::S(mid(s(0), i(1), Some(i(2))))),
        ids::MIDSET => return ok(V::S(midset(s(0), i(1), None, s(2))?)),
        ids::MIDSET_N => return ok(V::S(midset(s(0), i(1), Some(i(2)), s(3))?)),
        ids::CHR_S => {
            let c = i(0);
            if !(0..=255).contains(&c) {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            return ok(V::S(vec![c as u8]));
        }
        ids::ASC => return ok(V::I(i64::from(*s(0).first().ok_or(Stop::Err(code::ILLEGAL_FUNCTION_CALL))?))),
        ids::ASC_N => {
            let k = i(1);
            if k < 1 {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            // qbs_asc: a position past the end is an illegal function call too
            return ok(V::I(i64::from(*s(0).get(k as usize - 1).ok_or(Stop::Err(code::ILLEGAL_FUNCTION_CALL))?)));
        }
        // qb_func_instr / qb_func__instrrev semantics (start < 1 is allowed)
        ids::INSTR => return ok(V::I(qb_instr(1, s(0), s(1), false).into())),
        ids::INSTR_N => return ok(V::I(qb_instr(i(0) as i32, s(1), s(2), true).into())),
        ids::INSTRREV => return ok(V::I(qb_instrrev(0, s(0), s(1), false).into())),
        ids::INSTRREV_N => return ok(V::I(qb_instrrev(i(0) as i32, s(1), s(2), true).into())),
        ids::UCASE_S => return ok(V::S(s(0).to_ascii_uppercase())),
        ids::LCASE_S => return ok(V::S(s(0).to_ascii_lowercase())),
        ids::LTRIM_S => return ok(V::S(trim_l(s(0)))),
        ids::RTRIM_S => return ok(V::S(trim_r(s(0)))),
        ids::TRIM_S => return ok(V::S(trim_l(&trim_r(s(0))))),
        ids::SPACE_S => return ok(V::S(repeat(b' ', count(&a[0])?)?)),
        ids::STRING_S => {
            let c = i(1);
            if !(0..=255).contains(&c) {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            return ok(V::S(repeat(c as u8, count(&a[0])?)?));
        }
        ids::STRING_S_S => {
            let c = *s(1).first().ok_or(Stop::Err(code::ILLEGAL_FUNCTION_CALL))?;
            return ok(V::S(repeat(c, count(&a[0])?)?));
        }
        ids::LSET => {
            let n = s(0).len();
            let mut r = s(1)[..s(1).len().min(n)].to_vec();
            r.resize(n, b' ');
            return ok(V::S(r));
        }
        ids::RSET => {
            let n = s(0).len();
            let src = &s(1)[..s(1).len().min(n)];
            let mut r = vec![b' '; n - src.len()];
            r.extend_from_slice(src);
            return ok(V::S(r));
        }
        ids::ABS_I64 => return ok(V::I(i(0).wrapping_abs())),
        ids::ABS_F32 | ids::ABS_F64 => return ok(V::F(f(0).abs())),
        ids::ABS_F80 => return ok(V::X(a[0].x().abs())),
        ids::SGN_I64 => return ok(V::I(i(0).signum())),
        ids::SGN_F80 => {
            use std::cmp::Ordering::*;
            let z = qb_float80::F80::from_i64(0);
            return ok(V::I(match a[0].x().compare(z) {
                Some(Greater) => 1,
                Some(Less) => -1,
                _ => 0,
            }));
        }
        ids::SGN_F64 => {
            let x = f(0);
            return ok(V::I(if x > 0.0 { 1 } else if x < 0.0 { -1 } else { 0 }));
        }
        ids::INT_F32 => return ok(V::F(f64::from((f(0) as f32).floor()))),
        ids::INT_F64 => return ok(float1(&a[0], f64::floor)),
        ids::FIX_F32 | ids::FIX_F64 => return ok(float1(&a[0], f64::trunc)),
        ids::INT_F80 => return ok(V::X(qb_float80::qb::int_float(a[0].x()))),
        ids::FIX_F80 => return ok(V::X(qb_float80::qb::fix_float(a[0].x()))),
        ids::SQR => {
            if f(0) < 0.0 {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            return ok(float1(&a[0], f64::sqrt));
        }
        ids::SIN => return ok(float1(&a[0], f64::sin)),
        ids::COS => return ok(float1(&a[0], f64::cos)),
        ids::TAN => return ok(float1(&a[0], f64::tan)),
        ids::ATN => return ok(float1(&a[0], f64::atan)),
        ids::LOG => {
            if f(0) <= 0.0 {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            return ok(float1(&a[0], f64::ln));
        }
        ids::EXP_S => return match qb_runtime::mathfn::exp_single(f(0)) {
            Ok(v) => ok(V::F(v)),
            Err(c) => e(c),
        },
        // EXP of a _FLOAT keeps the 80-bit precision (QB64's func_exp_float: expl).
        ids::EXP_F80 => return match qb_float80::qb::exp_float(a[0].x()) {
            Ok(v) => ok(V::X(v)),
            Err(c) => e(c),
        },
        ids::EXP => {
            let r = f(0).exp();
            if r.is_infinite() {
                return e(code::OVERFLOW);
            }
            return ok(V::F(r));
        }
        ids::ROUND_F64 => return ok(cvt(Ty::I64, Ty::F64, &a[0], true)),
        ids::RND => return ok(V::F(f64::from(rt.rnd.rnd(None)))),
        ids::RND_N => return ok(V::F(f64::from(rt.rnd.rnd(Some(f(0) as f32))))),
        ids::RANDOMIZE => rt.rnd.randomize(f(0)),
        ids::RANDOMIZEUSING => rt.rnd.randomize_using(f(0)),
        ids::TIMER_N => {
            return match timer_now(Some(f(0))) {
                Ok(v) => ok(V::F(v)),
                Err(c) => e(c),
            };
        }
        ids::TIMER => {
            // 18.2 steps per second as a SINGLE, like QBasic and QB64: programs that time
            // a short loop with plain TIMER depend on it.
            let v = timer_now(None).unwrap_or(0.0);
            return ok(V::F(v));
        }
        ids::ERR => return ok(V::I(err.into())),
        ids::ERL => return ok(V::I(erl.into())),
        ids::ERRORLINE => return ok(V::I(errline.into())),
        ids::INCLERRORLINE => return ok(V::I(vm.inclerr().0.into())),
        ids::INCLERRORFILE_S => return ok(V::S(vm.inclerr().1)),
        ids::LINEINPUT => {
            if !rt.window {
                fill(rt, None);
            }
            web_type_line(vm, false, false)?;
            let rt = vm.rt();
            let start = rt.stdin.rpos;
            let line = console_line(rt)?;
            echo_input(vm, start, true)?;
            return ok(V::S(line));
        }
        ids::INPUT_S => {
            // INPUT$(n) from the keyboard: keys of the window, or stdin bytes on the
            // console (none left at its end: what was read, like INPUT's empty line)
            let n = i(0);
            if n < 0 {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            let n = n as usize;
            if rt.display.started {
                let mut got = Vec::new();
                while got.len() < n {
                    let rt = vm.rt();
                    let cm = &mut rt.cmem[..];
                    let k = rt.input.inkey(cm);
                    if k.is_empty() {
                        // the window keeps showing; closing it ends the program
                        idle_frame(rt);
                        qb_runtime::systime::sleep_ms(10);
                    }
                    got.extend_from_slice(&k);
                }
                // an extended key is two bytes: INPUT$(n) is n bytes all the same
                got.truncate(n);
                return ok(V::S(got));
            }
            // a console or terminal: the keys as they are typed, without Enter and without echo
            #[cfg(not(target_arch = "wasm32"))]
            if rt.stdin.rpos >= rt.stdin.rbuf.len() && stdin_is_terminal() && console_key_source(rt) {
                rt.flush();
                let mut got = Vec::new();
                let mut console = true;
                while got.len() < n {
                    match qb_runtime::console::keys::read_key(true) {
                        // keys without a character (arrows, F1) are no part of INPUT$
                        Some(k) if k.first() != Some(&0) => got.extend_from_slice(&k),
                        Some(_) => {}
                        None => {
                            console = false;
                            break;
                        }
                    }
                }
                if console {
                    // the rest of a character longer than one byte comes with the next read
                    let rest = got.split_off(n);
                    rt.stdin.rbuf.extend_from_slice(&rest);
                    return ok(V::S(got));
                }
                rt.stdin.rbuf.extend_from_slice(&got);
            }
            fill(rt, Some(n));
            let s = &mut rt.stdin;
            let end = (s.rpos + n).min(s.rbuf.len());
            let got = s.rbuf[s.rpos..end].to_vec();
            s.rpos = end;
            return ok(V::S(got));
        }
        ids::INPUTPROMPT | ids::INPUTPROMPT_T => {
            if i(1) == 0 {
                rt.input_line = None;
                rt.input_prompt = s(0).to_vec();
                rt.input_types = a.get(2).map(|t| t.s().split(|&c| c == b' ').map(<[u8]>::to_vec).collect());
                input_text(vm, s(0), false)?;
            }
        }
        ids::INPUTITEM_S | ids::INPUTITEM_N | ids::INPUTITEM_I | ids::INPUTITEM_X => {
            let numeric = name != "INPUTITEM.s";
            if vm.rt().input_line.is_none() {
                // first item: the statement reads one line; its values come from
                // that line only. An answer that does not fit the variables (too few
                // or too many items, a number that is not one or too large) is asked
                // again, as QBasic does ("Redo from start"), while more input can
                // come; at the end of redirected input the line is taken as it is
                // (missing values empty / 0), so the program does not loop forever.
                loop {
                    let rt = vm.rt();
                    if !rt.window {
                        fill(rt, None);
                    }
                    web_type_line(vm, numeric, true)?;
                    let rt = vm.rt();
                    let start = rt.stdin.rpos;
                    let line = console_line(rt)?;
                    echo_input(vm, start, true)?;
                    let rt = vm.rt();
                    let ok = rt.input_types.as_ref().is_none_or(|t| input_answer_ok(&line, t));
                    if ok || !more_input(rt) {
                        rt.input_line = Some(Reader { rbuf: line, rpos: 0, eof: true });
                        break;
                    }
                    // the answer ended with a new line on a terminal or the screen page;
                    // redirected input was not shown
                    let rt = vm.rt();
                    if !rt.screen_console() && !(stdin_is_terminal() && rt.out_tty) && rt.col != 1 {
                        rt.write(0, b"\n")?;
                    }
                    input_text(vm, b"Redo from start", true)?;
                    let prompt = vm.rt().input_prompt.clone();
                    input_text(vm, &prompt, false)?;
                }
            }
            let rt = vm.rt();
            let line = rt.input_line.as_mut().expect("read above");
            // past the end of the line: an empty value
            let item = read_item(line, numeric).unwrap_or_default();
            if name == "INPUTITEM.s" {
                return ok(V::S(item));
            }
            if name == "INPUTITEM.x" {
                return ok(V::X(qb_runtime::val::val(&item).map_or(qb_float80::F80::from_f64(0.0), qb_float80::F80::from_bytes)));
            }
            if name == "INPUTITEM.i" {
                let v = super::files::exact_i64(&item).unwrap_or_else(|| qb_runtime::round::bits64(val(&item).round_ties_even()));
                return ok(V::I(v));
            }
            return ok(V::F(val(&item)));
        }
        ids::KILL => {
            let spec = os_path(s(0));
            let files = super::glob::glob_files(&spec);
            if files.is_empty() {
                return e(code::FILE_NOT_FOUND);
            }
            for f in files {
                if qb_runtime::hostfs::remove_file(&f).is_err() {
                    return e(code::PATH_FILE_ACCESS_ERROR);
                }
            }
        }
        ids::NAME => {
            let (from, to) = (os_path(s(0)), os_path(s(1)));
            if !qb_runtime::hostfs::exists(&from) {
                return e(code::FILE_NOT_FOUND);
            }
            // NAME does not replace a file (`rename` does, without a word): error 58,
            // unless both names are the one file (a change of letter case on Windows)
            let same = || qb_runtime::hostfs::same_file(&from, &to);
            if qb_runtime::hostfs::exists(&to) && !same() {
                return e(code::FILE_ALREADY_EXISTS);
            }
            if let Err(x) = qb_runtime::hostfs::rename(&from, &to) {
                return e(qb_runtime::hostfs::error_code(&x, code::FILE_NOT_FOUND));
            }
        }
        ids::MKDIR => {
            if let Err(x) = qb_runtime::hostfs::create_dir(&os_path(s(0))) {
                return e(qb_runtime::hostfs::error_code(&x, code::PATH_FILE_ACCESS_ERROR));
            }
        }
        ids::RMDIR => {
            if let Err(x) = qb_runtime::hostfs::remove_dir(&os_path(s(0))) {
                return e(qb_runtime::hostfs::error_code(&x, code::PATH_FILE_ACCESS_ERROR));
            }
        }
        ids::CHDIR => {
            if !qb_runtime::hostfs::set_current_dir(&os_path(s(0))) {
                return e(code::PATH_NOT_FOUND);
            }
        }
        ids::FILEEXISTS => {
            return ok(V::I(if qb_runtime::hostfs::is_file(&os_path(s(0))) { -1 } else { 0 }))
        }
        ids::DIREXISTS => {
            return ok(V::I(if qb_runtime::hostfs::is_dir(&os_path(s(0))) { -1 } else { 0 }))
        }
        ids::POS => return ok(V::I(rt.col as i64)),
        ids::FUNC_LPOS => return ok(V::I(rt.lprint.pos() as i64)),
        ids::CSRLIN => return ok(V::I(1)),
        // _ECHO text: a line on the console (stdout), also from a window program
        ids::SUB_ECHO => {
            rt.write(0, s(0))?;
            rt.nl(0)?;
        }
        // _STDERR ON | OFF: what the program writes to standard output (PRINT, COLOR, LOCATE)
        // goes to standard error until OFF; `qb run` keeps its own messages apart from the
        // program's output this way
        ids::SUB_STDERR => {
            rt.flush();
            qb_runtime::console::stdio::stdout_to_stderr(i(0) == 1);
            rt.stdout_changed();
        }
        ids::SLEEP => {
            // with a window: n seconds or until a key is pressed (no time: until a key)
            #[cfg(not(target_arch = "wasm32"))]
            if rt.window {
                let ms = a.first().map(|v| v.f()).filter(|&s| s > 0.0).map(|s| (s * 1000.0).min(86_400_000.0) as i64);
                let until = ms.map(|m| qb_runtime::systime::ticks() + m);
                let seen = super::input::KEY_PRESSES.load(std::sync::atomic::Ordering::Relaxed);
                while until.is_none_or(|u| qb_runtime::systime::ticks() < u)
                    && super::input::KEY_PRESSES.load(std::sync::atomic::Ordering::Relaxed) == seen
                {
                    idle_frame(rt);
                    qb_runtime::systime::sleep_ms(10);
                }
                return Ok(None);
            }
            // a console program: n seconds or until a key is pressed (no time: until a key)
            #[cfg(not(target_arch = "wasm32"))]
            if !rt.web {
                rt.flush(); // text printed before SLEEP shows while it waits
                let ms = a.first().map(|v| v.f()).filter(|&s| s > 0.0).map(|s| (s * 1000.0).min(86_400_000.0) as u64);
                qb_runtime::console::stdio::wait_key(ms);
                return Ok(None);
            }
            // the browser runner waits for the time only; SLEEP without a time returns
            if rt.web && a.first().is_some_and(|v| v.f() > 0.0) {
                if rt.display.started && rt.display.autodisplay != 0 {
                    rt.display.capture(qb_runtime::gfx::capture::KIND_DISPLAY);
                }
                qb_runtime::systime::sleep_ms((a[0].f() * 1000.0).min(86_400_000.0) as u64);
            }
        }
        ids::ASCSET => {
            let mut t = s(0).to_vec();
            let p = i(1);
            if p < 1 || p as usize > t.len() {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            t[p as usize - 1] = i(2) as u8;
            return ok(V::S(t));
        }
        ids::COMMAND_S => return ok(V::S(program_args()[1..].join(&b' '))),
        ids::COMMAND_S_N => {
            // COMMAND$(n): argument n (0 = the program), "" out of range
            let a = program_args();
            let n = i(0);
            return ok(V::S(if n >= 0 && (n as usize) < a.len() { a[n as usize].clone() } else { vec![] }));
        }
        ids::ENVIRON_S => {
            use qb_runtime::osstr::{bytes_of, os_string};
            return ok(V::S(std::env::var_os(os_string(s(0))).map(|v| bytes_of(&v)).unwrap_or_default()));
        }
        ids::ENVIRON_S_N => {
            let k = i(0);
            // entries count from 1: QB64 raises "Illegal function call" for 0 and below
            if k < 1 {
                return e(code::ILLEGAL_FUNCTION_CALL);
            }
            // vars() panics on a variable that is not Unicode
            let v = std::env::vars_os().nth((k - 1) as usize).map(|(a, b)| {
                let mut t = qb_runtime::osstr::bytes_of(&a);
                t.push(b'=');
                t.extend_from_slice(&qb_runtime::osstr::bytes_of(&b));
                t
            });
            return ok(V::S(v.unwrap_or_default()));
        }
        ids::ENVIRON => {
            // on the bytes: text that is not UTF-8 (CHR$(233)) is kept as it is
            let t = s(0);
            let lead = t.len() - t.trim_ascii_start().len();
            let split = t.iter().position(|&b| b == b'=').or_else(|| t[lead..].iter().position(|&b| b == b' ').map(|p| p + lead));
            if let Some(p) = split {
                let k = t[..p].trim_ascii();
                let v = if t[p] == b' ' { t[p + 1..].trim_ascii_start() } else { &t[p + 1..] };
                // names and values set_var/remove_var panic on
                if k.is_empty() || k.iter().any(|&b| b == b'=' || b == 0) || v.contains(&0) {
                    return e(code::ILLEGAL_FUNCTION_CALL);
                }
                // the program's bytes as the system's string, as ENVIRON$ reads them back
                let (k, v) = (qb_runtime::osstr::os_string(k), qb_runtime::osstr::os_string(v));
                if v.is_empty() {
                    // SAFETY: the program thread is the only one touching the environment.
                    unsafe { std::env::remove_var(&k) };
                } else {
                    // SAFETY: as above.
                    unsafe { std::env::set_var(&k, &v) };
                }
            }
        }
        ids::SHELL => {
            rt.flush();
            let st = shell_command(s(0)).status();
            // the command may have changed files this program has read ahead
            qb_runtime::gfs::invalidate_read_ahead();
            return ok(V::I(st.ok().and_then(|s| s.code()).unwrap_or(-1).into()));
        }
        ids::DATE_S => return ok(V::S(qb_runtime::systime::date_string().into_bytes())),
        ids::TIME_S => return ok(V::S(qb_runtime::systime::time_string().into_bytes())),
        // TIME$ = / DATE$ =: a program-local clock offset (the OS clock is not set)
        ids::TIME_S_SET => return qb_runtime::systime::set_time(s(0)).map(|()| None).map_err(Stop::Err),
        ids::DATE_S_SET => return qb_runtime::systime::set_date(s(0)).map(|()| None).map_err(Stop::Err),
        ids::DEFLATE_S => {
            return ok(V::S(qb_runtime::compress::deflate(s(0))));
        }
        ids::INFLATE_S | ids::INFLATE_S_N => {
            // a given size is used as is; otherwise the buffer starts near the likely size
            // (a few times the input) and doubles. More than 512 MiB of output (a zip bomb)
            // is error 7 instead of exhausting memory.
            const INFLATE_CAP: u64 = 512 << 20;
            const INFLATE_FIRST: u64 = 64 << 10;
            let src = s(0);
            let guess = name == "_INFLATE$";
            let mut size: u64 =
                if guess { (src.len() as u64).saturating_mul(4).clamp(INFLATE_FIRST, INFLATE_CAP) } else { i(1).max(0) as u64 };
            loop {
                if size > INFLATE_CAP {
                    return e(code::OUT_OF_MEMORY);
                }
                let mut dst = Vec::new();
                if dst.try_reserve_exact(size as usize).is_err() {
                    return e(code::OUT_OF_MEMORY);
                }
                dst.resize(size as usize, 0);
                let (r, out_len) = qb_runtime::compress::inflate(src, &mut dst);
                if guess && r == qb_runtime::compress::Z_BUF_ERROR {
                    if size == INFLATE_CAP {
                        return e(code::OUT_OF_MEMORY);
                    }
                    size = size.saturating_mul(2).min(INFLATE_CAP);
                    continue;
                }
                dst.truncate(out_len);
                return ok(V::S(dst));
            }
        }
        ids::VARSEG => return ok(V::I(0x1000)),
        ids::DEFSEG => rt.def_seg = Some((i(0) as u16 as usize) * 16),
        ids::DEFSEG_D => rt.def_seg = None,
        ids::PEEK | ids::POKE => {
            let at = rt.def_seg.unwrap_or(DBLOCK) + (i(0) as u16 as usize);
            let at = at % rt.cmem.len();
            refresh_bios(rt, at);
            if name == "POKE" {
                rt.cmem[at] = i(1) as u8;
            } else {
                return ok(V::I(rt.cmem[at].into()));
            }
        }
        ids::STRCMP | ids::STRICMP => return ok(V::I(str_compare(s(0), s(1), name == "_STRICMP"))),
        ids::CWD_S => {
            // the system's bytes: CHDIR _CWD$ works in a folder whose name is not UTF-8
            let d = qb_runtime::hostfs::current_dir();
            return ok(V::S(d));
        }
        ids::STARTDIR_S => return ok(V::S(start_dir().to_vec())),
        _ => return e(73),
    }
    Ok(None)
}

/// A program path in the host's form: `\` and `/` both separate directories
/// (as QB64's `fixdir`), so `'$INCLUDE:'dir\file.bas'` and `_FILEEXISTS("a\b")` work
/// on Linux and macOS too.
fn os_path(b: &[u8]) -> std::path::PathBuf {
    // the file may be one the program wrote through a file number
    qb_runtime::gfs::flush_pending();
    let mut v = b.to_vec();
    qb_runtime::gfs::fixdir(&mut v);
    qb_runtime::gfs::os_path(&v)
}

/// Browser runner: draws the stdin bytes INPUT consumed since `start` on the
/// screen page (line breaks as newlines), like a typed answer.
fn echo_input(vm: &mut dyn Host<'_>, mut start: usize, mut line: bool) -> R<()> {
    let rt = vm.rt();
    if !rt.screen_console() {
        return Ok(());
    }
    if start < rt.web_typed_end {
        // typed live: already on the screen, with its newline
        start = rt.web_typed_end;
        line = false;
    }
    let mut text = rt.stdin.rbuf[start.min(rt.stdin.rpos)..rt.stdin.rpos].to_vec();
    if line && text.last() != Some(&b'\n') {
        text.push(b'\n');
    }
    if !screen_out(vm) {
        return Ok(());
    }
    for (k, seg) in text.split(|&c| c == b'\n').enumerate() {
        if k > 0
            && let Some(r) = super::display::call_id(vm, "SCREENNL", super::ids::SCREENNL, &[]) {
                r?;
            }
        let seg: Vec<u8> = seg.iter().copied().filter(|&c| c != b'\r').collect();
        if !seg.is_empty()
            && let Some(r) = super::display::call_id(vm, "SCREENPRINT", super::ids::SCREENPRINT, &[V::S(seg)]) {
                r?;
            }
    }
    Ok(())
}

/// /// Browser runner / window: when INPUT has used up the given stdin text and
/// keys arrive live (the page, the window), waits for a typed line (drawn as
/// it is typed, where the prompt went: on the screen or the console; Backspace
/// edits, Enter ends) and appends it to the stdin text.
/// `input`: an INPUT statement (not LINE INPUT), whose variables' types refuse
/// keys, as QB64's INPUT does: in a numeric item a key that cannot be part of
/// a number, and a comma past the last variable.
fn web_type_line(vm: &mut dyn Host<'_>, numeric: bool, input: bool) -> R<()> {
    {
        let rt = vm.rt();
        if !typed_input(rt) || rt.stdin.rpos < rt.stdin.rbuf.len() {
            return Ok(());
        }
    }
    let mut line: Vec<u8> = Vec::new();
    let types = if input { vm.rt().input_types.clone() } else { None };
    // `on_screen` and `on_console`: the same thing for each of the two
    let draw = |vm: &mut dyn Host<'_>, on_screen: &[u8], on_console: &[u8]| -> R<()> {
        if !screen_out(vm) {
            return vm.rt().write(0, on_console);
        }
        if let Some(r) = super::display::call_id(vm, "SCREENPRINT", super::ids::SCREENPRINT, &[V::S(on_screen.to_vec())]) {
            r?;
        }
        Ok(())
    };
    loop {
        let k = {
            let rt = vm.rt();
            let cm = &mut rt.cmem[..];
            rt.input.inkey(cm)
        };
        match k.as_slice() {
            [] => {
                idle_frame(vm.rt());
                qb_runtime::systime::sleep_ms(15);
            }
            [13] => break,
            [8] => {
                if line.pop().is_some() {
                    // cursor left, blank, cursor left (PRINT control characters)
                    draw(vm, &[29, b' ', 29], b"\x08 \x08")?;
                }
            }
            [c] if *c >= 32 => {
                if types.as_ref().is_some_and(|t| !typed_key_ok(&line, *c, t)) {
                    continue;
                }
                line.push(*c);
                draw(vm, &[*c], &[*c])?;
            }
            _ => {}
        }
    }
    if !screen_out(vm) {
        vm.rt().write(0, b"\n")?;
    } else if let Some(r) = super::display::call_id(vm, "SCREENNL", super::ids::SCREENNL, &[]) {
        r?;
    }
    if numeric && line.is_empty() {
        // an empty answer to a numeric INPUT is 0, as in QBasic
        line.push(b'0');
    }
    let rt = vm.rt();
    rt.stdin.rbuf.extend_from_slice(&line);
    rt.stdin.rbuf.push(b'\n');
    rt.web_typed_end = rt.stdin.rbuf.len();
    Ok(())
}

/// Whether key `c` may follow the typed `line` of an INPUT whose variables have
/// the storage types `types` (see [`web_type_line`]); the whole answer is
/// checked again at Enter ([`input_answer_ok`]).
fn typed_key_ok(line: &[u8], c: u8, types: &[Vec<u8>]) -> bool {
    let mut item = 0;
    let mut quoted = false;
    for &b in line {
        match b {
            b'"' => quoted = !quoted,
            b',' if !quoted => item += 1,
            _ => {}
        }
    }
    if c == b',' && !quoted {
        return item + 1 < types.len();
    }
    match types.get(item) {
        None => false,
        Some(t) if t.as_slice() == b"str" => true,
        Some(_) => c == b' ' || b"0123456789+-.EeDdHhOoBb&!#%".contains(&c),
    }
}

/// Keys come from the console the program runs in: there is no window to type into
/// (`$CONSOLE:ONLY`) and no input script drives the keys.
#[cfg(not(target_arch = "wasm32"))]
fn console_key_source(rt: &RtState<'_>) -> bool {
    static SCRIPTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    !rt.window && !*SCRIPTED.get_or_init(|| std::env::var_os("QBNEX_INPUT_SCRIPT").is_some_and(|s| !s.is_empty()))
}

/// A key typed on the console of a program without a window, as INKEY$ gives it.
#[cfg(not(target_arch = "wasm32"))]
fn console_key(rt: &RtState<'_>, wait: bool) -> Option<Vec<u8>> {
    if !console_key_source(rt) {
        return None;
    }
    qb_runtime::console::keys::read_key(wait)
}

/// INPUT reads keys typed live (the page delivers them, or the window).
fn typed_input(rt: &RtState<'_>) -> bool {
    #[cfg(target_arch = "wasm32")]
    return rt.web && qb_runtime::systime::web::interactive();
    #[cfg(not(target_arch = "wasm32"))]
    return rt.window;
}

/// While the program waits (typed INPUT, SLEEP): the screen keeps showing,
/// and a closed window ends the program.
pub(crate) fn idle_frame(rt: &mut RtState<'_>) {
    if !rt.display.started || rt.display.autodisplay == 0 {
        #[cfg(not(target_arch = "wasm32"))]
        if rt.window && super::window::closed() {
            close_exit(rt);
        }
        return;
    }
    #[cfg(target_arch = "wasm32")]
    rt.display.capture(qb_runtime::gfx::capture::KIND_DISPLAY);
    #[cfg(not(target_arch = "wasm32"))]
    if rt.window {
        if super::window::closed() {
            close_exit(rt);
        }
        let now = qb_runtime::systime::ticks();
        if now - rt.web_frame_at >= 32 {
            rt.web_frame_at = now;
            super::window::present(&rt.display);
        }
    }
}

/// Says on stderr that the program ended with a file whose last bytes could not be
/// written (QBasic error `err`, 0 for none): there is no program left to raise it in.
pub(crate) fn report_unwritten(err: i32) {
    if err != 0 {
        eprintln!(
            "qb: a file the program left open could not be written completely: {} (error {err})",
            qb_runtime::error::human_error(err)
        );
    }
}

/// The window was closed while the program waits: end it (`end_program`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn close_exit(rt: &mut RtState<'_>) -> ! {
    rt.flush();
    // `exit` drops nothing: the page LPRINT has collected goes out here, and the file
    // of COMMON values no COMMON statement read is removed
    rt.lprint.eject();
    super::dosx::chain_cleanup(&mut rt.dos);
    rt.display.capture(qb_runtime::gfx::capture::KIND_END);
    report_unwritten(qb_runtime::fileio::close_all());
    crate::finish_open();
    std::process::exit(0)
}
/// Console input: reads stdin until `rt.stdin` holds a whole line from its
/// position on (`bytes` None) or `bytes` bytes (INPUT$), or stdin ends. Read as
/// needed, not all of stdin at the first INPUT: a terminal gives one line at a
/// time, and a pipe that another program still writes is read as it comes.
/// What the program printed is flushed before it waits.
fn fill(rt: &mut RtState<'_>, bytes: Option<usize>) {
    if rt.stdin.eof {
        return;
    }
    let tty = stdin_is_terminal();
    if tty {
        // a line is typed with echo and editing again (INKEY$ read keys one at a time)
        qb_runtime::console::keys::key_mode_off();
    }
    let rd = &mut rt.stdin;
    // the lines read before are not needed again
    if rd.rpos >= 1 << 16 && rd.rpos * 2 >= rd.rbuf.len() {
        rd.rbuf.drain(..rd.rpos);
        rt.web_typed_end = rt.web_typed_end.saturating_sub(rd.rpos);
        rd.rpos = 0;
    }
    let ready = |rd: &Reader| {
        let b = &rd.rbuf[rd.rpos..];
        match bytes {
            Some(n) => b.len() >= n,
            // CR at the end: a LF may follow (CR LF), except from a terminal
            None => b.iter().position(|&c| c == b'\n' || c == b'\r' || c == 26).is_some_and(|p| b[p] != b'\r' || p + 1 < b.len() || tty),
        }
    };
    if ready(&rt.stdin) {
        return;
    }
    rt.flush();
    let mut chunk = vec![0u8; 1 << 16];
    let mut stdin = std::io::stdin();
    let rd = &mut rt.stdin;
    while !ready(rd) {
        match stdin.read(&mut chunk) {
            Ok(0) => {
                rd.eof = true;
                return;
            }
            Ok(n) => {
                let first = !STDIN_STARTED.swap(true, std::sync::atomic::Ordering::Relaxed);
                let at = rd.rbuf.len();
                rd.rbuf.extend_from_slice(&chunk[..n]);
                // a file saved as "UTF-8 with BOM" sent to stdin: the mark is no part of the first line
                if first && rd.rbuf[at..].starts_with(b"\xEF\xBB\xBF") {
                    rd.rbuf.drain(at..at + 3);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => {
                rd.eof = true;
                return;
            }
        }
    }
}

/// The first bytes of stdin were read (see [`fill`]).
static STDIN_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// stdin is a terminal (or console): its lines are typed while the program waits.
fn stdin_is_terminal() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *T.get_or_init(|| std::io::IsTerminal::is_terminal(&std::io::stdin()))
    }
    #[cfg(target_arch = "wasm32")]
    false
}

/// A console INPUT answer that does not fit can be answered again: keys are
/// typed (window, page, terminal not yet at its end) or redirected input still
/// has a line.
fn more_input(rt: &mut RtState<'_>) -> bool {
    if typed_input(rt) {
        return true;
    }
    if !rt.web && !rt.window {
        if stdin_is_terminal() {
            return !rt.stdin.eof;
        }
        fill(rt, None);
    }
    let s = &rt.stdin;
    s.rpos < s.rbuf.len() && s.rbuf[s.rpos] != 26
}

/// Prints INPUT's prompt or message where PRINT goes (`newline`: and ends the line).
fn input_text(vm: &mut dyn Host<'_>, text: &[u8], newline: bool) -> R<()> {
    if vm.rt().screen_console() && screen_out(vm) {
        if let Some(r) = super::display::call_id(vm, "SCREENPRINT", super::ids::SCREENPRINT, &[V::S(text.to_vec())]) {
            r?;
        }
        if newline
            && let Some(r) = super::display::call_id(vm, "SCREENNL", super::ids::SCREENNL, &[]) {
                r?;
            }
        return Ok(());
    }
    let rt = vm.rt();
    rt.write(0, text)?;
    if newline {
        rt.write(0, b"\n")?;
    }
    Ok(())
}

/// QBasic's check of a console INPUT answer (`types`: storage type of each
/// variable): one item per variable, separated by commas (a quoted string may
/// hold commas; after its closing quote only spaces may follow), and each
/// numeric item empty (0) or a number its variable can hold.
fn input_answer_ok(line: &[u8], types: &[Vec<u8>]) -> bool {
    let blank = |c: u8| c == b' ' || c == b'\t';
    let mut items: Vec<(&[u8], bool)> = Vec::new();
    let mut p = 0;
    loop {
        while p < line.len() && blank(line[p]) {
            p += 1;
        }
        if p < line.len() && line[p] == b'"' {
            let q = p + 1;
            match line[q..].iter().position(|&c| c == b'"') {
                None => {
                    items.push((&line[q..], true));
                    p = line.len();
                }
                Some(k) => {
                    items.push((&line[q..q + k], true));
                    p = q + k + 1;
                    while p < line.len() && blank(line[p]) {
                        p += 1;
                    }
                    if p < line.len() && line[p] != b',' {
                        return false;
                    }
                }
            }
        } else {
            let e = line[p..].iter().position(|&c| c == b',').map_or(line.len(), |k| p + k);
            let mut t = &line[p..e];
            while let [rest @ .., c] = t
                && blank(*c)
            {
                t = rest;
            }
            items.push((t, false));
            p = e;
        }
        if p >= line.len() {
            break;
        }
        p += 1;
    }
    items.len() == types.len()
        && items.iter().zip(types).all(|(&(t, quoted), ty)| ty.as_slice() == b"str" || (!quoted && input_number_ok(t, ty)))
}

/// A numeric INPUT item: empty, a decimal number (sign, digits with a point,
/// E or D exponent, a type suffix) or &H / &O / &B digits, in the range of
/// the storage type `ty` (an integer is rounded first, as it is stored).
fn input_number_ok(t: &[u8], ty: &[u8]) -> bool {
    if t.is_empty() {
        return true;
    }
    let bits: u32 = match ty {
        b"i8" | b"u8" => 8,
        b"i16" | b"u16" => 16,
        b"i32" | b"u32" => 32,
        b"i64" | b"u64" => 64,
        _ => 0,
    };
    if t[0] == b'&' {
        let (radix, start) = match t.get(1).map(u8::to_ascii_uppercase) {
            Some(b'H') => (16, 2),
            Some(b'O') => (8, 2),
            Some(b'B') => (2, 2),
            _ => (8, 1),
        };
        let mut d = &t[start..];
        if let [rest @ .., b'%' | b'&'] = d {
            d = rest;
        }
        if d.is_empty() {
            return false;
        }
        let mut v: u128 = 0;
        for &c in d {
            let Some(x) = (c as char).to_digit(radix) else { return false };
            v = v * u128::from(radix) + u128::from(x);
            if v > u128::from(u64::MAX) {
                return false;
            }
        }
        // an integer takes its bits (&HFFFF is -1 in an INTEGER, 65535 in an _UNSIGNED one)
        return bits == 0 || v < 1u128 << bits;
    }
    let mut i = 0;
    if matches!(t[0], b'+' | b'-') {
        i = 1;
    }
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < t.len() && t[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - s
    };
    let mut n = digits(&mut i);
    if i < t.len() && t[i] == b'.' {
        i += 1;
        n += digits(&mut i);
    }
    if n == 0 {
        return false;
    }
    if i < t.len() && matches!(t[i], b'E' | b'e' | b'D' | b'd') {
        i += 1;
        if i < t.len() && matches!(t[i], b'+' | b'-') {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return false;
        }
    }
    if i < t.len() && matches!(t[i], b'!' | b'#' | b'%' | b'&') {
        i += 1;
    }
    if i != t.len() {
        return false;
    }
    // as the value is stored: a DOUBLE rounds the last ones below 2^63 and 2^64 up to them
    if bits == 64
        && let Some(n) = super::files::whole_number(t)
    {
        return if ty == b"i64" { i64::try_from(n).is_ok() } else { u64::try_from(n).is_ok() };
    }
    let v = val(t);
    let r = v.round_ties_even();
    match ty {
        b"i8" => (-128.0..=127.0).contains(&r),
        b"u8" => (0.0..=255.0).contains(&r),
        b"i16" => (-32768.0..=32767.0).contains(&r),
        b"u16" => (0.0..=65535.0).contains(&r),
        b"i32" => (-2_147_483_648.0..=2_147_483_647.0).contains(&r),
        b"u32" => (0.0..=4_294_967_295.0).contains(&r),
        b"i64" => (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&r),
        b"u64" => (0.0..18_446_744_073_709_551_616.0).contains(&r),
        b"f32" => v.abs() <= f64::from(f32::MAX),
        b"f80" => true,
        _ => v.is_finite(),
    }
}

fn read_line(f: &mut Reader) -> R<Vec<u8>> {
    let b = &f.rbuf;
    let mut p = f.rpos;
    if p >= b.len() || b[p] == 26 {
        return e(code::INPUT_PAST_END_OF_FILE);
    }
    let mut line = Vec::new();
    while p < b.len() && b[p] != b'\n' && b[p] != b'\r' && b[p] != 26 {
        line.push(b[p]);
        p += 1;
    }
    f.rpos = skip_eol(b, p);
    Ok(line)
}

/// One line of console input. At the end of stdin the console has no end of
/// file: the line is empty, so console INPUT never sees an end of file
/// (the browser runner keeps error 62, it has no more keys to wait for).
fn console_line(rt: &mut RtState<'_>) -> R<Vec<u8>> {
    let s = &rt.stdin;
    if !rt.web && (s.rpos >= s.rbuf.len() || s.rbuf[s.rpos] == 26) {
        return Ok(Vec::new());
    }
    read_line(&mut rt.stdin)
}

/// Consumes one line terminator (CR, LF or CR LF) at `p`.
fn skip_eol(b: &[u8], mut p: usize) -> usize {
    if p < b.len() && b[p] == b'\r' {
        p += 1;
        if p < b.len() && b[p] == b'\n' {
            p += 1;
        }
    } else if p < b.len() && b[p] == b'\n' {
        p += 1;
    }
    p
}

/// One INPUT # item: quoted strings, comma/line separated; numbers also end at a space.
fn read_item(f: &mut Reader, numeric: bool) -> R<Vec<u8>> {
    let b = &f.rbuf;
    let mut p = f.rpos;
    let end = |p: usize| p >= b.len() || b[p] == 26;
    while !end(p) && (b[p] == b' ' || (numeric && (b[p] == b'\r' || b[p] == b'\n'))) {
        p += 1;
    }
    if end(p) {
        return e(code::INPUT_PAST_END_OF_FILE);
    }
    let mut item = Vec::new();
    if b[p] == b'"' {
        p += 1;
        while !end(p) && b[p] != b'"' {
            item.push(b[p]);
            p += 1;
        }
        if !end(p) {
            p += 1;
        }
        while !end(p) && b[p] != b',' && b[p] != b'\r' && b[p] != b'\n' {
            p += 1;
        }
    } else {
        while !end(p) && b[p] != b',' && b[p] != b'\r' && b[p] != b'\n' && !(numeric && b[p] == b' ') {
            item.push(b[p]);
            p += 1;
        }
        while item.last() == Some(&b' ') {
            item.pop();
        }
        if numeric {
            while !end(p) && b[p] == b' ' {
                p += 1;
            }
        }
    }
    if !end(p) && b[p] == b',' {
        p += 1;
    } else {
        p = skip_eol(b, p);
    }
    f.rpos = p;
    Ok(item)
}

/// Runs CALL ABSOLUTE's machine `c` to its end: interrupts go to [`bios_int`],
/// IN and OUT to the ports of INP and OUT, and a closed window ends the program.
fn run_machine(vm: &mut dyn Host<'_>, c: &mut super::cpu::Machine) -> R<()> {
    use super::cpu::{Exit, AX};
    loop {
        match c.run(&mut vm.rt().cmem).map_err(Stop::Err)? {
            Exit::Return => return Ok(()),
            Exit::Int(n) => {
                if bios_int(vm, n, c)? {
                    return Ok(());
                }
            }
            Exit::In { port, size } => {
                let lo = super::dosx::inp(vm, i64::from(port))?.unwrap_or(0xFF) as u32 & 255;
                let v = if size == 8 { lo } else { lo | (super::dosx::inp(vm, i64::from(port) + 1)?.unwrap_or(0xFF) as u32 & 255) << 8 };
                let keep = if size == 8 { !0xFF } else { !0xFFFF };
                c.r[AX] = c.r[AX] & keep | v;
            }
            Exit::Out { port, value, size } => {
                super::dosx::out(vm, i64::from(port), i64::from(value & 255));
                if size > 8 {
                    super::dosx::out(vm, i64::from(port) + 1, i64::from(value >> 8 & 255));
                }
            }
            Exit::Yield => {
                #[cfg(not(target_arch = "wasm32"))]
                if super::window::closed() {
                    close_exit(vm.rt());
                }
            }
        }
    }
}

/// Text written by a BIOS or DOS output function: printed as PRINT prints it.
fn bios_print(vm: &mut dyn Host<'_>, text: &[u8]) -> R<()> {
    call(vm, "PRINTS", vec![V::I(0), V::S(text.to_vec())]).map(|_| ())
}

/// The BIOS key code (scan code high, character low) of what INKEY$ returned.
fn bios_key_code(k: &[u8]) -> u16 {
    match k {
        [0, scan, ..] => u16::from(*scan) << 8,
        [c, ..] => {
            const ROWS: [(&[u8], &[u8], u8); 4] = [
                (b"1234567890-=", b"!@#$%^&*()_+", 0x02),
                (b"qwertyuiop[]", b"QWERTYUIOP{}", 0x10),
                (b"asdfghjkl;'`", b"ASDFGHJKL:\"~", 0x1E),
                (b"\\zxcvbnm,./", b"|ZXCVBNM<>?", 0x2B),
            ];
            let scan = match c {
                27 => 0x01,
                8 => 0x0E,
                9 => 0x0F,
                13 => 0x1C,
                b' ' => 0x39,
                _ => ROWS
                    .iter()
                    .find_map(|(plain, shifted, first)| plain.iter().chain(shifted.iter()).position(|x| x == c).map(|p| first + (p % plain.len()) as u8))
                    .unwrap_or(0),
            };
            u16::from(scan) << 8 | u16::from(*c)
        }
        [] => 0,
    }
}

/// The next key for INT 16h / INT 21h: `wait` until there is one; `remove`
/// takes it, otherwise it stays for the next read.
fn bios_read_key(vm: &mut dyn Host<'_>, wait: bool, remove: bool) -> R<Option<u16>> {
    loop {
        if let Some(k) = vm.rt().bios_key {
            if remove {
                vm.rt().bios_key = None;
            }
            return Ok(Some(k));
        }
        let k = match call(vm, "INKEY$", vec![])? {
            Some(V::S(s)) if !s.is_empty() => Some(bios_key_code(&s)),
            _ => None,
        };
        if let Some(k) = k {
            if !remove {
                vm.rt().bios_key = Some(k);
            }
            return Ok(Some(k));
        }
        if !wait {
            return Ok(None);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if super::window::closed() {
            close_exit(vm.rt());
        }
        qb_runtime::systime::sleep_ms(5);
    }
}

/// Answers software interrupt `n` of CALL ABSOLUTE or CALL INTERRUPT[X] on the
/// registers of `c`: the mouse (INT 33h, functions 0 and 3), DOS character
/// output, keyboard, date, time, version and exit (INT 21h functions 01h, 02h,
/// 06h, 07h, 08h, 09h, 0Bh, 2Ah, 2Ch, 30h, 4Ch), video mode, cursor and
/// character output (INT 10h functions 00h, 02h, 03h, 09h, 0Ah, 0Eh, 0Fh) and
/// the keyboard (INT 16h functions 00h-02h, 10h-12h). Others leave the registers
/// as they are. `true`: the routine ends (INT 20h, INT 21h function 4Ch).
fn bios_int(vm: &mut dyn Host<'_>, n: u8, c: &mut super::cpu::Machine) -> R<bool> {
    use super::cpu::{AX, BX, CX, DS, DX, ZF};
    let ah = c.r[AX] >> 8 & 255;
    let (al, dl) = (c.r[AX] & 255, c.r[DX] & 255);
    let set8 = |c: &mut super::cpu::Machine, k: usize, high: bool, v: u32| {
        c.r[k] = if high { c.r[k] & !0xFF00 | (v & 255) << 8 } else { c.r[k] & !0xFF | (v & 255) };
    };
    let set16 = |c: &mut super::cpu::Machine, k: usize, v: u32| c.r[k] = c.r[k] & !0xFFFF | (v & 0xFFFF);
    match (n, ah) {
        (0x33, _) => {
            let rt = vm.rt();
            rt.input.pump(&mut rt.cmem[..]);
            let mouse = rt.input.latest_mouse();
            let page = rt.display.mouse_page();
            int33(&mut c.r, mouse, page);
        }
        (0x20, _) | (0x21, 0x4C) => return Ok(true),
        (0x21, 0x02) => {
            bios_print(vm, &[dl as u8])?;
            set8(c, AX, false, dl);
        }
        (0x21, 0x06) if dl != 0xFF => {
            bios_print(vm, &[dl as u8])?;
            set8(c, AX, false, dl);
        }
        (0x21, 0x01 | 0x06 | 0x07 | 0x08) => {
            // 06h with DL = FFh: a key if there is one (ZF clear), else ZF set
            let wait = ah != 0x06;
            let k = bios_read_key(vm, wait, true)?;
            let ch = k.map_or(0, |k| u32::from(k & 255));
            set8(c, AX, false, ch);
            c.flags = if k.is_some() { c.flags & !ZF } else { c.flags | ZF };
            if ah == 0x01 && k.is_some() {
                bios_print(vm, &[ch as u8])?;
            }
        }
        (0x21, 0x09) => {
            // the text at DS:DX up to "$"
            let rt = vm.rt();
            let base = usize::from(c.s[DS]) * 16;
            let mut text = Vec::new();
            for k in 0..0x10000usize {
                let b = rt.cmem.get(base + ((c.r[DX] as usize + k) & 0xFFFF)).copied().unwrap_or(b'$');
                if b == b'$' {
                    break;
                }
                text.push(b);
            }
            bios_print(vm, &text)?;
            set8(c, AX, false, u32::from(b'$'));
        }
        (0x21, 0x0B) => {
            let k = bios_read_key(vm, false, false)?;
            set8(c, AX, false, if k.is_some() { 0xFF } else { 0 });
        }
        (0x21, 0x2A) => {
            // DATE$ is "mm-dd-yyyy" (the program's clock, as DATE$ shows it)
            let d = qb_runtime::systime::date_string();
            let num = |r: std::ops::Range<usize>| d.get(r).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let (m, day, y) = (num(0..2), num(3..5), num(6..10));
            // weekday (0 = Sunday), Sakamoto's method
            const T: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
            let yy = if m < 3 { y.saturating_sub(1) } else { y };
            let wd = (yy + yy / 4 - yy / 100 + yy / 400 + T[(m.clamp(1, 12) - 1) as usize] + day) % 7;
            set16(c, CX, y);
            set8(c, DX, true, m);
            set8(c, DX, false, day);
            set8(c, AX, false, wd);
        }
        (0x21, 0x2C) => {
            // TIME$ is "hh:mm:ss"; hundredths from TIMER
            let t = qb_runtime::systime::time_string();
            let num = |r: std::ops::Range<usize>| t.get(r).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let secs = timer_now(Some(0.01)).unwrap_or(0.0);
            set8(c, CX, true, num(0..2));
            set8(c, CX, false, num(3..5));
            set8(c, DX, true, num(6..8));
            set8(c, DX, false, ((secs.fract() * 100.0) as u32).min(99));
        }
        (0x21, 0x30) => {
            // MS-DOS 5.0, as QBasic's
            set16(c, AX, 0x0005);
            set16(c, BX, 0);
            set16(c, CX, 0);
        }
        (0x10, 0x00) => {
            // the SCREEN a BIOS mode stands for; a console program has no screen to switch
            let mode = match al & 0x7F {
                0..=3 | 7 => Some(0),
                4 | 5 => Some(1),
                6 => Some(2),
                0x0D => Some(7),
                0x0E => Some(8),
                0x0F => Some(10),
                0x10 => Some(9),
                0x11 => Some(11),
                0x12 => Some(12),
                0x13 => Some(13),
                _ => None,
            };
            if let Some(m) = mode
                && !vm.rt().console_only
            {
                call(vm, "qbg_screen", [m, 0, 0, 0, 0, 1].into_iter().map(V::I).collect())?;
            }
        }
        (0x10, 0x02) => {
            let (row, col) = (c.r[DX] >> 8 & 255, dl);
            call(vm, "qbg_sub_locate", [i64::from(row) + 1, i64::from(col) + 1, 0, 0, 0, 3].into_iter().map(V::I).collect())?;
        }
        (0x10, 0x03) => {
            let row = call(vm, "CSRLIN", vec![])?.map_or(1, |v| v.i());
            let col = call(vm, "POS", vec![V::I(0)])?.map_or(1, |v| v.i());
            set8(c, DX, true, (row - 1).clamp(0, 255) as u32);
            set8(c, DX, false, (col - 1).clamp(0, 255) as u32);
            // the standard underline cursor
            set16(c, CX, 0x0607);
        }
        (0x10, 0x09 | 0x0A) => {
            // AL written CX times from the cursor, which stays where it was
            let row = call(vm, "CSRLIN", vec![])?.map_or(1, |v| v.i());
            let col = call(vm, "POS", vec![V::I(0)])?.map_or(1, |v| v.i());
            let times = (c.r[CX] & 0xFFFF) as usize;
            bios_print(vm, &vec![al as u8; times])?;
            call(vm, "qbg_sub_locate", [row, col, 0, 0, 0, 3].into_iter().map(V::I).collect())?;
        }
        (0x10, 0x0E) => bios_print(vm, &[al as u8])?,
        (0x10, 0x0F) => {
            let (mode, cols, _) = bios_video(&vm.rt().display);
            set8(c, AX, false, u32::from(mode));
            set8(c, AX, true, u32::from(cols));
            set8(c, BX, true, 0);
        }
        (0x16, 0x00 | 0x10) => {
            let k = bios_read_key(vm, true, true)?.unwrap_or(0);
            set16(c, AX, u32::from(k));
        }
        (0x16, 0x01 | 0x11) => {
            let k = bios_read_key(vm, false, false)?;
            if let Some(k) = k {
                set16(c, AX, u32::from(k));
                c.flags &= !ZF;
            } else {
                c.flags |= ZF;
            }
        }
        (0x16, 0x02 | 0x12) => {
            let rt = vm.rt();
            rt.input.pump(&mut rt.cmem[..]);
            let flags = u32::from(rt.cmem[0x417]);
            set8(c, AX, false, flags);
        }
        _ => {}
    }
    Ok(false)
}
/// INT 33h of CALL ABSOLUTE: a minimal DOS mouse driver (AX 0 reset:
/// AX=-1, BX=2 buttons; 3 status: BX buttons, CX/DX position; 1, 2, 7, 8 and
/// the rest do nothing). `mouse`: latest (x, y, buttons) in page pixels;
/// `page`: (text, mode, width, height, font width, font height).
fn int33(reg: &mut [u32; 8], mouse: (i32, i32, u32), page: Option<(bool, u16, i32, i32, i32, i32)>) {
    let set = |reg: &mut [u32; 8], i: usize, v: i32| reg[i] = reg[i] & !0xFFFF | (v as u32 & 0xFFFF);
    const AX: usize = 0;
    const CX: usize = 1;
    const DX: usize = 2;
    const BX: usize = 3;
    match reg[AX] & 0xFFFF {
        0 => {
            set(reg, AX, -1);
            set(reg, BX, 2);
        }
        3 => {
            let (x, y, b) = mouse;
            set(reg, BX, (b & 1) as i32 + if b & 4 != 0 { 2 } else { 0 });
            let (text, mode, w, h, fw, fh) = page.unwrap_or((true, 0, 80, 25, 8, 16));
            let (cx, dx) = if text {
                // 8 units per character cell, whatever the font
                ((x * 8 / fw.max(1)).min(w * 8 - 1), (y * 8 / fh.max(1)).min(h * 8 - 1))
            } else if matches!(mode, 1 | 7 | 13) {
                (x * 2, y)
            } else {
                (x, y)
            };
            set(reg, CX, cx);
            set(reg, DX, dx);
        }
        _ => {}
    }
}

/// Empty keyboard polls in one millisecond past which a loop counts as only waiting.
const IDLE_POLLS: u32 = 50;

/// A loop that does nothing but wait for a key (`DO: k$ = INKEY$: LOOP UNTIL k$ <> ""`)
/// gives the processor back: past `IDLE_POLLS` empty polls within one millisecond,
/// the poll waits a millisecond, so the loop takes about 1% of a core instead of all
/// of it, and a key still answers within a millisecond or two. A loop that does real
/// work between its polls (a game frame) never polls that often and keeps its speed.
fn idle_poll(rt: &mut RtState<'_>, empty: bool) {
    if !empty {
        rt.idle_polls = 0;
        return;
    }
    let now = qb_runtime::systime::ticks();
    if now != rt.idle_ms {
        rt.idle_ms = now;
        rt.idle_polls = 0;
    }
    rt.idle_polls += 1;
    if rt.idle_polls > IDLE_POLLS {
        rt.flush();
        qb_runtime::systime::sleep_ms(1);
    }
}

/// Keyboard, mouse and frame-rate builtins (rt/input.rs).
fn input_call<'a>(vm: &mut dyn Host<'a>, name: &str, a: &[V]) -> Option<R<Option<V>>> {
    let rt = vm.rt();
    if rt.web && matches!(name, "INKEY$" | "qbs_inkey" | "func__keyhit" | "func__keydown" | "func__mouseinput") {
        // browser runner: a program polling the keyboard in a loop still shows its frames
        let now = qb_runtime::systime::ticks();
        if now - rt.web_frame_at >= 33 && rt.display.started && rt.display.autodisplay != 0 {
            rt.web_frame_at = now;
            rt.display.capture(qb_runtime::gfx::capture::KIND_DISPLAY);
        }
    }
    let cm = &mut rt.cmem[..];
    let v = match name {
        "INKEY$" | "qbs_inkey" => {
            // a prompt printed before the program waits for a key
            if rt.out_dirty {
                let _ = rt.out.flush();
                rt.out_dirty = false;
            }
            let cm = &mut rt.cmem[..];
            let k = rt.input.inkey(cm);
            #[cfg(not(target_arch = "wasm32"))]
            if k.is_empty()
                && let Some(c) = console_key(rt, false)
            {
                return Some(Ok(Some(V::S(c))));
            }
            idle_poll(rt, k.is_empty());
            V::S(k)
        }
        "func__keyhit" => {
            rt.input.pump(cm);
            let k = qb_runtime::keybuf::qb_keyhit_pop();
            idle_poll(rt, k == 0);
            V::I(i64::from(k))
        }
        "func__keydown" => {
            rt.input.pump(cm);
            let x = a[0].i();
            if x <= 0 {
                return Some(e(code::ILLEGAL_FUNCTION_CALL));
            }
            V::I(if qb_runtime::keybuf::qb_keyheld(x as u32) != 0 { -1 } else { 0 })
        }
        // the mouse functions take an optional pipe handle as their last argument
        "func__mouseinput" | "func__mousewheel" | "func__mousex" | "func__mousey" | "func__mousemovementx" | "func__mousemovementy" => {
            rt.input.pump(cm);
            let q = match rt.input.queue(a[0].i(), a[1].i() != 0) {
                Ok(q) => q,
                Err(x) => return Some(Err(x)),
            };
            match name {
                "func__mouseinput" => V::I(if rt.input.mouseinput(q) { -1 } else { 0 }),
                "func__mousewheel" => V::I(i64::from(rt.input.mousewheel(q))),
                "func__mousemovementx" => V::F(f64::from(rt.input.mouse_movement(q).0)),
                "func__mousemovementy" => V::F(f64::from(rt.input.mouse_movement(q).1)),
                _ => {
                    let (x, y) = rt.input.mouse_xy(q);
                    // inside the page; a text page counts in character cells from 1
                    let (w, h) = rt.display.display_size();
                    let (x, y) = (x.clamp(0, (w - 1).max(0)), y.clamp(0, (h - 1).max(0)));
                    let (x, y) = match rt.display.mouse_page() {
                        Some((true, _, _, _, fw, fh)) => (x / fw.max(1) + 1, y / fh.max(1) + 1),
                        _ => (x, y),
                    };
                    V::F(f64::from(if name == "func__mousex" { x } else { y }))
                }
            }
        }
        "func__mousebutton" => {
            rt.input.pump(cm);
            let i = a[0].i();
            if i < 1 {
                return Some(e(code::ILLEGAL_FUNCTION_CALL));
            }
            match rt.input.queue(a[1].i(), a[2].i() != 0) {
                Ok(q) => V::I(if rt.input.mousebutton(q, i as i32) { -1 } else { 0 }),
                Err(x) => return Some(Err(x)),
            }
        }
        "func__mousepipeopen" => V::I(i64::from(rt.input.pipe_open())),
        "sub__mouseinputpipe" | "sub__mousepipeclose" => {
            let r = rt.input.queue(a[0].i(), true).and_then(|q| if name == "sub__mouseinputpipe" { rt.input.pipe_pass(q) } else { rt.input.pipe_close(q) });
            return Some(r.map(|_| None));
        }
        // _DEVICES and the functions that read a device: from the first use on the
        // game controllers are watched too
        "func__devices" | "func__device" | "func__deviceinput" | "func__button" | "func__buttonchange" | "func__axis" | "func__wheel"
        | "func__lastbutton" | "func__lastaxis" | "func__lastwheel" | "func_stick" | "func_strig" => {
            rt.input.devices.controllers = true;
            rt.input.pump(cm);
            let d = &mut rt.input.devices;
            let (n, passed) = (a.first().map_or(0, |v| v.i() as i32), a.get(1).is_some_and(|v| v.i() != 0));
            let r = match name {
                "func__devices" => Ok(V::I(i64::from(d.count()))),
                "func__device" => d.name(n, passed).map(V::S),
                "func__deviceinput" => d.input(n, passed).map(|v| V::I(i64::from(v))),
                "func__button" => d.button_down(n, passed).map(|v| V::I(i64::from(v))),
                "func__buttonchange" => d.button_change(n, passed).map(|v| V::I(i64::from(v))),
                "func__axis" => d.axis(n, passed, false).map(|v| V::F(f64::from(v))),
                "func__wheel" => d.axis(n, passed, true).map(|v| V::F(f64::from(v))),
                "func__lastbutton" => d.last(n, passed, 0).map(|v| V::I(i64::from(v))),
                "func__lastaxis" => d.last(n, passed, 1).map(|v| V::I(i64::from(v))),
                "func__lastwheel" => d.last(n, passed, 2).map(|v| V::I(i64::from(v))),
                // STICK(n[, axis pair]) and STRIG(n[, controller]): (n, option, passed)
                _ => {
                    let (option, passed) = (a[1].i(), a[2].i() != 0);
                    if !(0..=65535).contains(&a[0].i()) || (passed && !(1..=65535).contains(&option)) {
                        e(code::ILLEGAL_FUNCTION_CALL)
                    } else if name == "func_stick" {
                        Ok(V::I(i64::from(d.stick(n, if passed { option as i32 } else { 1 }))))
                    } else {
                        Ok(V::I(i64::from(d.strig(n, passed.then_some(option as i32)))))
                    }
                }
            };
            return Some(r.map(Some));
        }
        "func__freetimer" => V::I(i64::from(qb_runtime::events::timers().alloc())),
        "sub_timer" => {
            // TIMER[(n)] ON|OFF|STOP|FREE: (n, option 1..4, passed)
            let i = if a[2].i() == 0 { 0 } else { a[0].i() as i32 };
            if let Err(c) = qb_runtime::events::timers().statement(i, a[1].i() as i32) {
                return Some(e(c));
            }
            return Some(Ok(None));
        }
        "sub_key" => {
            // KEY(n) ON|OFF|STOP (n, option 1..3): the VM delivers trapped keys at safe points
            let k = a[0].i();
            if !(0..=31).contains(&k) {
                return Some(e(code::ILLEGAL_FUNCTION_CALL));
            }
            let option = a[1].i() as i32;
            if let Err(c) = qb_runtime::events::with_onkeys(|keys| qb_runtime::events::key_statement(keys, k as i32, option)) {
                return Some(e(c));
            }
            return Some(Ok(None));
        }
        "DELAYBEGIN" => {
            // _DELAY s: the deadline in ms; the emitter loops on DELAYSTEP so events run
            let s = a[0].f();
            if !(0.0..=2147483.647).contains(&s) {
                return Some(e(code::ILLEGAL_FUNCTION_CALL));
            }
            if rt.web && rt.display.started && rt.display.autodisplay != 0 {
                rt.display.capture(qb_runtime::gfx::capture::KIND_DISPLAY);
            }
            V::F(qb_runtime::systime::ticks() as f64 + s * 1000.0)
        }
        "DELAYSTEP" => {
            // sleeps at most 9 ms; 1 while the deadline is ahead
            rt.input.pump(cm);
            let left = a[0].f() - qb_runtime::systime::ticks() as f64;
            if left <= 0.0 {
                V::I(0)
            } else {
                qb_runtime::systime::sleep_ms(left.clamp(1.0, 9.0) as u64);
                V::I(1)
            }
        }
        "sub__limit" => {
            // _LIMIT fps: sleep until 1/fps after the previous frame
            let fps = a[0].f();
            rt.input.pump(cm);
            if fps <= 0.0 || 1000.0 / fps > 60000.0 {
                return Some(e(code::ILLEGAL_FUNCTION_CALL));
            }
            if fps > 0.0 {
                // browser runner: the frame drawn so far is shown before the wait
                if rt.web && rt.display.started && rt.display.autodisplay != 0 {
                    rt.display.capture(qb_runtime::gfx::capture::KIND_DISPLAY);
                }
                // Monotonic ms (qb_runtime::systime also serves the browser build). The
                // frame time keeps its fraction and each frame is due one frame time
                // after the last one was: in whole ms from the end of the sleep,
                // _LIMIT 60 ran at 62.5 frames a second and anything over 1000 at full speed.
                let frame = 1000.0 / fps;
                let now = qb_runtime::systime::ticks() as f64;
                let due = match rt.limit_last {
                    // a program that fell behind does not run fast to catch up
                    Some(last) => (last + frame).max(now - frame),
                    None => now,
                };
                if due > now {
                    // what was printed goes out before the wait (into a file, a loop that only
                    // waits lost it all when stopped with Ctrl+C)
                    rt.flush();
                    qb_runtime::systime::sleep_ms((due - now) as u64);
                }
                rt.limit_last = Some(due);
            }
            return Some(Ok(None));
        }
        _ => return None,
    };
    Some(Ok(Some(v)))
}

/// Math and bit builtins named by their registry/libm callnames (`_ACOS`, `_D2R`,
/// `_SEC`, `_SHL`, `_STRCMP`, ...), computed in double as in QB64.
fn math_call(name: &str, a: &[V]) -> Option<R<Option<V>>> {
    let x = |k: usize| a[k].f();
    let f80 = |v: f64| Some(Ok(Some(V::X(qb_float80::F80::from_f64(v)))));
    let bad = || Some(e(code::ILLEGAL_FUNCTION_CALL));
    let v = a.first().map_or(0.0, V::f);
    match name {
        "acos" => f80(v.acos()),
        "asin" => f80(v.asin()),
        "ceil" => f80(v.ceil()),
        "sinh" => f80(v.sinh()),
        "cosh" => f80(v.cosh()),
        "tanh" => f80(v.tanh()),
        "asinh" => f80(v.asinh()),
        "acosh" => f80(v.acosh()),
        "atanh" => f80(v.atanh()),
        "atan2" => f80(v.atan2(x(1))),
        "hypot" => f80(v.hypot(x(1))),
        "func_deg2rad" => f80(v * 0.017453292519943295),
        "func_rad2deg" => f80(v * 57.29577951308232),
        "func_deg2grad" => f80(v * 1.111111111111111),
        "func_grad2deg" => f80(v * 0.9),
        "func_rad2grad" => f80(v * 63.66197723675816),
        "func_grad2rad" => f80(v * 0.01570796326794896),
        "func_arcsec" | "func_arccsc" => {
            // no angle has a secant or cosecant between -1 and 1
            if v.is_nan() || v.abs() < 1.0 {
                return bad();
            }
            f80(if name == "func_arcsec" { v.recip().acos() } else { v.recip().asin() })
        }
        "func_arccot" => f80(2.0 * 1f64.atan() - v.atan()),
        "func_sech" => f80(v.cosh().recip()),
        "func_csch" | "func_coth" => {
            if v == 0.0 {
                return bad();
            }
            f80(if name == "func_csch" { v.sinh().recip() } else { v.tanh().recip() })
        }
        "func_sec" | "func_csc" | "func_cot" => {
            let d = match name {
                "func_sec" => v.cos(),
                "func_csc" => v.sin(),
                _ => v.tan(),
            };
            if d == 0.0 {
                return bad();
            }
            f80(1.0 / d)
        }
        "func_pi" => {
            let pi = std::f64::consts::PI;
            Some(Ok(Some(V::F(if a[1].i() != 0 { pi * v } else { pi }))))
        }
        "func__shl" | "func__shr" | "func__setbit" | "func__resetbit" | "func__togglebit" | "func__readbit" => {
            let (n, b) = (a[0].i() as u64, (a[1].i() as u32) & 63);
            let r = match name {
                "func__shl" => n << b,
                "func__shr" => n >> b,
                "func__setbit" => n | 1 << b,
                "func__resetbit" => n & !(1 << b),
                "func__togglebit" => n ^ 1 << b,
                _ => {
                    if n & 1 << b != 0 {
                        u64::MAX
                    } else {
                        0
                    }
                }
            };
            Some(Ok(Some(V::I(r as i64))))
        }
        "func__str_compare" | "func__str_nc_compare" => Some(Ok(Some(V::I(str_compare(a[0].s(), a[1].s(), name == "func__str_nc_compare"))))),
        _ => None,
    }
}

/// `_STRCMP` (`nocase` false) / `_STRICMP` (`nocase` true): -1, 0 or 1.
fn str_compare(p: &[u8], q: &[u8], nocase: bool) -> i64 {
    let o = if nocase { p.to_ascii_lowercase().cmp(&q.to_ascii_lowercase()) } else { p.cmp(q) };
    o as i64
}

static PROGRAM_ARGS: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
static PROGRAM_EXE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// The program file when the launcher started this runner from its cache folder.
pub fn set_program_exe(path: std::path::PathBuf) {
    let _ = PROGRAM_EXE.set(path);
}

/// The program's argv as BASIC sees it: [program, args...]. `qb-exec prog.qir a b`
/// sets it to [prog.qir, a, b] (`set_program_args`); a packaged program uses its own argv.
/// The system's own bytes (`osstr`): `std::env::args` panicked on an argument that is
/// not Unicode (a Latin-1 file name on Linux).
pub(crate) fn program_args() -> &'static [Vec<u8>] {
    PROGRAM_ARGS.get_or_init(|| {
        let mut a: Vec<Vec<u8>> = std::env::args_os().map(|s| qb_runtime::osstr::bytes_of(&s)).collect();
        // COMMAND$(0) is the executable's full path (as QB64's GetModuleFileName), also
        // when the program was started through PATH by its bare name, or with no argv;
        // the program file, not the runner the launcher unpacked into its cache
        if let Some(exe) = PROGRAM_EXE.get().cloned().or_else(|| std::env::current_exe().ok()) {
            let exe = qb_runtime::osstr::bytes_of(exe.as_os_str());
            match a.first_mut() {
                Some(first) => *first = exe,
                None => a.push(exe),
            }
        }
        if a.is_empty() {
            a.push(Vec::new());
        }
        a
    })
}

static START_DIR: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

/// `_STARTDIR$`: the current directory when the program started (a later CHDIR
/// does not change it). The VM records it when it is created.
pub(crate) fn start_dir() -> &'static [u8] {
    START_DIR.get_or_init(qb_runtime::hostfs::current_dir)
}

/// BIOS data area bytes that follow the machine, brought up to date before a
/// PEEK of address `at` (linear): the video mode `&H449`, the text columns
/// `&H44A` (a word) and the rows minus one `&H484` of the visible screen, and
/// the timer tick count `&H46C` (a dword, ticks since midnight in the steps of
/// plain TIMER, so `PEEK` and `TIMER` agree) with the midnight flag `&H470`.
pub(crate) fn refresh_bios(rt: &mut RtState<'_>, at: usize) {
    match at {
        0x449..=0x44B | 0x484 => {
            let (mode, cols, rows) = bios_video(&rt.display);
            rt.cmem[0x449] = mode;
            rt.cmem[0x44A..0x44C].copy_from_slice(&cols.to_le_bytes());
            rt.cmem[0x484] = rows.saturating_sub(1);
        }
        0x46C..=0x470 => {
            let t = timer_now(None).unwrap_or(0.0);
            let ticks = (t * 18.2).round() as u32;
            rt.cmem[0x46C..0x470].copy_from_slice(&ticks.to_le_bytes());
            rt.cmem[0x470] = 0;
        }
        _ => {}
    }
}

/// BIOS video mode, text columns and text rows of the screen `d` shows. Screens
/// without a BIOS mode (`_NEWIMAGE` 256-colour and 32-bit) read as mode `&H13`.
fn bios_video(d: &super::display::Display) -> (u8, u16, u8) {
    if !d.started {
        return (3, 80, 25);
    }
    // SAFETY: the display page of a started screen is a live registry entry.
    let p = unsafe { &*d.display_page() };
    let mode = match p.compatible_mode {
        0 => 3,
        1 => 4,
        2 => 6,
        7 => 0x0D,
        8 => 0x0E,
        9 => 0x10,
        10 => 0x0F,
        11 => 0x11,
        12 => 0x12,
        _ => 0x13,
    };
    if p.compatible_mode == 0 {
        return (mode, p.width, u8::try_from(p.height).unwrap_or(u8::MAX));
    }
    let fh = if matches!(p.font, 8 | 14 | 16) { p.font as u16 } else { 16 };
    (mode, p.width / 8, u8::try_from(p.height / fh).unwrap_or(u8::MAX))
}

/// TIMER now at `accuracy` (None: plain TIMER), from the 64-bit tick count:
/// no jump when a 32-bit count would wrap (49.7 days).
fn timer_now(accuracy: Option<f64>) -> Result<f64, i32> {
    let (first, day) = timer_origin();
    let elapsed = qb_runtime::systime::ticks().saturating_sub(first).max(0) as u64;
    qb_runtime::timer::timer_ms(elapsed, day, accuracy)
}

/// TIMER's reference, taken at the first TIMER call: the millisecond tick count and the
/// local time of day in milliseconds at that moment (`qb_runtime::timer` adds the ticks
/// that passed since). The time of day includes the offset `TIME$ =` / `DATE$ =` set.
fn timer_origin() -> (i64, u32) {
    static ORIGIN: std::sync::OnceLock<(i64, u32)> = std::sync::OnceLock::new();
    let (first, day) = *ORIGIN.get_or_init(|| {
        use qb_runtime::systime;
        let now = systime::unix_time();
        let secs = now.floor();
        let day = systime::day_ms(systime::local_hms(secs as i64)) + ((now - secs) * 1000.0) as u32;
        (systime::ticks(), day)
    });
    let day = (i64::from(day) + qb_runtime::systime::clock_offset_ms()).rem_euclid(86_400_000) as u32;
    (first, day)
}

/// The writer the program prints to is the process stdout (see [`crate::print_to_stdout`]).
pub(crate) static STDOUT_TEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets the program's argv (first call wins), as the system gave it.
pub fn set_program_args(args: Vec<std::ffi::OsString>) {
    let _ = PROGRAM_ARGS.set(args.iter().map(|a| qb_runtime::osstr::bytes_of(a)).collect());
}

/// `qb_func_instr` (qbs.rs) on slices.
pub(crate) fn qb_instr(start: i32, s: &[u8], t: &[u8], passed: bool) -> i32 {
    let mut start = if passed { start } else { 1 };
    let (slen, tlen) = (s.len() as i32, t.len() as i32);
    if slen == 0 {
        return 0;
    }
    if start < 1 {
        start = 1;
        if tlen == 0 {
            return 0;
        }
    }
    if start > slen {
        return 0;
    }
    if tlen == 0 {
        return start;
    }
    if start + tlen - 1 > slen {
        return 0;
    }
    // memchr's searcher, not a compare at each position: INSTR over a long string
    // (and the compiler's own line scans) ran at well under a byte per nanosecond
    let hay = &s[start as usize - 1..];
    let found = if let [c] = t { memchr::memchr(*c, hay) } else { memchr::memmem::find(hay, t) };
    found.map_or(0, |p| p as i32 + start)
}

/// `qb_func__instrrev` (qbs.rs) on slices.
pub(crate) fn qb_instrrev(start: i32, s: &[u8], t: &[u8], passed: bool) -> i32 {
    let (slen, tlen) = (s.len() as i32, t.len() as i32);
    if slen == 0 || tlen > slen {
        return 0;
    }
    let mut start = start;
    if !passed {
        if tlen == slen && s == t {
            return 1;
        }
        start = slen - tlen + 1;
    }
    if start < 1 || start > slen {
        start = slen - tlen + 1;
    }
    if tlen == 0 {
        return start - 1;
    }
    if start + tlen - 1 > slen {
        start = slen - tlen + 1;
    }
    // the last match that starts at or before `start` (matches may overlap)
    let end = (start + tlen - 1) as usize;
    memchr::memmem::rfind(&s[..end], t).map_or(0, |p| p as i32 + 1)
}

#[cfg(test)]
mod string_tests {
    use super::{midset_into, trimmed_end};

    #[test]
    fn trimmed_end_matches_a_byte_by_byte_scan() {
        for len in 0..80 {
            for keep in 0..=len {
                let mut s = vec![b' '; len];
                if keep > 0 {
                    s[keep - 1] = b'x';
                }
                let want = s.iter().rposition(|c| *c != b' ').map_or(0, |p| p + 1);
                assert_eq!(trimmed_end(&s), want, "len {len} keep {keep}");
            }
        }
    }

    #[test]
    fn midset_into_reuses_the_buffer() {
        let mut dst = b"old contents".to_vec();
        assert_eq!(midset_into(b"abcdef", 2, None, b"XYZW", &mut dst), Ok(()));
        assert_eq!(dst, b"aXYZWf");
        assert_eq!(midset_into(b"abcdef", 5, None, b"XYZW", &mut dst), Ok(()));
        assert_eq!(dst, b"abcdXY");
        assert_eq!(midset_into(b"abcdef", 2, Some(1), b"XYZW", &mut dst), Ok(()));
        assert_eq!(dst, b"aXcdef");
        assert!(midset_into(b"abc", 0, None, b"X", &mut dst).is_err());
        assert!(midset_into(b"abc", 4, None, b"X", &mut dst).is_err());
        assert!(midset_into(b"abc", 1, Some(-1), b"X", &mut dst).is_err());
    }
}

#[cfg(test)]
mod int33_tests {
    use super::int33;

    #[test]
    fn reset_reports_a_two_button_mouse() {
        let mut r = [0u32; 8];
        int33(&mut r, (0, 0, 0), None);
        assert_eq!((r[0], r[3]), (0xFFFF, 2));
    }

    #[test]
    fn status_scales_text_cells_to_8_units_and_maps_buttons() {
        let mut r = [3u32, 0, 0, 0, 0, 0, 0, 0];
        // right button down (bit 2), 8x16 font: x 100 -> 100, y 48 -> 24
        int33(&mut r, (100, 48, 4), Some((true, 0, 80, 25, 8, 16)));
        assert_eq!((r[3], r[1], r[2]), (2, 100, 24));
        // clamped to the last cell
        let mut r = [3u32, 0, 0, 0, 0, 0, 0, 0];
        int33(&mut r, (5000, 5000, 1), Some((true, 0, 80, 25, 8, 16)));
        assert_eq!((r[3], r[1], r[2]), (1, 639, 199));
        // SCREEN 12: pixels as they are
        let mut r = [3u32, 0, 0, 0, 0, 0, 0, 0];
        int33(&mut r, (10, 20, 0), Some((false, 12, 640, 480, 8, 16)));
        assert_eq!((r[1], r[2]), (10, 20));
    }
}

/// The shell running command line `cmd` (SHELL, CHAIN, RUN): `cmd /s /c "<cmd>"`
/// (`qb_runtime::shell::cmd_arguments`) with the line passed as written (std's argument
/// quoting would escape the quotes in it), or `sh -c <cmd>` with the program's bytes.
pub(crate) fn shell_command(cmd: &[u8]) -> std::process::Command {
    // the other program may read files this one wrote through a file number
    qb_runtime::gfs::flush_pending();
    // the other program gets the terminal in line mode, with echo
    qb_runtime::console::keys::key_mode_off();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd");
        c.raw_arg(qb_runtime::osstr::os_string(&qb_runtime::shell::cmd_arguments(cmd)));
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg(qb_runtime::osstr::os_string(cmd));
        c
    }
}

#[cfg(all(test, windows))]
mod shell_tests {
    #[test]
    fn quotes_in_a_shell_command_reach_cmd_as_written() {
        let o = super::shell_command(b"echo \"x y\"").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim_end(), "\"x y\"");
    }

    #[test]
    fn a_quoted_program_path_with_quoted_arguments_runs() {
        // "C:\Program Files\..." "a b" lost its first and last quote to cmd /c
        let d = std::env::temp_dir().join(format!("qb_test_{}_shell ใน โฟลเดอร์", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("show args.cmd");
        std::fs::write(&f, b"@echo [%~1][%~2]\r\n").unwrap();
        let quoted = format!("\"{}\" \"p q\" r", f.display());
        let o = super::shell_command(quoted.as_bytes()).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim_end(), "[p q][r]");
        // a line the program wrapped in one more pair itself, as QB64 programs had to
        let wrapped = format!("\"{quoted}\"");
        let o = super::shell_command(wrapped.as_bytes()).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim_end(), "[p q][r]");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod route_tests {
    use super::super::ids;
    use super::{pure, Pure, Stop, DIRECT, R, V};

    /// A VM to call builtins on (a program that does nothing).
    fn with_vm(f: impl FnOnce(&mut crate::vm::Vm<'_, '_>)) -> Vec<u8> {
        let src = qb_ir::parse("QIR 1\nmeta console only\nfunc main\nline 1\nend\nendfunc\n").unwrap();
        let m = crate::lower(&src).unwrap();
        let mut out = Vec::new();
        {
            let mut vm = crate::vm::Vm::new(&m, &mut out);
            f(&mut vm);
        }
        out
    }

    /// The module of `call_from`'s chain (or `input_call`) that answers builtin `n`
    /// called with `a`, if any. These are the modules a VM skips for a builtin of
    /// [`DIRECT`] and for the numeric builtins `pure_call` runs.
    fn answered_by(vm: &mut crate::vm::Vm<'_, '_>, n: &'static str, a: &[V]) -> Option<&'static str> {
        let id = ids::of(n);
        let probes: [(&str, Option<R<Option<V>>>); 10] = [
            ("display", super::super::display::call_id(vm, n, id, a)),
            ("dosx", super::super::dosx::call(vm, n, a)),
            ("winx", super::super::winx::call(vm, n, a)),
            ("audiox", super::super::audiox::call(vm, n, a)),
            ("scene3d", super::super::scene3d::call(vm, n, a)),
            ("netx", super::super::netx::call(vm, n, a)),
            ("files", super::super::files::call(vm, n, a)),
            ("memx", super::super::memx::call(vm, n, a)),
            ("input", super::input_call(vm, n, a)),
            ("print_on_screen", super::print_on_screen(vm, n, id, a)),
        ];
        probes.into_iter().find_map(|(m, r)| r.map(|_| m))
    }

    fn arg_sets() -> Vec<Vec<V>> {
        vec![
            vec![],
            vec![V::I(0), V::S(b"text".to_vec()), V::I(2), V::I(3)],
            vec![V::S(b"text".to_vec()), V::I(2), V::I(3)],
            vec![V::F(2.5), V::F(1.5)],
            vec![V::I(65), V::I(66)],
        ]
    }

    fn plain(r: R<Option<V>>) -> Result<Option<V>, i32> {
        r.map_err(|Stop::Err(c)| c)
    }

    /// The numeric builtins of [`Pure::Num`] are answered by no module before
    /// `call_main`, so running them through `pure_call` skips nothing; and the
    /// chain gives the same result as `call_main` alone.
    #[test]
    fn pure_numeric_names_are_only_in_call_main() {
        let names = [
            "ABS.i64", "ABS.f32", "ABS.f64", "SGN.i64", "SGN.f64", "INT.f32", "INT.f64", "FIX.f32", "FIX.f64", "SQR", "SIN", "COS",
            "TAN", "ATN", "LOG", "EXP.s", "EXP",
        ];
        with_vm(|vm| {
            for n in names {
                assert!(matches!(pure(n), Some(Pure::Num(_))), "{n} is not a pure numeric builtin");
                for a in [vec![V::F(2.5)], vec![V::I(-3)], vec![V::F(0.0)]] {
                    assert_eq!(answered_by(vm, n, &a), None, "{n} is answered by an rt module");
                    let chain = plain(super::call_from(vm, n, ids::of(n), a.clone().into(), &mut 0));
                    let main = plain(super::call_main_id(vm, n, ids::of(n), &a));
                    assert_ne!(main, Err(73), "{n} is not a case of call_main");
                    assert_eq!(chain, main, "{n}({a:?}) differs between the chain and call_main");
                }
            }
        });
    }

    /// Every name of [`DIRECT`] is answered by no module that `call_from` asks
    /// before `call_main` (other than the PRINT-to-screen case `call_direct` keeps),
    /// whatever its arguments; and the functions among them give through the chain
    /// what `call_direct` gives.
    #[test]
    fn rt_names_are_not_handled_by_modules() {
        with_vm(|vm| {
            for &n in DIRECT {
                for a in arg_sets() {
                    let by = answered_by(vm, n, &a);
                    assert!(by.is_none(), "{n} is answered by rt module {}", by.unwrap_or_default());
                }
            }
            // results of the side-effect-free ones (PRINT, RND, TIMER and INPUT excluded)
            for n in ["MID$", "LEFT$", "RIGHT$", "INSTR", "CHR$", "ASC", "STRING$", "HEX$", "OCT$", "LEN"] {
                for a in arg_sets().into_iter().skip(1) {
                    let chain = plain(super::call_from(vm, n, ids::of(n), a.clone().into(), &mut 0));
                    let direct = plain(super::call_direct(vm, n, ids::of(n), a.clone().into()));
                    assert_ne!(direct, Err(73), "{n} is not a case of call_main");
                    assert_eq!(chain, direct, "{n}({a:?}) differs between the chain and call_direct");
                }
            }
        });
        // PRINT through the chain and directly writes the same bytes
        for n in ["PRINTS", "PRINTZONE", "PRINTNL", "PRINTTAB", "PRINTSPC", "PRINTN.i64", "PRINTN.f64"] {
            let a = vec![V::I(0), V::S(b"ab".to_vec())];
            let a2 = if n.starts_with("PRINTN.") { vec![V::I(0), V::I(42)] } else { a };
            let via_chain = with_vm(|vm| {
                let _ = super::call_from(vm, n, ids::of(n), a2.clone().into(), &mut 0);
                let _ = super::call_from(vm, "PRINTNL", ids::PRINTNL, vec![V::I(0)].into(), &mut 0);
            });
            let direct = with_vm(|vm| {
                let _ = super::call_direct(vm, n, ids::of(n), a2.clone().into());
                let _ = super::call_direct(vm, "PRINTNL", ids::PRINTNL, vec![V::I(0)].into());
            });
            assert_eq!(via_chain, direct, "{n}");
            assert!(!direct.is_empty(), "{n} printed nothing");
        }
    }

    /// Every case of a module that takes a builtin only under a condition
    /// (`"NAME" if ...` or `"A" | "B" if ...`) is a name whose cached stage never
    /// skips that module: a call answered by a later module once would otherwise
    /// bypass it for good. (This one reads the sources: the condition depends on
    /// program state, such as an open file number, that a probe cannot cover.)
    #[test]
    fn guarded_cases_are_never_skipped() {
        let modules = [
            (0, include_str!("display.rs")),
            (1, include_str!("dosx.rs")),
            (2, include_str!("winx.rs")),
            (4, include_str!("audiox.rs")),
            (5, include_str!("scene3d.rs")),
            (6, include_str!("netx.rs")),
            (7, include_str!("files.rs")),
            (8, include_str!("memx.rs")),
        ];
        let mut found = 0;
        for (k, src) in modules {
            for line in src.lines() {
                let t = line.trim_start();
                let Some(arm) = t.split(" => ").next().filter(|_| t.starts_with('"') && t.contains(" => ")) else { continue };
                let Some((pats, _)) = arm.split_once(" if ") else { continue };
                for p in pats.split('|') {
                    let n = p.trim().trim_matches('"');
                    let stage = super::guarded_stage(n);
                    assert!(stage.is_some_and(|s| s <= k), "{n} is taken by module {k} only under a condition but its stage can skip it");
                    found += 1;
                }
            }
        }
        // the scan sees the known cases (files, netx, dosx)
        assert!(found >= 18, "{found}");
    }

    /// PEEK of the BIOS video mode and timer tick: text mode 3 for a console
    /// program, and the tick count of plain TIMER (18.2 per second since midnight).
    #[test]
    fn bios_video_mode_and_timer_tick() {
        with_vm(|vm| {
            let peek = |vm: &mut crate::vm::Vm<'_, '_>, at: i64| match plain(super::call(vm, "PEEK", vec![V::I(at)])) {
                Ok(Some(v)) => v.i(),
                r => panic!("PEEK {at:#x}: {r:?}"),
            };
            assert!(plain(super::call(vm, "DEFSEG", vec![V::I(0)])).is_ok());
            assert_eq!(peek(vm, 0x449), 3);
            assert_eq!(peek(vm, 0x44A) + 256 * peek(vm, 0x44B), 80);
            assert_eq!(peek(vm, 0x484), 24);
            let timer = match plain(super::call(vm, "TIMER", vec![])) {
                Ok(Some(v)) => v.f(),
                r => panic!("TIMER: {r:?}"),
            };
            let tick = (0..4).map(|k| peek(vm, 0x46C + k) << (8 * k)).sum::<i64>();
            // (a tick may pass between the two reads, or midnight)
            let want = (timer * 18.2).round() as i64;
            assert!((tick - want).abs() <= 2 || tick < 2, "tick {tick}, TIMER {timer}");
        });
    }

    /// PRINT is recognised by number, and every PRINT name has one.
    #[test]
    fn print_names_have_numbers() {
        for n in ["PRINTS", "PRINTZONE", "PRINTNL", "PRINTTAB", "PRINTSPC", "PRINTN.i64", "PRINTN.u64", "PRINTN.f32", "PRINTN.f64", "PRINTN.f80"] {
            assert!(super::is_print(ids::of(n)), "{n}");
        }
        assert!(!super::is_print(ids::of("WRITES")));
    }
}