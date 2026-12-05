//! Callbacks into BASIC: `_OFFSET(name)` of a SUB/FUNCTION is a C function
//! pointer (a `qb_ffi` trampoline) that library code can call during a
//! DECLARE LIBRARY call of the VM; the procedure then runs in this VM.

use super::{Frame, REF_TABLE, RefT, Vm};
use crate::bytecode::{CbBind, MTy, Slot, Ty, XTy};
use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Callback state of one VM.
pub(super) struct State {
    /// trampolines of the procedures whose address was taken (per `Module::xcbs`)
    tr: Trampolines,
    /// a callback runs: RET into this frame count ends it (`Vm::ret`)
    pub depth: usize,
    /// result registers of the callback that just returned
    ret: (u64, u64, Vec<u8>),
    /// error inside a callback, raised when the library call returns
    err: Option<i32>,
    /// END/SYSTEM inside a callback: the program ends when the library call returns
    end: bool,
}

impl State {
    pub fn new(n: usize) -> State {
        State { tr: Trampolines::new(n), depth: usize::MAX, ret: (0, 0, Vec::new()), err: None, end: false }
    }

    /// After a library call: `Ok(true)` when the program ended inside a
    /// callback, `Err(code)` for an error inside one (or a callback called
    /// from another thread).
    pub fn after_call(&mut self) -> Result<bool, i32> {
        if self.tr.foreign_call() {
            return Err(5);
        }
        if self.end {
            return Ok(true);
        }
        match self.err.take() {
            Some(e) => Err(e),
            None => Ok(false),
        }
    }
}

thread_local! {
    /// (trampoline set id, VM) of the DECLARE LIBRARY call running on this thread
    static CUR: Cell<(u64, usize)> = const { Cell::new((0, 0)) };
}
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// trampoline sets (VMs) whose procedure was called from another thread
static FOREIGN: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static ANY_FOREIGN: AtomicBool = AtomicBool::new(false);

/// The trampolines of one VM; freed with it.
struct Trampolines {
    id: u64,
    ptrs: Vec<usize>,
    /// STRING results handed to the library, per callback
    texts: Vec<Vec<u8>>,
}

impl Trampolines {
    fn new(n: usize) -> Trampolines {
        Trampolines { id: NEXT_ID.fetch_add(1, Ordering::Relaxed) & 0xFFF_FFFF_FFFF, ptrs: vec![0; n], texts: vec![Vec::new(); n] }
    }

    /// A procedure of this VM was called from another thread since the last check.
    fn foreign_call(&self) -> bool {
        if !ANY_FOREIGN.load(Ordering::Relaxed) {
            return false;
        }
        let mut f = FOREIGN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let hit = f.contains(&self.id);
        f.retain(|&i| i != self.id);
        hit
    }
}

impl Drop for Trampolines {
    fn drop(&mut self) {
        for &p in &self.ptrs {
            if p != 0 {
                qb_ffi::free_callback(p as *const core::ffi::c_void);
            }
        }
    }
}

/// Marks `vm` as the VM whose library call runs on this thread; returns what
/// [`leave`] puts back.
pub(super) fn enter(vm: &mut Vm<'_, '_>) -> (u64, usize) {
    let me = (vm.cb.tr.id, std::ptr::from_mut(vm) as usize);
    CUR.with(|c| c.replace(me))
}

pub(super) fn leave(prev: (u64, usize)) {
    CUR.with(|c| c.set(prev));
}

/// What every trampoline of a VM runs (`qb_ffi::CallbackFn`).
fn handler(data: usize, args: &[qb_ffi::Value]) -> qb_ffi::Value {
    let (id, c) = ((data as u64) >> 20, (data as u64 & 0xF_FFFF) as u32);
    let (cur, vm) = CUR.with(Cell::get);
    if vm == 0 || cur != id {
        // Not inside a library call of this VM on this thread (another thread,
        // or a pointer kept after the call): BASIC cannot run here. The library
        // gets 0 and the program stops with an error at its next library call.
        let mut f = FOREIGN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !f.contains(&id) {
            eprintln!("a SUB/FUNCTION passed with _OFFSET was called from another thread or after the library call returned: it is not run");
            f.push(id);
        }
        ANY_FOREIGN.store(true, Ordering::Relaxed);
        return qb_ffi::Value::Void;
    }
    // SAFETY: `enter` set the VM that is inside this library call on this
    // thread; the interpreter loop of that call holds no reference into the VM
    // across the foreign call.
    let vm = unsafe { &mut *(vm as *mut Vm<'static, 'static>) };
    vm.run_callback(c, args)
}

impl Vm<'_, '_> {
    /// `_OFFSET(name)` of a SUB/FUNCTION: the C function pointer of its
    /// trampoline (`Module::xcbs[c]`), made at the first use.
    pub(super) fn callback_ptr(&mut self, c: u32) -> Result<usize, i32> {
        let p = self.cb.tr.ptrs[c as usize];
        if p != 0 {
            return Ok(p);
        }
        let xcb = &self.m.xcbs[c as usize];
        let sig = qb_ffi::Signature::new(xcb.args.iter().map(|&t| super::xty(t)).collect(), super::xty(xcb.ret));
        let data = ((self.cb.tr.id << 20) | u64::from(c)) as usize;
        match qb_ffi::make_callback(sig, handler, data) {
            Ok(p) => {
                self.cb.tr.ptrs[c as usize] = p as usize;
                Ok(p as usize)
            }
            Err(e) => {
                self.rt.flush();
                eprintln!("_OFFSET({}): {e}", self.m.funcs[xcb.func as usize].name);
                Err(5)
            }
        }
    }

    /// Runs the procedure of callback `c` for library code that called its
    /// trampoline during a DECLARE LIBRARY call of this VM (same thread). The
    /// arguments arrive by value in the C types of the parameters. An error or
    /// END inside it stops it (the library gets 0) and is acted on when the
    /// library call returns ([`State::after_call`]).
    fn run_callback(&mut self, c: u32, args: &[qb_ffi::Value]) -> qb_ffi::Value {
        use qb_ffi::Value as Vl;
        if self.cb.err.is_some() || self.cb.end {
            return Vl::Void;
        }
        let m = self.m;
        let xcb = &m.xcbs[c as usize];
        let func = &m.funcs[xcb.func as usize];
        let depth = self.frames.len();
        let entry = match self.call(xcb.func, xcb.desc, func.entry) {
            Ok(e) => e,
            Err(e) => {
                self.cb.err = Some(e);
                return Vl::Void;
            }
        };
        let (nb, sb) = (self.nb, self.sb);
        for ((&bind, &t), &v) in xcb.binds.iter().zip(&xcb.args).zip(args) {
            let (lo, hi) = match (t, v) {
                (XTy::F80, Vl::F80(x)) => (x.mant, u64::from(x.se)),
                (_, Vl::F32(x)) => (f64::from(x).to_bits(), 0),
                (_, Vl::F64(x)) => (x.to_bits(), 0),
                (_, Vl::I(x)) => (x as u64, 0),
                (_, Vl::U(x)) => (x, 0),
                (_, Vl::Ptr(p)) => (p as u64, 0),
                _ => (0, 0),
            };
            let text = || {
                if lo == 0 {
                    Vec::new()
                } else {
                    // SAFETY: the library passes a NUL-terminated string for a STRING parameter
                    unsafe { std::ffi::CStr::from_ptr(lo as usize as *const core::ffi::c_char) }.to_bytes().to_vec()
                }
            };
            match bind {
                CbBind::N(r) => {
                    self.nums[nb + r as usize] = lo;
                    if t == XTy::F80 {
                        self.nums[nb + r as usize + 1] = hi;
                    }
                }
                // a `char *`: the text up to its zero byte
                CbBind::S(r) => self.strs[sb + r as usize] = text(),
                // a reference parameter refers to a cell after the window (dropped with it)
                CbBind::R(r) if t == XTy::Str => {
                    let i = self.str_top;
                    self.push_strs(1);
                    self.strs[i] = text();
                    self.refs.push(RefT::S(i));
                    self.nums[nb + r as usize] = (self.refs.len() - 1) as u64 | REF_TABLE;
                }
                CbBind::R(r) => {
                    let i = self.nums.len();
                    self.nums.push(lo);
                    self.nums.push(hi);
                    self.nums[nb + r as usize] = i as u64;
                }
                // memory mode: a variable owned by the callback's frame
                CbBind::M { r, v, t: mt } => {
                    let (p, id) = self.mem.new_var(&m.mvars[v as usize]);
                    self.owned.push(id);
                    self.nums[nb + r as usize] = p;
                    let stored = match mt {
                        MTy::Str => {
                            let s = text();
                            crate::rt::str_store_hook(&mut self.rt, p, s.len());
                            self.mem.st_str(p, &s)
                        }
                        MTy::F80 => self.mem.bytes(p, 10).map(|b| b.copy_from_slice(&qb_ffi::F80 { mant: lo, se: hi as u16 }.to_bytes())),
                        _ => self.mem.st(mt, p, lo),
                    };
                    if let Err(e) = stored {
                        self.cb.err = Some(e);
                    }
                }
            }
        }
        if self.cb.err.is_some() {
            self.unwind_callback(depth);
            return Vl::Void;
        }
        let saved = (self.stop_depth, self.cb.depth);
        self.stop_depth = depth;
        self.cb.depth = depth;
        let r = self.exec_impl::<false>(entry);
        (self.stop_depth, self.cb.depth) = saved;
        match r {
            Ok(u32::MAX) => {
                self.cb.end = true;
                return Vl::Void;
            }
            Ok(_) => {}
            Err((code, _)) => {
                self.cb.err = Some(code);
                self.unwind_callback(depth);
                return Vl::Void;
            }
        }
        let (lo, hi, text) = std::mem::take(&mut self.cb.ret);
        match xcb.ret {
            XTy::Void => Vl::Void,
            XTy::I8 | XTy::I16 | XTy::I32 | XTy::I64 => Vl::I(lo as i64),
            XTy::U8 | XTy::U16 | XTy::U32 | XTy::U64 => Vl::U(lo),
            XTy::Ptr => Vl::Ptr(lo as usize),
            XTy::F32 => Vl::F32(f64::from_bits(lo) as f32),
            XTy::F64 => Vl::F64(f64::from_bits(lo)),
            XTy::F80 => Vl::F80(qb_ffi::F80 { mant: lo, se: hi as u16 }),
            XTy::Str => {
                // the text stays until the next call of this callback
                let slot = &mut self.cb.tr.texts[c as usize];
                *slot = text;
                slot.push(0);
                Vl::Ptr(slot.as_ptr() as usize)
            }
        }
    }

    /// RET of the callback frame `fr` (just taken off `frames`): keeps its result.
    #[cold]
    pub(super) fn callback_result(&mut self, fr: &Frame) {
        let func = &self.m.funcs[fr.func as usize];
        self.cb.ret = match func.ret {
            Some((Slot::N(r), t)) => {
                let i = fr.nb + r as usize;
                (self.nums[i], if t == Ty::F80 { self.nums[i + 1] } else { 0 }, Vec::new())
            }
            Some((Slot::S(r), _)) => (0, 0, std::mem::take(&mut self.strs[fr.sb + r as usize])),
            _ => (0, 0, Vec::new()),
        };
    }

    /// Leaves the frames a failed callback left above `depth`.
    #[cold]
    fn unwind_callback(&mut self, depth: usize) {
        while self.frames.len() > depth {
            let Some(fr) = self.frames.pop() else { break };
            let cx = self.ctx(fr.caller_view);
            self.unbind_args(&fr, cx, usize::MAX);
            self.drop_window(&fr);
            self.set_view(fr.caller_view);
        }
        // depths only grow toward the top of the stack: pop the deeper entries
        while self.gosub.last().is_some_and(|g| g.depth > depth) {
            self.gosub.pop();
        }
        self.try_unwind(depth);
    }
}
