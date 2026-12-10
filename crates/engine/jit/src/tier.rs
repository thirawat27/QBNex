//! Tiering policy: interpret first, compile what gets hot.
//!
//! The VM calls [`Tiering::tick`] at SUB/FUNCTION entry (`pc = ENTRY_CALL`)
//! and at loop headers (back-edge targets, `pc` = block pc). When a counter
//! reaches the threshold, `tick` asks for that function: the embedder lowers it with
//! the functions it calls natively and hands them to [`Tiering::compile`]. The rest of
//! the program stays bytecode until it gets hot itself, so a large library costs nothing
//! for the parts a program hardly uses. With [`Mode::Eager`] everything is compiled before
//! the first statement runs (`qb --jit`).
//!
//! A big part (more than [`BACKGROUND_INSTS`] instructions) is compiled on
//! another thread in Hot mode: the VM keeps interpreting, and `tick` returns
//! the native code once it is ready, so a large program never stalls at its
//! first hot loop.

use crate::codegen::{compile_part, Compiled, NativeFn, Target};
use crate::mir::{FuncId, Module};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError};

/// Parts with more instructions than this compile in the background (Hot mode).
pub const BACKGROUND_INSTS: usize = 10_000;

/// Compiled code handed from the compiler thread to the VM thread.
struct Ready(Compiled);
// SAFETY: the code memory and function pointers are process-wide; the value is moved to
// the VM thread once and used only there.
unsafe impl Send for Ready {}

/// Instructions in `m` (what the compile time grows with).
fn size(m: &Module) -> usize {
    m.funcs.iter().flat_map(|f| &f.blocks).map(|b| b.insts.len() + 1).sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Never compile.
    Off,
    /// Compile after `threshold` ticks at one point.
    Hot,
    /// Compile everything up front.
    Eager,
}

pub const DEFAULT_THRESHOLD: u32 = 1000;

/// What [`Tiering::tick`] says about one arrival.
pub enum Tick {
    /// Stay in the VM.
    Cold,
    /// The function is hot and not compiled: call [`Tiering::compile`] with it.
    Compile,
    /// Enter this native code now.
    Run(NativeFn),
}

pub struct Tiering {
    pub mode: Mode,
    pub threshold: u32,
    counts: HashMap<(FuncId, u32), u32>,
    /// Native code of each function that has some.
    fns: Vec<Option<NativeFn>>,
    /// Owners of the code memory, one for each compile.
    parts: Vec<Compiled>,
    /// Compilation failed once: nothing more is compiled.
    failed: Option<String>,
    /// background compilation in progress
    pending: Option<Receiver<Result<Ready, String>>>,
}

impl Tiering {
    pub fn new(mode: Mode, threshold: u32) -> Tiering {
        Tiering { mode, threshold: threshold.max(1), counts: HashMap::new(), fns: Vec::new(), parts: Vec::new(), failed: None, pending: None }
    }

    /// Reads `QB_JIT` (`off`, `eager`, or a threshold number) — default: hot, 1000.
    pub fn from_env() -> Tiering {
        match std::env::var("QB_JIT").ok().as_deref() {
            Some("off") | Some("0") => Tiering::new(Mode::Off, DEFAULT_THRESHOLD),
            Some("eager") | Some("all") => Tiering::new(Mode::Eager, 1),
            Some(n) => Tiering::new(Mode::Hot, n.parse().unwrap_or(DEFAULT_THRESHOLD)),
            None => Tiering::new(Mode::Hot, DEFAULT_THRESHOLD),
        }
    }

    /// Installs code compiled ahead of time: every tick returns it at once.
    pub fn preload(&mut self, c: Compiled) {
        self.install(c);
        if self.mode == Mode::Off {
            self.mode = Mode::Hot;
        }
    }

    fn install(&mut self, c: Compiled) {
        self.fns.clone_from(&c.fns);
        self.parts.push(c);
    }

    pub fn failure(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// Compiles nothing more (the embedder could not prepare a function, or the compiler
    /// declined): what is not native by now stays in the VM.
    pub fn give_up(&mut self, reason: String) {
        self.failed.get_or_insert(reason);
        self.pending = None;
    }

    /// Takes the code of the compiler thread when it is ready; whether the thread is still busy.
    fn busy(&mut self) -> bool {
        let Some(rx) = &self.pending else { return false };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(Ready(c))) => self.install(c),
            Ok(Err(e)) => self.give_up(e),
            // (the thread always sends; this only guards the channel: a panic on
            // it ends the whole process, as the workspace builds with
            // `panic = "abort"`, which is why `compile` reports every failure
            // it can foresee as a `CompileError` instead of panicking)
            Err(TryRecvError::Disconnected) => self.give_up("JIT compiler thread stopped".into()),
        }
        self.pending = None;
        false
    }

    /// Counts one arrival at `(func, pc)`.
    #[inline]
    pub fn tick(&mut self, func: FuncId, pc: u32) -> Tick {
        if let Some(&Some(f)) = self.fns.get(func as usize) {
            return Tick::Run(f);
        }
        self.tick_cold(func, pc)
    }

    fn tick_cold(&mut self, func: FuncId, pc: u32) -> Tick {
        // after a failed compile nothing more is compiled: stop counting
        if self.mode == Mode::Off || self.failed.is_some() {
            return Tick::Cold;
        }
        if self.mode == Mode::Hot {
            let c = self.counts.entry((func, pc)).or_insert(0);
            *c = c.saturating_add(1);
            if *c < self.threshold {
                return Tick::Cold;
            }
        }
        if self.busy() || self.failed.is_some() {
            return Tick::Cold;
        }
        match self.fns.get(func as usize) {
            Some(&Some(f)) => Tick::Run(f),
            _ => Tick::Compile,
        }
    }

    /// Compiles the functions of `m` that have blocks (the others are compiled already, or
    /// not called by these), now when they are small, else on another thread. The code of
    /// `func` if it is there.
    pub fn compile(&mut self, m: Module, func: FuncId) -> Option<NativeFn> {
        let known = self.fns.clone();
        if self.mode == Mode::Hot && size(&m) > BACKGROUND_INSTS {
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new().name("qb-jit".into()).spawn(move || {
                let _ = tx.send(compile_part(&m, &known, Target::Host).map(Ready).map_err(|e| e.0));
            });
            match spawned {
                Ok(_) => self.pending = Some(rx),
                Err(e) => self.give_up(format!("compiler thread: {e}")),
            }
            return None;
        }
        match compile_part(&m, &known, Target::Host) {
            Ok(c) => self.install(c),
            Err(e) => self.give_up(e.0),
        }
        self.fns.get(func as usize).copied().flatten()
    }
}
