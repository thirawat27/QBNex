//! `_MEM` family: lock tags (`mem_lock`), `_MEMNEW`, `_MEMFREE`, `_MEMEXISTS`,
//! `_MEMGET`, `_MEMFILL`, `_MEMCOPY`, `_MEM(offset, size)`.
//!
//! A `_MEM` variable is a [`MemBlock`] in program memory, so its layout is
//! fixed (`repr(C)`, the QB64 `_MEM` layout); its `lock_offset` points at a
//! [`MemLock`] owned by this module.
//!
//! Error codes are returned to the caller, which raises them.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::Mutex;

use crate::error::code;

/// `lock_id` written into a block by `_MEMFREE`; never a live lock id.
pub const MEM_LOCK_INVALID_ID: u64 = 1_073_741_821;
/// First lock id handed out is this + 1 (must never be 0 or 1).
pub const MEM_LOCK_INITIAL_ID: u64 = 1_073_741_823;
const MEM_LOCK_BLOCK_SIZE: usize = 10_000;
/// `mem_block.type` of `_MEMNEW` / `_MEM(offset, size)` blocks.
pub const MEMNEW_TYPE: isize = 16_384;

/// The `_MEM` type: QB64's `mem_block` layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemBlock {
    pub offset: isize,
    pub size: isize,
    pub lock_id: i64,
    pub lock_offset: isize,
    pub type_: isize,
    pub elementsize: isize,
    pub image: i32,
    pub sound: i32,
}

/// `MemLock::type_` of an unsecured block (`_MEM(offset, size)`): freed by `_MEMFREE`.
pub const LOCK_UNSECURED: i32 = 0;
/// `MemLock::type_` of a `_MEMNEW` allocation: `_MEMFREE` releases the buffer.
pub const LOCK_MEMNEW: i32 = 1;
/// `MemLock::type_` of an image (`_MEMIMAGE`): lives until the image is freed.
pub const LOCK_IMAGE: i32 = 2;
/// `MemLock::type_` of variables (`_MEM(var)`, `_MEMSTR`): shared by many blocks,
/// so `_MEMFREE` of one block only invalidates that block.
pub const LOCK_SCOPE: i32 = 3;
/// `MemLock::type_` of a sound (`_MEMSOUND`).
pub const LOCK_SOUND: i32 = 5;

/// QB64's `mem_lock`. `type_`: one of the `LOCK_*` values (4 is an array).
#[repr(C)]
#[derive(Debug)]
pub struct MemLock {
    pub id: u64,
    pub type_: i32,
    pub offset: *mut c_void,
}

const EMPTY_LOCK: MemLock = MemLock { id: 0, type_: 0, offset: null_mut() };

struct Pool {
    /// Locks live in fixed blocks so their addresses never move.
    blocks: Vec<Box<[MemLock]>>,
    next: usize,
    /// Last lock id handed out.
    last_id: u64,
    /// First lock of the newest lock block (`_MEMSOUND` uses it as the lock
    /// of an invalid block).
    base: *mut MemLock,
    freed: Vec<*mut MemLock>,
    /// `_MEMNEW` allocations keyed by the address of their lock.
    memnew: BTreeMap<usize, RawBuf>,
}

// SAFETY: the raw pointers only refer to locks owned by `blocks`.
unsafe impl Send for Pool {}

static POOL: Mutex<Pool> = Mutex::new(Pool {
    blocks: Vec::new(),
    next: MEM_LOCK_BLOCK_SIZE,
    last_id: MEM_LOCK_INITIAL_ID,
    base: null_mut(),
    freed: Vec::new(),
    memnew: BTreeMap::new(),
});

fn pool() -> std::sync::MutexGuard<'static, Pool> {
    POOL.lock().unwrap_or_else(|e| e.into_inner())
}

/// `new_mem_lock()`: takes a fresh (or recycled) lock, gives it the next id
/// and returns it.
pub fn new_mem_lock() -> *mut MemLock {
    let mut p = pool();
    let lock = if let Some(l) = p.freed.pop() {
        l
    } else {
        if p.next == MEM_LOCK_BLOCK_SIZE {
            let block: Box<[MemLock]> = (0..MEM_LOCK_BLOCK_SIZE).map(|_| EMPTY_LOCK).collect();
            p.blocks.push(block);
            p.next = 0;
            p.base = p.blocks.last_mut().expect("just pushed").as_mut_ptr();
        }
        let i = p.next;
        p.next += 1;
        let block = p.blocks.last_mut().expect("block allocated above");
        &mut block[i] as *mut MemLock
    };
    p.last_id += 1;
    // SAFETY: `lock` points into `blocks`, which the pool lock guards.
    unsafe {
        (*lock).id = p.last_id;
        (*lock).type_ = LOCK_UNSECURED;
        (*lock).offset = null_mut();
    }
    lock
}

/// First lock of the newest lock block (null before the first lock).
pub fn mem_lock_base() -> *mut MemLock {
    pool().base
}

/// `free_mem_lock()`: invalidates the lock, releases a `_MEMNEW` allocation and
/// recycles the lock.
///
/// # Safety
/// `lock` must come from [`new_mem_lock`].
pub unsafe fn free_mem_lock(lock: *mut MemLock) {
    let mut p = pool();
    // SAFETY: caller contract.
    unsafe {
        (*lock).id = 0;
        if (*lock).type_ == LOCK_MEMNEW {
            p.memnew.remove(&(lock as usize));
        }
        (*lock).type_ = LOCK_UNSECURED;
        (*lock).offset = null_mut();
    }
    p.freed.push(lock);
}

/// Lock id stored at `lock_offset`, or `None` for a null lock pointer.
///
/// # Safety
/// `lock_offset` must be null or point to a readable `MemLock`.
unsafe fn lock_of(lock_offset: isize) -> Option<u64> {
    if lock_offset == 0 {
        None
    } else {
        // SAFETY: caller contract.
        Some(unsafe { (*(lock_offset as *const MemLock)).id })
    }
}

/// True when `[off, off+bytes)` lies inside the block.
/// Computed in i128: legacy `off + bytes` wrapped for offsets near the top of
/// the address space and passed the check.
fn in_range(b: &MemBlock, off: isize, bytes: isize) -> bool {
    let end = off as i128 + bytes as i128;
    !(off < b.offset || end > b.offset as i128 + b.size as i128)
}

/// `_MEMFREE`. Returns 0 or the error code (309 no lock, 307 already freed).
///
/// Legacy freed a `_MEMNEW` buffer twice (vector erase + `free`), corrupting
/// the heap; here it is released once.
///
/// # Safety
/// `blk.lock_offset` must be null or point to a lock from [`new_mem_lock`].
pub unsafe fn memfree(blk: &mut MemBlock) -> i32 {
    // SAFETY: caller contract.
    let Some(id) = (unsafe { lock_of(blk.lock_offset) }) else { return code::MEMORY_NOT_INITIALIZED };
    if id != blk.lock_id as u64 {
        return code::MEMORY_ALREADY_FREED;
    }
    let lock = blk.lock_offset as *mut MemLock;
    // SAFETY: caller contract. Unsecured and _MEMNEW locks belong to this block
    // alone; image, scope and sound locks are shared and outlive it.
    unsafe {
        if (*lock).type_ == LOCK_UNSECURED || (*lock).type_ == LOCK_MEMNEW {
            free_mem_lock(lock);
        }
    }
    blk.lock_id = MEM_LOCK_INVALID_ID as i64;
    0
}

/// `_MEM(offset, size)`: an unsecured block over arbitrary memory.
pub fn mem_at_offset(offset: isize, size: isize, new_error: bool) -> (MemBlock, i32) {
    let lock = new_mem_lock();
    // SAFETY: fresh lock from the pool.
    let id = unsafe { (*lock).id };
    let mut b = MemBlock {
        offset,
        size,
        lock_id: id as i64,
        lock_offset: lock as isize,
        type_: MEMNEW_TYPE,
        elementsize: 1,
        image: -1,
        sound: 0,
    };
    let mut err = 0;
    if size < 0 || new_error {
        b.type_ = 0;
        b.size = 0;
        b.offset = 0;
        if size < 0 {
            err = code::INVALID_SIZE;
        }
    }
    (b, err)
}

/// A `_MEMNEW` buffer owned through a raw pointer. BASIC keeps the address
/// as an integer and reads/writes it later; moving a `Box<[u8]>` (into the
/// pool map) retags it and invalidates that address under Rust's aliasing
/// rules (found by miri). The raw allocation is never moved.
pub(crate) struct RawBuf(*mut [u8]);

// SAFETY: the buffer is plain bytes owned by the pool; access is serialised by
// the pool mutex or by the BASIC thread that owns the block.
unsafe impl Send for RawBuf {}

impl RawBuf {
    fn new(b: Box<[u8]>) -> RawBuf {
        RawBuf(Box::into_raw(b))
    }

    fn ptr(&self) -> *mut u8 {
        self.0.cast()
    }
}

impl Drop for RawBuf {
    fn drop(&mut self) {
        // SAFETY: created by Box::into_raw in `new` and dropped once.
        drop(unsafe { Box::from_raw(self.0) });
    }
}

/// `_MEMNEW(bytes)`. A negative size still returns a (useless) block plus error 5.
pub fn memnew(bytes: isize, new_error: bool) -> (MemBlock, i32) {
    let lock = new_mem_lock();
    // SAFETY: fresh lock from the pool.
    let id = unsafe { (*lock).id };
    let mut b = MemBlock {
        offset: 0,
        size: 0,
        lock_id: id as i64,
        lock_offset: lock as isize,
        type_: MEMNEW_TYPE,
        elementsize: 1,
        image: -1,
        sound: 0,
    };
    if new_error {
        b.type_ = 0;
        return (b, 0);
    }
    if bytes < 0 {
        return (b, 5);
    }
    if bytes == 0 {
        b.offset = 1; // non-zero = success
        return (b, 0);
    }
    let mut v: Vec<u8> = Vec::new();
    if v.try_reserve_exact(bytes as usize).is_err() {
        return (b, 0);
    }
    v.resize(bytes as usize, 0);
    let buf = RawBuf::new(v.into_boxed_slice());
    let ptr = buf.ptr();
    pool().memnew.insert(lock as usize, buf);
    b.offset = ptr as isize;
    b.size = bytes;
    // SAFETY: fresh lock from the pool.
    unsafe {
        (*lock).type_ = LOCK_MEMNEW;
        (*lock).offset = ptr.cast();
    }
    (b, 0)
}

/// `_MEMEXISTS`: -1 while the block's lock is alive, else 0.
///
/// # Safety
/// `blk.lock_offset` must be null or point to a readable `MemLock`.
pub unsafe fn memexists(blk: &MemBlock) -> i32 {
    // SAFETY: caller contract.
    match unsafe { lock_of(blk.lock_offset) } {
        Some(id) if id == blk.lock_id as u64 => -1,
        _ => 0,
    }
}

/// `_MEMGET` address check. Returns the address to read from and an error
/// code; on error the address is null. (Legacy returned a zeroed scratch
/// buffer here, which the next failed check reused and freed while the first
/// caller could still hold it; the runner never reads after an error.)
///
/// # Safety
/// `blk.lock_offset` must be null or point to a readable `MemLock`.
pub unsafe fn memget(blk: &MemBlock, off: isize, bytes: isize) -> (*mut c_void, i32) {
    // SAFETY: caller contract.
    let err = match unsafe { lock_of(blk.lock_offset) } {
        None => code::MEMORY_NOT_INITIALIZED,
        Some(id) if id != blk.lock_id as u64 => code::MEMORY_HAS_BEEN_FREED,
        Some(_) if !in_range(blk, off, bytes) => code::MEMORY_REGION_OUT_OF_RANGE,
        Some(_) => return (off as *mut c_void, 0),
    };
    (null_mut(), err)
}

/// `_MEMFILL` without checks: repeats the `sbytes`-byte pattern at `src` over
/// `dbytes` bytes at `doff`.
///
/// # Safety
/// `doff` must be writable for `dbytes` bytes and `src` readable for the pattern,
/// which is not part of what is written.
pub unsafe fn memfill_nochecks(doff: isize, dbytes: isize, src: *const u8, sbytes: isize) {
    if dbytes <= 0 {
        return;
    }
    let dst = doff as *mut u8;
    // SAFETY: caller contract.
    unsafe {
        // Legacy wraps the source index after each byte (`si>=sbytes`), so a
        // zero or negative pattern length repeats the first byte.
        if sbytes <= 1 {
            std::ptr::write_bytes(dst, *src, dbytes as usize);
            return;
        }
        // the pattern once, then what is written so far again and again
        let total = dbytes as usize;
        let mut done = total.min(sbytes as usize);
        std::ptr::copy_nonoverlapping(src, dst, done);
        while done < total {
            let n = done.min(total - done);
            std::ptr::copy_nonoverlapping(dst, dst.add(done), n);
            done += n;
        }
    }
}

/// `_MEMFILL` with checks. Returns 0 or 309/308/301/300.
///
/// # Safety
/// As [`memfill_nochecks`] once the checks pass; `blk.lock_offset` null or valid.
pub unsafe fn memfill(blk: &MemBlock, doff: isize, dbytes: isize, src: *const u8, sbytes: isize) -> i32 {
    // SAFETY: caller contract.
    match unsafe { lock_of(blk.lock_offset) } {
        None => return code::MEMORY_NOT_INITIALIZED,
        Some(id) if id != blk.lock_id as u64 => return code::MEMORY_HAS_BEEN_FREED,
        Some(_) => {}
    }
    if dbytes < 0 || sbytes == 0 {
        return code::INVALID_SIZE;
    }
    if !in_range(blk, doff, dbytes) {
        return code::MEMORY_REGION_OUT_OF_RANGE;
    }
    if blk.sound != 0 {
        // the mixer reads a _MEMSOUND block while the program writes it: byte by
        // byte with atomic stores, the pattern repeated as memfill_nochecks does
        let n = sbytes.max(1) as usize;
        // SAFETY: src is readable for the pattern (caller contract).
        let pat = unsafe { std::slice::from_raw_parts(src, n) };
        for d in 0..dbytes as usize {
            // SAFETY: the range was checked against the live block.
            unsafe { qb_audio::decode::store_relaxed((doff as *mut u8).add(d), &pat[d % n..d % n + 1]) };
        }
        return 0;
    }
    // SAFETY: range checked against the block.
    unsafe { memfill_nochecks(doff, dbytes, src, sbytes) };
    0
}

/// `_MEMCOPY`. Returns 0 or one of 300-313 as legacy did.
///
/// # Safety
/// Lock offsets null or valid; ranges inside their blocks are accessible.
pub unsafe fn memcopy(s: &MemBlock, soff: isize, bytes: isize, d: &MemBlock, doff: isize) -> i32 {
    // SAFETY: caller contract.
    let (sid, did) = unsafe { (lock_of(s.lock_offset), lock_of(d.lock_offset)) };
    let (sid, did) = match (sid, did) {
        (None, None) => return code::BOTH_MEMORIES_NOT_INITIALIZED,
        (None, _) => return code::SOURCE_MEMORY_NOT_INITIALIZED,
        (_, None) => return code::DESTINATION_MEMORY_NOT_INITIALIZED,
        (Some(a), Some(b)) => (a, b),
    };
    let sbad = sid != s.lock_id as u64;
    let dbad = did != d.lock_id as u64;
    let srange = !in_range(s, soff, bytes);
    let drange = !in_range(d, doff, bytes);
    if bytes < 0 || srange || drange || sbad || dbad {
        if sbad && dbad {
            return code::BOTH_MEMORIES_FREED;
        }
        if sbad {
            return code::SOURCE_MEMORY_FREED;
        }
        if dbad {
            return code::DESTINATION_MEMORY_FREED;
        }
        if bytes < 0 {
            return code::INVALID_SIZE;
        }
        if srange {
            return if drange { code::BOTH_MEMORIES_OUT_OF_RANGE } else { code::SOURCE_MEMORY_OUT_OF_RANGE };
        }
        return code::DESTINATION_MEMORY_OUT_OF_RANGE;
    }
    // SAFETY: both ranges checked against live blocks; a _MEMSOUND block on either
    // side is read by the mixer meanwhile, so it is copied with atomic accesses.
    unsafe {
        if s.sound != 0 || d.sound != 0 {
            qb_audio::decode::copy_relaxed(soff as *const u8, doff as *mut u8, bytes as usize);
        } else {
            std::ptr::copy(soff as *const u8, doff as *mut u8, bytes as usize);
        }
    }
    0
}

/// `_MEM(variable)`: block over a variable guarded by an existing lock.
///
/// # Safety
/// `lock` must point to a readable `MemLock`.
pub unsafe fn mem(offset: isize, size: isize, type_: i32, elementsize: isize, lock: *mut MemLock) -> MemBlock {
    MemBlock {
        offset,
        size,
        // SAFETY: caller contract.
        lock_id: unsafe { (*lock).id } as i64,
        lock_offset: lock as isize,
        type_: type_ as isize,
        elementsize,
        image: -1,
        sound: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_of(b: &MemBlock) -> &'static [u8] {
        // SAFETY: tests only read blocks they just allocated.
        unsafe { std::slice::from_raw_parts(b.offset as *const u8, b.size as usize) }
    }

    /// `offset + bytes` past `isize::MAX` must count as out of range
    /// (it wrapped and let `_MEMFILL`/`_MEMCOPY`/`_MEMGET` touch foreign memory).
    #[test]
    fn range_checks_do_not_wrap() {
        let (b, e) = memnew(16, false);
        assert_eq!(e, 0);
        let pat = [7u8];
        unsafe {
            assert_eq!(memfill(&b, b.offset + 8, isize::MAX, pat.as_ptr(), 1), 300);
            assert_eq!(memfill(&b, isize::MAX - 2, 4, pat.as_ptr(), 1), 300);
            assert_eq!(memcopy(&b, b.offset + 1, isize::MAX, &b, b.offset), 302 + 2);
            let (p, err) = memget(&b, isize::MAX - 2, 8);
            assert_eq!(err, 300);
            assert_ne!(p as isize, isize::MAX - 2);
            assert_eq!(memfill(&b, b.offset, 16, pat.as_ptr(), 1), 0);
            assert_eq!(memfill(&b, b.offset + 1, 16, pat.as_ptr(), 1), 300);
        }
        assert!(bytes_of(&b).iter().all(|&x| x == 7));
    }

    /// A failed `_MEMGET` check allocates nothing, whatever the byte count:
    /// the error with a null address.
    #[test]
    fn failed_memget_with_huge_size_does_not_abort() {
        let (b, _) = memnew(4, false);
        unsafe {
            let (p, err) = memget(&b, b.offset + 100, isize::MAX / 2);
            assert!(p.is_null());
            assert_eq!(err, 300);
            let (p, err) = memget(&b, b.offset + 100, 8);
            assert!(p.is_null());
            assert_eq!(err, 300);
        }
    }

    #[test]
    fn layouts_match_common_h() {
        assert_eq!(std::mem::size_of::<MemBlock>(), 6 * std::mem::size_of::<isize>() + 8);
        assert_eq!(std::mem::size_of::<MemLock>(), 8 + 8 + std::mem::size_of::<usize>());
    }

    #[test]
    fn new_lock_gets_next_id_and_is_published() {
        let a = new_mem_lock();
        let b = new_mem_lock();
        unsafe {
            assert!((*a).id > MEM_LOCK_INITIAL_ID);
            assert!((*b).id > (*a).id);
            assert_eq!((*b).type_, 0);
            assert!((*b).offset.is_null());
            assert!(!a.is_null() && a != b);
            free_mem_lock(a);
            assert_eq!((*a).id, 0);
            free_mem_lock(b);
        }
    }

    #[test]
    fn memnew_allocates_zeroed_block() {
        let (b, e) = memnew(16, false);
        assert_eq!(e, 0);
        assert_eq!((b.size, b.type_, b.elementsize, b.image, b.sound), (16, MEMNEW_TYPE, 1, -1, 0));
        assert_eq!(bytes_of(&b), &[0u8; 16]);
        unsafe {
            let lock = b.lock_offset as *mut MemLock;
            assert_eq!((*lock).type_, 1);
            assert_eq!((*lock).id, b.lock_id as u64);
            assert_eq!(memexists(&b), -1);
        }
    }

    #[test]
    fn memnew_zero_negative_and_after_error() {
        let (z, e) = memnew(0, false);
        assert_eq!((z.offset, z.size, e), (1, 0, 0));
        let (n, e) = memnew(-1, false);
        assert_eq!((n.offset, n.size, n.type_, e), (0, 0, MEMNEW_TYPE, 5));
        let (x, e) = memnew(10, true);
        assert_eq!((x.offset, x.size, x.type_, e), (0, 0, 0, 0));
    }

    /// A block marked as `_MEMSOUND` takes the atomic path of _MEMFILL and
    /// _MEMCOPY, with the same bytes as the plain path.
    #[test]
    fn sound_blocks_fill_and_copy_like_others() {
        let (mut s, _) = memnew(10, false);
        let (mut d, _) = memnew(10, false);
        unsafe {
            for sound in [0, 1] {
                (s.sound, d.sound) = (sound, sound);
                assert_eq!(memfill(&s, s.offset, 10, b"abc".as_ptr(), 3), 0);
                assert_eq!(bytes_of(&s), b"abcabcabca");
                assert_eq!(memcopy(&s, s.offset + 1, 6, &d, d.offset + 2), 0);
                assert_eq!(&bytes_of(&d)[2..8], b"bcabca");
                // overlapping, within one block
                assert_eq!(memcopy(&s, s.offset, 8, &s, s.offset + 2), 0);
                assert_eq!(bytes_of(&s), b"ababcabcab");
                assert_eq!(memfill(&d, d.offset, 10, [0u8].as_ptr(), 1), 0);
            }
            (s.sound, d.sound) = (0, 0);
            memfree(&mut s);
            memfree(&mut d);
        }
    }

    #[test]
    fn memfree_invalidates_and_reports_double_free() {
        let (mut b, _) = memnew(8, false);
        unsafe {
            assert_eq!(memfree(&mut b), 0);
            assert_eq!(b.lock_id as u64, MEM_LOCK_INVALID_ID);
            assert_eq!(memexists(&b), 0);
            assert_eq!(memfree(&mut b), 307);
            let mut null = MemBlock::default();
            assert_eq!(memfree(&mut null), 309);
        }
    }

    #[test]
    fn memget_checks() {
        let (b, _) = memnew(8, false);
        unsafe {
            assert_eq!(memget(&b, b.offset + 4, 4), ((b.offset + 4) as *mut c_void, 0));
            let (p, e) = memget(&b, b.offset + 5, 4);
            assert_eq!(e, 300);
            assert!(p.is_null());
            assert_eq!(memget(&b, b.offset - 1, 1).1, 300);
            assert_eq!(memget(&MemBlock::default(), 0, 1).1, 309);
            // A 0-byte read gives the check error
            let (p, e) = memget(&b, b.offset + 9, 0);
            assert_eq!(e, 300);
            assert!(p.is_null());
            let mut stale = b;
            stale.lock_id += 1;
            assert_eq!(memget(&stale, b.offset, 1).1, 308);
        }
    }

    #[test]
    fn memfill_repeats_patterns_of_every_length() {
        for pattern in 1..=9u8 {
            let src: Vec<u8> = (1..=pattern).collect();
            for size in 0..=40 {
                let (mut b, _) = memnew(42, false);
                // SAFETY: the block holds 42 bytes, `src` the pattern.
                unsafe {
                    memfill_nochecks(b.offset, 42, [0u8].as_ptr(), 1);
                    memfill_nochecks(b.offset + 1, size, src.as_ptr(), src.len() as isize);
                }
                let want: Vec<u8> = (0..42).map(|i| if i >= 1 && i <= size { src[(i - 1) as usize % src.len()] } else { 0 }).collect();
                assert_eq!(bytes_of(&b), &want[..], "pattern {pattern}, size {size}");
                // SAFETY: the block and its lock are live.
                assert_eq!(unsafe { memfree(&mut b) }, 0);
            }
        }
    }

    #[test]
    fn memfill_patterns_and_errors() {
        let (b, _) = memnew(10, false);
        unsafe {
            assert_eq!(memfill(&b, b.offset, 10, [7u8].as_ptr(), 1), 0);
            assert_eq!(bytes_of(&b), &[7; 10]);
            assert_eq!(memfill(&b, b.offset + 1, 7, [1u8, 2, 3].as_ptr(), 3), 0);
            assert_eq!(bytes_of(&b), &[7, 1, 2, 3, 1, 2, 3, 1, 7, 7]);
            assert_eq!(memfill(&b, b.offset, -1, [1u8].as_ptr(), 1), 301);
            assert_eq!(memfill(&b, b.offset, 1, [1u8].as_ptr(), 0), 301);
            assert_eq!(memfill(&b, b.offset, 11, [1u8].as_ptr(), 1), 300);
            assert_eq!(memfill(&MemBlock::default(), 0, 1, [1u8].as_ptr(), 1), 309);
            let mut stale = b;
            stale.lock_id -= 1;
            assert_eq!(memfill(&stale, b.offset, 1, [1u8].as_ptr(), 1), 308);
            memfill_nochecks(b.offset, 3, [9u8, 8].as_ptr(), 0);
            assert_eq!(&bytes_of(&b)[..3], &[9, 9, 9]);
        }
    }

    #[test]
    fn memcopy_moves_and_reports_each_error() {
        let (s, _) = memnew(8, false);
        let (d, _) = memnew(4, false);
        unsafe {
            memfill(&s, s.offset, 8, [1u8, 2, 3, 4, 5, 6, 7, 8].as_ptr(), 8);
            assert_eq!(memcopy(&s, s.offset + 2, 4, &d, d.offset), 0);
            assert_eq!(bytes_of(&d), &[3, 4, 5, 6]);
            assert_eq!(memcopy(&s, s.offset, 6, &s, s.offset + 2), 0); // overlap = memmove
            assert_eq!(bytes_of(&s), &[1, 2, 1, 2, 3, 4, 5, 6]);
            let null = MemBlock::default();
            assert_eq!(memcopy(&null, 0, 1, &null, 0), 312);
            assert_eq!(memcopy(&null, 0, 1, &d, d.offset), 310);
            assert_eq!(memcopy(&s, s.offset, 1, &null, 0), 311);
            let (mut ss, mut dd) = (s, d);
            ss.lock_id += 1;
            dd.lock_id += 1;
            assert_eq!(memcopy(&ss, s.offset, 1, &dd, d.offset), 313);
            assert_eq!(memcopy(&ss, s.offset, 1, &d, d.offset), 305);
            assert_eq!(memcopy(&s, s.offset, 1, &dd, d.offset), 306);
            assert_eq!(memcopy(&s, s.offset, -1, &d, d.offset), 301);
            assert_eq!(memcopy(&s, s.offset + 7, 2, &d, d.offset + 3), 304);
            assert_eq!(memcopy(&s, s.offset + 7, 2, &d, d.offset), 302);
            assert_eq!(memcopy(&s, s.offset, 5, &d, d.offset), 303);
        }
    }

    #[test]
    fn mem_at_offset_and_mem() {
        let (b, e) = mem_at_offset(1234, 10, false);
        assert_eq!((b.offset, b.size, b.type_, b.elementsize, b.image, e), (1234, 10, MEMNEW_TYPE, 1, -1, 0));
        let (b, e) = mem_at_offset(1234, -1, false);
        assert_eq!((b.offset, b.size, b.type_, e), (0, 0, 0, 301));
        let lock = new_mem_lock();
        let m = unsafe { mem(55, 4, 1 + 128, 4, lock) };
        assert_eq!((m.offset, m.size, m.type_, m.elementsize, m.lock_offset), (55, 4, 129, 4, lock as isize));
        assert_eq!(m.lock_id as u64, unsafe { (*lock).id });
    }
}
