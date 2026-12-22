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

// ---------------------------------------------------------------- arrays

#[derive(Debug, Clone)]
enum ArrData {
    I8(Vec<i8>),
    U8(Vec<u8>),
    I16(Vec<i16>),
    U16(Vec<u16>),
    I32(Vec<i32>),
    U32(Vec<u32>),
    I64(Vec<i64>),
    F32(Vec<f32>),
    F64(Vec<f64>),
    Str(Vec<Vec<u8>>),
}

/// `$e` for the elements `$v` of any array but a string array, `$s` for those of one.
macro_rules! each_arr {
    ($d:expr, $v:ident => $e:expr, $s:expr) => {
        match $d {
            ArrData::I8($v) => $e,
            ArrData::U8($v) => $e,
            ArrData::I16($v) => $e,
            ArrData::U16($v) => $e,
            ArrData::I32($v) => $e,
            ArrData::U32($v) => $e,
            ArrData::I64($v) => $e,
            ArrData::F32($v) => $e,
            ArrData::F64($v) => $e,
            ArrData::Str($v) => $s,
        }
    };
}

#[derive(Debug)]
pub(crate) struct Arr {
    dims: Vec<(i64, i64)>,
    data: ArrData,
    /// What JIT'd code reads for inline 1-D numeric element access
    /// (`data` reallocates only in REDIM, which makes the view anew).
    pub(crate) view: qb_jit::ctx::ArrView,
    /// static array (`dims`): a second DIM keeps it and ERASE only clears it
    fixed: bool,
    /// stands for an array that was never dimensioned (no elements; its first use
    /// is QBasic's implicit `DIM name(10)`): made when such an array is passed as
    /// `a()`, so the callee's DIM / REDIM is the caller's too
    unset: bool,
}

impl Clone for Arr {
    fn clone(&self) -> Arr {
        let mut a = Arr::with_data(self.dims.clone(), self.data.clone());
        a.fixed = self.fixed;
        a.unset = self.unset;
        a
    }
}

/// An array slot's array. A whole array passed as `a()` is shared, not moved:
/// the callee's slot holds the same pointer for the duration of the call (and
/// does not own it, see `Vm::call`), so the array stays usable under every name
/// it has, and DIM, REDIM and ERASE change it in place. A raw pointer rather
/// than a `Box`, because two slots may point at it.
#[repr(transparent)]
pub(crate) struct ArrBox(core::ptr::NonNull<Arr>);

impl ArrBox {
    fn new(a: Arr) -> ArrBox {
        ArrBox(core::ptr::NonNull::from(Box::leak(Box::new(a))))
    }
    /// A second slot's handle on the same array; it must be given up with
    /// [`ArrBox::forget`], never dropped, and only while the owner lives.
    fn share(&self) -> ArrBox {
        ArrBox(self.0)
    }
    /// Gives up a shared handle without freeing the array.
    fn forget(self) {
        std::mem::forget(self)
    }
}

impl Drop for ArrBox {
    fn drop(&mut self) {
        // SAFETY: an owning handle came from `Box::leak` in `new`; shared handles
        // are forgotten, never dropped
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

impl std::ops::Deref for ArrBox {
    type Target = Arr;
    fn deref(&self) -> &Arr {
        // SAFETY: the array lives as long as its owning handle, which outlives
        // every shared one; the VM uses one handle at a time
        unsafe { self.0.as_ref() }
    }
}

impl std::ops::DerefMut for ArrBox {
    fn deref_mut(&mut self) -> &mut Arr {
        // SAFETY: as for `deref`
        unsafe { self.0.as_mut() }
    }
}

impl std::fmt::Debug for ArrBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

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

/// `n` copies of `v`, or error 7 (out of memory) when the system has not the room:
/// `vec![v; n]` ends the process instead (DIM a#(400000000) on a small machine).
fn filled<T: Clone>(n: usize, v: T) -> Result<Vec<T>, i32> {
    let mut x = Vec::new();
    x.try_reserve_exact(n).map_err(|_| 7)?;
    x.resize(n, v);
    Ok(x)
}

/// `v` with `n` elements, new ones 0 / "". Growing takes half as much again as `v` has
/// (when the system has the room), so that the next steps find it; a vector that shrinks
/// to less than half its storage gives the rest back.
fn resize_kept<T: Clone + Default>(v: &mut Vec<T>, n: usize) -> Result<(), i32> {
    if n > v.capacity() {
        let (len, cap) = (v.len(), v.capacity());
        if v.try_reserve_exact(n.max(cap + cap / 2) - len).is_err() {
            v.try_reserve_exact(n - len).map_err(|_| 7)?;
        }
    }
    v.resize(n, T::default());
    if n < v.capacity() / 2 {
        v.shrink_to_fit();
    }
    Ok(())
}

/// Puts `new` in slot `slot`: in place when the slot has an array, which other
/// slots may share.
fn put_arr(slot: &mut Option<ArrBox>, new: Arr) {
    match slot {
        Some(a) => **a = new,
        None => *slot = Some(ArrBox::new(new)),
    }
}

impl Arr {
    fn new(ty: MTy, dims: Vec<(i64, i64)>) -> Result<Arr, i32> {
        // no dimensions (an erased array) is no elements: a reference taken to an
        // element before the ERASE then fails with error 9 instead of reaching a dummy
        let mut count: usize = usize::from(!dims.is_empty());
        for &(lb, ub) in &dims {
            if ub < lb {
                return Err(code::SUBSCRIPT_OUT_OF_RANGE);
            }
            // checked: (i64::MIN TO i64::MAX) wraps to 0 elements with bounds that accept every subscript
            let n = ub.checked_sub(lb).and_then(|d| d.checked_add(1)).ok_or(7)?;
            count = count.checked_mul(usize::try_from(n).map_err(|_| 7)?).ok_or(7)?;
        }
        if count > (1 << 31) {
            return Err(code::OUT_OF_MEMORY); // out of memory
        }
        let data = match ty {
            MTy::I8 => ArrData::I8(filled(count, 0)?),
            MTy::U8 => ArrData::U8(filled(count, 0)?),
            MTy::I16 => ArrData::I16(filled(count, 0)?),
            MTy::U16 => ArrData::U16(filled(count, 0)?),
            MTy::I32 => ArrData::I32(filled(count, 0)?),
            MTy::U32 => ArrData::U32(filled(count, 0)?),
            MTy::I64 | MTy::U64 | MTy::Ptr => ArrData::I64(filled(count, 0)?),
            MTy::F32 => ArrData::F32(filled(count, 0.0)?),
            MTy::F64 => ArrData::F64(filled(count, 0.0)?),
            MTy::Str => ArrData::Str(filled(count, Vec::new())?),
            MTy::F80 => return Err(code::ILLEGAL_FUNCTION_CALL), // _FLOAT arrays live in memory mode
        };
        Ok(Arr::with_data(dims, data))
    }

    /// CLEAR: every element back to 0 / "" (the storage stays where it is).
    fn zero(&mut self) {
        each_arr!(&mut self.data, v => v.fill(Default::default()), v.iter_mut().for_each(Vec::clear))
    }

    fn with_data(dims: Vec<(i64, i64)>, mut data: ArrData) -> Arr {
        let ptr = each_arr!(&mut data, v => v.as_mut_ptr().cast::<u8>(), {
            let _ = v;
            core::ptr::null_mut()
        });
        let view = match dims.as_slice() {
            [(lb, ub)] if !ptr.is_null() => qb_jit::ctx::ArrView::one(ptr, *lb, ub - lb + 1),
            [(l1, u1), (l2, u2)] if !ptr.is_null() => qb_jit::ctx::ArrView::two(ptr, [*l1, *l2], [u1 - l1 + 1, u2 - l2 + 1]),
            _ => qb_jit::ctx::ArrView::NONE,
        };
        Arr { dims, data, view, fixed: false, unset: false }
    }

    /// `REDIM _PRESERVE` of a one-dimensional array that stays one-dimensional: the
    /// storage grows or shrinks where it is. An array that grows by one element at a
    /// time was copied as a whole at each step. False (nothing done): the general way.
    fn resize_1d(&mut self, dims: &[(i64, i64)]) -> Result<bool, i32> {
        let (&[_], &[(lb, ub)]) = (self.dims.as_slice(), dims) else { return Ok(false) };
        let n = ub.checked_sub(lb).and_then(|d| d.checked_add(1)).and_then(|n| usize::try_from(n).ok());
        let Some(n) = n.filter(|n| (1..=1 << 31).contains(n)) else { return Ok(false) };
        each_arr!(&mut self.data, v => resize_kept(v, n)?, resize_kept(v, n)?);
        let data = std::mem::replace(&mut self.data, ArrData::I8(Vec::new()));
        *self = Arr::with_data(dims.to_vec(), data);
        Ok(true)
    }

    /// Number of elements.
    fn len(&self) -> usize {
        each_arr!(&self.data, v => v.len(), v.len())
    }

    /// LBOUND / UBOUND of dimension `dim`.
    fn bound(&self, dim: i64, upper: bool) -> Result<i64, i32> {
        let k = usize::try_from(dim).ok().and_then(|d| d.checked_sub(1));
        let &(lb, ub) = k.and_then(|k| self.dims.get(k)).ok_or(9)?;
        Ok(i64::from(if upper { ub } else { lb } as i32))
    }

    /// String element `o`, if this is a string array that has it.
    fn str_at(&mut self, o: usize) -> Option<&mut Vec<u8>> {
        match &mut self.data {
            ArrData::Str(v) => v.get_mut(o),
            _ => None,
        }
    }

    #[cfg(test)]
    fn ty(&self) -> MTy {
        match self.data {
            ArrData::I8(_) => MTy::I8,
            ArrData::U8(_) => MTy::U8,
            ArrData::I16(_) => MTy::I16,
            ArrData::U16(_) => MTy::U16,
            ArrData::I32(_) => MTy::I32,
            ArrData::U32(_) => MTy::U32,
            ArrData::I64(_) => MTy::I64,
            ArrData::F32(_) => MTy::F32,
            ArrData::F64(_) => MTy::F64,
            ArrData::Str(_) => MTy::Str,
        }
    }

    #[inline(always)]
    fn off1(&self, i: i64) -> Result<usize, i32> {
        match self.dims.as_slice() {
            [(lb, ub)] if i >= *lb && i <= *ub => Ok((i - lb) as usize),
            _ => Err(9),
        }
    }

    fn off(&self, idx: impl Iterator<Item = i64>, n: usize) -> Result<usize, i32> {
        if self.dims.len() != n {
            return Err(9);
        }
        let mut off: usize = 0;
        for (i, &(lb, ub)) in idx.zip(&self.dims) {
            if i < lb || i > ub {
                return Err(9);
            }
            off = off * (ub - lb + 1) as usize + (i - lb) as usize;
        }
        Ok(off)
    }

    /// numeric element as register bits
    #[inline(always)]
    fn get(&self, o: usize) -> u64 {
        match &self.data {
            ArrData::I8(v) => v[o] as i64 as u64,
            ArrData::U8(v) => u64::from(v[o]),
            ArrData::I16(v) => v[o] as i64 as u64,
            ArrData::U16(v) => u64::from(v[o]),
            ArrData::I32(v) => v[o] as i64 as u64,
            ArrData::U32(v) => u64::from(v[o]),
            ArrData::I64(v) => v[o] as u64,
            ArrData::F32(v) => f64::from(v[o]).to_bits(),
            ArrData::F64(v) => v[o].to_bits(),
            ArrData::Str(_) => 0,
        }
    }

    /// store register bits (already converted to the element type)
    #[inline(always)]
    fn set(&mut self, o: usize, b: u64) {
        match &mut self.data {
            ArrData::I8(v) => v[o] = b as i8,
            ArrData::U8(v) => v[o] = b as u8,
            ArrData::I16(v) => v[o] = b as i16,
            ArrData::U16(v) => v[o] = b as u16,
            ArrData::I32(v) => v[o] = b as i32,
            ArrData::U32(v) => v[o] = b as u32,
            ArrData::I64(v) => v[o] = b as i64,
            ArrData::F32(v) => v[o] = f64::from_bits(b) as f32,
            ArrData::F64(v) => v[o] = f64::from_bits(b),
            ArrData::Str(_) => {}
        }
    }

    fn strs(&mut self) -> &mut Vec<Vec<u8>> {
        match &mut self.data {
            ArrData::Str(v) => v,
            _ => unreachable!("string access to numeric array"),
        }
    }

    /// QB64 `REDIM _PRESERVE`: QB64 keeps the bytes in place and its arrays are
    /// column-major (first subscript fastest, as memory-mode arrays here), so an
    /// element keeps its column-major linear position. Register arrays are
    /// row-major: offsets are mapped through that position.
    fn preserve_from(&mut self, old: Arr) {
        let (od, nd) = (&old.dims, &self.dims);
        match (&mut self.data, old.data) {
            (ArrData::I8(d), ArrData::I8(s)) => copy_preserved(d, s, od, nd),
            (ArrData::U8(d), ArrData::U8(s)) => copy_preserved(d, s, od, nd),
            (ArrData::I16(d), ArrData::I16(s)) => copy_preserved(d, s, od, nd),
            (ArrData::U16(d), ArrData::U16(s)) => copy_preserved(d, s, od, nd),
            (ArrData::I32(d), ArrData::I32(s)) => copy_preserved(d, s, od, nd),
            (ArrData::U32(d), ArrData::U32(s)) => copy_preserved(d, s, od, nd),
            (ArrData::I64(d), ArrData::I64(s)) => copy_preserved(d, s, od, nd),
            (ArrData::F32(d), ArrData::F32(s)) => copy_preserved(d, s, od, nd),
            (ArrData::F64(d), ArrData::F64(s)) => copy_preserved(d, s, od, nd),
            (ArrData::Str(d), ArrData::Str(s)) => copy_preserved(d, s, od, nd),
            _ => {}
        }
    }
}

/// Copies element `p` (column-major linear position) of `s` (dims `od`) to
/// position `p` of `d` (dims `nd`), for every position both arrays have.
fn copy_preserved<T: Default>(d: &mut [T], mut s: Vec<T>, od: &[(i64, i64)], nd: &[(i64, i64)]) {
    if od.len() <= 1 && nd.len() <= 1 {
        // one dimension: both layouts are the linear order
        for (x, y) in d.iter_mut().zip(s) {
            *x = y;
        }
        return;
    }
    for p in 0..d.len().min(s.len()) {
        d[row_major(nd, p)] = std::mem::take(&mut s[row_major(od, p)]);
    }
}

/// Row-major offset (this VM's layout) of the element whose column-major
/// linear position (QB64's layout) is `p`.
fn row_major(dims: &[(i64, i64)], mut p: usize) -> usize {
    // subscript k is `p % n_k` of what the earlier ones left; its row-major
    // stride is the product of the extents after it
    let mut rest: usize = dims.iter().map(|&(lb, ub)| (ub - lb + 1) as usize).product();
    let mut off = 0;
    for &(lb, ub) in dims {
        let n = (ub - lb + 1) as usize;
        rest /= n;
        off += (p % n) * rest;
        p /= n;
    }
    off
}

/// CHAIN of a COMMON array (register mode): its bounds and its elements in
/// QB64's column-major order, as `CHAINPUTA` / `CHAINPUTAS` of memory mode
/// write them. An array that was never dimensioned goes with no bounds.
fn chain_put_arr(dos: &mut crate::rt::dosx::Dos, a: Option<&mut Arr>, k: ChainK) {
    use crate::rt::dosx as dx;
    let mut b = Vec::new();
    if k != ChainK::Str {
        b.extend_from_slice(&k.size().to_le_bytes());
    }
    match a {
        None => dx::put_bounds(&mut b, &[]),
        Some(a) if a.unset => dx::put_bounds(&mut b, &[]),
        Some(a) => {
            let dims = a.dims.clone();
            dx::put_bounds(&mut b, &dims);
            let n = dx::elements(&dims) as usize;
            for p in 0..n {
                let o = row_major(&dims, p);
                if k == ChainK::Str {
                    let s = &a.strs()[o];
                    b.extend_from_slice(&(s.len() as u32).to_le_bytes());
                    b.extend_from_slice(s);
                } else {
                    k.encode(a.get(o), &mut b);
                }
            }
        }
    }
    dx::chain_put(dos, if k == ChainK::Str { 4 } else { 3 }, &b);
}

/// COMMON array (register mode) takes the array passed at its position: a
/// dynamic array gets the passed bounds, a static one keeps its bounds and
/// takes the values when it has as many elements (`CHAINGETA` of memory mode).
/// Anything of another kind or element size leaves the array as it is.
/// The array changes in place (other slots may share it).
fn chain_get_arr(dos: &mut crate::rt::dosx::Dos, slot: &mut Option<ArrBox>, ty: MTy, k: ChainK) -> Result<(), i32> {
    use crate::rt::dosx as dx;
    let Some(b) = dx::chain_next(dos, if k == ChainK::Str { 4 } else { 3 }) else { return Ok(()) };
    let mut at = 0;
    if k != ChainK::Str && dx::take_u32(&b, &mut at) != Some(k.size()) {
        return Ok(());
    }
    let Some(dims) = dx::take_bounds(&b, &mut at) else { return Ok(()) };
    let n = dx::elements(&dims) as usize;
    if n == 0 {
        return Ok(()); // not dimensioned where it came from
    }
    match slot.as_deref() {
        Some(x) if x.fixed => {
            if dx::elements(&x.dims) as usize != n {
                return Ok(());
            }
        }
        _ => put_arr(slot, Arr::new(ty, dims)?),
    }
    let arr = slot.as_deref_mut().expect("dimensioned above");
    let own = arr.dims.clone();
    let es = k.size() as usize;
    for p in 0..n {
        let o = row_major(&own, p);
        if k == ChainK::Str {
            let Some(len) = dx::take_u32(&b, &mut at) else { break };
            let Some(s) = dx::take(&b, &mut at, len as usize) else { break };
            arr.strs()[o] = s.to_vec();
        } else {
            let Some(x) = dx::take(&b, &mut at, es) else { break };
            arr.set(o, k.decode(x));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- events

struct EvShared {
    pending: AtomicU32,
}

/// Lets other threads (timer, keyboard, ...) raise events. Event 0 is TIMER.
#[derive(Clone)]
pub struct EventHandle(Arc<EvShared>);

/// Largest buffer a returned frame's string register keeps (`Vm::str_top`).
const SPARE_STR_MAX: usize = 1 << 14;

/// A buffer above this goes back to the system when a value under a quarter of its size
/// replaces what it held.
const LARGE_STR: usize = 1 << 20;

/// Empties `dst` for a value of `len` bytes.
#[inline(always)]
pub(crate) fn make_room(dst: &mut Vec<u8>, len: usize) {
    if dst.capacity() > LARGE_STR && len < dst.capacity() / 4 {
        *dst = Vec::new();
    } else {
        dst.clear();
    }
}

/// `dst` = `src`, in the buffer of `dst` (which `src` is not part of).
#[inline(always)]
pub(crate) fn refill(dst: &mut Vec<u8>, src: &[u8]) {
    make_room(dst, src.len());
    dst.extend_from_slice(src);
}

/// Index in `Vm::strs` of the string register place `p` (of the frame `cx`) is. None: it is
/// something else, or the debugger has to see the argument's text during the call.
#[inline(always)]
fn str_register(p: Place, cx: Ctx) -> Option<usize> {
    match p {
        _ if cfg!(feature = "debug") => None,
        Place::S(r) => Some(cx.sb + r as usize),
        Place::SG(g) => Some(g as usize),
        _ => None,
    }
}

/// Deepest chain of procedure calls: an endless recursion stops here with error 7.
const MAX_FRAMES: usize = 1_000_000;

/// Registers the VM keeps room for when procedures return; room for more, after a deep
/// recursion, goes back to the system.
const SPARE_REGS: usize = 1 << 16;

/// Most arguments a builtin of the VM's fast path takes (LINE: 8).
const FAST_ARGS: usize = 8;

/// Event bit of the `QB_PROFILE` sampler.
const PROFILE_EV: u32 = 31;
/// Event bit native code leaves for, to read the arrays again: one was made by its
/// first use. There is nothing to run.
const ARRAYS_EV: u32 = 29;

struct Profile {
    path: std::path::PathBuf,
    counts: std::collections::HashMap<(u32, u32), u32>,
    /// inclusive samples: every (function, line) on the call stack, once per sample;
    /// line `u32::MAX` counts the function as a whole
    incl: std::collections::HashMap<(u32, u32), u32>,
    /// calls per function (exact, not sampled)
    calls: Vec<u64>,
    /// calls per (caller, callee)
    edges: std::collections::HashMap<(u32, u32), u64>,
}

impl EventHandle {
    pub fn raise(&self, id: u32) {
        if id < 32 {
            self.0.pending.fetch_or(1 << id, Ordering::Release);
        }
    }
}

// ---------------------------------------------------------------- machine

#[derive(Debug, Clone, Copy)]
struct Frame {
    /// memory blocks owned by the frame start here in `Vm::owned`
    owned: usize,
    func: u32,
    ret: u32,
    nb: usize,
    sb: usize,
    ab: usize,
    caller_view: usize,
    desc: u32,
    /// the frame's reference parameters start here in `Vm::refs`
    refs: usize,
}

/// State of `SUB _GL` calls at display frames (a window program; the browser runner has none).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct GlFrames {
    /// no OpenGL context could be made: frames are presented in software
    failed: bool,
    /// a frame's SUB _GL is running (no nested frame from its safe points)
    busy: bool,
}

/// `Gs::ev` of an ON KEY(i) handler: `KEY_EV - i` (timers use their slot >= 0, -1 = plain GOSUB).
const KEY_EV: i32 = -2;
/// `Gs::ev` of the ON PLAY handler (below every ON KEY value).
const PLAY_EV: i32 = -1000;
/// `Gs::ev` of an ON STRIG handler.
const STRIG_EV: i32 = -2000;

/// GOSUBs that may be waiting for their RETURN; one more is error 7 (Out of memory).
const MAX_GOSUB_DEPTH: usize = 1 << 20;

/// Longest string: LEN and the string positions are LONGs.
pub(crate) const MAX_STR: usize = i32::MAX as usize;

/// A TRY body being executed.
#[derive(Debug, Clone, Copy)]
struct TryBody {
    /// number of the TRY statement
    id: u32,
    /// frames, waiting GOSUBs and the current view when it was entered
    depth: usize,
    gosubs: usize,
    view: usize,
    /// the ON ERROR handler that was set before it
    handler: Option<u32>,
}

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

enum PVal {
    N(u64),
    S(Vec<u8>),
}

/// A reference register refers to `Vm::refs[v & !REF_TABLE]` when it has this
/// bit, else to numeric register `v` of `Vm::nums` (no table entry: native
/// code passes a SHARED variable `g` as `g`, see `jit.rs` `native_call`).
pub(crate) const REF_TABLE: u64 = 1 << 63;

/// What a [`Slot::R`] parameter refers to (`Vm::refs`): absolute indices, valid
/// while the frame that holds the storage is active (always longer than the
/// reference's own frame).
#[derive(Clone, Copy, Debug)]
enum RefT {
    /// numeric register (`Vm::nums`)
    N(usize),
    /// string register (`Vm::strs`)
    S(usize),
    /// element `o` of the array in slot `a` (`Vm::arrs`); checked at each use,
    /// since the callee may REDIM or ERASE the array
    E(usize, usize),
}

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
    xlibs: Vec<(String, Result<qb_ffi::Library, Option<String>>)>,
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

#[inline(always)]
fn b(v: bool) -> u64 {
    if v {
        -1i64 as u64
    } else {
        0
    }
}

/// Integer division: 32-bit `idiv` when both operands fit (much cheaper than 64-bit on x86-64).
#[inline(always)]
fn idiv(x: i64, y: i64, w: W) -> i64 {
    if w == W::U64 {
        return ((x as u64) / (y as u64)) as i64;
    }
    if w != W::W64 && x as i32 as i64 == x && y as i32 as i64 == y {
        (x as i32).wrapping_div(y as i32) as i64
    } else {
        x.wrapping_div(y)
    }
}

#[inline(always)]
fn irem(x: i64, y: i64, w: W) -> i64 {
    if w == W::U64 {
        return ((x as u64) % (y as u64)) as i64;
    }
    if w != W::W64 && x as i32 as i64 == x && y as i32 as i64 == y {
        (x as i32).wrapping_rem(y as i32) as i64
    } else {
        x.wrapping_rem(y)
    }
}

fn rt_f(v: &V) -> f64 {
    match v {
        V::F(f) => *f,
        V::X(x) => x.to_f64(),
        V::I(i) => *i as f64,
        _ => 0.0,
    }
}

fn rt_i(v: &V) -> i64 {
    match v {
        V::I(i) => *i,
        V::F(f) => *f as i64,
        V::X(x) => x.to_i64(qb_float80::Round::Zero),
        V::P(p) => *p as i64,
        V::S(_) => 0,
    }
}

impl<'o> Host<'o> for Vm<'_, 'o> {
    fn rt(&mut self) -> &mut RtState<'o> {
        &mut self.rt
    }
    fn err(&self) -> i32 {
        self.err
    }
    fn erl(&self) -> u32 {
        self.erl
    }
    fn errline(&self) -> u32 {
        self.errline
    }
    fn inclerr(&self) -> (u32, Vec<u8>) {
        match self.inclerr {
            Some((l, f)) => (l, self.m.srcfiles.get(f as usize).cloned().unwrap_or_default()),
            None => (0, Vec::new()),
        }
    }
    fn set_last_line(&mut self, n: u32) {
        self.last_line = n;
    }
    fn set_end_code(&mut self, code: i32) {
        self.end_code = code;
    }
    fn try_enter(&mut self, id: u32) {
        let depth = self.frames.len();
        self.try_unwind(depth);
        // The same TRY of the same procedure call is still listed: its body was left
        // by a jump (GOTO, EXIT of a loop around it). It and what was inside it end here.
        if let Some(k) = self.try_stack.iter().rposition(|e| e.id == id && e.depth == depth) {
            self.on_error = self.try_stack[k].handler;
            self.try_stack.truncate(k);
        }
        self.try_stack.push(TryBody { id, depth, gosubs: self.gosub.len(), view: self.view, handler: self.on_error });
    }
    fn try_leave(&mut self) {
        let depth = self.frames.len();
        self.try_unwind(depth);
        if let Some(e) = self.try_stack.pop_if(|e| e.depth == depth) {
            self.on_error = e.handler;
        }
    }
    fn try_catch(&mut self) {
        self.try_caught = true;
    }
    fn bytes(&mut self, p: u64, len: usize) -> crate::rt::R<&mut [u8]> {
        self.mem.bytes(p, len).map_err(Stop::Err)
    }
    fn array_extent(&mut self, p: u64) -> crate::rt::R<(u64, u64)> {
        self.mem.array_extent(p).map_err(Stop::Err)
    }
    fn array_dims(&mut self, p: u64) -> crate::rt::R<(Vec<(i64, i64)>, bool)> {
        self.mem.dims(p).map_err(Stop::Err)
    }
    fn array_redim(&mut self, p: u64, dims: Vec<(i64, i64)>) -> crate::rt::R<()> {
        self.mem.keep_freed = self.frames.len() > 1;
        let r = self.mem.dim(p, crate::bytecode::DimMode::Redim, dims).map_err(Stop::Err);
        self.prune_retired();
        r
    }
    fn str_data(&mut self, p: u64) -> crate::rt::R<u64> {
        self.mem.str_data(p).map_err(Stop::Err)
    }
    fn load_str(&mut self, p: u64) -> crate::rt::R<Vec<u8>> {
        self.mem.ld_str(p).map(|s| s.to_vec()).map_err(Stop::Err)
    }
    fn store_str(&mut self, p: u64, s: &[u8]) -> crate::rt::R<()> {
        rt::str_store_hook(&mut self.rt, p, s.len());
        self.mem.st_str(p, s).map_err(Stop::Err)
    }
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
                mem.group_strs = m.vgroups.iter().map(|g| g.strs.clone()).collect();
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

    /// Runs native code for the function containing `pc`, entered at `pc`
    /// (a back-edge target) on the current register window. `None` = not
    /// compiled (yet); `Ok((pc, event))` = continue interpreting at `pc`
    /// (dispatch events first when `event`).
    #[inline(never)]
    fn jit_enter(&mut self, pc: u32, np: *mut u64) -> Option<Result<(u32, bool), (i32, u32)>> {
        if !self.jit.as_deref()?.wants(pc) {
            return None;
        }
        let me = self as *mut Self as *mut core::ffi::c_void;
        let globals = self.nums.as_mut_ptr();
        let ev: *const AtomicU32 = &self.ev.pending;
        let mask = self.poll_mask;
        let js: &mut crate::jit::JitState = self.jit.as_deref_mut()?;
        // SAFETY: native code works on the current window `np` and calls back
        // into this VM only through `vm_op` (one non-control instruction).
        let hosts = vm_hosts();
        let arrs = self.arrs.as_mut_ptr() as *mut u64;
        // SAFETY: `ab` + the frame's array count is inside `arrs`; Option<ArrBox> is one nullable pointer.
        let tables = [unsafe { arrs.add(self.ab) }, arrs];
        // This frame's GOSUB entries move to the native stack for the native session.
        let base = js.gosub_len();
        let (depth, view) = (self.frames.len(), self.view);
        let n = self.gosub.len();
        let k = self.gosub.iter().rev().take_while(|g| g.depth == depth && g.view == view).count();
        if (base + k as u32 + 1) >= crate::jit::GOSUB_CAP {
            return None;
        }
        // an ON TIMER/KEY handler's GOSUB keeps its slot (done() at RETURN): stay in the VM
        if self.gosub[n - k..].iter().any(|g| g.ev != -1) {
            return None;
        }
        if self.gosub[..n - k].last().is_some_and(|g| g.depth == depth) {
            js.gosub_push(crate::jit::GOSUB_VM_BELOW);
        }
        for g in &self.gosub[n - k..] {
            js.gosub_push(g.ret);
        }
        self.gosub.truncate(n - k);
        js.set_gosub_base(base);
        let js: *mut crate::jit::JitState = js;
        // SAFETY: as above; no reference into the JIT state is held across native code
        // (the views stay where they are for the whole run: native code may keep the pointer)
        let mviews: *const [qb_jit::ctx::MemView] = self.mem.views();
        let strs = self.str_tables();
        let st = unsafe { crate::jit::JitState::enter(js, pc, np, globals, ev, mask, me, &hosts, tables, &*mviews, strs) };
        let js: &mut crate::jit::JitState = self.jit.as_deref_mut()?;
        for r in js.gosub_take(base) {
            if r != crate::jit::GOSUB_VM_BELOW {
                self.gosub.push(Gs { ev: -1, ret: r, depth, view });
            }
        }
        let st = st?;
        let frames = js.take_frames();
        if !frames.is_empty() {
            self.push_native_frames(frames);
        }
        Some(st)
    }

    /// The string registers of the current frame and of the module, for native code.
    fn str_tables(&self) -> [*const u8; 2] {
        let p = self.strs.as_ptr();
        // SAFETY: the window of the frame starts inside `strs` (or at its end)
        [unsafe { p.add(self.sb) }.cast(), p.cast()]
    }

    /// Rebuilds the VM frames of native calls that were still active when
    /// native code stopped (error, event, deopt), so the VM continues inside
    /// the innermost callee exactly as if it had made the calls itself.
    #[cold]
    fn push_native_frames(&mut self, frames: Vec<(u32, Vec<u64>, u32)>) {
        for (f, regs, call_pc) in frames {
            let Ins::Call { desc, .. } = self.m.code[call_pc as usize] else { unreachable!("chain points at a CALL") };
            let func = &self.m.funcs[f as usize];
            let (nb, sb, ab) = (self.nums.len(), self.str_top, self.arrs.len());
            // registers no instruction writes: native code keeps them out of the frame
            let written = crate::jit::written_regs(self.m, f as usize);
            let keep = |r: usize| written[r] || func.params.iter().any(|p| matches!(*p, Slot::N(q) | Slot::R(q) if q as usize == r));
            self.nums.extend((0..func.n_num() as usize).map(|r| if keep(r) { regs[r] } else { func.num_init[r] }));
            self.push_strs(func.n_str);
            self.arrs.resize_with(ab + func.n_arr() as usize, || None);
            let cx = self.cur_ctx();
            for (arg, &slot) in self.m.calls[desc as usize].args.iter().zip(&func.params) {
                if let (Arg::Ref(p), Slot::A(_)) = (*arg, slot) {
                    // (an array argument cannot fail)
                    let _ = self.bind_ref(self.m.places[p as usize], slot, cx, (nb, sb, ab));
                }
            }
            self.frames.push(Frame { owned: self.owned.len(), func: f, ret: call_pc + 1, nb, sb, ab, caller_view: self.view, desc, refs: self.refs.len() });
            self.set_view(self.frames.len() - 1);
        }
    }

    /// CALL at `pc` made from native code: the VM pushes the frame and runs
    /// the callee to its RET (entering native code again for its loops).
    /// `Ok(next)`: back in the caller; `Ok(u32::MAX)`: END inside the callee.
    /// Deep native/VM nesting is left to the VM (`Ok(pc)`: not executed).
    fn call_from_native(&mut self, pc: u32) -> Result<u32, (i32, u32)> {
        if self.jit_nest >= 16 {
            return Ok(pc);
        }
        let depth = self.frames.len();
        // the CALL itself; an event waiting to be handled at it is the interpreter's
        let entry = match self.m.code[pc as usize] {
            Ins::Call { f, desc } if self.ev.pending.load(Ordering::Relaxed) & self.poll_mask == 0 => self.call(f, desc, pc + 1).map_err(|c| (c, pc))?,
            _ => self.step_one(pc)?,
        };
        // u32::MAX: the program ended at the CALL's event poll (window closed), with
        // the callee's frame already pushed; there is nothing to run
        if self.frames.len() == depth || entry == u32::MAX {
            return Ok(entry);
        }
        let saved = self.stop_depth;
        self.stop_depth = depth;
        self.jit_nest += 1;
        let r = self.exec_impl::<false>(entry);
        self.jit_nest -= 1;
        self.stop_depth = saved;
        r
    }

    /// Executes exactly the instruction at `pc` (used by native code for
    /// everything it does not compile itself). Returns the next pc.
    pub(crate) fn step_one(&mut self, pc: u32) -> Result<u32, (i32, u32)> {
        self.exec_impl::<true>(pc)
    }

    /// Handle for raising events from other threads.
    pub fn events(&self) -> EventHandle {
        EventHandle(self.ev.clone())
    }

    pub fn run(&mut self) -> Result<(), RunError> {
        self.run_status().map(|_| ())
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

    /// RUN / CLEAR (`rt::dosx`): `main` starts over with fresh variables (STATIC
    /// ones live in its frame too); its first statement (RUNFROM) jumps to
    /// target `k` (0 = the start). RUN also forgets array dimensions (the DIMs
    /// run again); CLEAR keeps them with zero elements, as static arrays.
    fn restart(&mut self, k: i32, run: bool) {
        let m = self.m;
        let main = &m.funcs[0];
        while self.frames.len() > 1 {
            // (no copies back: every variable starts over)
            let fr = self.frames.pop().unwrap();
            self.release_arrays(&fr);
        }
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

    // ------------------------------------------------------------ strings

    #[inline(always)]
    fn sget(&self, r: R) -> &[u8] {
        if r & K != 0 {
            &self.m.kstr[(r & !K) as usize]
        } else if r & M != 0 {
            self.mem.peek_str(self.nums[self.nb + (r & !M) as usize])
        } else if r & GS != 0 {
            &self.strs[(r & !GS) as usize]
        } else {
            &self.strs[self.sb + r as usize]
        }
    }

    fn sget_in(&self, sb: usize, r: R) -> &[u8] {
        if r & K != 0 {
            &self.m.kstr[(r & !K) as usize]
        } else {
            &self.strs[sb + r as usize]
        }
    }

    #[inline(always)]
    fn sdst(&mut self, r: R) -> &mut Vec<u8> {
        let i = self.sb + r as usize;
        &mut self.strs[i]
    }

    /// d = s, which keeps the former buffer of d for the next value made in it.
    #[inline(always)]
    fn take_s(&mut self, d: R, s: R) {
        let (i, j) = (self.sb + d as usize, self.sb + s as usize);
        self.strs.swap(i, j);
        if self.strs[j].capacity() > LARGE_STR {
            self.strs[j] = Vec::new();
        }
    }

    /// Module-level string `g` = s, in its own buffer (no allocation per store).
    #[inline(always)]
    fn set_gs(&mut self, g: R, s: R) {
        let src: *const [u8] = self.sget(s);
        let dst = &mut self.strs[g as usize];
        if !std::ptr::eq(dst.as_slice(), src) {
            // SAFETY: distinct buffers (checked above)
            refill(dst, unsafe { &*src });
        }
    }

    /// d = CHR$(c)
    #[inline(always)]
    fn chr(&mut self, d: R, c: i64) -> Result<(), i32> {
        let c = u8::try_from(c).map_err(|_| 5)?;
        let dst = self.sdst(d);
        dst.clear();
        dst.push(c);
        Ok(())
    }

    /// d = a(i), into the register's own buffer (no allocation per load).
    #[inline(always)]
    fn ld_e1s(&mut self, d: R, a: R, i: i64) -> Result<(), i32> {
        let arr = self.arr(a, 1)?;
        let o = arr.off1(i)?;
        let src: *const [u8] = arr.strs()[o].as_slice();
        let dst = self.sdst(d);
        // SAFETY: an array element and a register are distinct buffers
        refill(dst, unsafe { &*src });
        Ok(())
    }

    /// a(i) = s, into the element's own buffer (no allocation per store).
    #[inline(always)]
    fn st_e1s(&mut self, a: R, i: i64, s: R) -> Result<(), i32> {
        let src: *const [u8] = self.sget(s);
        let arr = self.arr(a, 1)?;
        let o = arr.off1(i)?;
        let dst = &mut arr.strs()[o];
        // SAFETY: the source is a register, a constant or memory, never an array
        // element; finding the array (or creating it) moves none of those buffers
        refill(dst, unsafe { &*src });
        Ok(())
    }

    /// a(i) = a(i) + s (`Ins::AppE1S`), in the element's own buffer.
    #[inline(never)]
    fn app_e1s(&mut self, a: R, i: i64, s: R) -> Result<(), i32> {
        let src: *const [u8] = if s == NONE { &[] } else { self.sget(s) };
        let arr = self.arr(a, 1)?;
        let o = arr.off1(i)?;
        let dst = &mut arr.strs()[o];
        // SAFETY: as in `st_e1s`, the source is never an array element
        let src = unsafe { &*src };
        if dst.len() + src.len() > MAX_STR {
            return Err(14);
        }
        dst.try_reserve(src.len()).map_err(|_| 14)?;
        dst.extend_from_slice(src);
        Ok(())
    }

    /// d = s (copy, reusing d's buffer)
    fn smov(&mut self, d: R, s: R) {
        if s == d {
            return;
        }
        let src: *const [u8] = self.sget(s);
        let dst = self.sdst(d);
        // SAFETY: s != d, so src is another buffer (or a constant) that `dst` does not alias
        refill(dst, unsafe { &*src });
    }

    /// `MID$(s, ...) = v$`, `ASC(s, i) = c` (`Ins::PutS`) in the string's own buffer.
    #[inline(never)]
    fn put_s(&mut self, s: R, args: u32) -> Result<(), i32> {
        let a = &self.m.bargs[args as usize];
        let int = |vm: &Self, k: usize| vm.rt_arg(a[k].0, a[k].1).i();
        let start = int(self, 0);
        let last = a.len() - 1;
        let n = (last == 2).then(|| int(self, 1));
        let byte;
        let val: *const [u8] = if a[last].1 == Ty::Str {
            self.sget(a[last].0)
        } else {
            byte = [int(self, last) as u8];
            &byte
        };
        let t: &mut [u8] = if s & M != 0 {
            let p = self.nums[self.nb + (s & !M) as usize];
            let len = self.mem.peek_str(p).len();
            rt::str_store_hook(&mut self.rt, p, len);
            self.mem.str_bytes(p)?
        } else if s & GS != 0 {
            &mut self.strs[(s & !GS) as usize]
        } else {
            &mut self.strs[self.sb + s as usize]
        };
        let at = start.wrapping_sub(1);
        if at < 0 || at as usize >= t.len() || n.is_some_and(|n| n < 0) {
            return Err(code::ILLEGAL_FUNCTION_CALL);
        }
        let at = at as usize;
        let k = val.len().min(t.len() - at).min(n.map_or(usize::MAX, |n| n as usize));
        // SAFETY: `k` bytes fit both ends (above); the value may be the same string, which
        // `copy` allows for
        unsafe { core::ptr::copy(val.cast::<u8>(), t.as_mut_ptr().add(at), k) };
        Ok(())
    }

    /// The string in memory at `s` = itself + a (`Ins::AppM`), in its own buffer.
    #[inline(never)]
    fn app_m(&mut self, s: R, a: R) -> Result<(), i32> {
        let p = self.nums[self.nb + (s & !M) as usize];
        let len = self.mem.peek_str(p).len() + self.sget(a).len();
        if len > MAX_STR {
            return Err(14);
        }
        rt::str_store_hook(&mut self.rt, p, len);
        if a & K == 0 && a & M != 0 {
            // a part in memory may be this very string
            let x = self.sget(a).to_vec();
            return self.mem.app_str(p, &x);
        }
        let x: *const [u8] = self.sget(a);
        // SAFETY: the part is a register or a constant, not a buffer of the memory strings
        self.mem.app_str(p, unsafe { &*x })
    }

    /// Module-level string `g` = g + a [+ bb] (`Ins::AppGS`), in its own buffer.
    // (out of the interpreter loop: inlined, these helpers slowed down its dispatch)
    #[inline(never)]
    fn app_gs(&mut self, g: R, a: R, bb: R) -> Result<(), i32> {
        let g = g as usize;
        let la = self.sget(a).len();
        let lb = if bb == NONE { 0 } else { self.sget(bb).len() };
        if self.strs[g].len() + la + lb > MAX_STR {
            return Err(14);
        }
        // a part that is the global itself (not produced by the lowering, but cheap to allow)
        let own = |vm: &Self, r: R| r != NONE && r & K == 0 && r & M == 0 && (if r & GS != 0 { (r & !GS) as usize } else { vm.sb + r as usize }) == g;
        if own(self, a) || own(self, bb) {
            let mut v = self.strs[g].clone();
            v.extend_from_slice(self.sget(a));
            if bb != NONE {
                v.extend_from_slice(self.sget(bb));
            }
            self.strs[g] = v;
            return Ok(());
        }
        self.strs[g].try_reserve(la + lb).map_err(|_| 14)?;
        let x: *const [u8] = self.sget(a);
        // SAFETY: neither part is g's buffer (checked above), so the reservation did not move them
        self.strs[g].extend_from_slice(unsafe { &*x });
        if bb != NONE {
            let y: *const [u8] = self.sget(bb);
            self.strs[g].extend_from_slice(unsafe { &*y });
        }
        Ok(())
    }

    /// d = a + bb; error 14 (out of string space) past [`MAX_STR`] or when the
    /// system has not the room (`a$ = a$ + a$` in a loop ended the process).
    fn concat(&mut self, d: R, a: R, bb: R) -> Result<(), i32> {
        let total = self.sget(a).len() + self.sget(bb).len();
        if total > MAX_STR {
            return Err(14);
        }
        if a == d {
            let dst = self.sdst(d);
            dst.try_reserve(total - dst.len()).map_err(|_| 14)?;
            if bb == d {
                let n = dst.len();
                dst.extend_from_within(..n);
            } else {
                let src: *const [u8] = self.sget(bb);
                // SAFETY: bb != d
                self.sdst(d).extend_from_slice(unsafe { &*src });
            }
        } else if bb == d {
            let mut v = Vec::new();
            v.try_reserve_exact(total).map_err(|_| 14)?;
            v.extend_from_slice(self.sget(a));
            v.extend_from_slice(self.sget(bb));
            *self.sdst(d) = v;
        } else {
            let x: *const [u8] = self.sget(a);
            let y: *const [u8] = self.sget(bb);
            let dst = self.sdst(d);
            make_room(dst, total);
            dst.try_reserve(total).map_err(|_| 14)?;
            // SAFETY: a != d and bb != d
            unsafe {
                dst.extend_from_slice(&*x);
                dst.extend_from_slice(&*y);
            }
        }
        Ok(())
    }

    /// d = s[from..to] (d may be s)
    fn ssub(&mut self, d: R, s: R, from: usize, to: usize) {
        if d == s {
            let v = self.sdst(d);
            v.truncate(to);
            v.drain(..from);
        } else {
            let src: *const [u8] = &self.sget(s)[from..to];
            let dst = self.sdst(d);
            // SAFETY: d != s
            refill(dst, unsafe { &*src });
        }
    }

    /// Argument of a builtin as the shared runtime takes it.
    fn rt_arg(&self, r: R, ty: Ty) -> V {
        match ty {
            Ty::Str => V::S(self.sget(r).to_vec()),
            Ty::F80 => V::X(self.xget(r)),
            Ty::F32 | Ty::F64 => V::F(f64::from_bits(self.nums[self.nb + r as usize])),
            _ => V::I(self.nums[self.nb + r as usize] as i64),
        }
    }

    /// The builtins of a loop over the lines of a file, with a file number `ch`: run here
    /// without the argument vector and the module chain. `false`: not one of them, or the
    /// general way has to take it (nothing done yet).
    #[inline(never)]
    fn file_fast(&mut self, f: u32, d: R, a: &[(R, Ty)], ch: i64) -> Result<bool, i32> {
        use qb_runtime::fileio as fio;
        use rt::ids::{EOF, LINEINPUT, PRINTNL, PRINTN_I64, PRINTS};
        let Some(&id) = self.ids.get(f as usize) else { return Ok(false) };
        let Some(ch) = i32::try_from(ch).ok().filter(|c| *c > 0) else { return Ok(false) };
        let err = match (id, a) {
            (PRINTS, &[_, (s, Ty::Str)]) => fio::file_print(ch, self.sget(s), false, false, false),
            (PRINTNL, _) => fio::file_print(ch, b"", false, false, true),
            (PRINTN_I64, &[_, (r, t)]) => {
                let mut b = qb_runtime::numfmt::str_i64(self.rt_arg(r, t).i());
                b.push(b' ');
                fio::file_print(ch, &b, false, false, false)
            }
            (LINEINPUT, &[_]) if d != NONE => return Ok(fio::line_input_into(ch, &mut self.strs[self.sb + d as usize])),
            (EOF, &[_]) if d != NONE => {
                let (v, err) = fio::eof(ch);
                if err == 0 {
                    self.nums[self.nb + d as usize] = i64::from(v) as u64;
                }
                err
            }
            _ => return Ok(false),
        };
        match err {
            0 => Ok(true),
            // a SCRN: file: the general way writes it to the console (nothing was written)
            fio::PRINT_TO_SCREEN => Ok(false),
            e => Err(e),
        }
    }

    /// QIR `rt` builtin through the shared runtime. `Ok(Some(code))` = the program exits.
    fn rt_call(&mut self, f: u32, d: R, args: u32) -> Result<Option<i32>, i32> {
        let m = self.m;
        let rty = m.rtfns[f as usize].1;
        let a = &m.bargs[args as usize];
        let res = match (self.pure.get(f as usize).copied().flatten(), a.as_slice()) {
            // UCASE$, the TRIMs, ...: the result into the destination's own buffer
            (Some(p), &[(r, Ty::Str)]) if rty == Some(Ty::Str) && d != NONE && {
                let i = self.sb + d as usize;
                if r == d {
                    rt::builtins::pure_str_in_place(p, &mut self.strs[i])
                } else {
                    let src: *const [u8] = self.sget(r);
                    // SAFETY: r != d, so the argument is another buffer (a register, a
                    // constant, a module-level or a memory string) than the destination
                    rt::builtins::pure_str_into(p, unsafe { &*src }, &mut self.strs[i])
                }
            } => return Ok(None),
            // STR$ of an integer, SPACE$, MKI$, MKL$: into the destination's own buffer
            (
                Some(
                    p @ (rt::builtins::Pure::StrNum(_)
                    | rt::builtins::Pure::Space
                    | rt::builtins::Pure::MkI
                    | rt::builtins::Pure::MkL),
                ),
                &[(r, ty)],
            )
                if rty == Some(Ty::Str) && d != NONE && ty != Ty::Str && {
                    let v = self.rt_arg(r, ty);
                    rt::builtins::pure_num_into(p, &v, &mut self.strs[self.sb + d as usize])
                } =>
            {
                return Ok(None)
            }
            // ASC(s$, i) = c: the string with the byte replaced into the destination's own
            // buffer (no argument vector, no new string)
            (_, &[(r, Ty::Str), (pr, pt), (cr, ct)])
                if d != NONE && self.ids.get(f as usize) == Some(&rt::ids::ASCSET) && pt != Ty::Str && ct != Ty::Str =>
            {
                let (p, c) = (self.rt_arg(pr, pt).i(), self.rt_arg(cr, ct).i());
                let i = self.sb + d as usize;
                let n = self.sget(r).len();
                if p < 1 || p as usize > n {
                    return Err(code::ILLEGAL_FUNCTION_CALL);
                }
                if r != d {
                    let src: *const [u8] = self.sget(r);
                    let dst = &mut self.strs[i];
                    // SAFETY: r != d, so the argument is another buffer than the destination
                    refill(dst, unsafe { &*src });
                }
                self.strs[i][p as usize - 1] = c as u8;
                return Ok(None);
            }
            // MID$(s$, p[, n]) = r$: the new string into the destination's own buffer
            (_, &[(s, Ty::Str), (pr, pt), .., (r, Ty::Str)])
                if d != NONE
                    && s != d
                    && r != d
                    && pt != Ty::Str
                    && matches!(
                        (self.ids.get(f as usize).copied(), a.len()),
                        (Some(rt::ids::MIDSET), 3) | (Some(rt::ids::MIDSET_N), 4)
                    )
                    && (a.len() == 3 || a[2].1 != Ty::Str) =>
            {
                let p = self.rt_arg(pr, pt).i();
                let n = (a.len() == 4).then(|| self.rt_arg(a[2].0, a[2].1).i());
                let (t, rs): (*const [u8], *const [u8]) = (self.sget(s), self.sget(r));
                // SAFETY: s != d and r != d, so both arguments are other buffers than the
                // destination
                rt::builtins::midset_into(unsafe { &*t }, p, n, unsafe { &*rs }, &mut self.strs[self.sb + d as usize])?;
                return Ok(None);
            }
            // PRINT #, LINE INPUT # and EOF of an open file: called for every line
            (None, &[(ch, ct), ..]) if ct != Ty::Str && self.file_fast(f, d, a, self.rt_arg(ch, ct).i())? => return Ok(None),
            // one argument: no argument vector, no name dispatch
            (Some(p), &[(r, Ty::Str)]) => rt::builtins::pure_call(p, self.sget(r), &V::I(0)).map(Some),
            (Some(p), &[(r, ty)]) => rt::builtins::pure_call(p, b"", &self.rt_arg(r, ty)).map(Some),
            // PSET, POINT, LINE, the 32-bit colors: called per pixel, so without the
            // argument vector and the module chain
            (None, list) if list.len() <= FAST_ARGS && self.ids.get(f as usize).is_some_and(|&id| rt::display::is_fast(id)) => {
                self.rt_call_fast(f, args)
            }
            _ => self.rt_call_dispatch(f, args),
        };
        match res {
            // RUN, CLEAR, RUN file$, CHAIN: leave like END (run_status restarts the program)
            // (RUN file$ / CHAIN: with the exit code of the program that ran instead)
            Ok(_) if self.rt.dos.stops() => Ok(Some(if self.rt.dos.restart.is_some() { 0 } else { self.rt.dos.end_code.unwrap_or(0) })),
            Ok(v) => {
                if let (Some(ty), Some(v)) = (rty, v) {
                    match (ty, v) {
                        (Ty::Str, V::S(s)) => *self.sdst(d) = s,
                        (Ty::Str, _) => self.sdst(d).clear(),
                        (Ty::F80, v) => {
                            let x = match v {
                                V::X(x) => x,
                                V::F(f) => qb_float80::F80::from_f64(f),
                                V::I(i) => qb_float80::F80::from_i64(i),
                                _ => qb_float80::F80::from_i64(0),
                            };
                            self.xset(d, x);
                        }
                        (Ty::F32 | Ty::F64, v) => self.nums[self.nb + d as usize] = rt_f(&v).to_bits(),
                        (_, v) => self.nums[self.nb + d as usize] = rt_i(&v) as u64,
                    }
                }
                Ok(None)
            }
            Err(Stop::Err(c)) => Err(c),
        }
    }

    /// A builtin of `rt::display::is_fast` with its arguments in an array on the
    /// stack (at most [`FAST_ARGS`]). Out of `rt_call` for the same reason as
    /// [`Self::rt_call_dispatch`].
    #[inline(never)]
    fn rt_call_fast(&mut self, f: u32, args: u32) -> Result<Option<V>, Stop> {
        let m = self.m;
        let list = &m.bargs[args as usize];
        let mut v: [V; FAST_ARGS] = [const { V::I(0) }; FAST_ARGS];
        for (slot, &(r, ty)) in v.iter_mut().zip(list) {
            *slot = self.rt_arg(r, ty);
        }
        rt::display::call_fast(&mut self.rt, self.ids[f as usize], &v[..list.len()])
    }

    /// The builtins without a fast path: argument vector and name dispatch. Kept
    /// out of `rt_call` so that its large stack frame (on Windows, a stack probe
    /// on every call) is paid only by these.
    #[inline(never)]
    fn rt_call_dispatch(&mut self, f: u32, args: u32) -> Result<Option<V>, Stop> {
        let m = self.m;
        let name = m.rtfns[f as usize].0;
        let a = &m.bargs[args as usize];
        let vals: rt::builtins::Args = a.iter().map(|&(r, ty)| self.rt_arg(r, ty)).collect();
        let id = self.ids.get(f as usize).copied().unwrap_or(rt::ids::NONE);
        if self.direct.get(f as usize).copied().unwrap_or(false) {
            rt::builtins::call_direct(self, name, id, vals)
        } else {
            let mut stage = self.stage.get(f as usize).copied().unwrap_or(0);
            let r = rt::builtins::call_from(self, name, id, vals, &mut stage);
            if let Some(s) = self.stage.get_mut(f as usize) {
                *s = stage;
            }
            r
        }
    }

    // ------------------------------------------------------------ arrays

    fn arr_index(&self, a: R, ab: usize) -> usize {
        if a & G != 0 {
            (a & !G) as usize
        } else {
            ab + a as usize
        }
    }

    /// Array for element access; an undeclared array gets QBasic's implicit
    /// `DIM name(10)` per subscript.
    fn arr_at(&mut self, a: R, n: usize, cx: Ctx) -> Result<&mut Arr, i32> {
        let i = self.arr_index(a, cx.ab);
        if self.arrs[i].as_deref().is_none_or(|x| x.unset) {
            let f = if a & G != 0 { 0 } else { cx.func as usize };
            let ty = self.m.funcs[f].arr_tys[(a & !G) as usize];
            put_arr(&mut self.arrs[i], Arr::new(ty, vec![(self.m.option_base, 10); n])?);
        }
        Ok(self.arrs[i].as_deref_mut().unwrap())
    }

    #[inline(always)]
    fn arr(&mut self, a: R, n: usize) -> Result<&mut Arr, i32> {
        let cx = self.cur_ctx();
        self.arr_at(a, n, cx)
    }

    fn cur_ctx(&self) -> Ctx {
        Ctx { nb: self.nb, sb: self.sb, ab: self.ab, func: self.frames[self.view].func }
    }

    fn dim(&mut self, a: R, dims_r: R, n: u32, mode: DimMode) -> Result<(), i32> {
        let mut dims = Vec::with_capacity(n as usize);
        for k in 0..n as usize {
            let lb = self.nums[self.nb + dims_r as usize + 2 * k] as i64;
            let ub = self.nums[self.nb + dims_r as usize + 2 * k + 1] as i64;
            dims.push((lb, ub));
        }
        let cx = self.cur_ctx();
        let i = self.arr_index(a, cx.ab);
        let f = if a & G != 0 { 0 } else { cx.func as usize };
        let ty = self.m.funcs[f].arr_tys[(a & !G) as usize];
        let dimensioned = self.arrs[i].as_ref().is_some_and(|a| !a.dims.is_empty());
        if mode == DimMode::Static && dimensioned {
            return Ok(()); // a static array is dimensioned once (SUB ... STATIC, hoisted DIM)
        }
        if mode == DimMode::Dim && dimensioned {
            return Err(10); // duplicate definition
        }
        if mode == DimMode::RedimPreserve
            && let Some(cur) = self.arrs[i].as_deref_mut()
            && cur.resize_1d(&dims)?
        {
            return Ok(());
        }
        let mut new = Arr::new(ty, dims)?;
        new.fixed = mode == DimMode::Static;
        // in place: the array may be shared with a caller (passed as a())
        match self.arrs[i].as_deref_mut() {
            Some(cur) => {
                let old = std::mem::replace(cur, new);
                if mode == DimMode::RedimPreserve {
                    cur.preserve_from(old);
                }
            }
            None => self.arrs[i] = Some(ArrBox::new(new)),
        }
        Ok(())
    }

    fn elem_off(&mut self, a: R, i: R, n: u32, cx: Ctx) -> Result<(usize, usize), i32> {
        let start = cx.nb + i as usize;
        let ai = self.arr_index(a, cx.ab);
        // implicit DIM first; then the subscripts are read where they are (no Vec per access)
        self.arr_at(a, n as usize, cx)?;
        let arr = self.arrs[ai].as_deref().expect("arr_at made it");
        let o = arr.off(self.nums[start..start + n as usize].iter().map(|&x| x as i64), n as usize)?;
        Ok((ai, o))
    }

    // ------------------------------------------------------------ places

    /// Value of a scalar place; a string is moved out (`take`) or copied.
    fn place_take(&mut self, p: Place, cx: Ctx, take: bool) -> Result<PVal, i32> {
        let s = |v: &mut Vec<u8>| PVal::S(if take { std::mem::take(v) } else { v.clone() });
        Ok(match p {
            Place::N(r, _) => PVal::N(self.nums[cx.nb + r as usize]),
            Place::NG(g, _) => PVal::N(self.nums[g as usize]),
            Place::S(r) => s(&mut self.strs[cx.sb + r as usize]),
            Place::SG(g) => s(&mut self.strs[g as usize]),
            Place::A(_) => return Err(13),
            Place::E { a, i, n, ty } => {
                let (ai, o) = self.elem_off(a, i, n, cx)?;
                let arr = self.arrs[ai].as_deref_mut().unwrap();
                if ty == Ty::Str {
                    s(&mut arr.strs()[o])
                } else {
                    PVal::N(arr.get(o))
                }
            }
            Place::R(r, ty) => {
                let t = self.ref_in(cx, r)?;
                if ty == Ty::Str {
                    s(self.ref_str(t)?)
                } else {
                    PVal::N(self.ref_ld(t)?)
                }
            }
        })
    }

    fn place_put(&mut self, p: Place, cx: Ctx, v: PVal) -> Result<(), i32> {
        match (p, v) {
            (Place::N(r, _), PVal::N(x)) => self.nums[cx.nb + r as usize] = x,
            (Place::NG(g, _), PVal::N(x)) => self.nums[g as usize] = x,
            (Place::S(r), PVal::S(s)) => self.strs[cx.sb + r as usize] = s,
            (Place::SG(g), PVal::S(s)) => self.strs[g as usize] = s,
            (Place::E { a, i, n, .. }, v) => {
                let (ai, o) = self.elem_off(a, i, n, cx)?;
                let arr = self.arrs[ai].as_deref_mut().unwrap();
                match v {
                    PVal::S(s) => arr.strs()[o] = s,
                    PVal::N(x) => arr.set(o, x),
                }
            }
            (Place::R(r, _), v) => {
                let t = self.ref_in(cx, r)?;
                match v {
                    PVal::S(s) => *self.ref_str(t)? = s,
                    PVal::N(x) => self.ref_st(t, x)?,
                }
            }
            _ => return Err(13),
        }
        Ok(())
    }

    // ------------------------------------------------------------ reference parameters

    /// What a [`Slot::R`] parameter bound to place `p` (of the frame `cx`) refers to.
    fn reference(&mut self, p: Place, cx: Ctx) -> Result<RefT, i32> {
        Ok(match p {
            Place::N(r, _) => RefT::N(cx.nb + r as usize),
            Place::NG(g, _) => RefT::N(g as usize),
            Place::S(r) => RefT::S(cx.sb + r as usize),
            Place::SG(g) => RefT::S(g as usize),
            Place::E { a, i, n, .. } => {
                let (ai, o) = self.elem_off(a, i, n, cx)?;
                RefT::E(ai, o)
            }
            // a reference passed on refers to the same storage
            Place::R(r, _) => self.ref_in(cx, r)?,
            Place::A(_) => return Err(13),
        })
    }

    /// Target of reference register `r` of frame `cx`.
    #[inline]
    fn ref_in(&self, cx: Ctx, r: R) -> Result<RefT, i32> {
        self.ref_of(self.nums[cx.nb + r as usize])
    }

    /// The target of reference value `v` (see [`REF_TABLE`]). Only the loader's
    /// reference parameters are read like this; the value is checked all the same.
    #[inline]
    fn ref_of(&self, v: u64) -> Result<RefT, i32> {
        if v & REF_TABLE != 0 {
            self.refs.get((v & !REF_TABLE) as usize).copied().ok_or(5)
        } else if (v as usize) < self.nums.len() {
            Ok(RefT::N(v as usize))
        } else {
            Err(5)
        }
    }

    #[inline]
    fn ref_ld(&self, t: RefT) -> Result<u64, i32> {
        match t {
            RefT::N(i) => Ok(self.nums[i]),
            RefT::E(a, o) => match self.arrs[a].as_deref() {
                Some(arr) if o < arr.len() => Ok(arr.get(o)),
                _ => Err(9), // the array was erased or made smaller meanwhile
            },
            RefT::S(_) => Err(13),
        }
    }

    #[inline]
    fn ref_st(&mut self, t: RefT, v: u64) -> Result<(), i32> {
        match t {
            RefT::N(i) => self.nums[i] = v,
            RefT::E(a, o) => match self.arrs[a].as_deref_mut() {
                Some(arr) if o < arr.len() => arr.set(o, v),
                _ => return Err(9),
            },
            RefT::S(_) => return Err(13),
        }
        Ok(())
    }

    #[inline]
    fn ref_str(&mut self, t: RefT) -> Result<&mut Vec<u8>, i32> {
        match t {
            RefT::S(i) => Ok(&mut self.strs[i]),
            RefT::E(a, o) => self.arrs[a].as_deref_mut().and_then(|arr| arr.str_at(o)).ok_or(9),
            RefT::N(_) => Err(13),
        }
    }

    // ------------------------------------------------------------ CHAIN / COMMON

    /// `Ins::Chain`: COMMON (`get`) or CHAIN of the variable or array at place
    /// `pl`, with the same bytes CHAINGET / CHAINPUT and their array forms use
    /// in memory mode (rt/dosx.rs).
    fn chain(&mut self, pl: u32, get: bool, k: ChainK) -> Result<(), i32> {
        use crate::rt::dosx as dx;
        let p = self.m.places[pl as usize];
        let cx = self.cur_ctx();
        if let Place::A(a) = p {
            // in place: the array may be shared with a caller
            let f = if a & G != 0 { 0 } else { cx.func as usize };
            let ty = self.m.funcs[f].arr_tys[(a & !G) as usize];
            let i = self.arr_index(a, cx.ab);
            let dos = &mut self.rt.dos;
            return if get {
                chain_get_arr(dos, &mut self.arrs[i], ty, k)
            } else {
                chain_put_arr(dos, self.arrs[i].as_deref_mut(), k);
                Ok(())
            };
        }
        let v = self.place_take(p, cx, true)?;
        let dos = &mut self.rt.dos;
        let v = match v {
            PVal::N(bits) if get => match dx::chain_next(dos, 1) {
                Some(b) if b.len() == k.size() as usize => PVal::N(k.decode(&b)),
                _ => PVal::N(bits),
            },
            PVal::N(bits) => {
                let mut b = Vec::new();
                k.encode(bits, &mut b);
                dx::chain_put(dos, 1, &b);
                PVal::N(bits)
            }
            PVal::S(s) if get => PVal::S(dx::chain_next(dos, 2).unwrap_or(s)),
            PVal::S(s) => {
                dx::chain_put(dos, 2, &s);
                PVal::S(s)
            }
        };
        self.place_put(p, cx, v)
    }

    // ------------------------------------------------------------ calls

    /// Passes BYREF argument `p` (of the frame `cx`) to parameter `slot` of a
    /// callee whose window starts at `nb`/`sb`/`ab`.
    fn bind_ref(&mut self, p: Place, slot: Slot, cx: Ctx, (nb, sb, ab): (usize, usize, usize)) -> Result<(), i32> {
        match (p, slot) {
            (Place::A(a), Slot::A(r)) => {
                // shared for the call, so the array is the same under every name it has
                let i = self.arr_index(a, cx.ab);
                if self.arrs[i].is_none() {
                    // never dimensioned: a placeholder the first DIM or use fills in,
                    // for the caller as well
                    let mut u = Arr::with_data(Vec::new(), ArrData::I16(Vec::new()));
                    u.unset = true;
                    self.arrs[i] = Some(ArrBox::new(u));
                }
                let h = self.arrs[i].as_ref().unwrap().share();
                self.arrs[ab + r as usize] = Some(h);
            }
            (p, Slot::R(r)) => {
                self.nums[nb + r as usize] = match self.reference(p, cx)? {
                    RefT::N(i) => i as u64,
                    t => {
                        self.refs.push(t);
                        (self.refs.len() - 1) as u64 | REF_TABLE
                    }
                };
            }
            // A SHARED string (or one of the main module's, whose frame is the first)
            // is moved into the procedure like any other: a procedure that names it
            // gets a reference instead (`byref`), and an ON ERROR or event handler sees
            // the text written back first (`handler_enter`). Copying it made each call
            // cost the string's length, so a loop that grew a string through a SUB was
            // quadratic. The debugger reads the main module's variables while a
            // procedure runs, so with it the text is still copied.
            #[cfg(feature = "debug")]
            (Place::SG(_), Slot::S(r)) => {
                let v = self.place_take(p, cx, false)?;
                self.slot_put(Slot::S(r), nb, sb, v)?;
            }
            #[cfg(feature = "debug")]
            (Place::S(_), Slot::S(r)) if self.view == 0 => {
                let v = self.place_take(p, cx, false)?;
                self.slot_put(Slot::S(r), nb, sb, v)?;
            }
            (p, s) => {
                let v = self.place_take(p, cx, true)?;
                self.slot_put(s, nb, sb, v)?;
            }
        }
        Ok(())
    }

    fn slot_put(&mut self, s: Slot, nb: usize, sb: usize, v: PVal) -> Result<(), i32> {
        match (s, v) {
            (Slot::N(r), PVal::N(x)) => self.nums[nb + r as usize] = x,
            (Slot::S(r), PVal::S(x)) => self.strs[sb + r as usize] = x,
            _ => return Err(13),
        }
        Ok(())
    }

    /// End of the first `upto` arguments of a call (`fr` = the callee's frame, `cx`
    /// = the caller's): BYREF copies go back to their arguments, the callee's handles
    /// on shared arrays are given up. RET, every way of leaving a procedure other
    /// than RET, and a call whose arguments failed all come here.
    fn unbind_args(&mut self, fr: &Frame, cx: Ctx, upto: usize) {
        let m = self.m;
        let func = &m.funcs[fr.func as usize];
        let cd = &m.calls[fr.desc as usize];
        for (arg, &slot) in cd.args.iter().zip(&func.params).take(upto) {
            let Arg::Ref(p) = *arg else { continue };
            let p = m.places[p as usize];
            let v = match slot {
                Slot::N(r) => {
                    let x = self.nums[fr.nb + r as usize];
                    match p {
                        Place::N(q, _) => self.nums[cx.nb + q as usize] = x,
                        Place::NG(g, _) => self.nums[g as usize] = x,
                        _ => {
                            // the element may be gone (array erased/redimmed inside the SUB)
                            let _ = self.place_put(p, cx, PVal::N(x));
                        }
                    }
                    continue;
                }
                Slot::S(r) if let Some(q) = str_register(p, cx) => {
                    // (as in `call`; what the argument held meanwhile goes with the window)
                    self.strs.swap(q, fr.sb + r as usize);
                    continue;
                }
                Slot::S(r) => PVal::S(std::mem::take(&mut self.strs[fr.sb + r as usize])),
                Slot::A(r) => {
                    if let Some(h) = self.arrs[fr.ab + r as usize].take() {
                        h.forget();
                    }
                    continue;
                }
                Slot::R(_) => continue,
            };
            let _ = self.place_put(p, cx, v);
        }
    }

    /// Gives up the handles frame `fr` has on its callers' arrays (array
    /// parameters, see `bind_ref`); the arrays stay with their owners.
    fn release_arrays(&mut self, fr: &Frame) {
        for &slot in &self.m.funcs[fr.func as usize].params {
            if let Slot::A(r) = slot
                && let Some(h) = self.arrs.get_mut(fr.ab + r as usize).and_then(Option::take)
            {
                h.forget();
            }
        }
    }

    /// Storage of the variable group `g` (`Ins::NewVA`), owned by the current frame.
    #[inline(never)]
    fn new_frame(&mut self, g: u32) -> u64 {
        let (p, id) = self.mem.new_frame(g, self.m.vgroups[g as usize].size);
        self.owned.push(id);
        self.vbase = p;
        p
    }

    /// String registers for a new frame of `n` registers, after `str_top` (empty: the
    /// registers of returned frames were emptied by `drop_window`).
    fn push_strs(&mut self, n: u32) {
        let end = self.str_top + n as usize;
        if self.strs.len() < end {
            self.strs.resize_with(end, Vec::new);
        }
        self.str_top = end;
    }

    /// Frees the window of `fr`, the frame just removed from `frames`.
    fn drop_window(&mut self, fr: &Frame) {
        self.nums.truncate(fr.nb);
        // the registers stay, emptied, with their buffers for the registers of later calls
        for v in &mut self.strs[fr.sb..self.str_top] {
            if v.capacity() > SPARE_STR_MAX {
                *v = Vec::new();
            } else {
                v.clear();
            }
        }
        self.str_top = fr.sb;
        self.arrs.truncate(fr.ab);
        self.refs.truncate(fr.refs);
        self.free_owned(fr.owned);
    }

    /// Gives back the stacks' room after a deep recursion. Only where no native code and
    /// no callback is under way, which hold addresses into them.
    #[cold]
    #[inline(never)]
    fn trim_stacks(&mut self) {
        self.nums.shrink_to(SPARE_REGS);
        self.frames.shrink_to(SPARE_REGS);
        self.strs.truncate(self.str_top.max(SPARE_REGS));
        self.strs.shrink_to(SPARE_REGS);
    }

    /// ON ERROR / event handlers and `SUB _GL` run module-level code while
    /// procedures are suspended. The BYREF copies those procedures hold
    /// (`Slot::N` / `Slot::S`) are written to their arguments when such code
    /// starts, and read again when it goes back into the procedures, so the
    /// handler and the procedure see one variable, as with real references.
    /// `byref_sync` holds, per handler running, the frame count below which the
    /// arguments are the current values.
    #[cold]
    fn handler_enter(&mut self) {
        let from = self.byref_sync.last().copied().unwrap_or(1);
        let n = self.frames.len();
        self.sync_frames(from, n, true);
        self.byref_sync.push(n.max(from));
    }

    /// The handler [`Vm::handler_enter`] started goes back into the procedures.
    #[cold]
    fn handler_leave(&mut self) {
        if let Some(to) = self.byref_sync.pop() {
            let from = self.byref_sync.last().copied().unwrap_or(1);
            self.sync_frames(from, to, false);
        }
    }

    /// Writes the BYREF copies of frames `lo..hi` to their arguments (`out`,
    /// innermost first) or reads them back (outermost first).
    ///
    /// Strings are moved both ways, as at a call: the suspended procedures cannot
    /// read their copies while the handler runs, and copying made every event or
    /// error under a deep recursion cost the length of every BYREF string twice.
    /// The debugger shows the main module's variables during a call, so with it
    /// they are copied, as `bind_ref` does.
    fn sync_frames(&mut self, lo: usize, hi: usize, out: bool) {
        let m = self.m;
        let moved = !cfg!(feature = "debug");
        let hi = hi.min(self.frames.len());
        for k in lo..hi {
            let fr = self.frames[if out { hi - 1 - (k - lo) } else { k }];
            let cx = self.ctx(fr.caller_view);
            let func = &m.funcs[fr.func as usize];
            for (arg, &slot) in m.calls[fr.desc as usize].args.iter().zip(&func.params) {
                let Arg::Ref(p) = *arg else { continue };
                let p = m.places[p as usize];
                match (slot, out) {
                    (Slot::N(r), true) => {
                        let _ = self.place_put(p, cx, PVal::N(self.nums[fr.nb + r as usize]));
                    }
                    (Slot::S(r), true) => {
                        let s = &mut self.strs[fr.sb + r as usize];
                        let v = if moved { std::mem::take(s) } else { s.clone() };
                        let _ = self.place_put(p, cx, PVal::S(v));
                    }
                    (Slot::N(r), false) => {
                        if let Ok(PVal::N(x)) = self.place_take(p, cx, false) {
                            self.nums[fr.nb + r as usize] = x;
                        }
                    }
                    (Slot::S(r), false) => {
                        if let Ok(PVal::S(s)) = self.place_take(p, cx, moved) {
                            self.strs[fr.sb + r as usize] = s;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn call(&mut self, f: u32, desc: u32, ret: u32) -> Result<u32, i32> {
        let m = self.m;
        let func = &m.funcs[f as usize];
        let cd = &m.calls[desc as usize];
        let cx = self.cur_ctx();
        let (nb, sb, ab) = (self.nums.len(), self.str_top, self.arrs.len());
        if self.frames.len() > MAX_FRAMES {
            return Err(7); // out of stack space (QB: error 7 / 28)
        }
        self.nums.extend_from_slice(&func.num_init);
        self.push_strs(func.n_str);
        self.arrs.resize_with(ab + func.n_arr() as usize, || None);
        let fr = Frame { owned: self.owned.len(), func: f, ret, nb, sb, ab, caller_view: self.view, desc, refs: self.refs.len() };
        for (k, (arg, &slot)) in cd.args.iter().zip(&func.params).enumerate() {
            let r = match *arg {
                // the common cases first: a number, a numeric variable passed BYREF
                Arg::N(r) if let Slot::N(d) = slot => {
                    self.nums[nb + d as usize] = self.nums[cx.nb + r as usize];
                    continue;
                }
                Arg::Ref(p) if let (Place::N(q, _), Slot::N(d)) = (m.places[p as usize], slot) => {
                    self.nums[nb + d as usize] = self.nums[cx.nb + q as usize];
                    continue;
                }
                // a string variable: the two registers swap their buffers (the callee's is
                // empty), so no text is copied and no buffer made or freed
                Arg::Ref(p) if let (Some(q), Slot::S(d)) = (str_register(m.places[p as usize], cx), slot) => {
                    self.strs.swap(q, sb + d as usize);
                    continue;
                }
                Arg::N(r) => self.slot_put(slot, nb, sb, PVal::N(self.nums[cx.nb + r as usize])),
                // a string by value: copied into the buffer the callee's register kept
                Arg::S(r) if let Slot::S(d) = slot => {
                    let mut buf = std::mem::take(&mut self.strs[sb + d as usize]);
                    refill(&mut buf, self.sget_in(cx.sb, r));
                    self.strs[sb + d as usize] = buf;
                    continue;
                }
                Arg::S(r) => {
                    let v = PVal::S(self.sget_in(cx.sb, r).to_vec());
                    self.slot_put(slot, nb, sb, v)
                }
                Arg::SMove(r) => {
                    let v = PVal::S(std::mem::take(&mut self.strs[cx.sb + r as usize]));
                    self.slot_put(slot, nb, sb, v)
                }
                Arg::Ref(p) => self.bind_ref(m.places[p as usize], slot, cx, (nb, sb, ab)),
            };
            if let Err(e) = r {
                // the call does not happen: what earlier arguments moved out of the
                // caller goes back
                self.unbind_args(&fr, cx, k);
                self.drop_window(&fr);
                return Err(e);
            }
        }
        self.frames.push(fr);
        self.set_view(self.frames.len() - 1);
        if let Some(p) = self.profile.as_deref_mut() {
            p.calls[f as usize] += 1;
            *p.edges.entry((cx.func, f)).or_default() += 1;
        }
        Ok(func.entry)
    }

    /// Frees the bytes of arrays redimensioned or erased inside a SUB/FUNCTION
    /// ([`crate::mem::Mem::keep_freed`]) once no register of an active procedure holds
    /// an address into them. An address is a plain number in a register; a number
    /// that only looks like one keeps the bytes a little longer, nothing else.
    fn prune_retired(&mut self) {
        if !self.mem.has_retired() {
            return;
        }
        // the main module passes addresses but keeps none across statements
        let from = self.frames.get(1).map_or(self.nums.len(), |f| f.nb);
        let regs = &self.nums[from..];
        self.mem.prune_retired(|lo, hi| regs.iter().any(|&v| v >= lo && v < hi));
    }

    /// Ends the TRY bodies of procedure calls deeper than `depth` (EXIT SUB inside a
    /// TRY, or a handler that left the procedure): the handler set before the first
    /// of them is in force again.
    fn try_unwind(&mut self, depth: usize) {
        while let Some(e) = self.try_stack.pop_if(|e| e.depth > depth) {
            self.on_error = e.handler;
        }
    }

    fn ret(&mut self) -> Result<u32, i32> {
        let m = self.m;
        if self.frames.len() < 2 {
            return Err(51);
        }
        let fr = self.frames.pop().unwrap();
        let func = &m.funcs[fr.func as usize];
        let cd = &m.calls[fr.desc as usize];
        let cx = self.ctx(fr.caller_view);
        if self.frames.len() == self.cb.depth {
            self.callback_result(&fr);
        }
        if let (Some(d), Some((slot, rty))) = (cd.dest, func.ret) {
            match slot {
                Slot::N(r) => {
                    self.nums[cx.nb + d as usize] = self.nums[fr.nb + r as usize];
                    if rty == Ty::F80 {
                        self.nums[cx.nb + d as usize + 1] = self.nums[fr.nb + r as usize + 1];
                    }
                }
                // the caller's former buffer goes to the callee's register (kept by drop_window)
                Slot::S(r) => self.strs.swap(cx.sb + d as usize, fr.sb + r as usize),
                Slot::A(_) | Slot::R(_) => {}
            }
        }
        self.unbind_args(&fr, cx, usize::MAX);
        self.drop_window(&fr);
        if self.mem.has_retired() {
            self.prune_retired();
        }
        let depth = self.frames.len();
        if !self.try_stack.is_empty() {
            self.try_unwind(depth);
        }
        // depths only grow toward the top of the stack (an entry is pushed at the current
        // frame count): popping the deeper ones is enough, no scan of a deep stack
        while self.gosub.last().is_some_and(|g| g.depth > depth) {
            self.gosub.pop();
        }
        self.set_view(fr.caller_view);
        Ok(fr.ret)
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

    fn free_owned(&mut self, from: usize) {
        while self.owned.len() > from {
            let p = self.owned.pop().unwrap();
            // FIELD on a variable of this procedure: the link ends with the variable
            // (a later GET stored the record into the freed slot)
            if !self.rt.field_vars.is_empty()
                && let Some((lo, hi)) = self.mem.var_range(p)
            {
                self.rt.field_vars.retain(|f| f.0 < lo || f.0 >= hi);
            }
            self.mem.free_var(p);
        }
    }

    fn mem_dims(&self, dims: R, n: u32) -> Vec<(i64, i64)> {
        (0..n as usize)
            .map(|k| {
                let b = self.nb + dims as usize + 2 * k;
                (self.nums[b] as i64, self.nums[b + 1] as i64)
            })
            .collect()
    }

    // ------------------------------------------------------------ errors

    fn func_of(&self, pc: u32) -> &Func {
        let fs = &self.m.funcs;
        let i = fs.partition_point(|f| f.entry <= pc).saturating_sub(1);
        &fs[i]
    }

    fn func_index(&self, pc: u32) -> u32 {
        self.m.funcs.partition_point(|f| f.entry <= pc).saturating_sub(1) as u32
    }

    /// `QB_PROFILE=<file>`: a thread asks for a sample every millisecond; the next safe
    /// point (loop back-edge, CALL) counts its function and source line. Native code
    /// leaves to the VM at each sample, so profile with `QB_JIT=off`.
    fn start_profile(&mut self) {
        let Some(path) = std::env::var_os("QB_PROFILE").filter(|p| !p.is_empty()) else { return };
        self.profile = Some(Box::new(Profile {
            path: path.into(),
            counts: std::collections::HashMap::new(),
            incl: std::collections::HashMap::new(),
            calls: vec![0; self.m.funcs.len()],
            edges: std::collections::HashMap::new(),
        }));
        let ev = self.events();
        std::thread::spawn(move || loop {
            ev.raise(PROFILE_EV);
            std::thread::sleep(std::time::Duration::from_millis(1));
        });
    }

    /// Writes the profile: samples, function and source line, hottest first.
    fn write_profile(&mut self) {
        let Some(p) = self.profile.take() else { return };
        let mut v: Vec<_> = p.counts.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        let total: u64 = v.iter().map(|x| u64::from(x.1)).sum();
        let mut out = format!("{total} samples\n");
        for ((f, loc), n) in v.iter().take(400) {
            let name = self.m.funcs.get(*f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:8} {name} {}\n", self.prof_loc_text(*loc)));
        }
        // inclusive: time spent in a function or a line, callees included
        let mut v: Vec<_> = p.incl.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        out.push_str("\ninclusive (functions)\n");
        for ((f, _), n) in v.iter().filter(|x| x.0 .1 == u32::MAX).take(150) {
            let name = self.m.funcs.get(*f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:8} {name}\n"));
        }
        let mut c: Vec<(usize, u64)> = p.calls.iter().copied().enumerate().filter(|x| x.1 > 0).collect();
        c.sort_by_key(|x| std::cmp::Reverse(x.1));
        out.push_str("\ncalls\n");
        for (f, n) in c.iter().take(150) {
            let name = self.m.funcs.get(*f).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:10} {name}\n"));
        }
        let mut e: Vec<_> = p.edges.into_iter().collect();
        e.sort_by_key(|x| std::cmp::Reverse(x.1));
        out.push_str("\ncalls (caller -> callee)\n");
        for ((a, b), n) in e.iter().take(200) {
            let name = |f: u32| self.m.funcs.get(f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:10} {} -> {}\n", name(*a), name(*b)));
        }
        out.push_str("\ninclusive (lines)\n");
        for ((f, loc), n) in v.iter().filter(|x| x.0 .1 != u32::MAX).take(600) {
            let name = self.m.funcs.get(*f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:8} {name} {}\n", self.prof_loc_text(*loc)));
        }
        let _ = std::fs::write(&p.path, out);
    }

    /// Source place of `pc` for the profile: the line in the main file, or for a statement
    /// of an `$INCLUDE` file (index below 254) the file index + 1 in the top 8 bits and the
    /// line in that file below them (`u32::MAX` stays free: it marks a whole function).
    fn prof_loc(&self, pc: u32) -> u32 {
        match self.incl_of(pc) {
            Some((line, file)) if file < 254 && line < 1 << 24 => ((file + 1) << 24) | line,
            _ => self.line_of(pc),
        }
    }

    /// `line N` or `<include file> line N` for a place from [`Self::prof_loc`].
    fn prof_loc_text(&self, loc: u32) -> String {
        let (file, line) = (loc >> 24, loc & 0xFF_FFFF);
        match file.checked_sub(1).and_then(|k| self.m.srcfiles.get(k as usize)) {
            Some(name) => format!("{} line {line}", String::from_utf8_lossy(name)),
            None => format!("line {loc}"),
        }
    }

    /// Index in `stmts` of the statement containing `pc`: none before the
    /// function's first `line` (the previous statement is another function's).
    fn stmt_of(&self, pc: u32) -> Option<usize> {
        let s = &self.m.stmts;
        let i = s.partition_point(|x| x.0 <= pc).checked_sub(1)?;
        (s[i].0 >= self.func_of(pc).entry).then_some(i)
    }

    fn line_of(&self, pc: u32) -> u32 {
        self.stmt_of(pc).map_or(0, |i| self.m.stmts[i].1)
    }

    /// (line in the file, index into `srcfiles`) when the statement at `pc` is inside an
    /// `$INCLUDE` file
    fn incl_of(&self, pc: u32) -> Option<(u32, u32)> {
        let i = self.stmt_of(pc)? as u32;
        let k = self.m.incls.binary_search_by_key(&i, |x| x.0).ok()?;
        let (_, line, file) = self.m.incls[k];
        Some((line, file))
    }

    fn stmt_start(&self, pc: u32) -> u32 {
        let f = self.func_of(pc);
        let s = &self.m.stmts;
        let i = s.partition_point(|x| x.0 <= pc);
        if i > 0 && s[i - 1].0 >= f.entry {
            s[i - 1].0
        } else {
            f.entry
        }
    }

    fn next_stmt(&self, pc: u32) -> u32 {
        let f = self.func_of(pc);
        let start = self.stmt_start(pc);
        let s = &self.m.stmts;
        let i = s.partition_point(|x| x.0 <= start);
        match s.get(i) {
            Some(&(p, _)) if p < f.end => p,
            _ => f.end - 1,
        }
    }

    /// Error dispatch: jump to the ON ERROR handler (module-level view, SUB
    /// frames kept so RESUME can return into them) or stop the program.
    fn raise(&mut self, code: i32, at: u32) -> Result<u32, RunError> {
        let unhandled = !matches!((self.on_error, self.in_handler), (Some(_), None));
        if unhandled && self.continue_unhandled {
            // unhandled error: with QBNEX_NO_ERROR_DIALOG or redirected output the
            // dialog becomes one stderr line and the program ends with exit code 1; otherwise
            // (headless, nobody answers the dialog) a non-critical error continues after the statement
            // COMMAND$(0): std::env::args() panicked on a program path that is not Unicode
            let cmd0 = crate::rt::builtins::program_args().first().cloned().unwrap_or_default();
            let (incl, file) = match self.incl_of(at) {
                Some((l, f)) => (l, self.m.srcfiles.get(f as usize).map(Vec::as_slice)),
                None => (0, None),
            };
            let d = qb_runtime::error::error_dialog(code as u32, self.line_of(at), incl, file, &cmd0);
            let nd = qb_runtime::error::no_dialog_now();
            // what the program printed comes before the report on stderr
            self.rt.flush();
            if nd || d.critical {
                let line = qb_runtime::error::report_line(&d.title, &d.body);
                use std::io::Write;
                let mut e = std::io::stderr().lock();
                let _ = e.write_all(&line);
                let _ = e.write_all(b"\n");
                return Err(RunError { code, line: self.line_of(at), msg: "reported".into() });
            }
            eprintln!("{}: {}", String::from_utf8_lossy(&d.title), String::from_utf8_lossy(&d.body));
            return Ok(self.next_stmt(at));
        }
        match (self.on_error, self.in_handler) {
            (Some(h), None) => {
                self.err = code;
                self.errline = self.line_of(at);
                self.inclerr = self.incl_of(at);
                self.erl = self.last_line;
                self.in_handler = Some((at, self.view));
                self.handler_enter();
                self.set_view(0);
                Ok(h)
            }
            _ => Err(RunError { code, line: self.line_of(at), msg: format!("error {code}") }),
        }
    }

    fn resume(&mut self, k: ResumeK, t: u32) -> Result<u32, i32> {
        let (at, view) = self.in_handler.take().ok_or(20)?; // RESUME without error
        Ok(match k {
            ResumeK::Same => {
                self.set_view(view);
                self.handler_leave();
                self.stmt_start(at)
            }
            ResumeK::Next => {
                self.set_view(view);
                self.handler_leave();
                let at = if std::mem::take(&mut self.try_caught) { self.leave_to_try(at) } else { at };
                self.next_stmt(at)
            }
            ResumeK::Label => {
                // RESUME label unwinds to the main module
                self.unwind_to_main();
                t
            }
        })
    }

    /// An error in a procedure or GOSUB routine called from a TRY body ends the calls: the
    /// frames and GOSUBs made since the TRY began are dropped. Returns the pc in the TRY
    /// body the error counts for: `at` itself, or the call.
    fn leave_to_try(&mut self, at: u32) -> u32 {
        let Some(&t) = self.try_stack.last() else { return at };
        // an event handler that interrupted the body goes on: what it interrupted, and the
        // trap it holds, are not the TRY's to end. A callback's frames belong to the
        // library that called it.
        if self.stop_depth != usize::MAX || self.gosub.get(t.gosubs..).is_none_or(|g| g.iter().any(|g| g.ev != -1)) {
            return at;
        }
        let at = match (self.gosub.get(t.gosubs), self.frames.get(t.depth)) {
            (Some(g), _) if g.depth == t.depth => g.ret - 1,
            (_, Some(f)) => f.ret - 1,
            _ => at,
        };
        self.drop_frames(t.depth);
        self.gosub.truncate(t.gosubs);
        self.set_view(t.view);
        at
    }

    /// Drops the frames above the first `depth`, innermost first: each procedure's BYREF
    /// copies go back to its caller as at RET, so nothing it changed is lost.
    fn drop_frames(&mut self, depth: usize) {
        while self.frames.len() > depth {
            let fr = self.frames.pop().unwrap();
            let cx = self.ctx(fr.caller_view);
            self.unbind_args(&fr, cx, usize::MAX);
            self.drop_window(&fr);
        }
    }

    /// Leaves every procedure: the main module's frame is the only one left and the
    /// current one (RESUME label, RETURN label out of an event handler).
    fn unwind_to_main(&mut self) {
        // the copies of procedures under a handler first take what the handler
        // left in their arguments; then, innermost first, each procedure's copies
        // go back to its caller as at RET, so nothing the procedures changed is lost
        if let Some(&top) = self.byref_sync.last() {
            self.sync_frames(1, top, false);
        }
        self.byref_sync.clear();
        self.drop_frames(1);
        while self.gosub.last().is_some_and(|g| g.depth > 1) {
            self.gosub.pop();
        }
        // as RET does: the TRY bodies of the procedures left end with them, or the next
        // TRY of the main module would take back a dead procedure's handler
        self.try_unwind(1);
        self.set_view(0);
    }

    /// The handler of event `ev` (`Gs::ev`) has returned: its trap may fire again.
    fn handler_done(ev: i32) {
        if ev >= 0 {
            qb_runtime::events::timers().done(ev);
        } else if ev == PLAY_EV {
            qb_runtime::events::play_trap().done();
        } else if ev == STRIG_EV {
            // SAFETY: program thread only.
            unsafe { qb_runtime::events::onstrig_inprogress = 0 };
        } else if ev <= KEY_EV {
            // SAFETY: program thread only.
            unsafe { qb_runtime::events::onkey_inprogress = 0 };
        }
    }

    /// One display frame drawn by `SUB _GL` (the GL display callback): the
    /// software screen goes behind, the program's SUB runs to completion with
    /// the context current, then the frame is swapped. Returns the pc to go on
    /// at (`pc`, or `u32::MAX` when the program ended inside the SUB).
    #[cfg(not(target_arch = "wasm32"))]
    #[cold]
    fn gl_frame(&mut self, pc: u32) -> u32 {
        let Some((f, desc)) = self.m.gl_sub else { return pc };
        let soft = crate::rt::window_pixels(&self.rt.display);
        if let Err(e) = qb_runtime::gl::begin_frame(soft.as_ref().map(|(p, w, h)| (p.as_slice(), *w, *h))) {
            eprintln!("qb-exec: SUB _GL is not run: no OpenGL context ({e})");
            self.gl.failed = true;
            crate::rt::window_present(&self.rt.display);
            return pc;
        }
        self.gl.busy = true;
        self.handler_enter();
        let depth = self.frames.len();
        let saved = self.stop_depth;
        let r = match self.call(f, desc, pc) {
            Ok(entry) => {
                self.stop_depth = depth;
                let r = self.exec_impl::<false>(entry);
                self.stop_depth = saved;
                r
            }
            Err(c) => Err((c, pc)),
        };
        qb_runtime::gl::end_frame();
        self.gl.busy = false;
        self.handler_leave();
        if qb_runtime::gl::offscreen() && !self.rt.display.screen_hide {
            // no visible OpenGL window (headless): the frame read back goes to the window layer
            if let Some((px, w, h)) = qb_runtime::gl::read_pixels() {
                crate::rt::window_present_pixels(&px, w, h);
            }
        }
        match r {
            Ok(u32::MAX) => u32::MAX,
            Ok(_) => pc,
            Err((code, at)) => {
                // an error inside SUB _GL ends the program (it runs outside the main flow)
                self.rt.flush();
                eprintln!("Unhandled error #{code} on line {} (in SUB _GL)", self.line_of(at));
                self.exit_code = 1;
                u32::MAX
            }
        }
    }

    // ------------------------------------------------------------ events

    /// Safe point with pending events: discard events that are OFF, run the
    /// handler of one that is ON as an implicit GOSUB at module level.
    #[cold]
    fn dispatch_events(&mut self, pc: u32) -> Option<u32> {
        let bits = self.ev.pending.swap(0, Ordering::AcqRel);
        if bits & (1 << PROFILE_EV) != 0 {
            let at = (self.func_index(pc), self.prof_loc(pc));
            // the line each frame is executing: the caller's is the CALL before its return pc
            let mut stack: Vec<(u32, u32)> = Vec::new();
            let mut cur = pc;
            for (k, fr) in self.frames.iter().enumerate().rev() {
                let f = self.func_index(cur);
                for key in [(f, self.prof_loc(cur)), (f, u32::MAX)] {
                    if !stack.contains(&key) {
                        stack.push(key);
                    }
                }
                if k == 0 {
                    break;
                }
                cur = fr.ret.saturating_sub(1);
            }
            if let Some(p) = self.profile.as_deref_mut() {
                *p.counts.entry(at).or_default() += 1;
                for key in stack {
                    *p.incl.entry(key).or_default() += 1;
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.rt.window {
            if crate::rt::window_closed() {
                // the close box ends the program (unless it reads close requests with `_EXIT`)
                self.exit_code = 0;
                return Some(u32::MAX);
            }
            if bits & (1 << crate::rt::PRESENT_EVENT) != 0 && self.rt.display.autodisplay != 0 {
                if self.m.gl_sub.is_some() && !self.gl.failed && !self.gl.busy {
                    // SUB _GL draws this frame; the register file may move: reload at `pc`
                    return Some(self.gl_frame(pc));
                }
                crate::rt::window_present(&self.rt.display);
            }
        }
        let _ = bits;
        // no new handlers while an ON ERROR handler runs
        if self.in_handler.is_some() {
            return None;
        }
        let mut t = qb_runtime::events::timers();
        for i in 0..t.count() {
            if let Some((id, _)) = t.take(i) {
                drop(t);
                // the handler runs as a GOSUB at module level and returns here
                self.gosub.push(Gs { ev: i, ret: pc, depth: self.frames.len(), view: self.view });
                self.handler_enter();
                if self.view != 0 {
                    self.set_view(0);
                }
                return Some(id - 1);
            }
        }
        drop(t);
        if self.play_poll {
            let notes = qb_audio::ffi::qb_snd_play_notes();
            let due = qb_runtime::events::play_trap().poll(notes);
            if let Some(id) = due {
                self.gosub.push(Gs { ev: PLAY_EV, ret: pc, depth: self.frames.len(), view: self.view });
                self.handler_enter();
                if self.view != 0 {
                    self.set_view(0);
                }
                return Some(id - 1);
            }
        }
        if self.key_poll {
            // ON KEY: keys pressed since the last safe point
            let rt = &mut self.rt;
            rt.input.pump(&mut rt.cmem);
            // SAFETY: program thread only.
            if unsafe { qb_runtime::events::onkey_inprogress } == 0 {
                let hit = qb_runtime::events::with_onkeys(|keys| {
                    keys.iter_mut().enumerate().find(|(_, k)| k.id != 0 && k.active == 1 && k.state > 0).map(|(i, k)| {
                        k.state -= 1;
                        (i, k.id)
                    })
                });
                if let Some((i, id)) = hit {
                    // SAFETY: as above.
                    unsafe { qb_runtime::events::onkey_inprogress = 1 };
                    self.gosub.push(Gs { ev: KEY_EV - i as i32, ret: pc, depth: self.frames.len(), view: self.view });
                    self.handler_enter();
                    if self.view != 0 {
                        self.set_view(0);
                    }
                    return Some(id - 1);
                }
            }
        }
        if !self.strig_slots.is_empty() {
            // ON STRIG: joystick buttons pressed since the last safe point
            let rt = &mut self.rt;
            rt.input.pump(&mut rt.cmem);
            // SAFETY: program thread only.
            if unsafe { qb_runtime::events::onstrig_inprogress } == 0 {
                let hit = qb_runtime::events::with_onstrigs(|slots| {
                    self.strig_slots.iter().find_map(|&s| {
                        let k = &mut slots[s];
                        (k.id != 0 && k.active == 1 && k.state > 0).then(|| {
                            k.state -= 1;
                            k.id
                        })
                    })
                });
                if let Some(id) = hit {
                    // SAFETY: as above.
                    unsafe { qb_runtime::events::onstrig_inprogress = 1 };
                    self.gosub.push(Gs { ev: STRIG_EV, ret: pc, depth: self.frames.len(), view: self.view });
                    self.handler_enter();
                    if self.view != 0 {
                        self.set_view(0);
                    }
                    return Some(id - 1);
                }
            }
        }
        None
    }

    /// ON KEY: safe points look at the keys.
    fn start_key_poll(&mut self) {
        if self.key_poll {
            return;
        }
        self.key_poll = true;
        self.start_poll_thread();
    }

    /// ON PLAY: safe points compare the music queue with the trap.
    fn start_play_poll(&mut self) {
        self.play_poll = true;
        self.start_poll_thread();
    }

    /// A thread raises event 0 every 10 ms so the VM looks at keys and the music queue.
    fn start_poll_thread(&mut self) {
        if self.poll_thread {
            return;
        }
        self.poll_thread = true;
        let ev = self.events();
        std::thread::spawn(move || loop {
            ev.raise(0);
            qb_runtime::systime::sleep_ms(10);
        });
    }

    /// Address of DECLARE LIBRARY function `i`: the runner's own qb-ext symbols,
    /// then the named library or the default system libraries. 453 = not found.
    fn xresolve(&mut self, i: usize) -> Result<usize, i32> {
        if self.xptrs[i] != 0 {
            return Ok(self.xptrs[i]);
        }
        let xf = &self.m.xfns[i];
        if xf.gl {
            // `_gl*`: only inside SUB _GL (error 270 outside it, as in QB64)
            #[cfg(not(target_arch = "wasm32"))]
            {
                if !qb_runtime::gl::in_frame() {
                    return Err(270);
                }
                let p = qb_runtime::gl::proc_address(&xf.name) as usize;
                if p == 0 {
                    return Err(453);
                }
                self.xptrs[i] = p;
                return Ok(p);
            }
            #[cfg(target_arch = "wasm32")]
            return Err(270);
        }
        let mut p = crate::ext_symbol(&xf.name).map(|p| p as usize);
        if p.is_some() {
            // the library reads file names (zip) as OPEN does, pending writes flushed first
            qb_ext::ffi::set_user_path(qb_runtime::gfs::user_path);
        }
        let mut lib = None;
        if p.is_none() && !xf.lib.is_empty() {
            // a library is opened once per run (a failed open too), not at every lookup
            let k = match self.xlibs.iter().position(|(n, _)| *n == xf.lib) {
                Some(k) => k,
                None => {
                    let l = qb_ffi::Library::open_dynamic(&xf.lib, None).map_err(|e| Some(e.to_string()));
                    self.xlibs.push((xf.lib.clone(), l));
                    self.xlibs.len() - 1
                }
            };
            p = self.xlibs[k].1.as_ref().ok().and_then(|l| l.symbol(&xf.name)).map(|p| p as usize);
            lib = Some(k);
        }
        if p.is_none() {
            p = qb_ffi::find_default_symbol(&xf.name).map(|p| p as usize);
        }
        let Some(p) = p else {
            // error 453 alone did not say why: the library's own reason (the files
            // tried, the system's message: a missing DLL it needs, a 32-bit DLL), once
            if let Some(Err(why)) = lib.map(|k| &mut self.xlibs[k].1)
                && let Some(why) = why.take()
            {
                eprintln!("qb-exec: {why}");
            }
            return Err(453);
        };
        self.xptrs[i] = p;
        Ok(p)
    }

    // ------------------------------------------------------------ TIMERTHREAD: ticks the ON TIMER table every millisecond and raises event 0.
    fn start_timer_thread(&mut self) {
        if self.timer_thread {
            return;
        }
        self.timer_thread = true;
        let ev = self.events();
        std::thread::spawn(move || loop {
            let now = qb_runtime::systime::ticks() as f64 * 0.001;
            if qb_runtime::events::timers().tick(now) {
                ev.raise(0);
            }
            qb_runtime::systime::sleep_ms(1);
        });
    }

    // ------------------------------------------------------------ builtins

    // ------------------------------------------------------------ hot loop

    /// Runs from `pc` until END (`Ok`) or an error (`Err((code, pc))`).
    fn exec(&mut self, pc: u32) -> Result<i32, (i32, u32)> {
        self.exec_impl::<false>(pc).map(|_| self.exit_code)
    }

    /// The interpreter loop. `STEP`: return after one instruction with the next pc.
    #[inline(always)]
    fn exec_impl<const STEP: bool>(&mut self, mut pc: u32) -> Result<u32, (i32, u32)> {
        let m: &'m Module = self.m;
        let mut stepped = false;
        let code = m.code.as_slice();
        let evp: *const AtomicU32 = &self.ev.pending;
        let mut np = self.np();
        macro_rules! r {
            ($x:expr) => {
                // SAFETY: operand < frame size (Module::validate), window inside `nums`
                unsafe { *np.add($x as usize) }
            };
        }
        macro_rules! ri {
            ($x:expr) => {
                (r!($x) as i64)
            };
        }
        macro_rules! rf {
            ($x:expr) => {
                f64::from_bits(r!($x))
            };
        }
        macro_rules! set {
            ($x:expr, $v:expr) => {{
                let v: u64 = $v;
                // SAFETY: as for r!
                unsafe { *np.add($x as usize) = v }
            }};
        }
        macro_rules! seti {
            ($x:expr, $v:expr) => {
                set!($x, ($v) as u64)
            };
        }
        macro_rules! setf {
            ($x:expr, $v:expr) => {
                set!($x, f64::to_bits($v))
            };
        }
        macro_rules! fail {
            ($c:expr) => {
                return Err(($c, pc - 1))
            };
        }
        macro_rules! tryc {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(c) => fail!(c),
                }
            };
        }
        macro_rules! reload {
            () => {
                np = self.np()
            };
        }
        macro_rules! poll {
            () => {
                // SAFETY: evp points into self.ev, alive as long as self
                if unsafe { (*evp).load(Ordering::Relaxed) } & self.poll_mask != 0 {
                    if let Some(h) = self.dispatch_events(pc) {
                        if h == u32::MAX {
                            return Ok(u32::MAX);
                        }
                        pc = h;
                        reload!();
                    }
                }
            };
        }
        macro_rules! jit {
            () => {
                if !STEP && self.jit.as_deref().is_some_and(|j| j.wants(pc)) {
                    match self.jit_enter(pc, np) {
                        None => {}
                        Some(Ok((p, _))) if p == u32::MAX => return Ok(u32::MAX),
                        Some(Ok((p, ev))) => {
                            pc = p;
                            reload!();
                            if ev {
                                poll!();
                            }
                        }
                        Some(Err(e)) => return Err(e),
                    }
                }
            };
        }
        loop {
            if STEP {
                if stepped {
                    return Ok(pc);
                }
                stepped = true;
            }
            #[cfg(feature = "debug")]
            if !STEP && self.dbg.is_some() {
                self.debug_statement(pc);
            }
            // SAFETY: every jump target is inside its function and every function
            // ends with ret/end (Module::validate), so pc stays in bounds
            let ins = unsafe { *code.get_unchecked(pc as usize) };
            pc += 1;
            match ins {
                Ins::Ldi { d, v } => seti!(d, v as i64),
                Ins::Ldk { d, k } => set!(d, m.nconst[k as usize]),
                Ins::Mov { d, s } => set!(d, r!(s)),
                Ins::GetG { d, g } => set!(d, self.nums[g as usize]),
                Ins::SetG { g, s } => {
                    let v = r!(s);
                    self.nums[g as usize] = v;
                }
                Ins::IToF { d, s } => setf!(d, ri!(s) as f64),
                Ins::IToFU { d, s } => setf!(d, r!(s) as f64),
                Ins::CmpU { c, d, a, b: y } => set!(d, b(c.test(r!(a), r!(y)))),
                Ins::BrU { c, a, b: y, t } => {
                    if c.test(r!(a), r!(y)) {
                        pc = t
                    }
                }
                Ins::Wrap { d, s, w } => seti!(d, w.wrap(ri!(s))),
                Ins::RoundF32 { d, s } => setf!(d, f64::from(rf!(s) as f32)),
                Ins::AddI16 { d, a, b } => seti!(d, (ri!(a) + ri!(b)) as i16 as i64),
                Ins::AddI32 { d, a, b } => seti!(d, (ri!(a) + ri!(b)) as i32 as i64),
                Ins::AddI64 { d, a, b } => seti!(d, ri!(a).wrapping_add(ri!(b))),
                Ins::SubI16 { d, a, b } => seti!(d, (ri!(a) - ri!(b)) as i16 as i64),
                Ins::SubI32 { d, a, b } => seti!(d, (ri!(a) - ri!(b)) as i32 as i64),
                Ins::SubI64 { d, a, b } => seti!(d, ri!(a).wrapping_sub(ri!(b))),
                Ins::MulI16 { d, a, b } => seti!(d, (ri!(a) * ri!(b)) as i16 as i64),
                Ins::MulI32 { d, a, b } => seti!(d, ri!(a).wrapping_mul(ri!(b)) as i32 as i64),
                Ins::MulI64 { d, a, b } => seti!(d, ri!(a).wrapping_mul(ri!(b))),
                Ins::IDiv { d, a, b, w } => {
                    let y = ri!(b);
                    if y == 0 {
                        fail!(11);
                    }
                    seti!(d, w.wrap(idiv(ri!(a), y, w)))
                }
                Ins::Mod { d, a, b, w } => {
                    let y = ri!(b);
                    if y == 0 {
                        fail!(11);
                    }
                    seti!(d, w.wrap(irem(ri!(a), y, w)))
                }
                Ins::And { d, a, b } => seti!(d, ri!(a) & ri!(b)),
                Ins::Or { d, a, b } => seti!(d, ri!(a) | ri!(b)),
                Ins::Xor { d, a, b } => seti!(d, ri!(a) ^ ri!(b)),
                Ins::Acc { op, d, a, b: y, wi, wo } => {
                    let (x, z) = (ri!(a), ri!(y));
                    let v = match op {
                        AccOp::Mul => x.wrapping_mul(z),
                        AccOp::IDiv | AccOp::Mod => {
                            if z == 0 {
                                fail!(11);
                            }
                            if op == AccOp::Mod {
                                irem(x, z, wi)
                            } else {
                                idiv(x, z, wi)
                            }
                        }
                        AccOp::And => x & z,
                        AccOp::Or => x | z,
                        AccOp::Xor => x ^ z,
                    };
                    seti!(d, wo.wrap(ri!(d).wrapping_add(wi.wrap(v))))
                }
                Ins::AddF { d, a, b } => setf!(d, rf!(a) + rf!(b)),
                Ins::SubF { d, a, b } => setf!(d, rf!(a) - rf!(b)),
                Ins::MulF { d, a, b } => setf!(d, rf!(a) * rf!(b)),
                Ins::PowF { d, a, b } => setf!(d, rf!(a).powf(rf!(b))),
                Ins::Un { op, d, s } => match op {
                    Un::NegI(w) => seti!(d, w.wrap(ri!(s).wrapping_neg())),
                    Un::NegF => setf!(d, -rf!(s)),
                    Un::Not => seti!(d, !ri!(s)),
                },
                Ins::CmpI { c, d, a, b: y } => set!(d, b(c.test(ri!(a), ri!(y)))),
                Ins::CmpF { c, d, a, b: y } => set!(d, b(c.test(rf!(a), rf!(y)))),
                Ins::CmpS { c, d, a, b: y } => {
                    let v = c.test(self.sget(a), self.sget(y));
                    set!(d, b(v))
                }
                Ins::Jmp { t } => pc = t,
                Ins::Loop { t } => {
                    pc = t;
                    poll!();
                    jit!();
                }
                Ins::JzI { s, t } => {
                    if r!(s) == 0 {
                        pc = t
                    }
                }
                Ins::JnzI { s, t } => {
                    if r!(s) != 0 {
                        pc = t
                    }
                }
                Ins::BrI { c, a, b: y, t } => {
                    if c.test(ri!(a), ri!(y)) {
                        pc = t
                    }
                }
                Ins::BrF { c, a, b: y, t } => {
                    if c.test(rf!(a), rf!(y)) {
                        pc = t
                    }
                }
                Ins::BrS { c, a, b: y, t } => {
                    if c.test(self.sget(a), self.sget(y)) {
                        pc = t
                    }
                }
                Ins::ForTestKI { v, lim, step, t, skip } => {
                    let (x, l) = (ri!(v), ri!(lim));
                    pc = if if ri!(step) < 0 { x < l } else { x > l } { t } else { pc - 1 + skip as u32 };
                }
                Ins::ForTestKF { v, lim, step, t, skip } => {
                    let (x, l) = (rf!(v), rf!(lim));
                    pc = if if rf!(step) < 0.0 { x < l } else { x > l } { t } else { pc - 1 + skip as u32 };
                }
                Ins::LoopForI { c, iv, lim, body, w } => {
                    let s = ri!(lim + 1);
                    let x = ri!(iv).wrapping_add(s);
                    seti!(c, x);
                    seti!(iv, w.wrap(x));
                    let l = ri!(lim);
                    if if s < 0 { x >= l } else { x <= l } {
                        pc = body;
                        poll!();
                        jit!();
                    }
                }
                Ins::Gosub { t } => {
                    // a routine left by GOTO never returns: QBasic runs out of stack too
                    if self.gosub.len() >= MAX_GOSUB_DEPTH {
                        fail!(7);
                    }
                    self.gosub.push(Gs { ev: -1, ret: pc, depth: self.frames.len(), view: self.view });
                    pc = t;
                }
                Ins::Return => match self.gosub.last().copied() {
                    Some(g) if g.depth == self.frames.len() => {
                        self.gosub.pop();
                        if g.ev != -1 {
                            Self::handler_done(g.ev);
                            self.handler_leave();
                        }
                        pc = g.ret;
                        if g.view != self.view {
                            self.set_view(g.view);
                            reload!();
                        }
                    }
                    _ => fail!(3),
                },
                Ins::Call { f, desc } => {
                    pc = tryc!(self.call(f, desc, pc));
                    reload!();
                    poll!();
                    // (an event handler may have moved `pc`)
                    if !STEP && pc == m.funcs[f as usize].entry && self.jit.as_deref().is_some_and(|j| j.wants_call(f)) {
                        jit!();
                    }
                }
                Ins::Ret => {
                    pc = tryc!(self.ret());
                    if self.nums.capacity() > 4 * SPARE_REGS && self.nums.len() < SPARE_REGS && !STEP && self.stop_depth == usize::MAX {
                        self.trim_stacks();
                    }
                    reload!();
                    if !STEP && self.frames.len() == self.stop_depth {
                        return Ok(pc);
                    }
                }
                Ins::End => {
                    self.exit_code = std::mem::take(&mut self.end_code);
                    self.ended = true;
                    return Ok(u32::MAX);
                }
                Ins::System { s } => {
                    self.exit_code = if s == NONE { 0 } else { ri!(s) as i32 };
                    self.by_system = true;
                    return Ok(u32::MAX);
                }
                Ins::Rt { f, d, args } => {
                    if let Some(code) = tryc!(self.rt_call(f, d, args)) {
                        self.exit_code = code;
                        return Ok(u32::MAX);
                    }
                }
                Ins::CvtFI { d, s, w, trunc } => {
                    let f = rf!(s);
                    let n = if !trunc && w != W::U64 {
                        // x87 FISTP semantics (`qb_runtime::round::qbr`)
                        qb_runtime::round::qb_qbr_f64(f)
                    } else {
                        let f = if trunc { f.trunc() } else { f.round_ties_even() };
                        if w == W::U64 || f >= 9.223_372_036_854_776e18 {
                            f as u64 as i64
                        } else {
                            f as i64
                        }
                    };
                    seti!(d, w.wrap(n))
                }
                Ins::Shl { d, a, b: y, w } => seti!(d, w.wrap(ri!(a).wrapping_shl((ri!(y) as u32) % w.bits()))),
                Ins::Shr { d, a, b: y, w } => {
                    let k = (ri!(y) as u32) % w.bits();
                    seti!(d, if w == W::U64 { (r!(a) >> k) as i64 } else { w.wrap(ri!(a) >> k) })
                }
                Ins::DivFI { d, a, b: y } => setf!(d, rf!(a) / rf!(y)),
                Ins::ReturnL { t } => match self.gosub.last().copied() {
                    Some(g) if g.depth == self.frames.len() => {
                        self.gosub.pop();
                        pc = t;
                        if g.ev != -1 {
                            // An event handler runs at module level and `t` is a label
                            // there: the trap is armed again as after RETURN, and the
                            // procedures the event interrupted are left, as RESUME label
                            // leaves them. Their register window does not fit main's code.
                            Self::handler_done(g.ev);
                            self.unwind_to_main();
                            reload!();
                        } else if g.view != self.view {
                            self.set_view(g.view);
                            reload!();
                        }
                    }
                    _ => fail!(3),
                },
                Ins::MovX { d, s } => {
                    let (m, e) = (r!(s), r!(s + 1));
                    set!(d, m);
                    set!(d + 1, e)
                }
                Ins::XBin { op, d, a, b: y } => {
                    let (x, z) = (self.xget(a), self.xget(y));
                    let v = match op {
                        XOp::Add => x + z,
                        XOp::Sub => x - z,
                        XOp::Mul => x * z,
                        XOp::Div => x / z,
                        XOp::Pow => tryc!(qb_float80::qb::pow2(x, z)),
                    };
                    self.xset(d, v);
                }
                Ins::XNeg { d, s } => {
                    let x = self.xget(s);
                    self.xset(d, -x);
                }
                Ins::XCmp { c, d, a, b: y } => {
                    let o = self.xget(a).compare(self.xget(y));
                    set!(d, b(c.test_ordering(o)))
                }
                Ins::XFromI { d, s, u } => {
                    let v = if u { qb_float80::F80::from_u64(r!(s)) } else { qb_float80::F80::from_i64(ri!(s)) };
                    self.xset(d, v);
                }
                Ins::XFromF { d, s } => {
                    let v = qb_float80::F80::from_f64(rf!(s));
                    self.xset(d, v);
                }
                Ins::XToF { d, s, f32 } => {
                    let x = self.xget(s);
                    setf!(d, if f32 { f64::from(x.to_f32()) } else { x.to_f64() })
                }
                Ins::XToI { d, s, w, trunc } => {
                    let x = self.xget(s);
                    seti!(d, w.of_f80(x, trunc))
                }
                Ins::NewVA { d, g } => {
                    let p = self.new_frame(g);
                    set!(d, p);
                    // the NewVO of the group's other variables follow: run them here, not
                    // one dispatch each (a procedure of the compiler has a hundred of them)
                    // SAFETY: a function ends with ret/end (Module::validate), so the
                    // instruction after this one exists
                    while let Ins::NewVO { d, off } = unsafe { *code.get_unchecked(pc as usize) } {
                        set!(d, p.wrapping_add(u64::from(off)));
                        pc += 1;
                    }
                }
                Ins::NewVO { d, off } => set!(d, self.vbase.wrapping_add(u64::from(off))),
                Ins::NewV { d, v } => {
                    let (p, id) = self.mem.new_var(&m.mvars[v as usize]);
                    self.owned.push(id);
                    set!(d, p)
                }
                Ins::LdM { t, d, p, off } => {
                    let a = r!(p).wrapping_add(u64::from(off));
                    if t == MTy::Str {
                        // into the register's own buffer (no allocation per load)
                        let src: *const [u8] = tryc!(self.mem.ld_str(a));
                        let dst = self.sdst(d);
                        // SAFETY: memory strings and string registers are separate buffers
                        refill(dst, unsafe { &*src });
                    } else if t == MTy::F80 {
                        let raw: [u8; 10] = tryc!(self.mem.bytes(a, 10)).try_into().unwrap();
                        self.xset(d, qb_float80::F80::from_bytes(raw));
                    } else {
                        let v = tryc!(self.mem.ld(t, a));
                        set!(d, v)
                    }
                }
                Ins::StM { t, p, off, s } => {
                    let a = r!(p).wrapping_add(u64::from(off));
                    if t == MTy::Str {
                        let v: *const [u8] = self.sget(s);
                        // SAFETY: the string registers are not touched by memory stores
                        let v = unsafe { &*v };
                        rt::str_store_hook(&mut self.rt, a, v.len());
                        tryc!(self.mem.st_str(a, v));
                    } else if t == MTy::F80 {
                        let raw = self.xget(s).to_bytes();
                        tryc!(self.mem.bytes(a, 10)).copy_from_slice(&raw);
                    } else {
                        tryc!(self.mem.st(t, a, r!(s)));
                    }
                }
                Ins::LdFs { d, p, off, len } => {
                    // into the register's own buffer (no allocation per load)
                    let a = r!(p).wrapping_add(u64::from(off));
                    let i = self.sb + d as usize;
                    tryc!(self.mem.ldfs_into(a, len, &mut self.strs[i]));
                }
                Ins::StFs { p, off, len, s } => {
                    let v: *const [u8] = self.sget(s);
                    // SAFETY: as for StM
                    tryc!(self.mem.stfs(r!(p).wrapping_add(u64::from(off)), len, unsafe { &*v }));
                }
                Ins::PAddM { d, p, o } => set!(d, r!(p).wrapping_add(r!(o))),
                Ins::CopyM { d, s, n } => tryc!(self.mem.copy(r!(d), r!(s), n)),
                Ins::DimM { a, dims, n, mode } => {
                    let b = self.mem_dims(dims, n);
                    self.mem.keep_freed = self.frames.len() > 1;
                    let r = self.mem.dim(r!(a), mode, b);
                    self.prune_retired();
                    tryc!(r);
                }
                Ins::AAddrM { d, a, i, n } => {
                    // subscripts on the stack (a heap Vec per element access was a hot allocation)
                    let mut buf = [0i64; 8];
                    let p = if (n as usize) <= buf.len() {
                        for k in 0..n {
                            buf[k as usize] = ri!(i + k);
                        }
                        tryc!(self.mem.aaddr(r!(a), &buf[..n as usize]))
                    } else {
                        let idx: Vec<i64> = (0..n).map(|k| ri!(i + k)).collect();
                        tryc!(self.mem.aaddr(r!(a), &idx))
                    };
                    set!(d, p)
                }
                Ins::BoundM { d, a, dim, upper } => {
                    let v = tryc!(self.mem.bound(r!(a), ri!(dim), upper));
                    // LBOUND/UBOUND are LONG (a 32-bit QIR register), as in register mode
                    seti!(d, v as i32 as i64)
                }
                Ins::EraseM { a } => {
                    self.mem.keep_freed = self.frames.len() > 1;
                    let r = self.mem.erase(r!(a));
                    self.prune_retired();
                    tryc!(r);
                }
                Ins::Erase { a } => {
                    // an erased array has no dimensions (subscript out of range until
                    // REDIM); None would mean "never dimensioned" (implicit 0 TO 10)
                    let i = self.arr_index(a, self.ab);
                    let f = if a & G != 0 { 0 } else { self.frames[self.view].func as usize };
                    let ty = self.m.funcs[f].arr_tys[(a & !G) as usize];
                    // a static array (also one passed as a() to the SUB doing the ERASE)
                    // keeps its dimensions and is only cleared, as in QBasic
                    let keep = match self.arrs[i].as_deref() {
                        Some(old) if old.fixed => Some(old.dims.clone()),
                        _ => None,
                    };
                    let mut new = tryc!(Arr::new(ty, keep.clone().unwrap_or_default()));
                    new.fixed = keep.is_some();
                    // in place: the array may be shared with a caller (passed as a())
                    put_arr(&mut self.arrs[i], new);
                }
                Ins::Chain { pl, get, k } => tryc!(self.chain(pl, get, k)),
                Ins::ReadN { d, typ } => {
                    use qb_runtime::numparse as np_;
                    let Some(item) = m.data.get(self.data_ptr) else { fail!(4) };
                    // (spaces are dropped; most items have none, and need no copy)
                    let t: std::borrow::Cow<[u8]> = if item.contains(&b' ') {
                        item.iter().copied().filter(|c| *c != b' ').collect::<Vec<u8>>().into()
                    } else {
                        item.as_slice().into()
                    };
                    let mut off = 0;
                    let float = typ & np_::ISFLOAT != 0;
                    // an empty item reads as 0
                    let r = if t.is_empty() {
                        Ok(if float { 0f64.to_bits() } else { 0 })
                    } else if typ == 64 {
                        np_::read_int64(&t, &mut off).map(|v| v as u64)
                    } else if typ == 64 | np_::ISUNSIGNED {
                        np_::read_uint64(&t, &mut off)
                    } else {
                        np_::read_float(&t, &mut off, typ).map(|v| {
                            if !float {
                                match v {
                                    np_::NumValue::Int(i) => i as u64,
                                    np_::NumValue::Float(f) => f as i64 as u64,
                                }
                            } else if typ & 511 == 32 {
                                f64::from(v.to_f64() as f32).to_bits()
                            } else {
                                v.to_f64().to_bits()
                            }
                        })
                    };
                    match r {
                        Ok(v) => {
                            self.data_ptr += 1;
                            set!(d, v)
                        }
                        // READ assigns 0 and the error is raised after the store (READCHK);
                        // Out of DATA stops at once
                        Err(4) => fail!(4),
                        Err(c) => {
                            set!(d, 0);
                            self.rt.read_err = c;
                        }
                    }
                }
                Ins::OnError { t } => {
                    self.on_error = (t != NONE).then_some(t);
                    // ON ERROR GOTO 0 inside a handler: the error it is handling is
                    // not handled after all and stops the program (QBasic's way to
                    // pass on an error the handler does not know).
                    if t == NONE && let Some((at, view)) = self.in_handler.take() {
                        self.set_view(view);
                        // the handler ends here as with RESUME: a runner that goes on
                        // after the error goes back into the procedures with their
                        // BYREF arguments read again
                        self.handler_leave();
                        return Err((self.err, at));
                    }
                }
                Ins::XCall { c } => {
                    let xc = &m.xcalls[c as usize];
                    let xf = &m.xfns[xc.f as usize];
                    #[cfg(not(target_arch = "wasm32"))]
                    if xf.gl && !qb_runtime::gl::in_frame() {
                        fail!(270);
                    }
                    let fp = tryc!(self.xresolve(xc.f as usize));
                    // the arguments stay on this stack: a call allocates nothing
                    let mut few = [qb_ffi::Value::Void; 12];
                    let mut many = Vec::new();
                    let vals = match few.get_mut(..xc.args.len()) {
                        Some(v) => v,
                        None => {
                            many.resize(xc.args.len(), qb_ffi::Value::Void);
                            many.as_mut_slice()
                        }
                    };
                    for ((&r, &t), val) in xc.args.iter().zip(&xc.tys).zip(vals.iter_mut()) {
                        use crate::bytecode::XTy as T;
                        *val = match t {
                            T::Str => {
                                // an empty string still points at readable memory (a zero
                                // byte), not the dangling pointer of an empty Vec
                                static EMPTY: [u8; 1] = [0];
                                let s = self.sget(r);
                                let p = if s.is_empty() { EMPTY.as_ptr() } else { s.as_ptr() };
                                qb_ffi::Value::Ptr(p as usize)
                            }
                            T::F32 => qb_ffi::Value::F32(rf!(r) as f32),
                            T::F64 => qb_ffi::Value::F64(rf!(r)),
                            T::F80 => qb_ffi::Value::F80(qb_ffi::F80 { mant: r!(r), se: r!(r + 1) as u16 }),
                            T::Ptr => qb_ffi::Value::Ptr(r!(r) as usize),
                            T::U8 | T::U16 | T::U32 | T::U64 => qb_ffi::Value::U(r!(r)),
                            _ => qb_ffi::Value::I(ri!(r)),
                        };
                    }
                    let plan = match &self.xplans[c as usize] {
                        Some(p) => p.clone(),
                        None => {
                            let tys = xc.tys.iter().map(|&t| xty(t)).collect();
                            let sig = if xf.variadic {
                                qb_ffi::Signature::variadic(tys, xty(xf.ret), xf.args.len())
                            } else {
                                qb_ffi::Signature::new(tys, xty(xf.ret))
                            };
                            self.xplans[c as usize].insert(qb_ffi::CallPlan::new(&sig).into()).clone()
                        }
                    };
                    // the library may call BASIC back (`_OFFSET(name)`) on this thread
                    let outer = callback::enter(self);
                    // SAFETY: the program declared this signature for the symbol (DECLARE LIBRARY)
                    let v = unsafe { plan.call(fp as *const core::ffi::c_void, vals) };
                    callback::leave(outer);
                    // a callback may have moved the register file
                    reload!();
                    if tryc!(self.cb.after_call()) {
                        return Ok(u32::MAX);
                    }
                    let v = match v {
                        Ok(v) => v,
                        Err(_) => fail!(5),
                    };
                    if let Some(d) = xc.dest {
                        match (xf.ret, v) {
                            (crate::bytecode::XTy::Str, qb_ffi::Value::Ptr(p)) => {
                                let s = if p == 0 {
                                    Vec::new()
                                } else {
                                    // SAFETY: a string result points to NUL-terminated bytes
                                    unsafe { std::ffi::CStr::from_ptr(p as *const core::ffi::c_char) }.to_bytes().to_vec()
                                };
                                *self.sdst(d) = s;
                            }
                            (_, qb_ffi::Value::I(x)) => seti!(d, x),
                            (_, qb_ffi::Value::U(x)) => set!(d, x),
                            (_, qb_ffi::Value::Ptr(x)) => set!(d, x as u64),
                            (_, qb_ffi::Value::F32(x)) => setf!(d, f64::from(x)),
                            (_, qb_ffi::Value::F64(x)) => setf!(d, x),
                            (_, qb_ffi::Value::F80(x)) => {
                                set!(d, x.mant);
                                set!(d + 1, u64::from(x.se));
                            }
                            (_, qb_ffi::Value::Void) => {}
                        }
                    }
                }
                Ins::FnAddr { d, c } => {
                    let p = tryc!(self.callback_ptr(c));
                    set!(d, p as u64);
                }
                Ins::OnTimer { s, x, t } => {
                    // event id = handler pc + 1 (0 = no handler)
                    tryc!(qb_runtime::events::timers().setup(ri!(s) as i32, rf!(x), t + 1, 0));
                    self.start_timer_thread();
                }
                Ins::OnKey { s, t } => {
                    let k = ri!(s) as i32;
                    tryc!(qb_runtime::events::with_onkeys(|keys| qb_runtime::events::onkey_setup(keys, k, t + 1, 0)));
                    self.start_key_poll();
                }
                Ins::OnStrig { s, x, t } => {
                    let (n, ctl) = (ri!(s) as i32, ri!(x) as i32);
                    let given = ctl != qb_ir::NO_CONTROLLER;
                    let slot = tryc!(qb_runtime::events::with_onstrigs(|slots| qb_runtime::events::onstrig_setup(slots, n, if given { ctl } else { 0 }, given, t + 1, 0)));
                    if let Some(slot) = slot {
                        if !self.strig_slots.contains(&slot) {
                            self.strig_slots.push(slot);
                        }
                        // the joysticks are read from now on
                        self.rt.input.devices.controllers = true;
                        self.start_poll_thread();
                    }
                }
                Ins::OnPlay { s, t } => {
                    tryc!(qb_runtime::events::play_trap().setup(ri!(s) as i32, t + 1));
                    self.start_play_poll();
                }
                Ins::Resume { k, t } => {
                    pc = tryc!(self.resume(k, t));
                    reload!();
                }
                Ins::Raise { s } => {
                    let c = ri!(s);
                    if !(1..=255).contains(&c) {
                        fail!(5);
                    }
                    fail!(c as i32);
                }
                Ins::MovS { d, s } => self.smov(d, s),
                Ins::TakeS { d, s } => self.take_s(d, s),
                Ins::GetGS { d, g } => {
                    let src: *const [u8] = self.strs[g as usize].as_slice();
                    let dst = self.sdst(d);
                    if !std::ptr::eq(dst.as_slice(), src) {
                        // SAFETY: distinct registers
                        refill(dst, unsafe { &*src });
                    }
                }
                Ins::SetGS { g, s } => self.set_gs(g, s),
                Ins::AppGS { g, a, b: y } => tryc!(self.app_gs(g, a, y)),
                Ins::PutS { s, args } => tryc!(self.put_s(s, args)),
                Ins::AppM { s, a } => tryc!(self.app_m(s, a)),
                Ins::Concat { d, a, b: y } => tryc!(self.concat(d, a, y)),
                Ins::LenS { d, s } => seti!(d, self.sget(s).len() as i64),
                Ins::Chr { d, s } => {
                    let c = ri!(s);
                    tryc!(self.chr(d, c))
                }
                Ins::Asc { d, s } => {
                    let c = match self.sget(s).first() {
                        Some(&c) => c,
                        None => fail!(5),
                    };
                    seti!(d, c as i64)
                }
                Ins::Instr { d, start, a, b: y, rev } => {
                    let (st, passed) = if start == NONE { (1, false) } else { (ri!(start) as i32, true) };
                    let find = if rev { rt::builtins::qb_instrrev } else { rt::builtins::qb_instr };
                    let v = find(st, self.sget(a), self.sget(y), passed);
                    seti!(d, i64::from(v))
                }
                Ins::AscAt { d, s, i } => {
                    let k = ri!(i);
                    if k < 1 {
                        fail!(5);
                    }
                    let Some(&c) = self.sget(s).get(k as usize - 1) else { fail!(5) };
                    seti!(d, i64::from(c))
                }
                Ins::Left { d, s, n } => {
                    // qbs_left: the count is clamped
                    let len = self.sget(s).len();
                    let k = ri!(n).clamp(0, len as i64) as usize;
                    self.ssub(d, s, 0, k);
                }
                Ins::Right { d, s, n } => {
                    let len = self.sget(s).len();
                    let k = ri!(n).clamp(0, len as i64) as usize;
                    self.ssub(d, s, len - k, len);
                }
                Ins::Mid { d, s, start, n } => {
                    // qb_func_mid: no errors
                    let len = self.sget(s).len();
                    let l = if n == NONE { None } else { Some(ri!(n)) };
                    let (from, to) = rt::builtins::mid_range(len, ri!(start), l);
                    self.ssub(d, s, from, to);
                }
                Ins::Dim { a, dims, n, mode } => tryc!(self.dim(a, dims, n, mode)),
                Ins::LdE1 { d, a, i } => {
                    let x = ri!(i);
                    let arr = tryc!(self.arr(a, 1));
                    let o = tryc!(arr.off1(x));
                    let v = arr.get(o);
                    set!(d, v)
                }
                Ins::StE1 { a, i, s } => {
                    let (x, v) = (ri!(i), r!(s));
                    let arr = tryc!(self.arr(a, 1));
                    let o = tryc!(arr.off1(x));
                    arr.set(o, v);
                }
                Ins::LdE1S { d, a, i } => {
                    let x = ri!(i);
                    tryc!(self.ld_e1s(d, a, x))
                }
                Ins::StE1S { a, i, s } => {
                    let x = ri!(i);
                    tryc!(self.st_e1s(a, x, s))
                }
                Ins::AppE1S { a, i, s } => {
                    let x = ri!(i);
                    tryc!(self.app_e1s(a, x, s))
                }
                Ins::LdE { d, a, i, n } => {
                    let cx = self.cur_ctx();
                    let (ai, o) = tryc!(self.elem_off(a, i, n, cx));
                    let v = self.arrs[ai].as_deref().unwrap().get(o);
                    set!(d, v)
                }
                Ins::StE { a, i, n, s } => {
                    let v = r!(s);
                    let cx = self.cur_ctx();
                    let (ai, o) = tryc!(self.elem_off(a, i, n, cx));
                    self.arrs[ai].as_deref_mut().unwrap().set(o, v);
                }
                Ins::LdES { d, a, i, n } => {
                    let cx = self.cur_ctx();
                    let (ai, o) = tryc!(self.elem_off(a, i, n, cx));
                    // into the register's own buffer (no allocation per load)
                    let src: *const [u8] = self.arrs[ai].as_deref_mut().unwrap().strs()[o].as_slice();
                    let dst = self.sdst(d);
                    // SAFETY: an array element and a register are distinct buffers
                    refill(dst, unsafe { &*src });
                }
                Ins::StES { a, i, n, s } => {
                    let cx = self.cur_ctx();
                    let (ai, o) = tryc!(self.elem_off(a, i, n, cx));
                    // into the element's own buffer (no allocation per store)
                    let src: *const [u8] = self.sget(s);
                    let dst = &mut self.arrs[ai].as_deref_mut().unwrap().strs()[o];
                    // SAFETY: the source is a register, a constant or memory, never an array
                    // element; finding the array (or creating it) moves none of those buffers
                    refill(dst, unsafe { &*src });
                }
                Ins::Bound { d, a, dim, upper } => {
                    let k = ri!(dim);
                    let i = self.arr_index(a, self.ab);
                    let Some(arr) = self.arrs[i].as_deref() else { fail!(9) };
                    seti!(d, tryc!(arr.bound(k, upper)))
                }
                Ins::ReadS { d } => {
                    let Some(item) = m.data.get(self.data_ptr) else { fail!(4) }; // out of DATA
                    self.data_ptr += 1;
                    let dst = self.sdst(d);
                    refill(dst, item);
                }
                Ins::Restore { i } => self.data_ptr = i as usize,
                Ins::LdR { d, r } => {
                    let t = tryc!(self.ref_in(self.cur_ctx(), r));
                    let v = tryc!(self.ref_ld(t));
                    set!(d, v)
                }
                Ins::StR { r, s } => {
                    let v = r!(s);
                    let t = tryc!(self.ref_in(self.cur_ctx(), r));
                    tryc!(self.ref_st(t, v));
                }
                Ins::LdRS { d, r } => {
                    let t = tryc!(self.ref_in(self.cur_ctx(), r));
                    let src: *const [u8] = tryc!(self.ref_str(t)).as_slice();
                    let dst = self.sdst(d);
                    // SAFETY: the target is a caller's string or element, never one of
                    // this frame's registers; nothing is reallocated in between
                    refill(dst, unsafe { &*src });
                }
                Ins::StRS { r, s } => {
                    let t = tryc!(self.ref_in(self.cur_ctx(), r));
                    let src: *const [u8] = self.sget(s);
                    let dst = tryc!(self.ref_str(t));
                    if !std::ptr::eq(dst.as_ptr(), src as *const u8) {
                        // SAFETY: distinct buffers (checked above); finding the target
                        // moves no string
                        refill(dst, unsafe { &*src });
                    }
                }
            }
        }
    }
}

/// VmOp callback for native code: executes the VM instruction `pc` on the
/// window `frame` (which is the VM's current one).
#[cfg_attr(feature = "native-syms", unsafe(export_name = qb_jit::vm_op_symbol!()))]
extern "C" fn vm_op(ctx: *mut qb_jit::Ctx, frame: *mut u64, pc: u32) -> u32 {
    // The VM runs code that may enter native code again and reuse the context:
    // the context is only reached through `ctx` before and after that, no
    // reference to it is held across. SAFETY: `user` was set by `jit_enter` to
    // the VM that entered native code (which holds no reference to itself meanwhile).
    let vm = unsafe { &mut *((*ctx).user as *mut Vm<'static, 'static>) };
    debug_assert_eq!(frame, vm.np());
    let is_call = matches!(vm.m.code[pc as usize], Ins::Call { .. });
    // (a library call may call BASIC procedures back, see `callback`)
    let r = if is_call || matches!(vm.m.code[pc as usize], Ins::XCall { .. }) {
        // Hand the native GOSUB entries of this frame to the VM around the call.
        let (depth, view) = (vm.frames.len(), vm.view);
        // SAFETY: as above
        let base = unsafe { (*ctx).gosub_base };
        let js = vm.jit.as_deref_mut().expect("native code runs with a JIT state");
        let mine = js.gosub_take(base);
        let below = mine.first() == Some(&crate::jit::GOSUB_VM_BELOW);
        if below {
            js.gosub_push(crate::jit::GOSUB_VM_BELOW);
        }
        let moved: Vec<u32> = mine.into_iter().filter(|r| *r != crate::jit::GOSUB_VM_BELOW).collect();
        let count = moved.len();
        vm.gosub.extend(moved.into_iter().map(|ret| Gs { ev: -1, ret, depth, view }));
        let r = if is_call { vm.call_from_native(pc) } else { vm.step_one(pc) };
        // Back to native: the same entries are on top again after a normal return.
        let n = vm.gosub.len();
        let k = vm.gosub.iter().rev().take(count).take_while(|g| g.depth == depth && g.view == view).count();
        let js = vm.jit.as_deref_mut().expect("JIT state");
        for g in &vm.gosub[n - k..] {
            js.gosub_push(g.ret);
        }
        vm.gosub.truncate(n - k);
        // (ctx may have been reused by nested native code: restore this session's base)
        js.set_gosub_base(base);
        r
    } else {
        vm.step_one(pc)
    };
    // Nested native code may have reused the context; the register file may have moved.
    // SAFETY: as above; nothing else uses the context now
    let ctx = unsafe { &mut *ctx };
    ctx.user = vm as *mut Vm<'static, 'static> as *mut core::ffi::c_void;
    ctx.frame = vm.np();
    ctx.globals = vm.nums.as_mut_ptr();
    let arrs = vm.arrs.as_mut_ptr() as *mut u64;
    // SAFETY: `ab` is inside `arrs`.
    ctx.tables = [unsafe { arrs.add(vm.ab) }, arrs];
    ctx.strs = vm.str_tables();
    ctx.mviews = vm.mem.views().as_ptr();
    ctx.mviews_len = vm.mem.views().len() as u64;
    ctx.ev_ptr = &vm.ev.pending;
    ctx.ev_mask = vm.poll_mask;
    ctx.forget();
    match r {
        Ok(next) if next == pc + 1 => {
            ctx.err = 0;
            qb_jit::status::OK
        }
        Ok(u32::MAX) => {
            ctx.exit_pc = 0;
            qb_jit::status::END
        }
        Ok(next) => {
            ctx.exit_pc = next;
            qb_jit::status::DEOPT
        }
        Err((code, at)) => {
            ctx.err = code;
            ctx.exit_pc = at;
            qb_jit::status::ERROR
        }
    }
}

fn host_vm<'a>(ctx: *mut qb_jit::Ctx) -> (&'a mut qb_jit::Ctx, &'a mut Vm<'static, 'static>) {
    // SAFETY: called only by native code entered through `jit_enter`, which set `user`.
    let ctx = unsafe { &mut *ctx };
    let vm = unsafe { &mut *(ctx.user as *mut Vm<'static, 'static>) };
    (ctx, vm)
}

/// Native `ld_e1` (numeric element of a 1-D array) as register bits.
pub(crate) extern "C" fn jit_lde1(ctx: *mut qb_jit::Ctx, a: i64, i: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 1).and_then(|arr| arr.off1(i).map(|o| (arr.get(o), arr.view.count != 0))) {
        Ok((v, new)) => {
            vm.arrays_changed(new);
            v as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

pub(crate) extern "C" fn jit_ste1(ctx: *mut qb_jit::Ctx, a: i64, i: i64, v: i64) {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 1).and_then(|arr| arr.off1(i).map(|o| (arr.set(o, v as u64), arr.view.count != 0))) {
        Ok(((), new)) => vm.arrays_changed(new),
        Err(c) => ctx.err = c,
    }
}

pub(crate) extern "C" fn jit_lde2(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 2).and_then(|arr| arr.off([i, j].into_iter(), 2).map(|o| (arr.get(o), arr.view.len2[0] != 0))) {
        Ok((v, new)) => {
            vm.arrays_changed(new);
            v as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

pub(crate) extern "C" fn jit_ste2(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64, v: i64) {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 2).and_then(|arr| arr.off([i, j].into_iter(), 2).map(|o| (arr.set(o, v as u64), arr.view.len2[0] != 0))) {
        Ok(((), new)) => vm.arrays_changed(new),
        Err(c) => ctx.err = c,
    }
}

/// An array that native code passed to a native function (`mir::Arg::Arr`).
fn jit_array<'a>(p: i64) -> &'a mut Arr {
    // SAFETY: the address comes from the VM's array table; only the VM frees or replaces
    // an array, and native code leaves to the VM first (its frames are VM frames then)
    unsafe { &mut *(p as *mut Arr) }
}

fn jit_array_get(ctx: *mut qb_jit::Ctx, p: i64, at: &[i64]) -> i64 {
    let arr = jit_array(p);
    match arr.off(at.iter().copied(), at.len()) {
        Ok(o) => arr.get(o) as i64,
        Err(c) => {
            host_vm(ctx).0.err = c;
            0
        }
    }
}

fn jit_array_set(ctx: *mut qb_jit::Ctx, p: i64, at: &[i64], v: i64) {
    let arr = jit_array(p);
    match arr.off(at.iter().copied(), at.len()) {
        Ok(o) => arr.set(o, v as u64),
        Err(c) => host_vm(ctx).0.err = c,
    }
}

pub(crate) extern "C" fn jit_lde1p(ctx: *mut qb_jit::Ctx, p: i64, i: i64) -> i64 {
    jit_array_get(ctx, p, &[i])
}

pub(crate) extern "C" fn jit_ste1p(ctx: *mut qb_jit::Ctx, p: i64, i: i64, v: i64) {
    jit_array_set(ctx, p, &[i], v)
}

pub(crate) extern "C" fn jit_lde2p(ctx: *mut qb_jit::Ctx, p: i64, i: i64, j: i64) -> i64 {
    jit_array_get(ctx, p, &[i, j])
}

pub(crate) extern "C" fn jit_ste2p(ctx: *mut qb_jit::Ctx, p: i64, i: i64, j: i64, v: i64) {
    jit_array_set(ctx, p, &[i, j], v)
}

/// LBOUND / UBOUND (`upper`) of dimension `dim` of array operand `a`.
pub(crate) extern "C" fn jit_bound(ctx: *mut qb_jit::Ctx, a: i64, dim: i64, upper: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let i = vm.arr_index(a as R, vm.ab);
    host_bound(ctx, vm.arrs[i].as_deref(), dim, upper)
}

/// The same for an array parameter of a native function.
pub(crate) extern "C" fn jit_boundp(ctx: *mut qb_jit::Ctx, p: i64, dim: i64, upper: i64) -> i64 {
    host_bound(host_vm(ctx).0, Some(jit_array(p)), dim, upper)
}

fn host_bound(ctx: &mut qb_jit::Ctx, arr: Option<&Arr>, dim: i64, upper: i64) -> i64 {
    match arr.map_or(Err(9), |a| a.bound(dim, upper != 0)) {
        Ok(v) => v,
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

pub(crate) extern "C" fn jit_lde1g(ctx: *mut qb_jit::Ctx, a: i64, i: i64) -> i64 {
    jit_lde1(ctx, a | G as i64, i)
}

pub(crate) extern "C" fn jit_ste1g(ctx: *mut qb_jit::Ctx, a: i64, i: i64, v: i64) {
    jit_ste1(ctx, a | G as i64, i, v)
}

pub(crate) extern "C" fn jit_lde2g(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) -> i64 {
    jit_lde2(ctx, a | G as i64, i, j)
}

pub(crate) extern "C" fn jit_ste2g(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64, v: i64) {
    jit_ste2(ctx, a | G as i64, i, j, v)
}

// Native code reads `Option<ArrBox>` table entries as plain pointers
// (no native code in a browser build, where pointers are 4 bytes).
#[cfg(not(target_arch = "wasm32"))]
const _: () = assert!(core::mem::size_of::<Option<ArrBox>>() == 8);

/// The VM entry points native code calls (same addresses for JIT and AOT code
/// of this executable).
pub(crate) fn vm_hosts() -> crate::jit::Hosts {
    crate::jit::Hosts { vm_op, view_off: core::mem::offset_of!(Arr, view) as u32, strs: str_layout(), plot: crate::rt::display::PLOT }
}

/// Where a `Vec<u8>` keeps the address and the number of its bytes: Rust does not
/// fix the order of its fields, so one with three different values is looked at.
#[cfg(not(target_arch = "wasm32"))]
fn str_layout() -> qb_jit::mir::StrLayout {
    static LAYOUT: std::sync::OnceLock<qb_jit::mir::StrLayout> = std::sync::OnceLock::new();
    const _: () = assert!(core::mem::size_of::<Vec<u8>>() == 24);
    *LAYOUT.get_or_init(|| {
        let mut v: Vec<u8> = Vec::with_capacity(64);
        v.extend_from_slice(b"abc");
        // SAFETY: a Vec is three initialised 8-byte words (checked above)
        let w = unsafe { core::ptr::read((&raw const v).cast::<[u64; 3]>()) };
        let at = |x: u64| w.iter().position(|&y| y == x).expect("a Vec holds its address and length") as u32 * 8;
        qb_jit::mir::StrLayout { stride: 24, ptr: at(v.as_ptr() as u64), len: at(v.len() as u64) }
    })
}

/// (no native code in a browser)
#[cfg(target_arch = "wasm32")]
fn str_layout() -> qb_jit::mir::StrLayout {
    qb_jit::mir::StrLayout::default()
}

impl Vm<'_, '_> {
    /// Native code asked the host for an element it can reach itself (`new`): the array
    /// was made after it read its view, so it has to leave once and read it again.
    fn arrays_changed(&self, new: bool) {
        if new {
            self.ev.pending.fetch_or(1 << ARRAYS_EV, Ordering::Release);
        }
    }

    /// String operand `r` of native code; `addr` is where a string in memory is (its
    /// register is not in the VM's window).
    fn native_str(&self, r: i64, addr: i64) -> &[u8] {
        let r = r as R;
        if r & K == 0 && r & M != 0 { self.mem.peek_str(addr as u64) } else { self.sget(r) }
    }
}

/// `r` as a host function's result: the error goes to the context.
fn host_try(ctx: &mut qb_jit::Ctx, r: Result<(), i32>) {
    if let Err(c) = r {
        ctx.err = c;
    }
}

/// Native `Ins::Concat`.
pub(crate) extern "C" fn jit_concat(ctx: *mut qb_jit::Ctx, d: i64, a: i64, b: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.concat(d as R, a as R, b as R));
}

/// Native `Ins::MovS` and `Ins::GetGS` (`s` is the module-level string then).
pub(crate) extern "C" fn jit_movs(ctx: *mut qb_jit::Ctx, d: i64, s: i64) {
    let (_, vm) = host_vm(ctx);
    let src: *const [u8] = vm.sget(s as R);
    let dst = vm.sdst(d as R);
    if !std::ptr::eq(dst.as_ptr(), src.cast()) {
        // SAFETY: distinct buffers (checked above; empty ones hold nothing)
        refill(dst, unsafe { &*src });
    }
}

/// Native `Ins::TakeS`.
pub(crate) extern "C" fn jit_takes(ctx: *mut qb_jit::Ctx, d: i64, s: i64) {
    host_vm(ctx).1.take_s(d as R, s as R);
}

/// Native `Ins::SetGS`.
pub(crate) extern "C" fn jit_setgs(ctx: *mut qb_jit::Ctx, g: i64, s: i64) {
    host_vm(ctx).1.set_gs(g as R, s as R);
}

/// Native `Ins::AppGS`.
pub(crate) extern "C" fn jit_appgs(ctx: *mut qb_jit::Ctx, g: i64, a: i64, b: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.app_gs(g as R, a as R, b as R));
}

/// Native `Ins::Chr`.
pub(crate) extern "C" fn jit_chr(ctx: *mut qb_jit::Ctx, d: i64, c: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.chr(d as R, c));
}

/// Native `Ins::Mid` (without a length: the largest) and `Ins::Left` (from 1).
pub(crate) extern "C" fn jit_mids(ctx: *mut qb_jit::Ctx, d: i64, s: i64, start: i64, n: i64) {
    let (_, vm) = host_vm(ctx);
    let (d, s) = (d as R, s as R);
    let (from, to) = rt::builtins::mid_range(vm.sget(s).len(), start, (n != i64::MAX).then_some(n));
    vm.ssub(d, s, from, to);
}

/// Native `Ins::Right`.
pub(crate) extern "C" fn jit_rights(ctx: *mut qb_jit::Ctx, d: i64, s: i64, n: i64) {
    let (_, vm) = host_vm(ctx);
    let (d, s) = (d as R, s as R);
    let len = vm.sget(s).len();
    vm.ssub(d, s, len - n.clamp(0, len as i64) as usize, len);
}

/// Native `Ins::LdE1S`.
pub(crate) extern "C" fn jit_lde1s(ctx: *mut qb_jit::Ctx, d: i64, a: i64, i: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.ld_e1s(d as R, a as R, i));
}

/// Native `Ins::StE1S`.
pub(crate) extern "C" fn jit_ste1s(ctx: *mut qb_jit::Ctx, a: i64, i: i64, s: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.st_e1s(a as R, i, s as R));
}

/// Native `Ins::AppE1S`.
pub(crate) extern "C" fn jit_appe1s(ctx: *mut qb_jit::Ctx, a: i64, i: i64, s: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.app_e1s(a as R, i, s as R));
}

/// Native `Ins::Asc`.
pub(crate) extern "C" fn jit_asc(ctx: *mut qb_jit::Ctx, s: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.sget(s as R).first() {
        Some(&c) => i64::from(c),
        None => {
            ctx.err = 5;
            0
        }
    }
}

/// Native `Ins::Instr`; `how`: 1 = a start was given, 2 = _INSTRREV.
pub(crate) extern "C" fn jit_instr(ctx: *mut qb_jit::Ctx, start: i64, a: i64, b: i64, how: i64) -> i64 {
    let (_, vm) = host_vm(ctx);
    let find = if how & 2 != 0 { rt::builtins::qb_instrrev } else { rt::builtins::qb_instr };
    i64::from(find(start as i32, vm.sget(a as R), vm.sget(b as R), how & 1 != 0))
}

/// `a(i) c s` for an element of a string array: `Ins::LdE1S` and the comparison after it.
pub(crate) extern "C" fn jit_cmpes(ctx: *mut qb_jit::Ctx, c: i64, a: i64, i: i64, s: i64, sa: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let e: *const [u8] = match vm.arr(a as R, 1).and_then(|arr| arr.off1(i).map(|o| arr.strs()[o].as_slice())) {
        Ok(e) => e,
        Err(c) => {
            ctx.err = c;
            return 0;
        }
    };
    // SAFETY: looking up the other operand moves no string
    let t = crate::jit::cmp_of(c).test(unsafe { &*e }, vm.native_str(s, sa));
    if t { -1 } else { 0 }
}

/// `SWAP a(i), a(j)` in a string array.
pub(crate) extern "C" fn jit_swapes(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) {
    let (ctx, vm) = host_vm(ctx);
    let r = vm.arr(a as R, 1).and_then(|arr| {
        let (i, j) = (arr.off1(i)?, arr.off1(j)?);
        arr.strs().swap(i, j);
        Ok(())
    });
    host_try(ctx, r);
}

/// Native `LEN` of a string that is not a register.
pub(crate) extern "C" fn jit_slen(ctx: *mut qb_jit::Ctx, r: i64, a: i64) -> i64 {
    host_vm(ctx).1.native_str(r, a).len() as i64
}

/// Native `ASC(s, i)` of a string that is not a register, as `Ins::AscAt`.
pub(crate) extern "C" fn jit_sbyte(ctx: *mut qb_jit::Ctx, r: i64, a: i64, i: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match usize::try_from(i.wrapping_sub(1)).ok().and_then(|k| vm.native_str(r, a).get(k)) {
        Some(&c) => i64::from(c),
        None => {
            ctx.err = qb_runtime::error::code::ILLEGAL_FUNCTION_CALL;
            0
        }
    }
}

/// Native `RND`, as bits of a DOUBLE.
pub(crate) extern "C" fn jit_rnd(ctx: *mut qb_jit::Ctx) -> i64 {
    f64::from(host_vm(ctx).1.rt.rnd.rnd(None)).to_bits() as i64
}

/// The value of a host function that can fail: an error goes to the context.
fn host_result<T: Default>(ctx: &mut qb_jit::Ctx, r: Result<T, Stop>) -> T {
    r.unwrap_or_else(|Stop::Err(code)| {
        ctx.err = code;
        T::default()
    })
}

/// Native `PSET` / `PRESET`; the coordinates are bits of DOUBLEs.
pub(crate) extern "C" fn jit_pset(ctx: *mut qb_jit::Ctx, preset: i64, x: i64, y: i64, c: i64, passed: i64) {
    let (ctx, vm) = host_vm(ctx);
    let (x, y) = (f64::from_bits(x as u64) as f32, f64::from_bits(y as u64) as f32);
    let r = rt::display::pset(&mut vm.rt, preset != 0, x, y, c as u32, passed as i32);
    if r.is_ok() {
        rt::display::plot_target(&vm.rt, ctx);
    }
    host_result(ctx, r)
}

/// Native `POINT`, as bits of a DOUBLE.
pub(crate) extern "C" fn jit_point(ctx: *mut qb_jit::Ctx, x: i64, y: i64, passed: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let (x, y) = (f64::from_bits(x as u64) as f32, f64::from_bits(y as u64) as f32);
    let r = rt::display::point(&mut vm.rt, x, y, passed as i32);
    host_result(ctx, r).to_bits() as i64
}

/// Native `_MEMGET` / `_MEMPUT`: the address of `n` bytes at `o` in the block at `m`.
pub(crate) extern "C" fn jit_memgetp(ctx: *mut qb_jit::Ctx, m: i64, o: i64, n: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let r = rt::memx::getp(vm, m as u64, o, n);
    if r.is_ok()
        && let Ok(b) = rt::memx::blk(vm, m as u64)
    {
        (ctx.blk, ctx.blk_lock) = (m as u64, b.lock_offset as u64);
    }
    host_result(ctx, r) as i64
}

/// Native string compare: `a c b` on string operands (constants allowed), -1 / 0
/// like `Ins::CmpS`. `aa`, `ba`: see [`Vm::native_str`].
pub(crate) extern "C" fn jit_cmps(ctx: *mut qb_jit::Ctx, c: i64, a: i64, aa: i64, b: i64, ba: i64) -> i64 {
    let (_, vm) = host_vm(ctx);
    let t = crate::jit::cmp_of(c).test(vm.native_str(a, aa), vm.native_str(b, ba));
    if t {
        -1
    } else {
        0
    }
}

/// Native `ld.ref`: what reference `t` (a reference register's value, see
/// [`REF_TABLE`]) refers to, as register bits.
pub(crate) extern "C" fn jit_ldr(ctx: *mut qb_jit::Ctx, t: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.ref_of(t as u64).and_then(|x| vm.ref_ld(x)) {
        Ok(v) => v as i64,
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

/// Native `st.ref`.
pub(crate) extern "C" fn jit_str(ctx: *mut qb_jit::Ctx, t: i64, v: i64) {
    let (ctx, vm) = host_vm(ctx);
    if let Err(c) = vm.ref_of(t as u64).and_then(|x| vm.ref_st(x, v as u64)) {
        ctx.err = c;
    }
}

/// Native `aaddr` with one subscript: the address of an element of an array in
/// addressable memory (`a` = its descriptor reference), as `Ins::AAddrM`.
pub(crate) extern "C" fn jit_aaddr1(ctx: *mut qb_jit::Ctx, a: i64, i: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.mem.aaddr(a as u64, &[i]) {
        Ok(p) => {
            vm.arrays_changed(vm.mem.has_view(a as u64));
            p as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

/// Native `aaddr` with two subscripts.
pub(crate) extern "C" fn jit_aaddr2(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.mem.aaddr(a as u64, &[i, j]) {
        Ok(p) => {
            vm.arrays_changed(vm.mem.has_view(a as u64));
            p as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

fn xty(t: crate::bytecode::XTy) -> qb_ffi::Ty {
    use crate::bytecode::XTy as T;
    match t {
        T::Void => qb_ffi::Ty::Void,
        T::I8 => qb_ffi::Ty::I8,
        T::U8 => qb_ffi::Ty::U8,
        T::I16 => qb_ffi::Ty::I16,
        T::U16 => qb_ffi::Ty::U16,
        T::I32 => qb_ffi::Ty::I32,
        T::U32 => qb_ffi::Ty::U32,
        T::I64 => qb_ffi::Ty::I64,
        T::U64 => qb_ffi::Ty::U64,
        T::F32 => qb_ffi::Ty::F32,
        T::F64 => qb_ffi::Ty::F64,
        T::F80 => qb_ffi::Ty::F80,
        T::Ptr | T::Str => qb_ffi::Ty::Ptr,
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
