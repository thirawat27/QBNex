//! The interpreter loop.

use super::*;

#[inline(always)]
pub(super) fn b(v: bool) -> u64 {
    if v {
        -1i64 as u64
    } else {
        0
    }
}

/// Integer division: 32-bit `idiv` when both operands fit (much cheaper than 64-bit on x86-64).
#[inline(always)]
pub(super) fn idiv(x: i64, y: i64, w: W) -> i64 {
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
pub(super) fn irem(x: i64, y: i64, w: W) -> i64 {
    if w == W::U64 {
        return ((x as u64) % (y as u64)) as i64;
    }
    if w != W::W64 && x as i32 as i64 == x && y as i32 as i64 == y {
        (x as i32).wrapping_rem(y as i32) as i64
    } else {
        x.wrapping_rem(y)
    }
}

impl<'m> Vm<'m, '_> {
    /// Runs from `pc` until END (`Ok`) or an error (`Err((code, pc))`).
    pub(super) fn exec(&mut self, pc: u32) -> Result<i32, (i32, u32)> {
        self.exec_impl::<false>(pc).map(|_| self.exit_code)
    }

    /// The interpreter loop. `STEP`: return after one instruction with the next pc.
    #[inline(always)]
    pub(super) fn exec_impl<const STEP: bool>(&mut self, mut pc: u32) -> Result<u32, (i32, u32)> {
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
                        qb_runtime::round::bits64(if trunc { f.trunc() } else { f.round_ties_even() })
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
                    let a = r!(a);
                    tryc!(self.change_array(a, mode == DimMode::RedimPreserve, |m| m.dim(a, mode, b)));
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
                    let a = r!(a);
                    tryc!(self.change_array(a, false, |m| m.erase(a)));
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
                    // a library function may write into a string: what it writes into a
                    // literal must not become the literal of the rest of the run (the copies
                    // stay until its result is read, which may point into them)
                    let mut literals: Vec<Vec<u8>> = Vec::new();
                    for ((&r, &t), val) in xc.args.iter().zip(&xc.tys).zip(vals.iter_mut()) {
                        use crate::bytecode::XTy as T;
                        *val = match t {
                            T::Str => {
                                // an empty string still points at readable memory (a zero
                                // byte), not the dangling pointer of an empty Vec
                                static EMPTY: [u8; 1] = [0];
                                let s = self.sget(r);
                                let p = if s.is_empty() {
                                    EMPTY.as_ptr()
                                } else if r & K != 0 {
                                    let copy = s.to_vec();
                                    let p = copy.as_ptr();
                                    literals.push(copy);
                                    p
                                } else {
                                    s.as_ptr()
                                };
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

    /// Executes exactly the instruction at `pc` (used by native code for
    /// everything it does not compile itself). Returns the next pc.
    pub(crate) fn step_one(&mut self, pc: u32) -> Result<u32, (i32, u32)> {
        self.exec_impl::<true>(pc)
    }
}
