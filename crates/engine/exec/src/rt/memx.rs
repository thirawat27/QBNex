//! `_MEM` builtins of the runtime, routed to `qb_runtime::mem`. A `_MEM`
//! variable is the `mem_block` UDT (`MemBlock`, 56 bytes); QIR passes its address.

use super::builtins::Host;
use super::{e, Stop, R, V};
use qb_runtime::error::code;
use qb_runtime::mem::{self, MemBlock};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Lock shared by the blocks over nothing: `_MEM` of an array without elements or of "".
static VAR_LOCK: AtomicUsize = AtomicUsize::new(0);

fn var_lock() -> *mut mem::MemLock {
    let p = VAR_LOCK.load(Ordering::Relaxed);
    if p != 0 {
        return p as *mut mem::MemLock;
    }
    let l = mem::new_mem_lock();
    // a scope lock: `_MEMFREE` of one variable block must not free the lock that
    // all the others share (and that a later `_MEMNEW` would then reuse)
    // SAFETY: fresh lock from the pool, not yet shared.
    unsafe { (*l).type_ = mem::LOCK_SCOPE };
    VAR_LOCK.store(l as usize, Ordering::Relaxed);
    l
}

/// The `_MEM` UDT at `p`, copied out: VM storage has no alignment, so it is
/// never taken as a `&MemBlock`.
pub(crate) fn blk(vm: &mut dyn Host<'_>, p: u64) -> R<MemBlock> {
    let b = vm.bytes(p, std::mem::size_of::<MemBlock>())?;
    // SAFETY: `p` addresses a _MEM UDT of `size_of::<MemBlock>()` bytes, whose layout
    // is `MemBlock` (repr(C), plain integers).
    Ok(unsafe { std::ptr::read_unaligned(b.as_ptr() as *const MemBlock) })
}

/// Stores `m` in the `_MEM` UDT at `p`.
fn set_blk(vm: &mut dyn Host<'_>, p: u64, m: MemBlock) -> R<()> {
    let b = vm.bytes(p, std::mem::size_of::<MemBlock>())?;
    // SAFETY: as in `blk`.
    unsafe { std::ptr::write_unaligned(b.as_mut_ptr() as *mut MemBlock, m) };
    Ok(())
}

fn chk(err: i32) -> R<()> {
    if err != 0 {
        return Err(Stop::Err(err));
    }
    Ok(())
}

// What native code reads of a `_MEM` variable (`Inst::MemAt`). There is none in a
// browser, where the block is laid out for addresses of 32 bits.
#[cfg(target_pointer_width = "64")]
const _: () = {
    let at = [
        core::mem::offset_of!(MemBlock, offset),
        core::mem::offset_of!(MemBlock, size),
        core::mem::offset_of!(MemBlock, lock_id),
        core::mem::offset_of!(MemBlock, lock_offset),
    ];
    let mut k = 0;
    while k < 4 {
        assert!(at[k] == qb_jit::ctx::BLOCK_FIELDS[k] as usize);
        k += 1;
    }
    assert!(core::mem::offset_of!(mem::MemLock, id) == 0);
};

/// Address of the `n` bytes at `o` of the `_MEM` block whose variable is at `p`
/// (`_MEMGET`, `_MEMPUT`).
pub(crate) fn getp(vm: &mut dyn Host<'_>, p: u64, o: i64, n: i64) -> R<u64> {
    let b = blk(vm, p)?;
    // SAFETY: b is a mem_block; memget checks the range and the lock.
    let (q, err) = unsafe { mem::memget(&b, o as isize, n as isize) };
    chk(err)?;
    Ok(q as u64)
}

/// Handles `name` if it is a `_MEM` builtin; `None` otherwise.
pub(crate) fn call<'a>(vm: &mut dyn Host<'a>, name: &str, a: &[V]) -> Option<R<Option<V>>> {
    let i = |k: usize| a[k].i();
    let p = |k: usize| a[k].p();
    let r = (|| -> R<Option<V>> {
        match name {
            // the objects of a CLASS (`objects.rs`)
            "OBJUSE" => {
                let (class, size) = (i(1) as u32, i(2) as usize);
                return vm.objects().obj_use(p(0), class, size, a[3].s()).map_err(Stop::Err).map(|q| Some(V::P(q)));
            }
            "OBJSET" => vm.objects().obj_set(p(0), p(1)).map_err(Stop::Err)?,
            "OBJCLONE" => vm.objects().obj_clone(p(0), p(1)).map_err(Stop::Err)?,
            "OBJTAKE" => return vm.objects().obj_take(p(0)).map_err(Stop::Err).map(|h| Some(V::I(h as i64))),
            "OBJGIVE" => vm.objects().obj_give(p(0), i(1) as u64).map_err(Stop::Err)?,
            "OBJCOUNT" => return Ok(Some(V::I(vm.objects().live_objects() as i64))),
            "_MEMNEW" => {
                let (b, err) = mem::memnew(i(1) as isize, false);
                set_blk(vm, p(0), b)?;
                chk(err)?;
            }
            "_MEMIMAGE" => {
                let b = super::display::memimage(vm, i(1) as i32, i(2) != 0)?;
                set_blk(vm, p(0), b)?;
            }
            "_MEMAT" => {
                let (b, err) = mem::mem_at_offset(i(1) as isize, i(2) as isize, false);
                set_blk(vm, p(0), b)?;
                chk(err)?;
            }
            "_MEMVAR" => {
                let lock = vm.var_lock(p(1)).unwrap_or_else(var_lock);
                // SAFETY: the address is VM storage of `size` bytes, live as long as the lock.
                let b = unsafe { mem::mem(p(1) as isize, i(2) as isize, i(3) as i32, i(4) as isize, lock) };
                set_blk(vm, p(0), b)?;
            }
            "_MEMSTR" => {
                // a variable-length STRING: its current characters, one byte per element
                let n = vm.load_str(p(1))?.len();
                let q = vm.str_data(p(1))?;
                let lock = vm.str_lock(p(1))?.unwrap_or_else(var_lock);
                // SAFETY: the characters stay in place until the string is assigned again,
                // which ends the lock.
                let b = unsafe { mem::mem(q as isize, n as isize, i(2) as i32, 1, lock) };
                set_blk(vm, p(0), b)?;
            }
            "_MEMEXISTS" => {
                let b = blk(vm, p(0))?;
                // SAFETY: b is a mem_block.
                return Ok(Some(V::I(unsafe { mem::memexists(&b) }.into())));
            }
            "_MEMFREE" => {
                let mut b = blk(vm, p(0))?;
                // SAFETY: b is a mem_block.
                let err = unsafe { mem::memfree(&mut b) };
                set_blk(vm, p(0), b)?;
                chk(err)?;
            }
            "_MEMGETP" => {
                return getp(vm, p(0), i(1), i(2)).map(|q| Some(V::P(q)));
            }
            "_MEMFILLP" | "_MEMFILLS" => {
                let src: Vec<u8> = if name == "_MEMFILLS" {
                    a[3].s().to_vec()
                } else {
                    let n = usize::try_from(i(4)).map_err(|_| Stop::Err(code::INVALID_SIZE))?;
                    vm.bytes(p(3), n)?.to_vec()
                };
                let b = blk(vm, p(0))?;
                // SAFETY: memfill checks the destination range.
                chk(unsafe { mem::memfill(&b, i(1) as isize, i(2) as isize, src.as_ptr(), src.len() as isize) })?;
            }
            "_MEMPUTS" => {
                let s = a[2].s().to_vec();
                let b = blk(vm, p(0))?;
                // SAFETY: memget checks the range.
                let (q, err) = unsafe { mem::memget(&b, i(1) as isize, s.len() as isize) };
                chk(err)?;
                if b.sound != 0 {
                    // the mixer reads a _MEMSOUND block meanwhile: atomic stores
                    // SAFETY: memget checked the range against the live block.
                    unsafe { qb_audio::decode::store_relaxed(q.cast::<u8>(), &s) };
                } else if !s.is_empty() {
                    vm.bytes(q as u64, s.len())?.copy_from_slice(&s);
                }
            }
            "_MEMGETS" => {
                // _MEMGET into a variable-length STRING: as many bytes as the string holds
                let n = vm.load_str(p(2))?.len();
                let b = blk(vm, p(0))?;
                // SAFETY: memget checks the range.
                let (q, err) = unsafe { mem::memget(&b, i(1) as isize, n as isize) };
                chk(err)?;
                if n > 0 {
                    let s = if b.sound != 0 {
                        // the mixer may write a _MEMSOUND block meanwhile: atomic loads
                        let mut s = vec![0u8; n];
                        // SAFETY: memget checked the range against the live block.
                        unsafe { qb_audio::decode::load_relaxed(q.cast::<u8>(), &mut s) };
                        s
                    } else {
                        vm.bytes(q as u64, n)?.to_vec()
                    };
                    vm.store_str(p(2), &s)?;
                }
            }
            "_MEMCOPY" => {
                let s = blk(vm, p(0))?;
                let d = blk(vm, p(3))?;
                // SAFETY: memcopy checks both ranges.
                chk(unsafe { mem::memcopy(&s, i(1) as isize, i(2) as isize, &d, i(4) as isize) })?;
            }
            "_ARRADDR" | "_ARRBYTES" => {
                let (addr, bytes) = vm.array_extent(p(0))?;
                return Ok(Some(if name == "_ARRADDR" { V::P(addr) } else { V::I(bytes as i64) }));
            }
            _ => return e(-1),
        }
        Ok(None)
    })();
    match r {
        Err(Stop::Err(-1)) => None,
        other => Some(other),
    }
}
