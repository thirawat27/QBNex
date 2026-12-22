//! Calls of the builtins (QIR `rt`), with the fast paths for the frequent ones.

use super::*;

/// Most arguments a builtin of the VM's fast path takes (LINE: 8).
pub(super) const FAST_ARGS: usize = 8;

pub(super) fn rt_f(v: &V) -> f64 {
    match v {
        V::F(f) => *f,
        V::X(x) => x.to_f64(),
        V::I(i) => *i as f64,
        _ => 0.0,
    }
}

pub(super) fn rt_i(v: &V) -> i64 {
    match v {
        V::I(i) => *i,
        V::F(f) => *f as i64,
        V::X(x) => x.to_i64(qb_float80::Round::Zero),
        V::P(p) => *p as i64,
        V::S(_) => 0,
    }
}

impl Vm<'_, '_> {
    /// Argument of a builtin as the shared runtime takes it.
    pub(super) fn rt_arg(&self, r: R, ty: Ty) -> V {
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
    pub(super) fn file_fast(&mut self, f: u32, d: R, a: &[(R, Ty)], ch: i64) -> Result<bool, i32> {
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
    pub(super) fn rt_call(&mut self, f: u32, d: R, args: u32) -> Result<Option<i32>, i32> {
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
    pub(super) fn rt_call_fast(&mut self, f: u32, args: u32) -> Result<Option<V>, Stop> {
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
    pub(super) fn rt_call_dispatch(&mut self, f: u32, args: u32) -> Result<Option<V>, Stop> {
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
}
