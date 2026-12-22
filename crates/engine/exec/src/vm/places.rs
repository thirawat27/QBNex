//! Places: array elements, reference parameters, CHAIN/COMMON values.

use super::*;

pub(super) enum PVal {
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
pub(super) enum RefT {
    /// numeric register (`Vm::nums`)
    N(usize),
    /// string register (`Vm::strs`)
    S(usize),
    /// element `o` of the array in slot `a` (`Vm::arrs`); checked at each use,
    /// since the callee may REDIM or ERASE the array
    E(usize, usize),
}

impl Vm<'_, '_> {
    pub(super) fn arr_index(&self, a: R, ab: usize) -> usize {
        if a & G != 0 {
            (a & !G) as usize
        } else {
            ab + a as usize
        }
    }

    /// Array for element access; an undeclared array gets QBasic's implicit
    /// `DIM name(10)` per subscript.
    pub(super) fn arr_at(&mut self, a: R, n: usize, cx: Ctx) -> Result<&mut Arr, i32> {
        let i = self.arr_index(a, cx.ab);
        if self.arrs[i].as_deref().is_none_or(|x| x.unset) {
            let f = if a & G != 0 { 0 } else { cx.func as usize };
            let ty = self.m.funcs[f].arr_tys[(a & !G) as usize];
            put_arr(&mut self.arrs[i], Arr::new(ty, vec![(self.m.option_base, 10); n])?);
        }
        Ok(self.arrs[i].as_deref_mut().unwrap())
    }

    #[inline(always)]
    pub(super) fn arr(&mut self, a: R, n: usize) -> Result<&mut Arr, i32> {
        let cx = self.cur_ctx();
        self.arr_at(a, n, cx)
    }

    pub(super) fn dim(&mut self, a: R, dims_r: R, n: u32, mode: DimMode) -> Result<(), i32> {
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

    pub(super) fn elem_off(&mut self, a: R, i: R, n: u32, cx: Ctx) -> Result<(usize, usize), i32> {
        let start = cx.nb + i as usize;
        let ai = self.arr_index(a, cx.ab);
        // implicit DIM first; then the subscripts are read where they are (no Vec per access)
        self.arr_at(a, n as usize, cx)?;
        let arr = self.arrs[ai].as_deref().expect("arr_at made it");
        let o = arr.off(self.nums[start..start + n as usize].iter().map(|&x| x as i64), n as usize)?;
        Ok((ai, o))
    }

    /// Value of a scalar place; a string is moved out (`take`) or copied.
    pub(super) fn place_take(&mut self, p: Place, cx: Ctx, take: bool) -> Result<PVal, i32> {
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

    pub(super) fn place_put(&mut self, p: Place, cx: Ctx, v: PVal) -> Result<(), i32> {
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

    /// What a [`Slot::R`] parameter bound to place `p` (of the frame `cx`) refers to.
    pub(super) fn reference(&mut self, p: Place, cx: Ctx) -> Result<RefT, i32> {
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
    pub(super) fn ref_in(&self, cx: Ctx, r: R) -> Result<RefT, i32> {
        self.ref_of(self.nums[cx.nb + r as usize])
    }

    /// The target of reference value `v` (see [`REF_TABLE`]). Only the loader's
    /// reference parameters are read like this; the value is checked all the same.
    #[inline]
    pub(super) fn ref_of(&self, v: u64) -> Result<RefT, i32> {
        if v & REF_TABLE != 0 {
            self.refs.get((v & !REF_TABLE) as usize).copied().ok_or(5)
        } else if (v as usize) < self.nums.len() {
            Ok(RefT::N(v as usize))
        } else {
            Err(5)
        }
    }

    #[inline]
    pub(super) fn ref_ld(&self, t: RefT) -> Result<u64, i32> {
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
    pub(super) fn ref_st(&mut self, t: RefT, v: u64) -> Result<(), i32> {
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
    pub(super) fn ref_str(&mut self, t: RefT) -> Result<&mut Vec<u8>, i32> {
        match t {
            RefT::S(i) => Ok(&mut self.strs[i]),
            RefT::E(a, o) => self.arrs[a].as_deref_mut().and_then(|arr| arr.str_at(o)).ok_or(9),
            RefT::N(_) => Err(13),
        }
    }

    /// `Ins::Chain`: COMMON (`get`) or CHAIN of the variable or array at place
    /// `pl`, with the same bytes CHAINGET / CHAINPUT and their array forms use
    /// in memory mode (rt/dosx.rs).
    pub(super) fn chain(&mut self, pl: u32, get: bool, k: ChainK) -> Result<(), i32> {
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

    pub(super) fn mem_dims(&self, dims: R, n: u32) -> Vec<(i64, i64)> {
        (0..n as usize)
            .map(|k| {
                let b = self.nb + dims as usize + 2 * k;
                (self.nums[b] as i64, self.nums[b + 1] as i64)
            })
            .collect()
    }
}
