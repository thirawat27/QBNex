//! Run-time context shared by the VM, the JIT'd code and host functions.
//!
//! Native code reads/writes the `#[repr(C)]` fields at fixed offsets
//! (`offset_of!`), so field order here is ABI.

use core::sync::atomic::AtomicU32;
use std::ffi::c_void;
use std::mem::offset_of;

/// Return status of compiled code (and of the reference interpreter).
pub mod status {
    /// Function returned normally (END SUB/FUNCTION, EXIT SUB).
    pub const OK: u32 = 0;
    /// END / SYSTEM.
    pub const END: u32 = 1;
    /// QB error: `Ctx::err`, `Ctx::exit_pc` (pc of the failing statement).
    pub const ERROR: u32 = 2;
    /// Event pending at a poll point: VM continues at `Ctx::exit_pc`.
    pub const EVENT: u32 = 3;
    /// Native code cannot continue (unknown OSR entry, RETURN to a VM-only site):
    /// VM continues at `Ctx::exit_pc`.
    pub const DEOPT: u32 = 4;
}

/// QB error numbers used by compiled code.
pub mod qberr {
    pub const RETURN_WITHOUT_GOSUB: i32 = 3;
    pub const ILLEGAL_CALL: i32 = 5;
    pub const OVERFLOW: i32 = 6;
    pub const DIV_ZERO: i32 = 11;
}

/// A JIT frame left behind by an abnormal exit (innermost first). The VM
/// materialises it as a frame of `func` whose slots are at `frame`; when that
/// frame returns, the parent continues after the call at `ret_pc`, storing
/// the result (if `dst != NO_DST`) into its slot `dst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainRec {
    pub func: u32,
    pub frame: *mut u64,
    pub ret_pc: u32,
    pub dst: u32,
}

pub const NO_DST: u32 = u32::MAX;

#[repr(C)]
pub struct Ctx {
    /// Non-zero = an event (ON TIMER/KEY, Ctrl+Break, ...) is pending.
    pub event: AtomicU32,
    pub err: i32,
    pub exit_pc: u32,
    pub globals: *mut u64,
    /// Shared GOSUB return stack (VM pcs).
    pub gosub: *mut u32,
    pub gosub_len: u32,
    pub gosub_cap: u32,
    /// GOSUB stack base of the frame being entered at an OSR point.
    pub gosub_base: u32,
    pub _pad: u32,
    /// Frame arena for JIT-to-JIT calls: its end, and where the next frame goes when
    /// the calling function is not a `call_only` one (those know the end of their own
    /// frame). A frame takes [`crate::mir::Func::arena_len`] slots, which grows with
    /// the function, so the arena bounds the native stack as well. Empty at every
    /// `VmOp`: a function that is entered natively makes none.
    pub arena_top: *mut u64,
    pub arena_end: *mut u64,
    /// Host state (VM, runtime).
    pub user: *mut c_void,
    /// Event word polled by native code: pending = `*ev_ptr & ev_mask != 0`.
    /// Defaults to `&event` / all bits; a VM points it at its own pending word.
    pub ev_ptr: *const AtomicU32,
    pub ev_mask: u32,
    pub _pad2: u32,
    /// Embedder tables of array pointers (`VAElem`): entry = null or a
    /// pointer to a structure holding an [`ArrView`] at `view_off`.
    pub tables: [*mut u64; 2],
    /// Set by a `VmOp` callback before it returns: the (possibly moved)
    /// frame and globals of the code that called it. Native code reloads
    /// both after every `VmOp` (a VM call may grow and move its register file).
    pub frame: *mut u64,
    /// The image `Inst::Plot` draws on: its object, pixels and size (0 x 0: none, the
    /// host draws), and the bits that make every color count as opaque there. The
    /// host function of `Inst::Plot` sets them; anything that may change the image
    /// has to call [`Ctx::forget`].
    pub plot: *mut u8,
    pub plot_px: *mut u32,
    pub plot_w: u64,
    pub plot_h: u64,
    pub plot_force: u64,
    /// The `_MEM` variable the host function of `Inst::MemAt` checked last, and the
    /// address of its lock ([`Ctx::forget`] as well).
    pub blk: u64,
    pub blk_lock: u64,
    /// Views of the arrays in addressable memory (`Inst::MAddr`): entry `id`
    /// describes the array whose descriptor reference is `1 << 63 | id`.
    /// `mviews_len` = 0: every element address takes the host call.
    pub mviews: *const MemView,
    pub mviews_len: u64,
    /// Arrays of the embedder's string objects (`Inst::SLen`, `Inst::SByte`): those
    /// of the current frame, and the module-level ones.
    pub strs: [*const u8; 2],
    /// [`ArrView::NONE`], read in place of the view of an array that does not exist yet.
    pub no_view: ArrView,
    /// [`MemView::NONE`], for a descriptor that has no view.
    pub no_mview: MemView,
    // ---- not accessed by native code ----
    pub chain: Vec<ChainRec>,
    gosub_buf: Vec<u32>,
    arena_buf: Vec<u64>,
}

pub(crate) const OFF_EV_PTR: i32 = offset_of!(Ctx, ev_ptr) as i32;
pub(crate) const OFF_EV_MASK: i32 = offset_of!(Ctx, ev_mask) as i32;
pub(crate) const OFF_TABLES: i32 = offset_of!(Ctx, tables) as i32;
pub(crate) const OFF_FRAME: i32 = offset_of!(Ctx, frame) as i32;
pub(crate) const OFF_PLOT: i32 = offset_of!(Ctx, plot) as i32;
pub(crate) const OFF_PLOT_PX: i32 = offset_of!(Ctx, plot_px) as i32;
pub(crate) const OFF_PLOT_W: i32 = offset_of!(Ctx, plot_w) as i32;
pub(crate) const OFF_PLOT_H: i32 = offset_of!(Ctx, plot_h) as i32;
pub(crate) const OFF_PLOT_FORCE: i32 = offset_of!(Ctx, plot_force) as i32;
pub(crate) const OFF_BLK: i32 = offset_of!(Ctx, blk) as i32;
pub(crate) const OFF_BLK_LOCK: i32 = offset_of!(Ctx, blk_lock) as i32;
pub(crate) const OFF_NO_MVIEW: i32 = offset_of!(Ctx, no_mview) as i32;

/// Offsets of the fields of a `_MEM` variable native code reads (`Inst::MemAt`): the
/// address and size of the block, the id it was made with and the address of its lock,
/// whose first field is the id of the block that is alive.
pub const BLOCK_FIELDS: [i32; 4] = [0, 8, 16, 24];
pub(crate) const OFF_VIEW_DATA: i32 = offset_of!(ArrView, data) as i32;
pub(crate) const OFF_VIEW_LB: i32 = offset_of!(ArrView, lbound) as i32;
pub(crate) const OFF_VIEW_COUNT: i32 = offset_of!(ArrView, count) as i32;
pub(crate) const OFF_MVIEWS: i32 = offset_of!(Ctx, mviews) as i32;
pub(crate) const OFF_MVIEWS_LEN: i32 = offset_of!(Ctx, mviews_len) as i32;
pub(crate) const OFF_STRS: i32 = offset_of!(Ctx, strs) as i32;
pub(crate) const OFF_NO_VIEW: i32 = offset_of!(Ctx, no_view) as i32;
pub(crate) const OFF_MV_DATA: i32 = offset_of!(MemView, data) as i32;
pub(crate) const OFF_MV_ESIZE: i32 = offset_of!(MemView, esize) as i32;
pub(crate) const OFF_MV_NDIM: i32 = offset_of!(MemView, ndim) as i32;
pub(crate) const OFF_MV_LB: i32 = offset_of!(MemView, lbound) as i32;
pub(crate) const OFF_MV_LEN: i32 = offset_of!(MemView, len) as i32;

/// An array in addressable memory as native code sees it (see `Inst::MAddr`):
/// element `(i[, j])` is at `data + ((i - lbound[0]) + (j - lbound[1]) * len[0]) * esize`
/// (the first subscript varies fastest, as in QB64).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MemView {
    pub data: u64,
    pub esize: i64,
    /// 1 or 2 for a dimensioned array with storage; 0 = no fast path.
    pub ndim: i64,
    pub _pad: i64,
    pub lbound: [i64; 2],
    pub len: [i64; 2],
}

/// log2 of `size_of::<MemView>()` (native code scales the id by a shift).
pub const MEM_VIEW_SHIFT: u32 = 6;
const _: () = assert!(core::mem::size_of::<MemView>() == 1 << MEM_VIEW_SHIFT);

impl MemView {
    pub const NONE: MemView = MemView { data: 0, esize: 0, ndim: 0, _pad: 0, lbound: [0; 2], len: [0; 2] };
}

pub(crate) const OFF_VIEW_LB2: i32 = offset_of!(ArrView, lbound2) as i32;
pub(crate) const OFF_VIEW_LEN2: i32 = offset_of!(ArrView, len2) as i32;

/// Non-owning view of a 1-D or 2-D array an embedder keeps (see `Inst::VAElem`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ArrView {
    /// Null = no fast path (always take the slow host call).
    pub data: *mut u8,
    pub lbound: i64,
    /// Element count; 0 for arrays with more than one dimension.
    pub count: i64,
    /// 2-D arrays: lower bound and length of each dimension, the second
    /// subscript varying fastest; `len2[0]` is 0 for every other array.
    pub lbound2: [i64; 2],
    pub len2: [i64; 2],
}

impl ArrView {
    pub const NONE: ArrView = ArrView { data: core::ptr::null_mut(), lbound: 0, count: 0, lbound2: [0; 2], len2: [0; 2] };

    /// View of a 1-D array of `count` elements from `lbound`.
    pub fn one(data: *mut u8, lbound: i64, count: i64) -> ArrView {
        ArrView { data, lbound, count, ..ArrView::NONE }
    }

    /// View of a 2-D array (second subscript varying fastest).
    pub fn two(data: *mut u8, lbound2: [i64; 2], len2: [i64; 2]) -> ArrView {
        ArrView { data, lbound2, len2, ..ArrView::NONE }
    }
}
pub(crate) const OFF_ERR: i32 = offset_of!(Ctx, err) as i32;
pub(crate) const OFF_EXIT_PC: i32 = offset_of!(Ctx, exit_pc) as i32;
pub(crate) const OFF_GLOBALS: i32 = offset_of!(Ctx, globals) as i32;
pub(crate) const OFF_GOSUB: i32 = offset_of!(Ctx, gosub) as i32;
pub(crate) const OFF_GOSUB_LEN: i32 = offset_of!(Ctx, gosub_len) as i32;
pub(crate) const OFF_GOSUB_CAP: i32 = offset_of!(Ctx, gosub_cap) as i32;
pub(crate) const OFF_GOSUB_BASE: i32 = offset_of!(Ctx, gosub_base) as i32;
pub(crate) const OFF_ARENA_TOP: i32 = offset_of!(Ctx, arena_top) as i32;
pub(crate) const OFF_ARENA_END: i32 = offset_of!(Ctx, arena_end) as i32;

/// Every offset and size native code is compiled against, in one list: code
/// built ahead of time carries a hash of it (see the embedder's image
/// fingerprint), so a runner whose `Ctx` or views changed refuses old code
/// instead of running it against the wrong fields.
pub const LAYOUT: [i32; 44] = [
    OFF_EV_PTR,
    OFF_EV_MASK,
    OFF_TABLES,
    OFF_FRAME,
    OFF_PLOT,
    OFF_PLOT_PX,
    OFF_PLOT_W,
    OFF_PLOT_H,
    OFF_PLOT_FORCE,
    OFF_BLK,
    OFF_BLK_LOCK,
    OFF_NO_MVIEW,
    BLOCK_FIELDS[0],
    BLOCK_FIELDS[1],
    BLOCK_FIELDS[2],
    BLOCK_FIELDS[3],
    OFF_VIEW_DATA,
    OFF_VIEW_LB,
    OFF_VIEW_COUNT,
    OFF_MVIEWS,
    OFF_MVIEWS_LEN,
    OFF_STRS,
    OFF_NO_VIEW,
    OFF_MV_DATA,
    OFF_MV_ESIZE,
    OFF_MV_NDIM,
    OFF_MV_LB,
    OFF_MV_LEN,
    OFF_VIEW_LB2,
    OFF_VIEW_LEN2,
    OFF_ERR,
    OFF_EXIT_PC,
    OFF_GLOBALS,
    OFF_GOSUB,
    OFF_GOSUB_LEN,
    OFF_GOSUB_CAP,
    OFF_GOSUB_BASE,
    OFF_ARENA_TOP,
    OFF_ARENA_END,
    size_of::<Ctx>() as i32,
    size_of::<ArrView>() as i32,
    size_of::<MemView>() as i32,
    size_of::<ChainRec>() as i32,
    MEM_VIEW_SHIFT as i32,
];

impl Ctx {
    /// New context over `globals` (must outlive the context's use).
    pub fn new(globals: *mut u64) -> Box<Ctx> {
        Self::with_capacity(globals, 1 << 16, 1 << 20)
    }

    pub fn with_capacity(globals: *mut u64, gosub_cap: usize, arena_slots: usize) -> Box<Ctx> {
        let mut gosub_buf = vec![0u32; gosub_cap];
        let mut arena_buf = vec![0u64; arena_slots];
        let mut c = Box::new(Ctx {
            event: AtomicU32::new(0),
            err: 0,
            exit_pc: 0,
            globals,
            gosub: gosub_buf.as_mut_ptr(),
            gosub_len: 0,
            gosub_cap: gosub_cap as u32,
            gosub_base: 0,
            _pad: 0,
            arena_top: arena_buf.as_mut_ptr(),
            arena_end: arena_buf.as_mut_ptr_range().end,
            user: core::ptr::null_mut(),
            ev_ptr: core::ptr::null(),
            ev_mask: u32::MAX,
            tables: [core::ptr::null_mut(); 2],
            frame: core::ptr::null_mut(),
            plot: core::ptr::null_mut(),
            plot_px: core::ptr::null_mut(),
            plot_w: 0,
            plot_h: 0,
            plot_force: 0,
            blk: u64::MAX,
            blk_lock: 0,
            mviews: core::ptr::null(),
            mviews_len: 0,
            strs: [core::ptr::null(); 2],
            no_view: ArrView::NONE,
            no_mview: MemView::NONE,
            _pad2: 0,
            chain: Vec::new(),
            gosub_buf,
            arena_buf,
        });
        c.ev_ptr = &c.event;
        c
    }

    /// Is an event pending (what native code checks)?
    pub fn event_pending(&self) -> bool {
        // SAFETY: `ev_ptr` points at `self.event` or at a word the embedder keeps alive.
        unsafe { (*self.ev_ptr).load(core::sync::atomic::Ordering::Relaxed) & self.ev_mask != 0 }
    }

    /// Current GOSUB stack (VM pcs), bottom first.
    pub fn gosub_stack(&self) -> &[u32] {
        &self.gosub_buf[..self.gosub_len as usize]
    }

    /// Clears error/exit state and the deopt chain (frames in the arena are released).
    pub fn reset_exit(&mut self) {
        self.err = 0;
        self.exit_pc = 0;
        self.chain.clear();
        self.arena_top = self.arena_buf.as_mut_ptr();
        self.forget();
    }

    /// The embedder did something that may have changed the image `Inst::Plot` draws on
    /// or the `_MEM` variable `Inst::MemAt` read: the next one asks the host again.
    #[inline]
    pub fn forget(&mut self) {
        self.plot_w = 0;
        self.plot_h = 0;
        self.blk = u64::MAX;
    }
}

// Import name of each runtime helper below, written once: the constant native code
// imports it by and the `export_name` of the helper (feature `native-syms`) both
// expand the same macro.
macro_rules! sym_qbr_f64 {
    () => {
        "qb_jit_qbr_f64"
    };
}
macro_rules! sym_pow_f64 {
    () => {
        "qb_jit_pow_f64"
    };
}
macro_rules! sym_zero_slots {
    () => {
        "qb_jit_zero_slots"
    };
}
macro_rules! sym_chain_push {
    () => {
        "qb_jit_chain_push"
    };
}
pub const SYM_QBR_F64: &str = sym_qbr_f64!();
pub const SYM_POW_F64: &str = sym_pow_f64!();
pub const SYM_ZERO_SLOTS: &str = sym_zero_slots!();
pub const SYM_CHAIN_PUSH: &str = sym_chain_push!();

/// Import name of the VM callback (`mir::Module::vm_op`), for the embedder's
/// `export_name` (feature `native-syms`).
#[doc(hidden)]
#[macro_export]
macro_rules! vm_op_symbol {
    () => {
        "qb_vm_op"
    };
}
pub const SYM_VM_OP: &str = vm_op_symbol!();

/// Import name of host function `$i` of a module (`concat!` of a literal), for
/// the embedder's `export_name` (feature `native-syms`).
#[doc(hidden)]
#[macro_export]
macro_rules! host_symbol {
    ($i:literal) => {
        concat!("qb_host_", $i)
    };
}

/// Import name of host function `i` of a module (same as [`host_symbol!`]).
pub fn host_symbol(i: u32) -> String {
    format!("{}{i}", host_symbol!(""))
}

/// Every runtime helper native code may call: (import name, address).
pub fn runtime_symbols() -> [(&'static str, usize); 4] {
    [
        (SYM_QBR_F64, qbr_f64 as *const () as usize),
        (SYM_POW_F64, pow_f64 as *const () as usize),
        (SYM_ZERO_SLOTS, zero_slots as *const () as usize),
        (SYM_CHAIN_PUSH, chain_push as *const () as usize),
    ]
}

/// Called by native code when a callee left abnormally.
#[cfg_attr(feature = "native-syms", unsafe(export_name = sym_chain_push!()))]
pub(crate) extern "C" fn chain_push(ctx: *mut Ctx, func: u32, frame: *mut u64, ret_pc: u32, dst: u32) {
    // SAFETY: native code passes the context it was entered with.
    let ctx = unsafe { &mut *ctx };
    ctx.chain.push(ChainRec { func, frame, ret_pc, dst });
}

/// Zeroes `n` slots (fresh callee frame).
#[cfg_attr(feature = "native-syms", unsafe(export_name = sym_zero_slots!()))]
pub(crate) extern "C" fn zero_slots(p: *mut u64, n: u64) {
    // SAFETY: native code passes a frame inside the arena with `n` slots.
    unsafe { core::ptr::write_bytes(p, 0, n as usize) };
}

#[cfg_attr(feature = "native-syms", unsafe(export_name = sym_pow_f64!()))]
pub extern "C" fn pow_f64(a: f64, b: f64) -> f64 {
    a.powf(b)
}

/// `qb_runtime::round::qb_qbr_f64` (exact QB rounding to INTEGER64).
#[cfg_attr(feature = "native-syms", unsafe(export_name = sym_qbr_f64!()))]
pub(crate) extern "C" fn qbr_f64(v: f64) -> i64 {
    qb_runtime::round::qb_qbr_f64(v)
}

#[cfg(test)]
mod tests {
    use super::{BLOCK_FIELDS, LAYOUT};

    /// Native code reads all four fields of a memory block.
    #[test]
    fn the_layout_lists_every_field_of_a_memory_block() {
        assert!(LAYOUT.windows(BLOCK_FIELDS.len()).any(|w| w == BLOCK_FIELDS));
    }
}
