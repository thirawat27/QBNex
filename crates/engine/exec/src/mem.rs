//! Addressable memory for QIR programs that need it (TYPE, `STRING * n`,
//! pointer arithmetic, GET/PUT of variables). Storage layout:
//!
//! - every memory-backed variable, array descriptor and array data area is a
//!   block; a pointer to variable or element storage is its real address (so
//!   `_MEM`, `_OFFSET` arithmetic and qb-runtime routines work on it, as in
//!   QB64); an array descriptor reference is `ARR_TAG | block id`
//! - a `str` slot in memory is an 8-byte handle into `strs` (0 = empty string)
//! - element layout: first subscript varies fastest (QB64)

use qb_runtime::error::code;
use crate::bytecode::{DimMode, MTy, MVar, TypeStrs, VGroup, ALL_STRS, NO_STRS, TYPE_STRS};
use qb_jit::ctx::MemView;
use qb_runtime::mem::{free_mem_lock, new_mem_lock, MemLock, LOCK_SCOPE};
use std::collections::BTreeMap;

pub(crate) enum Block {
    /// (`strs`: the string handles in it, see `MVar::strs`)
    Bytes { data: Vec<u8>, strs: u32 },
    /// the variables of `Module::vgroups[group]` (one call's `NewVA`)
    Frame { data: Vec<u8>, group: u32 },
    Arr(MArr),
    Free,
}

/// The bytes of an array freed while a SUB/FUNCTION was active, see `Mem::retired`.
struct Retired {
    bytes: Vec<u8>,
    /// the string handles in them (`MVar::strs`)
    strs: u32,
    /// The strings before this byte moved to the array's new storage (REDIM _PRESERVE).
    moved: usize,
}

pub(crate) struct MArr {
    esize: u32,
    strs: u32,
    dims: Vec<(i64, i64)>,
    data: Option<u32>,
    /// static array (`dims`): a second DIM keeps it, ERASE only clears it
    fixed: bool,
    /// ERASEd: no implicit `DIM name(10)` on its next use (subscript out of range)
    erased: bool,
}

#[derive(Default)]
pub(crate) struct Mem {
    blocks: Vec<Block>,
    free_blocks: Vec<u32>,
    strs: Vec<Vec<u8>>,
    free_strs: Vec<u64>,
    /// Capacity of the buffers that freed string handles keep (`FREE_STR_KEEP_TOTAL` at most).
    kept_str_bytes: usize,
    /// Set by the VM while a SUB/FUNCTION is active: the bytes of an array that is
    /// redimensioned or erased go to `retired` and are not freed at once. A BYREF
    /// parameter is the address of an element, and the callee (or a SUB it calls)
    /// may REDIM that SHARED array: the parameter then points into these bytes.
    pub(crate) keep_freed: bool,
    /// `OPTION BASE`: lower bound of an array used without DIM
    pub(crate) option_base: i64,
    /// Bytes of arrays freed while a SUB/FUNCTION was active (see `keep_freed`). The
    /// string handles in them stay allocated until the
    /// bytes are dropped: a parameter that points into the bytes is a string slot
    /// of its own, and a handle given back early went to the next new string, so
    /// storing through the parameter overwrote that other string.
    retired: Vec<Retired>,
    /// Storage of freed variables, by size (`VAR_POOL_MAX` bytes at most): `new_var`
    /// takes it zeroed instead of a new allocation. Every SUB/FUNCTION call creates
    /// the memory-backed variables of its frame (BYREF arguments, TYPE locals) and
    /// frees them at the return, so this is the hottest allocation of most programs.
    var_pool: Vec<Vec<Vec<u8>>>,
    /// `Module::vgroups` and `Module::type_strs`: where string handles are
    pub(crate) groups: Vec<VGroup>,
    pub(crate) type_strs: Vec<TypeStrs>,
    /// What native code reads to address array elements without a call: entry
    /// `id` describes the array block `id` (`MemView::NONE` for every other
    /// block). A fixed number of entries, so the table never moves; arrays with
    /// a larger id take the host call.
    views: Box<[MemView]>,
    /// Locks of the `_MEM` blocks over variables and arrays: the first address of the
    /// storage they lie in, its end address and the lock, which ends with the storage.
    /// Empty in a program without `_MEM(variable)`.
    locks: BTreeMap<u64, (u64, *mut MemLock)>,
    /// The same for the characters of variable-length strings, by string handle: until
    /// the string is assigned again.
    str_locks: BTreeMap<u64, *mut MemLock>,
    pub(crate) objects: crate::objects::Objects,
}

/// Arrays whose element addresses native code computes inline (block ids below this).
const MEM_VIEWS: usize = 4096;

/// Largest buffer a freed string handle keeps for its next string.
const FREE_STR_KEEP: usize = 1 << 14;
/// Most bytes all freed string handles keep together: without a bound, ERASE of an
/// array of 100 000 strings of 10 KB kept its whole gigabyte for the rest of the run.
const FREE_STR_KEEP_TOTAL: usize = 1 << 22;

/// Largest variable whose storage `Mem::var_pool` keeps, and how many per size.
const VAR_POOL_MAX: usize = 1 << 16;
const VAR_POOL_PER_SIZE: usize = 64;

/// Tag of an array-descriptor reference; every other pointer is a real address.
pub(crate) const ARR_TAG: u64 = 1 << 63;
/// Tag of a reference to an object in a string slot (`objects.rs`); a string handle never
/// has it.
pub(crate) const OBJ_TAG: u64 = 1 << 63;

type R<T> = Result<T, i32>;

/// `n` (> 0) zero bytes, or None when the system has not the room: `vec![0; n]`
/// ends the process instead, so DIM of a large array on a small machine could not
/// be caught with ON ERROR. Zeroed allocation keeps the pages untouched until used.
fn zeroed(n: usize) -> Option<Vec<u8>> {
    let layout = std::alloc::Layout::array::<u8>(n).ok().filter(|l| l.size() > 0)?;
    // SAFETY: the layout has a nonzero size
    let p = unsafe { std::alloc::alloc_zeroed(layout) };
    if p.is_null() {
        return None;
    }
    // SAFETY: `p` comes from the global allocator with the layout of `n` bytes of
    // alignment 1, and all `n` bytes are initialized (zero)
    Some(unsafe { Vec::from_raw_parts(p, n, n) })
}

/// First address and end address of `data`.
fn span(data: &[u8]) -> (u64, u64) {
    let lo = data.as_ptr() as u64;
    (lo, lo + data.len() as u64)
}

/// A lock for `_MEM` blocks over a variable: `_MEMFREE` of one of them does not free it.
fn scope_lock() -> *mut MemLock {
    let lock = new_mem_lock();
    // SAFETY: fresh lock from the pool, not yet shared.
    unsafe { (*lock).type_ = LOCK_SCOPE };
    lock
}

impl Mem {
    pub(crate) fn new() -> Mem {
        Mem { strs: vec![Vec::new()], views: vec![MemView::NONE; MEM_VIEWS].into_boxed_slice(), ..Mem::default() }
    }

    /// The element views native code reads (see `views`).
    pub(crate) fn views(&self) -> &[MemView] {
        &self.views
    }

    /// Whether native code can address the elements of array `desc` itself.
    pub(crate) fn has_view(&self, desc: u64) -> bool {
        self.views.get((desc & !ARR_TAG) as usize).is_some_and(|v| v.ndim != 0)
    }

    /// Brings the view of block `id` up to date with its array (if it is one).
    fn sync_view(&mut self, id: u32) {
        if id as usize >= self.views.len() {
            return;
        }
        let v = match self.blocks.get(id as usize) {
            Some(Block::Arr(a)) => match (a.data, a.dims.as_slice()) {
                (Some(d), dims @ ([_] | [_, _])) => {
                    let mut v = MemView { data: 0, esize: i64::from(a.esize), ndim: dims.len() as i64, ..MemView::NONE };
                    for (k, (lo, hi)) in dims.iter().enumerate() {
                        v.lbound[k] = *lo;
                        v.len[k] = hi - lo + 1;
                    }
                    v.data = self.block_addr(d);
                    v
                }
                _ => MemView::NONE,
            },
            _ => MemView::NONE,
        };
        self.views[id as usize] = v;
    }

    fn alloc(&mut self, b: Block) -> u32 {
        if let Some(i) = self.free_blocks.pop() {
            self.blocks[i as usize] = b;
            i
        } else {
            self.blocks.push(b);
            (self.blocks.len() - 1) as u32
        }
    }

    /// (first address, end address) of the storage of a variable or an array.
    pub(crate) fn var_range(&self, id: u32) -> Option<(u64, u64)> {
        match self.blocks.get(id as usize)? {
            Block::Bytes { data, .. } | Block::Frame { data, .. } => Some(span(data)),
            Block::Arr(a) => self.var_range(a.data?),
            Block::Free => None,
        }
    }

    /// The lock of the `_MEM` blocks over the storage that has the address `p`; None when
    /// no variable or array has it.
    pub(crate) fn lock_at(&mut self, p: u64) -> Option<*mut MemLock> {
        if let Some((_, &(end, lock))) = self.locks.range(..=p).next_back()
            && p < end
        {
            return Some(lock);
        }
        let blocks = self.blocks.iter().rev().filter_map(|b| match b {
            Block::Bytes { data, .. } | Block::Frame { data, .. } => Some(span(data)),
            _ => None,
        });
        let (lo, hi) = blocks.chain(self.retired.iter().map(|r| span(&r.bytes))).find(|(lo, hi)| (*lo..*hi).contains(&p))?;
        let lock = scope_lock();
        self.locks.insert(lo, (hi, lock));
        Some(lock)
    }

    /// The lock of the `_MEM` blocks over the characters of the string in slot `p`; None
    /// for "".
    pub(crate) fn str_lock(&mut self, p: u64) -> R<Option<*mut MemLock>> {
        let h = self.ld(MTy::U64, p)?;
        Ok((h != 0).then(|| *self.str_locks.entry(h).or_insert_with(scope_lock)))
    }

    /// The storage that begins at `lo` is given back: the `_MEM` blocks over it end.
    /// True when there were some.
    fn end_lock(&mut self, lo: u64) -> bool {
        if !self.locks.is_empty()
            && let Some((_, lock)) = self.locks.remove(&lo)
        {
            // SAFETY: a lock of `scope_lock`, given up once
            unsafe { free_mem_lock(lock) };
            return true;
        }
        false
    }

    /// The string with handle `h` changes or goes: the `_MEM` blocks over it end.
    #[inline]
    fn end_str_lock(&mut self, h: u64) {
        if !self.str_locks.is_empty()
            && let Some(lock) = self.str_locks.remove(&h)
        {
            // SAFETY: as in `end_lock`
            unsafe { free_mem_lock(lock) };
        }
    }

    /// Frees a variable's block (id from `new_var`).
    pub(crate) fn free_var(&mut self, id: u32) {
        self.free(id);
    }

    fn block_addr(&self, id: u32) -> u64 {
        match &self.blocks[id as usize] {
            Block::Bytes { data, .. } | Block::Frame { data, .. } => data.as_ptr() as u64,
            _ => 0,
        }
    }

    fn free(&mut self, i: u32) {
        let Some(slot) = self.blocks.get_mut(i as usize) else { return };
        let b = std::mem::replace(slot, Block::Free);
        match b {
            Block::Bytes { data, strs } => {
                let strs = self.own_strs(&data, strs);
                self.end_lock(data.as_ptr() as u64);
                self.free_handles(&data, strs);
                self.pool_var(data);
            }
            Block::Frame { data, group } => {
                let shared = self.end_lock(data.as_ptr() as u64);
                if let Some(g) = self.groups.get_mut(group as usize) {
                    // (taken out for the calls, and put back: nothing is copied)
                    let g = std::mem::take(g);
                    self.free_handles_at(&data, &g.strs);
                    if !shared {
                        self.free_handles_at(&data, &g.fields);
                    }
                    self.groups[group as usize] = g;
                }
                self.pool_var(data);
            }
            Block::Arr(a) => {
                if let Some(d) = a.data {
                    self.free(d);
                }
            }
            Block::Free => return,
        }
        self.sync_view(i);
        self.free_blocks.push(i);
    }

    /// Frees the data block of an array; see [`Mem::keep_freed`].
    fn free_data(&mut self, i: u32) {
        if self.keep_freed
            && let Some(Block::Bytes { data, strs }) = self.blocks.get_mut(i as usize)
        {
            let (bytes, strs) = (std::mem::take(data), *strs);
            let strs = self.own_strs(&bytes, strs);
            self.blocks[i as usize] = Block::Free;
            self.free_blocks.push(i);
            self.retire(Retired { bytes, strs, moved: 0 });
            return;
        }
        self.free(i);
    }

    /// Keeps the bytes of a freed array while a SUB/FUNCTION is active (with the
    /// string handles in them, see `retired`); otherwise frees them now.
    fn retire(&mut self, r: Retired) {
        self.end_lock(r.bytes.as_ptr() as u64);
        if self.keep_freed && !r.bytes.is_empty() {
            self.retired.push(r);
        } else {
            self.free_handles(&r.bytes[r.moved..], r.strs);
        }
    }

    /// The string handles (`MVar::strs`) that go with the storage `data`: not the STRING
    /// fields of a TYPE while a `_MEM` block is over it. `_MEMCOPY` may have copied their
    /// handles to another variable, which still names the strings.
    fn own_strs(&self, data: &[u8], strs: u32) -> u32 {
        if strs >= TYPE_STRS && self.locks.contains_key(&(data.as_ptr() as u64)) { NO_STRS } else { strs }
    }

    /// Frees the strings of the storage `bytes` that `strs` (`MVar::strs`) tells.
    fn free_handles(&mut self, bytes: &[u8], strs: u32) {
        match strs {
            NO_STRS => {}
            ALL_STRS => {
                for c in bytes.as_chunks::<8>().0 {
                    self.free_str(u64::from_le_bytes(*c));
                }
            }
            t => {
                let i = (t - TYPE_STRS) as usize;
                let Some(t) = self.type_strs.get_mut(i).map(std::mem::take) else { return };
                for element in bytes.chunks_exact(t.size.max(1) as usize) {
                    self.free_handles_at(element, &t.at);
                }
                self.type_strs[i] = t;
            }
        }
    }

    /// Frees the strings whose handles are at the offsets `at` of `bytes`.
    fn free_handles_at(&mut self, bytes: &[u8], at: &[u32]) {
        for &a in at {
            if let Some(h) = bytes.get(a as usize..).and_then(|b| b.first_chunk::<8>()) {
                self.free_str(u64::from_le_bytes(*h));
            }
        }
    }

    pub(crate) fn has_retired(&self) -> bool {
        !self.retired.is_empty()
    }

    /// (first address, end address) of the retired array bytes.
    pub(crate) fn retired_spans(&self) -> Vec<(u64, u64)> {
        self.retired.iter().map(|r| span(&r.bytes)).collect()
    }

    /// Frees the retired array bytes that none of the addresses `held` points into, with
    /// the strings they hold.
    pub(crate) fn prune_retired(&mut self, held: &[u64]) {
        let all = std::mem::take(&mut self.retired);
        for mut r in all {
            let (lo, hi) = span(&r.bytes);
            let mut at: Vec<usize> = held.iter().filter(|v| (lo..hi).contains(*v)).map(|v| (v - lo) as usize).collect();
            if !at.is_empty() {
                if r.moved != 0 {
                    self.copy_moved(&mut r, &mut at);
                }
                self.retired.push(r);
                continue;
            }
            // (a block over a BYREF parameter that pointed into them)
            self.end_lock(lo);
            self.free_handles(&r.bytes[r.moved..], r.strs);
        }
    }

    /// The strings of the first `r.moved` bytes belong to the new storage of the array now.
    /// The elements that an address points into (`held`: offsets) get copies of theirs: a
    /// parameter read "" after a REDIM _PRESERVE. Nothing reaches the other elements.
    fn copy_moved(&mut self, r: &mut Retired, held: &mut Vec<usize>) {
        let moved = std::mem::take(&mut r.moved);
        let (size, fields) = match r.strs {
            NO_STRS => return,
            ALL_STRS => (8, vec![0]),
            t => match self.type_strs.get((t - TYPE_STRS) as usize) {
                Some(t) => (t.size.max(1) as usize, t.at.clone()),
                None => return,
            },
        };
        held.iter_mut().for_each(|at| *at /= size);
        held.sort_unstable();
        held.dedup();
        for (i, element) in r.bytes[..moved].chunks_exact_mut(size).enumerate() {
            let held = held.binary_search(&i).is_ok();
            for &f in &fields {
                if let Some(slot) = element.get_mut(f as usize..).and_then(|b| b.first_chunk_mut::<8>()) {
                    let h = std::mem::take(slot);
                    if held {
                        let s = self.strs.get(u64::from_le_bytes(h) as usize).cloned().unwrap_or_default();
                        *slot = self.new_str(&s).to_le_bytes();
                    }
                }
            }
        }
    }

    /// Strings kept in memory-backed variables and arrays now.
    pub(crate) fn live_strings(&self) -> Vec<&[u8]> {
        (1..self.strs.len()).filter(|i| !self.free_strs.contains(&(*i as u64))).map(|i| self.strs[i].as_slice()).collect()
    }

    pub(crate) fn free_str(&mut self, h: u64) {
        if h & OBJ_TAG != 0 {
            self.release(h);
        } else if h != 0 && (h as usize) < self.strs.len() {
            self.end_str_lock(h);
            // a small buffer stays with the handle for the next new_str, while the
            // kept buffers stay under their total
            let v = &mut self.strs[h as usize];
            let cap = v.capacity();
            if cap > FREE_STR_KEEP || self.kept_str_bytes + cap > FREE_STR_KEEP_TOTAL {
                *v = Vec::new();
            } else {
                v.clear();
                self.kept_str_bytes += cap;
            }
            self.free_strs.push(h);
        }
    }

    /// The handle of a copy of the string `h`.
    pub(crate) fn copy_str(&mut self, h: u64) -> u64 {
        let s = self.strs.get(h as usize).cloned().unwrap_or_default();
        self.new_str(&s)
    }

    fn new_str(&mut self, s: &[u8]) -> u64 {
        if s.is_empty() {
            return 0;
        }
        if let Some(h) = self.free_strs.pop() {
            let v = &mut self.strs[h as usize];
            self.kept_str_bytes = self.kept_str_bytes.saturating_sub(v.capacity());
            v.clear();
            v.extend_from_slice(s);
            h
        } else {
            self.strs.push(s.to_vec());
            (self.strs.len() - 1) as u64
        }
    }

    /// Keeps the storage of a freed block for `new_var` (see `var_pool`).
    fn pool_var(&mut self, data: Vec<u8>) {
        let n = data.len();
        if n == 0 || n > VAR_POOL_MAX || data.capacity() != n {
            return;
        }
        if self.var_pool.len() <= n {
            self.var_pool.resize_with(n + 1, Vec::new);
        }
        let p = &mut self.var_pool[n];
        if p.len() < VAR_POOL_PER_SIZE {
            p.push(data);
        }
    }

    /// New zero-initialized storage for the variables of group `g` (`size` bytes):
    /// (pointer, block id).
    pub(crate) fn new_frame(&mut self, g: u32, size: u32) -> (u64, u32) {
        let n = size.max(1) as usize;
        let data = match self.var_pool.get_mut(n).and_then(Vec::pop) {
            Some(mut d) => {
                d.fill(0);
                d
            }
            None => vec![0; n],
        };
        let id = self.alloc(Block::Frame { data, group: g });
        (self.block_addr(id), id)
    }

    /// New zero-initialized storage for a variable: (pointer, block id).
    pub(crate) fn new_var(&mut self, v: &MVar) -> (u64, u32) {
        if v.array {
            let id = self.alloc(Block::Arr(MArr { esize: v.size, strs: v.strs, dims: vec![], data: None, fixed: false, erased: false }));
            return (ARR_TAG | u64::from(id), id);
        }
        let n = v.size.max(1) as usize;
        let data = match self.var_pool.get_mut(n).and_then(Vec::pop) {
            Some(mut d) => {
                d.fill(0);
                d
            }
            None => vec![0; n],
        };
        let id = self.alloc(Block::Bytes { data, strs: v.strs });
        (self.block_addr(id), id)
    }

    /// `len` bytes at the real address `p` (as in QB64, addresses are
    /// not checked beyond null and array references).
    pub(crate) fn bytes(&mut self, p: u64, len: usize) -> R<&mut [u8]> {
        if p == 0 || p & ARR_TAG != 0 {
            return Err(code::ILLEGAL_FUNCTION_CALL);
        }
        // SAFETY: QIR pointers come from addr/aaddr/padd on live storage (or
        // _MEM blocks of qb-runtime); validated programs keep them in range.
        Ok(unsafe { std::slice::from_raw_parts_mut(p as *mut u8, len) })
    }

    /// Numeric load: register bits (integers sign/zero-extended, floats as f64).
    /// A `_FLOAT` comes as the f64 bits of its value (the VM's own `_FLOAT`
    /// instructions read all 10 bytes through `bytes()`; this is for inspection).
    pub(crate) fn ld(&mut self, t: MTy, p: u64) -> R<u64> {
        if t == MTy::F80 {
            let b = self.bytes(p, 10)?;
            let mant = u64::from_le_bytes(b[..8].try_into().expect("8 bytes"));
            let se = u16::from_le_bytes([b[8], b[9]]);
            return Ok(qb_float80::F80 { mant, se }.to_f64().to_bits());
        }
        if p == 0 || p & ARR_TAG != 0 {
            return Err(code::ILLEGAL_FUNCTION_CALL);
        }
        // SAFETY: as `bytes`: `p` is `t.size()` bytes of live storage (unaligned reads,
        // little-endian like the former byte copy on the supported targets)
        Ok(unsafe {
            match t {
                MTy::I8 => (p as *const i8).read() as i64 as u64,
                MTy::U8 => u64::from((p as *const u8).read()),
                MTy::I16 => i16::from_le((p as *const i16).read_unaligned()) as i64 as u64,
                MTy::U16 => u64::from(u16::from_le((p as *const u16).read_unaligned())),
                MTy::I32 => i32::from_le((p as *const i32).read_unaligned()) as i64 as u64,
                MTy::U32 => u64::from(u32::from_le((p as *const u32).read_unaligned())),
                MTy::I64 | MTy::U64 | MTy::Ptr | MTy::Str | MTy::F64 => u64::from_le((p as *const u64).read_unaligned()),
                MTy::F32 => f64::from(f32::from_bits(u32::from_le((p as *const u32).read_unaligned()))).to_bits(),
                MTy::F80 => unreachable!("read above"),
            }
        })
    }

    pub(crate) fn st(&mut self, t: MTy, p: u64, bits: u64) -> R<()> {
        if t == MTy::F80 {
            // (as `ld`: the value as f64 bits)
            let x = qb_float80::F80::from_f64(f64::from_bits(bits));
            let b = self.bytes(p, 10)?;
            b[..8].copy_from_slice(&x.mant.to_le_bytes());
            b[8..].copy_from_slice(&x.se.to_le_bytes());
            return Ok(());
        }
        if p == 0 || p & ARR_TAG != 0 {
            return Err(code::ILLEGAL_FUNCTION_CALL);
        }
        // SAFETY: as `ld`; the low `t.size()` bytes of the value, little-endian
        unsafe {
            match t.size() {
                1 => (p as *mut u8).write(bits as u8),
                2 => (p as *mut u16).write_unaligned((bits as u16).to_le()),
                4 => {
                    let u = if t == MTy::F32 { (f64::from_bits(bits) as f32).to_bits() } else { bits as u32 };
                    (p as *mut u32).write_unaligned(u.to_le())
                }
                _ => (p as *mut u64).write_unaligned(bits.to_le()),
            }
        }
        Ok(())
    }

    /// The string variable stored at `p` without copying it (a string operand with
    /// [`crate::bytecode::M`]); "" when `p` is not valid storage.
    pub(crate) fn peek_str(&self, p: u64) -> &[u8] {
        if p == 0 || p & ARR_TAG != 0 {
            return &[];
        }
        // SAFETY: as `bytes`: p is the storage of a string variable (8-byte handle).
        let h = unsafe { (p as *const u64).read_unaligned() };
        self.strs.get(h as usize).map_or(&[][..], |v| v.as_slice())
    }

    /// The bytes of the string variable at `p`, to change in place.
    pub(crate) fn str_bytes(&mut self, p: u64) -> R<&mut [u8]> {
        let h = self.ld(MTy::U64, p)?;
        Ok(self.strs.get_mut(h as usize).map_or(&mut [][..], |v| v.as_mut_slice()))
    }

    pub(crate) fn ld_str(&mut self, p: u64) -> R<&[u8]> {
        let h = self.ld(MTy::U64, p)?;
        Ok(self.strs.get(h as usize).map_or(&[][..], |v| v.as_slice()))
    }

    /// Address of the characters of the string in slot `p` (0 for "").
    pub(crate) fn str_data(&mut self, p: u64) -> R<u64> {
        let h = self.ld(MTy::U64, p)?;
        Ok(self.strs.get_mut(h as usize).filter(|_| h != 0).map_or(0, |v| v.as_mut_ptr() as u64))
    }

    pub(crate) fn st_str(&mut self, p: u64, s: &[u8]) -> R<()> {
        let old = self.ld(MTy::U64, p)?;
        // Reuse the slot's buffer: freeing and allocating a large string on
        // every store (`a$(i) = a$(i) + x$`) made repeated appends to a
        // memory string allocation-bound.
        if old != 0 && !s.is_empty()
            && let Some(v) = self.strs.get_mut(old as usize) {
                let r = v.as_ptr_range();
                let src = s.as_ptr();
                if !(r.start <= src && src < r.end) {
                    crate::vm::refill(v, s);
                    self.end_str_lock(old);
                    return Ok(());
                }
            }
        // `s` may be (part of) the string being replaced: the new one is made first
        let h = self.new_str(s);
        self.free_str(old);
        self.st(MTy::U64, p, h)
    }

    /// Appends `s` to the string variable at `p`, in its own buffer.
    pub(crate) fn app_str(&mut self, p: u64, s: &[u8]) -> R<()> {
        let h = self.ld(MTy::U64, p)?;
        if h != 0
            && let Some(v) = self.strs.get_mut(h as usize)
        {
            v.try_reserve(s.len()).map_err(|_| code::OUT_OF_STRING_SPACE)?;
            v.extend_from_slice(s);
            self.end_str_lock(h);
            return Ok(());
        }
        self.st_str(p, s)
    }

    #[cfg(feature = "debug")]
    pub(crate) fn ldfs(&mut self, p: u64, len: u32) -> R<Vec<u8>> {
        Ok(self.bytes(p, len as usize)?.to_vec())
    }

    /// `ldfs` into `dst`, reusing its buffer (no allocation per load of a `STRING * n`).
    #[inline(never)]
    pub(crate) fn ldfs_into(&mut self, p: u64, len: u32, dst: &mut Vec<u8>) -> R<()> {
        let b = self.bytes(p, len as usize)?;
        dst.clear();
        dst.extend_from_slice(b);
        Ok(())
    }

    pub(crate) fn stfs(&mut self, p: u64, len: u32, s: &[u8]) -> R<()> {
        let b = self.bytes(p, len as usize)?;
        // the value, cut or padded with spaces to the length
        let k = s.len().min(b.len());
        b[..k].copy_from_slice(&s[..k]);
        b[k..].fill(b' ');
        Ok(())
    }

    pub(crate) fn copy(&mut self, dst: u64, src: u64, n: u32) -> R<()> {
        // both ranges are checked as before (null and array references fail)
        let s = self.bytes(src, n as usize)?.as_ptr();
        let d = self.bytes(dst, n as usize)?.as_mut_ptr();
        // SAFETY: both are `n` valid bytes (`bytes`); `copy` allows them to overlap,
        // as the former copy through a temporary did
        unsafe { std::ptr::copy(s, d, n as usize) };
        Ok(())
    }

    fn arr(&mut self, desc: u64) -> R<&mut MArr> {
        if desc & ARR_TAG == 0 {
            return Err(code::SUBSCRIPT_OUT_OF_RANGE);
        }
        match self.blocks.get_mut((desc & !ARR_TAG) as usize) {
            Some(Block::Arr(a)) => Ok(a),
            _ => Err(code::SUBSCRIPT_OUT_OF_RANGE),
        }
    }

    pub(crate) fn dim(&mut self, desc: u64, kind: DimMode, bounds: Vec<(i64, i64)>) -> R<()> {
        let mut n: u64 = 1;
        for (lo, hi) in &bounds {
            if hi < lo {
                return Err(code::SUBSCRIPT_OUT_OF_RANGE);
            }
            // checked: (i64::MIN TO i64::MAX) wraps to 0 elements with bounds that accept every subscript
            let k = hi.checked_sub(*lo).and_then(|d| d.checked_add(1)).ok_or(7)?;
            n = n.saturating_mul(k as u64);
        }
        let (esize, mut strs, old, olddims) = {
            let a = self.arr(desc)?;
            if kind == DimMode::Static && a.data.is_some() {
                return Ok(()); // a static array is dimensioned once
            }
            if kind == DimMode::Dim && a.data.is_some() {
                return Err(code::DUPLICATE_DEFINITION);
            }
            (a.esize, a.strs, a.data.take(), std::mem::take(&mut a.dims))
        };
        let total = n.saturating_mul(u64::from(esize));
        if kind == DimMode::RedimPreserve
            && let Some(ob) = old
            && self.grow_kept(ob, total)
        {
            let a = self.arr(desc)?;
            a.data = old;
            a.dims = bounds;
            a.fixed = false;
            a.erased = false;
            self.sync_view((desc & !ARR_TAG) as u32);
            return Ok(());
        }
        // at least one byte: element addresses of an array of a 0-byte TYPE point
        // into a real block (an empty Vec has none, only a dangling address)
        let data = if total > (1 << 31) { None } else { zeroed((total as usize).max(1)) };
        let Some(mut data) = data else {
            if let Ok(a) = self.arr(desc) {
                a.data = old;
                a.dims = olddims;
            }
            return Err(code::OUT_OF_MEMORY);
        };
        if kind == DimMode::RedimPreserve {
            if let Some(ob) = old {
                let od = match std::mem::replace(&mut self.blocks[ob as usize], Block::Bytes { data: vec![], strs: NO_STRS }) {
                    Block::Bytes { data, strs: s } => {
                        strs = self.own_strs(&data, s);
                        data
                    }
                    _ => vec![],
                };
                // the kept strings belong to the new array now; the old bytes keep only
                // those of the elements cut off
                let moved = od.len().min(data.len());
                data[..moved].copy_from_slice(&od[..moved]);
                self.free(ob);
                self.retire(Retired { bytes: od, strs, moved });
            }
        } else if let Some(ob) = old {
            self.free_data(ob);
        }
        let d = self.alloc(Block::Bytes { data, strs });
        let a = self.arr(desc)?;
        a.data = Some(d);
        a.dims = bounds;
        a.fixed = kind == DimMode::Static;
        a.erased = false;
        self.sync_view((desc & !ARR_TAG) as u32);
        Ok(())
    }

    /// Grows the bytes of array block `ob` to `total`, for an array that grows step by step
    /// (`REDIM _PRESERVE a(UBOUND(a) + 1)`): room for half as much again is taken with the
    /// new storage, and the next steps fill it without moving the elements. Each step
    /// copied the whole array. False (nothing done): not such a step, or no room.
    fn grow_kept(&mut self, ob: u32, total: u64) -> bool {
        let Some(Block::Bytes { data, strs }) = self.blocks.get(ob as usize) else { return false };
        let own = self.own_strs(data, *strs);
        let Some(Block::Bytes { data, strs }) = self.blocks.get_mut(ob as usize) else { return false };
        *strs = own;
        let len = data.len();
        let Some(total) = usize::try_from(total).ok().filter(|t| *t > len && *t <= (len + len / 2).clamp(256, 1 << 31)) else { return false };
        if total <= data.capacity() {
            data.resize(total, 0);
            // (every REDIM ends the `_MEM` blocks, also when the elements stay in place)
            let lo = data.as_ptr() as u64;
            self.end_lock(lo);
            return true;
        }
        let mut new = Vec::new();
        if new.try_reserve_exact(total + total / 2).is_err() {
            return false;
        }
        new.extend_from_slice(data);
        new.resize(total, 0);
        // the strings belong to the new storage now
        let bytes = std::mem::replace(data, new);
        self.retire(Retired { bytes, strs: own, moved: len });
        true
    }

    pub(crate) fn erase(&mut self, desc: u64) -> R<()> {
        let a = self.arr(desc)?;
        if a.fixed {
            // static array: cleared in place, dimensions kept (as in QBasic)
            let data = a.data;
            if let Some(d) = data {
                // Cleared where it is: an element passed by reference, or its address
                // held across the statement, still points into these bytes.
                let own = match &self.blocks[d as usize] {
                    Block::Bytes { data, strs } => self.own_strs(data, *strs),
                    _ => NO_STRS,
                };
                if let Block::Bytes { data, .. } = &mut self.blocks[d as usize] {
                    let old = if own != NO_STRS { data.clone() } else { Vec::new() };
                    data.fill(0);
                    self.free_handles(&old, own);
                }
            }
            return Ok(());
        }
        a.dims.clear();
        a.erased = true;
        if let Some(d) = a.data.take() {
            self.free_data(d);
        }
        self.sync_view((desc & !ARR_TAG) as u32);
        Ok(())
    }

    pub(crate) fn aaddr(&mut self, desc: u64, idx: &[i64]) -> R<u64> {
        // one subscript of a dimensioned array: the common case, one block lookup
        if desc & ARR_TAG != 0
            && let (Some(Block::Arr(a)), &[i]) = (self.blocks.get((desc & !ARR_TAG) as usize), idx)
            && let (Some(d), &[(lo, hi)]) = (a.data, a.dims.as_slice())
        {
            if i < lo || i > hi {
                return Err(code::SUBSCRIPT_OUT_OF_RANGE);
            }
            let off = (i - lo) * i64::from(a.esize);
            return Ok(self.block_addr(d).wrapping_add(off as u64));
        }
        let a = self.arr(desc)?;
        if a.data.is_none() && !a.erased && !idx.is_empty() {
            // never dimensioned: QBasic's implicit DIM name(10) (the register model's arr_at)
            self.dim(desc, DimMode::Dim, vec![(self.option_base, 10); idx.len()])?;
        }
        let a = self.arr(desc)?;
        let Some(d) = a.data else { return Err(code::SUBSCRIPT_OUT_OF_RANGE) };
        if idx.len() != a.dims.len() {
            return Err(code::SUBSCRIPT_OUT_OF_RANGE);
        }
        let mut off: i64 = 0;
        let mut mul: i64 = 1;
        for (i, (lo, hi)) in idx.iter().zip(&a.dims) {
            if i < lo || i > hi {
                return Err(code::SUBSCRIPT_OUT_OF_RANGE);
            }
            off += (i - lo) * mul;
            mul *= hi - lo + 1;
        }
        let esize = i64::from(a.esize);
        Ok(self.block_addr(d).wrapping_add((off * esize) as u64))
    }

    /// (address of the first element, total bytes) of an array.
    pub(crate) fn array_extent(&mut self, desc: u64) -> R<(u64, u64)> {
        let (data, n, esize) = {
            let a = self.arr(desc)?;
            let n: i64 = a.dims.iter().map(|(lo, hi)| hi - lo + 1).product();
            (a.data, n, a.esize)
        };
        Ok(match data {
            Some(d) => (self.block_addr(d), n as u64 * u64::from(esize)),
            None => (0, 0),
        })
    }

    /// Bounds of an array (empty: not dimensioned) and whether it is static.
    pub(crate) fn dims(&mut self, desc: u64) -> R<(Vec<(i64, i64)>, bool)> {
        let a = self.arr(desc)?;
        Ok((if a.data.is_some() { a.dims.clone() } else { Vec::new() }, a.fixed))
    }

    pub(crate) fn bound(&mut self, desc: u64, k: i64, upper: bool) -> R<i64> {
        let a = self.arr(desc)?;
        if a.data.is_none() || k < 1 || k as usize > a.dims.len() {
            return Err(code::SUBSCRIPT_OUT_OF_RANGE);
        }
        let (lo, hi) = a.dims[k as usize - 1];
        Ok(if upper { hi } else { lo })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float80_load_and_store_do_not_panic() {
        let mut m = Mem::new();
        let (p, _) = m.new_var(&MVar { size: 10, strs: NO_STRS, array: false });
        m.st(MTy::F80, p, 2.5f64.to_bits()).unwrap();
        assert_eq!(f64::from_bits(m.ld(MTy::F80, p).unwrap()), 2.5);
        let b = m.bytes(p, 10).unwrap();
        let x = qb_float80::F80 { mant: u64::from_le_bytes(b[..8].try_into().unwrap()), se: u16::from_le_bytes([b[8], b[9]]) };
        assert_eq!(x.to_f64(), 2.5);
    }

    #[test]
    fn element_of_a_zero_byte_type_points_into_a_block() {
        let mut m = Mem::new();
        let (desc, _) = m.new_var(&MVar { size: 0, strs: NO_STRS, array: true });
        m.dim(desc, DimMode::Dim, vec![(0, 9)]).unwrap();
        let p = m.aaddr(desc, &[3]).unwrap();
        let (lo, _) = m.array_extent(desc).unwrap();
        assert_eq!(p, lo);
        // the data block has a real byte there (an empty Vec has only a dangling address)
        let d = m.arr(desc).unwrap().data.unwrap();
        assert!(matches!(&m.blocks[d as usize], Block::Bytes { data, .. } if !data.is_empty() && data.as_ptr() as u64 == p));
    }

    /// The view native code reads gives the same element addresses as `aaddr`,
    /// follows REDIM, and is gone after ERASE and after the array is freed.
    #[test]
    fn array_views_follow_dim_redim_and_erase() {
        let mut m = Mem::new();
        let (desc, id) = m.new_var(&MVar { size: 12, strs: NO_STRS, array: true });
        let view = |m: &Mem| m.views()[id as usize];
        assert_eq!(view(&m).ndim, 0);
        m.dim(desc, DimMode::Redim, vec![(1, 5), (0, 3)]).unwrap();
        let v = view(&m);
        assert_eq!((v.ndim, v.esize, v.lbound, v.len), (2, 12, [1, 0], [5, 4]));
        let at = |v: MemView, i: i64, j: i64| v.data as i64 + ((i - v.lbound[0]) + (j - v.lbound[1]) * v.len[0]) * v.esize;
        assert_eq!(at(v, 4, 2) as u64, m.aaddr(desc, &[4, 2]).unwrap());
        m.dim(desc, DimMode::RedimPreserve, vec![(0, 99)]).unwrap();
        let v = view(&m);
        assert_eq!((v.ndim, v.lbound[0], v.len[0]), (1, 0, 100));
        assert_eq!(v.data + 7 * 12, m.aaddr(desc, &[7]).unwrap());
        m.erase(desc).unwrap();
        assert_eq!(view(&m).ndim, 0);
        m.dim(desc, DimMode::Redim, vec![(0, 1)]).unwrap();
        m.free_var(id);
        assert_eq!(view(&m).ndim, 0);
    }

    #[test]
    fn freed_strings_keep_a_bounded_total() {
        let mut m = Mem::new();
        let big = vec![b'x'; 10_000];
        let handles: Vec<u64> = (0..2_000).map(|_| m.new_str(&big)).collect();
        for &h in &handles {
            m.free_str(h);
        }
        let kept: usize = handles.iter().map(|&h| m.strs[h as usize].capacity()).sum();
        assert!(kept <= FREE_STR_KEEP_TOTAL, "{kept} bytes kept after freeing 20 MB of strings");
        assert_eq!(kept, m.kept_str_bytes);
        // reusing the handles gives their buffers back to the strings
        for _ in 0..handles.len() {
            m.new_str(b"y");
        }
        assert_eq!(m.kept_str_bytes, 0);
    }

    /// Storage the system cannot give is None (error 7 for DIM), not the end of the process.
    #[test]
    fn zeroed_storage_reports_failure() {
        assert_eq!(zeroed(16), Some(vec![0; 16]));
        assert_eq!(zeroed(isize::MAX as usize), None);
    }

    /// Retired string bytes keep their handles until they are pruned, then give them back.
    #[test]
    fn retired_string_handles_are_freed_when_pruned() {
        let mut m = Mem::new();
        let (desc, _) = m.new_var(&MVar { size: 8, strs: ALL_STRS, array: true });
        m.dim(desc, DimMode::Redim, vec![(0, 3)]).unwrap();
        let p = m.aaddr(desc, &[3]).unwrap();
        m.st_str(p, b"old").unwrap();
        m.keep_freed = true;
        m.dim(desc, DimMode::RedimPreserve, vec![(0, 1)]).unwrap();
        // the cut-off element still has its own string, which a new one does not take
        let q = m.aaddr(desc, &[0]).unwrap();
        m.st_str(q, b"new").unwrap();
        assert_eq!(m.ld_str(p).unwrap(), b"old");
        m.keep_freed = false;
        let before = m.free_strs.len();
        m.prune_retired(&[]);
        assert_eq!(m.free_strs.len(), before + 1);
    }

    /// An element that an address points into keeps its text when the array moves; the
    /// strings of the others are not copied.
    #[test]
    fn only_the_element_pointed_to_gets_a_copy_of_its_string() {
        let mut m = Mem::new();
        let (desc, _) = m.new_var(&MVar { size: 8, strs: ALL_STRS, array: true });
        m.dim(desc, DimMode::Redim, vec![(0, 99)]).unwrap();
        for i in 0..100 {
            let p = m.aaddr(desc, &[i]).unwrap();
            m.st_str(p, format!("s{i}").as_bytes()).unwrap();
        }
        let p = m.aaddr(desc, &[7]).unwrap();
        m.keep_freed = true;
        m.dim(desc, DimMode::RedimPreserve, vec![(0, 9999)]).unwrap();
        m.prune_retired(&[p]);
        assert_eq!(m.ld_str(p).unwrap(), b"s7");
        assert_eq!(m.live_strings().len(), 101);
        let q = m.aaddr(desc, &[7]).unwrap();
        m.st_str(q, b"new").unwrap();
        assert_eq!(m.ld_str(p).unwrap(), b"s7");
        m.prune_retired(&[]);
        assert_eq!(m.live_strings().len(), 100);
    }
}
