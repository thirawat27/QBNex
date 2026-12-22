//! String registers and the instructions on them.

use super::*;

/// Largest buffer a returned frame's string register keeps (`Vm::str_top`).
pub(super) const SPARE_STR_MAX: usize = 1 << 14;

/// A buffer above this goes back to the system when a value under a quarter of its size
/// replaces what it held.
pub(super) const LARGE_STR: usize = 1 << 20;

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
pub(super) fn str_register(p: Place, cx: Ctx) -> Option<usize> {
    match p {
        _ if cfg!(feature = "debug") => None,
        Place::S(r) => Some(cx.sb + r as usize),
        Place::SG(g) => Some(g as usize),
        _ => None,
    }
}

impl Vm<'_, '_> {
    #[inline(always)]
    pub(super) fn sget(&self, r: R) -> &[u8] {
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

    pub(super) fn sget_in(&self, sb: usize, r: R) -> &[u8] {
        if r & K != 0 {
            &self.m.kstr[(r & !K) as usize]
        } else {
            &self.strs[sb + r as usize]
        }
    }

    #[inline(always)]
    pub(super) fn sdst(&mut self, r: R) -> &mut Vec<u8> {
        let i = self.sb + r as usize;
        &mut self.strs[i]
    }

    /// d = s, which keeps the former buffer of d for the next value made in it.
    #[inline(always)]
    pub(super) fn take_s(&mut self, d: R, s: R) {
        let (i, j) = (self.sb + d as usize, self.sb + s as usize);
        self.strs.swap(i, j);
        if self.strs[j].capacity() > LARGE_STR {
            self.strs[j] = Vec::new();
        }
    }

    /// Module-level string `g` = s, in its own buffer (no allocation per store).
    #[inline(always)]
    pub(super) fn set_gs(&mut self, g: R, s: R) {
        let src: *const [u8] = self.sget(s);
        let dst = &mut self.strs[g as usize];
        if !std::ptr::eq(dst.as_slice(), src) {
            // SAFETY: distinct buffers (checked above)
            refill(dst, unsafe { &*src });
        }
    }

    /// d = CHR$(c)
    #[inline(always)]
    pub(super) fn chr(&mut self, d: R, c: i64) -> Result<(), i32> {
        let c = u8::try_from(c).map_err(|_| 5)?;
        let dst = self.sdst(d);
        dst.clear();
        dst.push(c);
        Ok(())
    }

    /// d = a(i), into the register's own buffer (no allocation per load).
    #[inline(always)]
    pub(super) fn ld_e1s(&mut self, d: R, a: R, i: i64) -> Result<(), i32> {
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
    pub(super) fn st_e1s(&mut self, a: R, i: i64, s: R) -> Result<(), i32> {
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
    pub(super) fn app_e1s(&mut self, a: R, i: i64, s: R) -> Result<(), i32> {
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
    pub(super) fn smov(&mut self, d: R, s: R) {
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
    pub(super) fn put_s(&mut self, s: R, args: u32) -> Result<(), i32> {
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
    pub(super) fn app_m(&mut self, s: R, a: R) -> Result<(), i32> {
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
    pub(super) fn app_gs(&mut self, g: R, a: R, bb: R) -> Result<(), i32> {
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
    pub(super) fn concat(&mut self, d: R, a: R, bb: R) -> Result<(), i32> {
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
    pub(super) fn ssub(&mut self, d: R, s: R, from: usize, to: usize) {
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
}
