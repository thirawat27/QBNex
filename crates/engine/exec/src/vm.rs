//! Typed register interpreter for [`crate::bytecode::Module`].
//!
//! - Registers: three banks (`nums` / `strs` / `arrs`) used as stacks of
//!   frames; a frame is a window starting at `nb`/`sb`/`ab`. The hot loop
//!   keeps a raw pointer to the current numeric window (refreshed whenever a
//!   frame is pushed/popped or the view changes) and indexes it without bounds
//!   checks; [`Module::validate`] proved every operand is inside its frame.
//! - Error handling: an error stops the hot loop with `(code, pc)`; `raise`
//!   either jumps to the ON ERROR handler (which sees module-level variables:
//!   the *view* switches to frame 0 without unwinding) or ends the program.
//!   Statement starts come from the `stmts` side table, so `LINE` costs nothing.
//! - BYREF arguments are copied in at the call and back at return (strings and
//!   arrays are moved, never copied). Visible difference from pointer
//!   semantics only when a SUB changes the same variable both through a
//!   parameter and through SHARED.
//! - Events (ON TIMER/ON KEY/...): other threads set bits in an atomic mask;
//!   the VM looks at it only at safe points (backward jumps, NEXT, CALL) and
//!   runs the handler as an implicit GOSUB at module level.

use qb_runtime::error::code;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::bytecode::*;
use crate::rt::{self, Host, RtState, Stop, V};
use crate::RunError;

#[cfg(feature = "debug")]
#[path = "debug.rs"]
pub mod debug;

#[path = "callback.rs"]
mod callback;
mod arrays;
mod builtin_calls;
mod calls;
mod errors;
mod events;
mod exec;
mod host;
mod library;
mod native;
mod places;
mod profile;
mod strings;

use arrays::*;
use calls::*;
use errors::*;
pub use events::EventHandle;
use events::*;
use library::*;
pub(crate) use native::*;
use places::*;
use profile::*;
pub(crate) use strings::refill;
use strings::*;

/// A fault inside QBNex (a Rust panic; the builds abort on it) writes the files'
/// pending bytes and reports itself like the program's own errors, instead of
/// Rust's "thread 'main' panicked" text. Installed once.
#[cfg(not(target_arch = "wasm32"))]
fn install_panic_report() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            qb_runtime::gfs::flush_for_panic();
            let what = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "unexpected failure".to_string()
            };
            let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
            let cmd0 = crate::rt::builtins::program_args().first().cloned().unwrap_or_default();
            let line = qb_runtime::error::internal_error_line(&cmd0, &what, &at);
            use std::io::Write;
            let mut e = std::io::stderr().lock();
            let _ = e.write_all(&line);
            let _ = e.write_all(b"\n");
            let _ = e.flush();
        }));
    });
}

/// GOSUBs that may be waiting for their RETURN; one more is error 7 (Out of memory).
const MAX_GOSUB_DEPTH: usize = 1 << 20;

/// Longest string: LEN and the string positions are LONGs.
pub(crate) const MAX_STR: usize = i32::MAX as usize;

#[derive(Debug, Clone, Copy)]
struct Gs {
    /// ON TIMER slot whose handler this GOSUB runs (-1 = a plain GOSUB)
    ev: i32,
    ret: u32,
    depth: usize,
    view: usize,
}

/// Register window of a frame (for places evaluated in the caller).
#[derive(Clone, Copy)]
struct Ctx {
    nb: usize,
    sb: usize,
    ab: usize,
    func: u32,
}

/// A library the program opened. It is never unloaded: a thread it started may still run
/// its code when the program ends.
type OpenLibrary = std::mem::ManuallyDrop<qb_ffi::Library>;

pub struct Vm<'m, 'o> {
    m: &'m Module,
    /// console/file output and the runtime state of the builtins
    rt: RtState<'o>,
    nums: Vec<u64>,
    strs: Vec<Vec<u8>>,
    arrs: Vec<Option<ArrBox>>,
    /// targets of the active [`Slot::R`] parameters (a stack: a frame's entries
    /// start at `Frame::refs`)
    refs: Vec<RefT>,
    /// see [`Vm::handler_enter`]
    byref_sync: Vec<usize>,
    frames: Vec<Frame>,
    view: usize,
    nb: usize,
    sb: usize,
    ab: usize,
    gosub: Vec<Gs>,
    on_error: Option<u32>,
    /// TRY bodies being executed, innermost last. See [`Host::try_enter`].
    try_stack: Vec<TryBody>,
    /// the handler of a TRY took the error: its RESUME NEXT goes on in the TRY body
    try_caught: bool,
    /// exit code of `END n` (set just before its END)
    end_code: i32,
    /// (pc of the failing instruction, view) while an error handler runs
    in_handler: Option<(u32, usize)>,
    err: i32,
    erl: u32,
    /// SYSTEM n / exit code of the program once it ended
    exit_code: i32,
    /// the program ended with END (or by running off main), not SYSTEM
    ended: bool,
    /// END's "Press any key to continue": None = no prompt (nobody could press
    /// a key); Some(wait) = print it, then wait for a key with `wait`
    end_prompt: Option<fn()>,
    /// the program ended with SYSTEM (a window closes at once; END keeps it open)
    by_system: bool,
    /// source line of the last error (_ERRORLINE)
    errline: u32,
    /// line and file index (`Module::srcfiles`) of the last error inside an `$INCLUDE` file
    /// (_INCLERRORLINE, _INCLERRORFILE$)
    inclerr: Option<(u32, u32)>,
    /// last numeric line label passed (QIR LASTLINE; ERL reports it)
    last_line: u32,
    /// the ON TIMER ticker thread runs
    timer_thread: bool,
    /// ON KEY was set up: safe points look at the keys (and a thread wakes them)
    key_poll: bool,
    /// ON PLAY was set up: safe points look at the music queue
    play_poll: bool,
    /// The ON STRIG slots that have a handler: safe points look at them.
    strig_slots: Vec<usize>,
    /// the thread that wakes safe points for ON KEY / ON PLAY runs
    poll_thread: bool,
    /// DECLARE LIBRARY: resolved function addresses (per `Module::xfns`) and loaded libraries
    xptrs: Vec<usize>,
    /// how each DECLARE LIBRARY call site passes its arguments (per `Module::xcalls`), worked out at its first call
    xplans: Vec<Option<std::rc::Rc<qb_ffi::CallPlan>>>,
    /// (library spec, the library or why it could not be opened): each opened once.
    /// The reason is `None` once it has been reported.
    xlibs: Vec<(String, Result<OpenLibrary, Option<String>>)>,
    /// SUB/FUNCTIONs passed to library code with `_OFFSET(name)`
    cb: callback::State,
    /// unhandled errors continue after the statement (the program executable, headless)
    continue_unhandled: bool,
    data_ptr: usize,
    ev: Arc<EvShared>,
    /// pending bits examined at safe points
    poll_mask: u32,
    /// JIT tier; `None` = interpret only (`QB_JIT=off`).
    jit: Option<Box<crate::jit::JitState>>,
    /// `QB_PROFILE=<file>`: samples per (function, source line), written at the end
    profile: Option<Box<Profile>>,
    /// `exec` returns when a RET brings the frame count back to this
    /// (calls made from native code run the callee to completion).
    stop_depth: usize,
    /// SUB _GL frames (`Module::gl_sub`)
    #[cfg(not(target_arch = "wasm32"))]
    gl: GlFrames,
    /// per `Module::rtfns` entry: the builtin runs without the runtime's name dispatch
    pure: Vec<Option<rt::builtins::Pure>>,
    /// per `Module::rtfns` entry: the builtin goes past the rt modules' name
    /// dispatch (`rt::builtins::call_direct`), resolved once here
    direct: Vec<bool>,
    /// per `Module::rtfns` entry: the module of the runtime's dispatch that answered
    /// it (`rt::builtins::call_from`), learned at its first call
    stage: Vec<u8>,
    /// per `Module::rtfns` entry: the number of its name (`rt::ids`), looked up once here
    ids: Vec<rt::ids::Id>,
    /// native -> VM -> native nesting of such calls
    jit_nest: u32,
    /// addressable memory (QIR TYPE / STRING * n / pointers)
    mem: crate::mem::Mem,
    owned: Vec<u32>,
    /// End of the string registers of the active frames. `strs` stays longer: the
    /// registers of returned frames keep their (emptied) buffers for the next calls,
    /// so a string assigned in a SUB/FUNCTION does not allocate (and free at the
    /// return) on every call.
    str_top: usize,
    /// storage of the variable group the last `NewVA` created (for the `NewVO` after it)
    vbase: u64,
    /// attached debugger (feature `debug`)
    #[cfg(feature = "debug")]
    dbg: Option<debug::DebugState>,
}

impl<'m, 'o> Vm<'m, 'o> {
    pub fn new(m: &'m Module, out: &'o mut dyn Write) -> Self {
        let _ = crate::rt::builtins::start_dir(); // _STARTDIR$ before any CHDIR
        let main = &m.funcs[0];
        let mut rt = RtState::new(out);
        rt.console_on = m.console.is_some();
        rt.console_only = m.console == Some(true);
        rt.display.screen_hide = m.screenhide;
        Vm {
            m,
            rt,
            nums: main.num_init.clone(),
            strs: vec![Vec::new(); main.n_str as usize],
            arrs: Vec::from_fn(main.n_arr() as usize, |_| None),
            refs: Vec::new(),
            byref_sync: Vec::new(),
            frames: vec![Frame { owned: 0, func: 0, ret: 0, nb: 0, sb: 0, ab: 0, caller_view: 0, desc: 0, refs: 0 }],
            view: 0,
            nb: 0,
            sb: 0,
            ab: 0,
            gosub: Vec::new(),
            on_error: None,
            try_stack: Vec::new(),
            try_caught: false,
            end_code: 0,
            in_handler: None,
            err: 0,
            erl: 0,
            exit_code: 0,
            ended: false,
            end_prompt: None,
            by_system: false,
            errline: 0,
            inclerr: None,
            last_line: 0,
            continue_unhandled: false,
            timer_thread: false,
            key_poll: false,
            play_poll: false,
            strig_slots: Vec::new(),
            poll_thread: false,
            xptrs: vec![0; m.xfns.len()],
            xplans: vec![None; m.xcalls.len()],
            xlibs: Vec::new(),
            cb: callback::State::new(m.xcbs.len()),
            data_ptr: 0,
            ev: Arc::new(EvShared { pending: AtomicU32::new(0) }),
            poll_mask: u32::MAX,
            jit: crate::jit::JitState::from_env(m),
            profile: None,
            stop_depth: usize::MAX,
            #[cfg(not(target_arch = "wasm32"))]
            gl: GlFrames::default(),
            pure: m.rtfns.iter().map(|(n, _)| rt::builtins::pure(n)).collect(),
            direct: m.rtfns.iter().map(|(n, _)| rt::builtins::route(n)).collect(),
            stage: vec![0; m.rtfns.len()],
            ids: m.rtfns.iter().map(|(n, _)| rt::ids::of(n)).collect(),
            jit_nest: 0,
            mem: {
                let mut mem = crate::mem::Mem::new();
                mem.option_base = m.option_base;
                mem.groups = m.vgroups.clone();
                mem.type_strs = m.type_strs.clone();
                mem
            },
            vbase: 0,
            owned: Vec::new(),
            str_top: main.n_str as usize,
            #[cfg(feature = "debug")]
            dbg: None,
        }
    }

    /// Uses native functions linked into this executable (qb-native).
    pub fn load_linked(&mut self, fns: &[qb_jit::NativeFn], fingerprint: u64) -> Result<(), String> {
        self.jit = Some(crate::jit::JitState::from_linked(self.m, fns, fingerprint, &vm_hosts())?);
        Ok(())
    }

    /// Uses native code compiled ahead of time (an image made by
    /// [`crate::build_native`] for this program); no JIT compilation happens.
    pub fn load_native(&mut self, image: &[u8]) -> Result<(), String> {
        let st = crate::jit::JitState::from_image(self.m, image, &vm_hosts())?;
        self.jit = Some(st);
        Ok(())
    }

    /// Unhandled (non-critical) errors print the error dialog's text on
    /// stderr and the program continues after the statement, as a headless
    /// program did when nobody answered the dialog; off by default (the error ends the run).
    pub fn set_continue_unhandled(&mut self, on: bool) {
        self.continue_unhandled = on;
    }

    /// END's "Press any key to continue" of console programs: `None`
    /// ends silently, `Some(wait)` prints the prompt and calls `wait` for the key.
    pub fn set_end_prompt(&mut self, wait: Option<fn()>) {
        self.end_prompt = wait;
    }

    /// Browser runner (qb-web, WebAssembly): the program runs on the screen page
    /// from its first statement (PRINT draws there, as in a window), INPUT
    /// reads `stdin` and echoes what it consumed on the screen, and only the
    /// VM runs (no native code in a browser).
    pub fn set_web_console(&mut self, stdin: &[u8]) {
        self.jit = None;
        let rt = &mut self.rt;
        rt.set_stdin(stdin);
        rt.web = true;
        let cmem = rt.cmem.as_mut_ptr();
        let (on, only) = (rt.console_on, rt.console_only);
        rt.display.start(cmem, on, only);
    }

    /// GUI program (no `$CONSOLE`) with a window (rt/window.rs): the screen
    /// starts at once (PRINT draws on it), INPUT reads typed keys, frames are
    /// presented while `_AUTODISPLAY` is on, and closing the window ends the
    /// program. The window layer itself runs on the main thread
    /// ([`crate::run_window_main`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_window(&mut self) {
        let rt = &mut self.rt;
        rt.window = true;
        rt.display.window = true;
        rt.display.gl = self.m.gl_sub.is_some();
        let cmem = rt.cmem.as_mut_ptr();
        let (on, only) = (rt.console_on, rt.console_only);
        rt.display.start(cmem, on, only);
        if !rt.display.title.is_empty() {
            crate::rt::window_set_title(&rt.display.title);
        }
        crate::rt::window_activate(self.events());
        crate::rt::window_present(&self.rt.display);
    }
    /// The visible screen page as a `QBFB` record (format of
    /// `qb_runtime::gfx::capture`: size, mode, pixels or text cells, palette).
    pub fn screen_record(&self) -> Option<Vec<u8>> {
        if !self.rt.display.started {
            return None;
        }
        qb_runtime::gfx::canvas::settle_all();
        // SAFETY: the display index is a live registry entry once the screen started.
        let im = unsafe { &*qb_runtime::gfx::registry::img.add(self.rt.display.display_index as usize) };
        qb_runtime::gfx::capture::record(im, qb_runtime::gfx::capture::KIND_DISPLAY)
    }

    /// Selects the JIT mode (overrides `QB_JIT`).
    pub fn set_jit(&mut self, mode: qb_jit::tier::Mode, threshold: u32) {
        self.jit = crate::jit::JitState::new(self.m, mode, threshold);
    }

    /// Why the JIT is not running native code, if it tried and failed.
    pub fn jit_failure(&self) -> Option<String> {
        self.jit.as_ref().and_then(|j| j.failure())
    }

    /// Number of times native code was entered.
    pub fn jit_entries(&self) -> u64 {
        self.jit.as_ref().map_or(0, |j| j.entries)
    }

    /// Handle for raising events from other threads.
    pub fn events(&self) -> EventHandle {
        EventHandle(self.ev.clone())
    }

    pub fn run(&mut self) -> Result<(), RunError> {
        self.run_status().map(|_| ())
    }

    /// Strings that memory-backed variables and arrays hold now (tests).
    #[doc(hidden)]
    pub fn live_strings(&self) -> Vec<&[u8]> {
        self.mem.live_strings()
    }

    /// Runs the program; returns its exit code (`SYSTEM n`).
    pub fn run_status(&mut self) -> Result<i32, RunError> {
        #[cfg(not(target_arch = "wasm32"))]
        install_panic_report();
        self.start_profile();
        let mut pc = self.m.funcs[0].entry;
        let r = loop {
            match self.exec(pc) {
                Ok(code) => {
                    if let Some((k, run)) = self.rt.dos.restart.take() {
                        qb_runtime::gfs::flush_pending();
                        self.restart(k, run);
                        pc = self.m.funcs[0].entry;
                        continue;
                    }
                    break Ok(code);
                }
                Err((code, at)) => match self.raise(code, at) {
                    Ok(h) => pc = h,
                    Err(e) => break Err(e),
                },
            }
        };
        // files the program left open have all their bytes before anything waits or ends
        crate::rt::builtins::report_unwritten(qb_runtime::fileio::gfs_error(qb_runtime::gfs::flush_at_end()));
        self.write_profile();
        if std::env::var_os("QB_JIT_STATS").is_some() {
            // tiering report for benchmarks (scripts/bench/corpus_perf.ps1)
            eprintln!("qb-exec: native entries {}, JIT {}", self.jit_entries(), self.jit_failure().unwrap_or_else(|| "ok".into()));
        }
        // frame record of the screen at END/SYSTEM
        self.rt.display.capture(qb_runtime::gfx::capture::KIND_END);
        // console program: END's "Press any key to continue" (console branch of
        // sub_end), only when somebody could press the key (see set_end_prompt)
        if !self.rt.window && r.is_ok() && self.ended
            && let Some(wait) = self.end_prompt {
                let text: &[u8] = if cfg!(windows) { b"\nPress any key to continue" } else { b"\nPress enter to continue" };
                let _ = self.rt.write(0, text);
                self.rt.flush();
                wait();
            }
        self.rt.flush();
        crate::rt::dosx::chain_cleanup(&mut self.rt.dos);
        // with a window, END keeps it open until it is closed (end() waits for stop_program);
        // after RUN file$ / CHAIN the window is already hidden and the other program has ended
        #[cfg(not(target_arch = "wasm32"))]
        // (headless without an input script: nobody can close the stand-in window, so END ends the program)
        if self.rt.window && r.is_ok() && !self.by_system && self.rt.dos.end_code.is_none() {
            crate::rt::window_present(&self.rt.display);
            if qb_runtime::window::qb_window_headless() != 0 && std::env::var_os("QBNEX_INPUT_SCRIPT").is_none_or(|s| s.is_empty()) {
                return r;
            }
            // the program is over: a close request it would have read with _EXIT closes the window
            crate::rt::window_release_exit();
            let mut at = qb_runtime::systime::ticks();
            while !crate::rt::window_closed() {
                qb_runtime::systime::sleep_ms(16);
                let now = qb_runtime::systime::ticks();
                if now - at >= 32 && self.rt.display.autodisplay != 0 {
                    at = now;
                    crate::rt::window_present(&self.rt.display);
                }
            }
        }
        r
    }

    /// Takes the calls under way off the stack. Their array parameters are second handles
    /// of the callers' arrays, which must not be freed with them.
    fn drop_calls(&mut self) {
        while self.frames.len() > 1 {
            let fr = self.frames.pop().unwrap();
            self.release_arrays(&fr);
        }
    }

    /// RUN / CLEAR (`rt::dosx`): `main` starts over with fresh variables (STATIC
    /// ones live in its frame too); its first statement (RUNFROM) jumps to
    /// target `k` (0 = the start). RUN also forgets array dimensions (the DIMs
    /// run again); CLEAR keeps them with zero elements, as static arrays.
    fn restart(&mut self, k: i32, run: bool) {
        let m = self.m;
        let main = &m.funcs[0];
        // (no copies back: every variable starts over)
        self.drop_calls();
        self.free_owned(0);
        self.refs.clear();
        self.byref_sync.clear();
        self.set_view(0);
        self.nums.clear();
        self.nums.extend_from_slice(&main.num_init);
        self.strs.clear();
        self.strs.resize_with(main.n_str as usize, Vec::new);
        self.str_top = main.n_str as usize;
        let n = main.n_arr() as usize;
        self.arrs.truncate(n);
        for a in &mut self.arrs {
            match a {
                Some(x) if !run => x.zero(),
                _ => *a = None,
            }
        }
        self.try_stack.clear();
        self.try_caught = false;
        self.gosub.clear();
        // the handlers on that stack never reach their RETURN: no trap stays "in progress"
        qb_runtime::events::timers().reset_in_progress();
        qb_runtime::events::play_trap().done();
        // SAFETY: the event tables are used by the program thread only.
        unsafe {
            qb_runtime::events::onkey_inprogress = 0;
            qb_runtime::events::onstrig_inprogress = 0;
        }
        if run {
            // no ON TIMER, ON PLAY, ON KEY or ON STRIG has run yet
            *qb_runtime::events::timers() = Default::default();
            *qb_runtime::events::play_trap() = Default::default();
            qb_runtime::events::with_onkeys(|keys| keys.fill(qb_runtime::events::OnKey { id: 0, pass: 0, active: 0, state: 0 }));
            qb_runtime::events::with_onstrigs(|slots| {
                for s in self.strig_slots.drain(..) {
                    slots[s] = qb_runtime::events::OnStrig { id: 0, pass: 0, active: 0, state: 0 };
                }
            });
        }
        self.on_error = None;
        self.in_handler = None;
        self.err = 0;
        self.data_ptr = 0;
        self.stop_depth = usize::MAX;
        self.jit_nest = 0;
        self.rt.dos.run_from = k;
    }

    #[inline(always)]
    fn np(&mut self) -> *mut u64 {
        // SAFETY: nb + frame size <= nums.len() (frames are pushed with their full size)
        unsafe { self.nums.as_mut_ptr().add(self.nb) }
    }

    fn set_view(&mut self, v: usize) {
        self.view = v;
        let f = self.frames[v];
        self.nb = f.nb;
        self.sb = f.sb;
        self.ab = f.ab;
    }

    fn ctx(&self, view: usize) -> Ctx {
        let f = self.frames[view];
        Ctx { nb: f.nb, sb: f.sb, ab: f.ab, func: f.func }
    }

    fn cur_ctx(&self) -> Ctx {
        Ctx { nb: self.nb, sb: self.sb, ab: self.ab, func: self.frames[self.view].func }
    }

    fn xget(&self, r: R) -> qb_float80::F80 {
        let b = self.nb + r as usize;
        qb_float80::F80 { mant: self.nums[b], se: self.nums[b + 1] as u16 }
    }

    fn xset(&mut self, r: R, x: qb_float80::F80) {
        let b = self.nb + r as usize;
        self.nums[b] = x.mant;
        self.nums[b + 1] = u64::from(x.se);
    }
}

/// The program may end inside a SUB or FUNCTION.
impl Drop for Vm<'_, '_> {
    fn drop(&mut self) {
        self.drop_calls();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruction_stays_small() {
        assert!(std::mem::size_of::<Ins>() <= 20, "{}", std::mem::size_of::<Ins>());
    }

    #[test]
    fn arrays_store_native_element_types() {
        let mut a = Arr::new(MTy::I16, vec![(0, 3)]).unwrap();
        a.set(2, (-5i64) as u64);
        assert_eq!(a.get(2) as i64, -5);
        assert_eq!(a.ty(), MTy::I16);
        let mut f = Arr::new(MTy::F32, vec![(1, 2)]).unwrap();
        f.set(f.off1(2).unwrap(), 0.1f64.to_bits());
        assert_eq!(f64::from_bits(f.get(1)), f64::from(0.1f32));
        assert_eq!(f.off1(3), Err(9));
    }
}
