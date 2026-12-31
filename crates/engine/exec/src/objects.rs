//! Objects of a CLASS. A variable, array element or field of a class is an 8-byte slot
//! with a reference: 0 before its first use, `OBJ_TAG` alone for NOTHING, else `OBJ_TAG`
//! and the address of the object's bytes (laid out as the TYPE of the class). In QIR the
//! slot is a TYPE with one `str` field, so whatever frees strings (a procedure's
//! variables, ERASE, REDIM) gives references back too, see [`Mem::free_str`].
//!
//! An object counts its references and goes with the last one. Objects that refer to each
//! other in a ring stay until the program ends.

use crate::mem::{Mem, OBJ_TAG};
use qb_runtime::error::code;
use std::alloc::{Layout, alloc_zeroed, dealloc};

/// What is in front of the bytes of an object.
#[repr(C, align(16))]
struct Head {
    refs: u64,
    class: u32,
    /// the objects made before and after this one (address of the bytes, 0: none)
    prev: u64,
    next: u64,
}

const HEAD: usize = size_of::<Head>();
// the compiler reads the class number there (docs/dev/qir.md, 6.1)
const _: () = assert!(HEAD - std::mem::offset_of!(Head, class) == 24);

/// The bytes of the objects of a class, and where the string and object slots are in them.
struct Class {
    size: usize,
    slots: Vec<u32>,
}

#[derive(Default)]
pub(crate) struct Objects {
    /// by the number the compiler gives a class
    classes: Vec<Option<Class>>,
    /// objects without a reference whose slots are still to be given back
    dying: Vec<u64>,
    /// the object made last, the start of the list of all
    newest: u64,
    live: u64,
}

impl Objects {
    fn bytes_of(&self, class: u32) -> usize {
        self.classes[class as usize].as_ref().map_or(0, |c| c.size)
    }

    /// Takes the object `at` out of the list and frees its memory.
    fn discard(&mut self, at: u64) {
        let o = at_head(at);
        // SAFETY: `at` is in the list, so it and its neighbours are allocated; `allocate`
        // made it with this layout
        unsafe {
            let Head { class, prev, next, .. } = *o;
            if prev == 0 {
                self.newest = next;
            } else {
                (*at_head(prev)).next = next;
            }
            if next != 0 {
                (*at_head(next)).prev = prev;
            }
            dealloc(o as *mut u8, layout(self.bytes_of(class)).expect("the layout it was allocated with"));
        }
        self.live -= 1;
    }
}

/// A program that ends or starts again (RUN, CLEAR) leaves its objects, and those of a ring.
impl Drop for Objects {
    fn drop(&mut self) {
        while self.newest != 0 {
            self.discard(self.newest);
        }
    }
}

fn at_head(at: u64) -> *mut Head {
    (at as usize - HEAD) as *mut Head
}

fn layout(size: usize) -> Option<Layout> {
    Layout::from_size_align(HEAD.checked_add(size)?, align_of::<Head>()).ok()
}

/// The head of the object `h` refers to; None for an unused slot and NOTHING.
fn head(h: u64) -> Option<*mut Head> {
    let at = h & !OBJ_TAG;
    (h & OBJ_TAG != 0 && at != 0).then(|| at_head(at))
}

type R<T> = Result<T, i32>;

impl Mem {
    /// Objects that exist now.
    pub(crate) fn live_objects(&self) -> u64 {
        self.objects.live
    }

    fn slot(&mut self, p: u64) -> R<u64> {
        self.ld(crate::bytecode::MTy::U64, p)
    }

    fn set_slot(&mut self, p: u64, h: u64) -> R<()> {
        self.st(crate::bytecode::MTy::U64, p, h)
    }

    fn allocate(&mut self, class: u32) -> R<u64> {
        let Some(Some(c)) = self.objects.classes.get(class as usize) else { return Err(code::INTERNAL_ERROR) };
        let l = layout(c.size).ok_or(code::OUT_OF_MEMORY)?;
        // SAFETY: the layout has the size of the head at least
        let p = unsafe { alloc_zeroed(l) };
        if p.is_null() {
            return Err(code::OUT_OF_MEMORY);
        }
        // SAFETY: `p` is fresh, aligned for a head and large enough for one
        unsafe { (p as *mut Head).write(Head { refs: 1, class, prev: 0, next: self.objects.newest }) };
        let at = p as u64 + HEAD as u64;
        if self.objects.newest != 0 {
            // SAFETY: an object of the list
            unsafe { (*at_head(self.objects.newest)).prev = at };
        }
        self.objects.newest = at;
        self.objects.live += 1;
        Ok(OBJ_TAG | at)
    }

    /// The address of the bytes of the object in the slot `p`. An unused slot gets a new
    /// object of `class` first (`size` bytes, slots at the 32-bit offsets `slots`).
    pub(crate) fn obj_use(&mut self, p: u64, class: u32, size: usize, slots: &[u8]) -> R<u64> {
        match self.slot(p)? {
            0 => {}
            OBJ_TAG => return Err(code::OBJECT_IS_NOTHING),
            h => return Ok(h & !OBJ_TAG),
        }
        let classes = &mut self.objects.classes;
        let k = class as usize;
        if classes.len() <= k {
            classes.resize_with(k + 1, || None);
        }
        if classes[k].is_none() {
            let slots = slots.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
            classes[k] = Some(Class { size, slots });
        }
        let h = self.allocate(class)?;
        self.obj_give(p, h)?;
        Ok(h & !OBJ_TAG)
    }

    fn retain(h: u64) {
        if let Some(o) = head(h) {
            // SAFETY: a slot that names an object keeps it alive
            unsafe { (*o).refs += 1 };
        }
    }

    /// The slot `dst` refers to the object of the slot `src`.
    pub(crate) fn obj_set(&mut self, dst: u64, src: u64) -> R<()> {
        let h = self.slot(src)?;
        Self::retain(h);
        self.obj_give(dst, h)
    }

    /// Puts the reference `h`, which the caller owns, into the slot `dst`.
    pub(crate) fn obj_give(&mut self, dst: u64, h: u64) -> R<()> {
        let old = self.slot(dst)?;
        self.set_slot(dst, h)?;
        self.release(old);
        Ok(())
    }

    /// Takes the reference out of the slot `p` (NOTHING when it was not used).
    pub(crate) fn obj_take(&mut self, p: u64) -> R<u64> {
        let h = self.slot(p)?;
        self.set_slot(p, 0)?;
        Ok(if h == 0 { OBJ_TAG } else { h })
    }

    /// The slot `dst` refers to a copy of the object of `src`: its strings are copied, the
    /// objects it refers to are shared.
    pub(crate) fn obj_clone(&mut self, dst: u64, src: u64) -> R<()> {
        let from = self.slot(src)?;
        let Some(o) = head(from) else { return self.obj_give(dst, from) };
        // SAFETY: as in `retain`
        let class = unsafe { (*o).class };
        let to = self.allocate(class)?;
        let (a, b) = (from & !OBJ_TAG, to & !OBJ_TAG);
        let c = self.objects.classes[class as usize].take().expect("a class with an object");
        // SAFETY: both are objects of `class`, `size` bytes each, and not the same
        unsafe { std::ptr::copy_nonoverlapping(a as usize as *const u8, b as usize as *mut u8, c.size) };
        let mut r = Ok(());
        for &at in &c.slots {
            let at = u64::from(at);
            r = r.and_then(|()| {
                let h = self.slot(a + at)?;
                let copy = if h & OBJ_TAG != 0 {
                    Self::retain(h);
                    h
                } else {
                    self.copy_str(h)
                };
                self.set_slot(b + at, copy)
            });
        }
        self.objects.classes[class as usize] = Some(c);
        r?;
        self.obj_give(dst, to)
    }

    /// Gives a reference back. What only this object referred to goes in a loop, not by
    /// recursion: the last reference to a list of a million nodes frees all of them.
    pub(crate) fn release(&mut self, h: u64) {
        let Some(o) = head(h) else { return };
        // SAFETY: as in `retain`
        let last = unsafe {
            (*o).refs -= 1;
            (*o).refs == 0
        };
        if !last {
            return;
        }
        self.objects.dying.push(h & !OBJ_TAG);
        if self.objects.dying.len() > 1 {
            return; // the loop below, further up, takes it
        }
        while let Some(&at) = self.objects.dying.last() {
            let o = at_head(at);
            // SAFETY: without a reference, but not deallocated before the end of this turn
            let class = unsafe { (*o).class } as usize;
            let c = self.objects.classes[class].take().expect("a class with an object");
            // (its place in the list stays taken, so that nested calls only add to it)
            let here = self.objects.dying.len() - 1;
            for &slot in &c.slots {
                let h = self.slot(at + u64::from(slot)).unwrap_or(0);
                self.free_str(h);
            }
            self.objects.classes[class] = Some(c);
            self.objects.dying.swap_remove(here);
            self.objects.discard(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::{ALL_STRS, MTy, MVar};

    /// A class of 24 bytes: a number, a string at 8 and an object at 16.
    fn slots() -> Vec<u8> {
        [8u32.to_le_bytes(), 16u32.to_le_bytes()].concat()
    }

    fn slot(m: &mut Mem) -> (u64, u32) {
        m.new_var(&MVar { size: 8, strs: ALL_STRS, array: false })
    }

    #[test]
    fn an_object_goes_with_its_last_reference() {
        let mut m = Mem::new();
        let ((a, ia), (b, ib)) = (slot(&mut m), slot(&mut m));
        let at = m.obj_use(a, 3, 24, &slots()).unwrap();
        m.st_str(at + 8, b"name").unwrap();
        m.obj_set(b, a).unwrap();
        assert_eq!(m.obj_use(b, 3, 24, &slots()).unwrap(), at);
        m.free_var(ia);
        assert_eq!((m.live_objects(), m.ld_str(at + 8).unwrap()), (1, &b"name"[..]));
        m.free_var(ib);
        assert_eq!(m.live_objects(), 0);
        assert!(m.live_strings().is_empty());
    }

    #[test]
    fn a_clone_has_its_own_strings_and_shares_its_objects() {
        let mut m = Mem::new();
        let (a, b) = (slot(&mut m).0, slot(&mut m).0);
        let at = m.obj_use(a, 0, 24, &slots()).unwrap();
        m.st_str(at + 8, b"one").unwrap();
        let inner = m.obj_use(at + 16, 0, 24, &slots()).unwrap();
        m.obj_clone(b, a).unwrap();
        let to = m.obj_use(b, 0, 24, &slots()).unwrap();
        m.st_str(to + 8, b"two").unwrap();
        assert_ne!(at, to);
        assert_eq!(m.ld_str(at + 8).unwrap(), b"one");
        assert_eq!(m.obj_use(to + 16, 0, 24, &slots()).unwrap(), inner);
        m.obj_give(a, 0).unwrap();
        assert_eq!(m.live_objects(), 2);
        m.obj_give(b, 0).unwrap();
        assert_eq!(m.live_objects(), 0);
    }

    #[test]
    fn nothing_is_an_error_to_use_and_a_long_list_is_freed_in_a_loop() {
        let mut m = Mem::new();
        let (a, t) = (slot(&mut m).0, slot(&mut m).0);
        let h = m.obj_take(a).unwrap();
        m.obj_give(a, h).unwrap();
        assert_eq!(m.obj_use(a, 0, 24, &slots()), Err(code::OBJECT_IS_NOTHING));
        for i in 0..300_000 {
            m.obj_give(t, 0).unwrap();
            let at = m.obj_use(t, 0, 24, &slots()).unwrap();
            m.st(MTy::U64, at, i).unwrap();
            m.obj_set(at + 16, a).unwrap();
            m.obj_set(a, t).unwrap();
        }
        assert_eq!(m.live_objects(), 300_000);
        m.obj_give(t, 0).unwrap();
        m.obj_give(a, 0).unwrap();
        assert_eq!(m.live_objects(), 0);
    }

    #[test]
    fn a_ring_ends_with_the_program() {
        let mut m = Mem::new();
        let a = slot(&mut m).0;
        let at = m.obj_use(a, 0, 24, &slots()).unwrap();
        m.obj_set(at + 16, a).unwrap();
        m.obj_give(a, 0).unwrap();
        assert_eq!(m.live_objects(), 1);
    }
}
