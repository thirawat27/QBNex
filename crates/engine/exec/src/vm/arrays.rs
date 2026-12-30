//! Arrays: their storage by element type, bounds, REDIM, and CHAIN/COMMON of whole arrays.

use super::*;

#[derive(Debug, Clone)]
pub(super) enum ArrData {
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
    pub(super) dims: Vec<(i64, i64)>,
    pub(super) data: ArrData,
    /// What JIT'd code reads for inline 1-D numeric element access
    /// (`data` reallocates only in REDIM, which makes the view anew).
    pub(crate) view: qb_jit::ctx::ArrView,
    /// static array (`dims`): a second DIM keeps it and ERASE only clears it
    pub(super) fixed: bool,
    /// stands for an array that was never dimensioned (no elements; its first use
    /// is QBasic's implicit `DIM name(10)`): made when such an array is passed as
    /// `a()`, so the callee's DIM / REDIM is the caller's too
    pub(super) unset: bool,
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
pub(crate) struct ArrBox(pub(super) core::ptr::NonNull<Arr>);

impl ArrBox {
    pub(super) fn new(a: Arr) -> ArrBox {
        ArrBox(core::ptr::NonNull::from(Box::leak(Box::new(a))))
    }
    /// A second slot's handle on the same array; it must be given up with
    /// [`ArrBox::forget`], never dropped, and only while the owner lives.
    pub(super) fn share(&self) -> ArrBox {
        ArrBox(self.0)
    }
    /// Gives up a shared handle without freeing the array.
    pub(super) fn forget(self) {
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

/// `n` copies of `v`, or error 7 (out of memory) when the system has not the room:
/// `vec![v; n]` ends the process instead (DIM a#(400000000) on a small machine).
pub(super) fn filled<T: Clone>(n: usize, v: T) -> Result<Vec<T>, i32> {
    let mut x = Vec::new();
    x.try_reserve_exact(n).map_err(|_| 7)?;
    x.resize(n, v);
    Ok(x)
}

/// `v` with `n` elements, new ones 0 / "". Growing takes half as much again as `v` has
/// (when the system has the room), so that the next steps find it; a vector that shrinks
/// to less than half its storage gives the rest back.
pub(super) fn resize_kept<T: Clone + Default>(v: &mut Vec<T>, n: usize) -> Result<(), i32> {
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
pub(super) fn put_arr(slot: &mut Option<ArrBox>, new: Arr) {
    match slot {
        Some(a) => **a = new,
        None => *slot = Some(ArrBox::new(new)),
    }
}

impl Arr {
    pub(super) fn new(ty: MTy, dims: Vec<(i64, i64)>) -> Result<Arr, i32> {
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

    /// CLEAR and ERASE: every element back to 0 / "" (the storage of the array stays where
    /// it is; that of its strings is given back).
    pub(super) fn zero(&mut self) {
        each_arr!(&mut self.data, v => v.fill(Default::default()), v.iter_mut().for_each(|s| *s = Vec::new()))
    }

    pub(super) fn with_data(dims: Vec<(i64, i64)>, mut data: ArrData) -> Arr {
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
    pub(super) fn resize_1d(&mut self, dims: &[(i64, i64)]) -> Result<bool, i32> {
        let (&[_], &[(lb, ub)]) = (self.dims.as_slice(), dims) else { return Ok(false) };
        let n = ub.checked_sub(lb).and_then(|d| d.checked_add(1)).and_then(|n| usize::try_from(n).ok());
        let Some(n) = n.filter(|n| (1..=1 << 31).contains(n)) else { return Ok(false) };
        each_arr!(&mut self.data, v => resize_kept(v, n)?, resize_kept(v, n)?);
        let data = std::mem::replace(&mut self.data, ArrData::I8(Vec::new()));
        *self = Arr::with_data(dims.to_vec(), data);
        Ok(true)
    }

    /// Number of elements.
    pub(super) fn len(&self) -> usize {
        each_arr!(&self.data, v => v.len(), v.len())
    }

    /// LBOUND / UBOUND of dimension `dim`.
    pub(super) fn bound(&self, dim: i64, upper: bool) -> Result<i64, i32> {
        let k = usize::try_from(dim).ok().and_then(|d| d.checked_sub(1));
        let &(lb, ub) = k.and_then(|k| self.dims.get(k)).ok_or(9)?;
        Ok(i64::from(if upper { ub } else { lb } as i32))
    }

    /// String element `o`, if this is a string array that has it.
    pub(super) fn str_at(&mut self, o: usize) -> Option<&mut Vec<u8>> {
        match &mut self.data {
            ArrData::Str(v) => v.get_mut(o),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn ty(&self) -> MTy {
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
    pub(super) fn off1(&self, i: i64) -> Result<usize, i32> {
        match self.dims.as_slice() {
            [(lb, ub)] if i >= *lb && i <= *ub => Ok((i - lb) as usize),
            _ => Err(9),
        }
    }

    pub(super) fn off(&self, idx: impl Iterator<Item = i64>, n: usize) -> Result<usize, i32> {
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
    pub(super) fn get(&self, o: usize) -> u64 {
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
    pub(super) fn set(&mut self, o: usize, b: u64) {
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

    pub(super) fn strs(&mut self) -> &mut Vec<Vec<u8>> {
        match &mut self.data {
            ArrData::Str(v) => v,
            _ => unreachable!("string access to numeric array"),
        }
    }

    /// QB64 `REDIM _PRESERVE`: QB64 keeps the bytes in place and its arrays are
    /// column-major (first subscript fastest, as memory-mode arrays here), so an
    /// element keeps its column-major linear position. Register arrays are
    /// row-major: offsets are mapped through that position.
    pub(super) fn preserve_from(&mut self, old: Arr) {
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
pub(super) fn copy_preserved<T: Default>(d: &mut [T], mut s: Vec<T>, od: &[(i64, i64)], nd: &[(i64, i64)]) {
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
pub(super) fn row_major(dims: &[(i64, i64)], mut p: usize) -> usize {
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
pub(super) fn chain_put_arr(dos: &mut crate::rt::dosx::Dos, a: Option<&mut Arr>, k: ChainK) {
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
pub(super) fn chain_get_arr(dos: &mut crate::rt::dosx::Dos, slot: &mut Option<ArrBox>, ty: MTy, k: ChainK) -> Result<(), i32> {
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
