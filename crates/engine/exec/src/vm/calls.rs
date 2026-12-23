//! Calls of SUB and FUNCTION: frames, their registers and their parameters.

use super::*;

/// Deepest chain of procedure calls: an endless recursion stops here with error 7.
pub(super) const MAX_FRAMES: usize = 1_000_000;

/// Registers the VM keeps room for when procedures return; room for more, after a deep
/// recursion, goes back to the system.
pub(super) const SPARE_REGS: usize = 1 << 16;

#[derive(Debug, Clone, Copy)]
pub(super) struct Frame {
    /// memory blocks owned by the frame start here in `Vm::owned`
    pub(super) owned: usize,
    pub(super) func: u32,
    pub(super) ret: u32,
    pub(super) nb: usize,
    pub(super) sb: usize,
    pub(super) ab: usize,
    pub(super) caller_view: usize,
    pub(super) desc: u32,
    /// the frame's reference parameters start here in `Vm::refs`
    pub(super) refs: usize,
}

impl Vm<'_, '_> {
    /// Passes BYREF argument `p` (of the frame `cx`) to parameter `slot` of a
    /// callee whose window starts at `nb`/`sb`/`ab`.
    pub(super) fn bind_ref(&mut self, p: Place, slot: Slot, cx: Ctx, (nb, sb, ab): (usize, usize, usize)) -> Result<(), i32> {
        match (p, slot) {
            (Place::A(a), Slot::A(r)) => {
                // shared for the call, so the array is the same under every name it has
                let i = self.arr_index(a, cx.ab);
                if self.arrs[i].is_none() {
                    // never dimensioned: a placeholder the first DIM or use fills in,
                    // for the caller as well
                    let mut u = Arr::with_data(Vec::new(), ArrData::I16(Vec::new()));
                    u.unset = true;
                    self.arrs[i] = Some(ArrBox::new(u));
                }
                let h = self.arrs[i].as_ref().unwrap().share();
                self.arrs[ab + r as usize] = Some(h);
            }
            (p, Slot::R(r)) => {
                self.nums[nb + r as usize] = match self.reference(p, cx)? {
                    RefT::N(i) => i as u64,
                    t => {
                        self.refs.push(t);
                        (self.refs.len() - 1) as u64 | REF_TABLE
                    }
                };
            }
            // A SHARED string (or one of the main module's, whose frame is the first)
            // is moved into the procedure like any other: a procedure that names it
            // gets a reference instead (`byref`), and an ON ERROR or event handler sees
            // the text written back first (`handler_enter`). Copying it made each call
            // cost the string's length, so a loop that grew a string through a SUB was
            // quadratic. The debugger reads the main module's variables while a
            // procedure runs, so with it the text is still copied.
            #[cfg(feature = "debug")]
            (Place::SG(_), Slot::S(r)) => {
                let v = self.place_take(p, cx, false)?;
                self.slot_put(Slot::S(r), nb, sb, v)?;
            }
            #[cfg(feature = "debug")]
            (Place::S(_), Slot::S(r)) if self.view == 0 => {
                let v = self.place_take(p, cx, false)?;
                self.slot_put(Slot::S(r), nb, sb, v)?;
            }
            (p, s) => {
                let v = self.place_take(p, cx, true)?;
                self.slot_put(s, nb, sb, v)?;
            }
        }
        Ok(())
    }

    pub(super) fn slot_put(&mut self, s: Slot, nb: usize, sb: usize, v: PVal) -> Result<(), i32> {
        match (s, v) {
            (Slot::N(r), PVal::N(x)) => self.nums[nb + r as usize] = x,
            (Slot::S(r), PVal::S(x)) => self.strs[sb + r as usize] = x,
            _ => return Err(13),
        }
        Ok(())
    }

    /// End of the first `upto` arguments of a call (`fr` = the callee's frame, `cx`
    /// = the caller's): BYREF copies go back to their arguments, the callee's handles
    /// on shared arrays are given up. RET, every way of leaving a procedure other
    /// than RET, and a call whose arguments failed all come here.
    pub(super) fn unbind_args(&mut self, fr: &Frame, cx: Ctx, upto: usize) {
        let m = self.m;
        let func = &m.funcs[fr.func as usize];
        let cd = &m.calls[fr.desc as usize];
        for (arg, &slot) in cd.args.iter().zip(&func.params).take(upto) {
            let Arg::Ref(p) = *arg else { continue };
            let p = m.places[p as usize];
            let v = match slot {
                Slot::N(r) => {
                    let x = self.nums[fr.nb + r as usize];
                    match p {
                        Place::N(q, _) => self.nums[cx.nb + q as usize] = x,
                        Place::NG(g, _) => self.nums[g as usize] = x,
                        _ => {
                            // the element may be gone (array erased/redimmed inside the SUB)
                            let _ = self.place_put(p, cx, PVal::N(x));
                        }
                    }
                    continue;
                }
                Slot::S(r) if let Some(q) = str_register(p, cx) => {
                    // (as in `call`; what the argument held meanwhile goes with the window)
                    self.strs.swap(q, fr.sb + r as usize);
                    continue;
                }
                Slot::S(r) => PVal::S(std::mem::take(&mut self.strs[fr.sb + r as usize])),
                Slot::A(r) => {
                    if let Some(h) = self.arrs[fr.ab + r as usize].take() {
                        h.forget();
                    }
                    continue;
                }
                Slot::R(_) => continue,
            };
            let _ = self.place_put(p, cx, v);
        }
    }

    /// Gives up the handles frame `fr` has on its callers' arrays (array
    /// parameters, see `bind_ref`); the arrays stay with their owners.
    pub(super) fn release_arrays(&mut self, fr: &Frame) {
        for &slot in &self.m.funcs[fr.func as usize].params {
            if let Slot::A(r) = slot
                && let Some(h) = self.arrs.get_mut(fr.ab + r as usize).and_then(Option::take)
            {
                h.forget();
            }
        }
    }

    /// Storage of the variable group `g` (`Ins::NewVA`), owned by the current frame.
    #[inline(never)]
    pub(super) fn new_frame(&mut self, g: u32) -> u64 {
        let (p, id) = self.mem.new_frame(g, self.m.vgroups[g as usize].size);
        self.owned.push(id);
        self.vbase = p;
        p
    }

    /// String registers for a new frame of `n` registers, after `str_top` (empty: the
    /// registers of returned frames were emptied by `drop_window`).
    pub(super) fn push_strs(&mut self, n: u32) {
        let end = self.str_top + n as usize;
        if self.strs.len() < end {
            self.strs.resize_with(end, Vec::new);
        }
        self.str_top = end;
    }

    /// Frees the window of `fr`, the frame just removed from `frames`.
    pub(super) fn drop_window(&mut self, fr: &Frame) {
        self.nums.truncate(fr.nb);
        // the registers stay, emptied, with their buffers for the registers of later calls
        for v in &mut self.strs[fr.sb..self.str_top] {
            if v.capacity() > SPARE_STR_MAX {
                *v = Vec::new();
            } else {
                v.clear();
            }
        }
        self.str_top = fr.sb;
        self.arrs.truncate(fr.ab);
        self.refs.truncate(fr.refs);
        self.free_owned(fr.owned);
    }

    /// Gives back the stacks' room after a deep recursion. Only where no native code and
    /// no callback is under way, which hold addresses into them.
    #[cold]
    #[inline(never)]
    pub(super) fn trim_stacks(&mut self) {
        self.nums.shrink_to(SPARE_REGS);
        self.frames.shrink_to(SPARE_REGS);
        self.strs.truncate(self.str_top.max(SPARE_REGS));
        self.strs.shrink_to(SPARE_REGS);
    }

    /// ON ERROR / event handlers and `SUB _GL` run module-level code while
    /// procedures are suspended. The BYREF copies those procedures hold
    /// (`Slot::N` / `Slot::S`) are written to their arguments when such code
    /// starts, and read again when it goes back into the procedures, so the
    /// handler and the procedure see one variable, as with real references.
    /// `byref_sync` holds, per handler running, the frame count below which the
    /// arguments are the current values.
    #[cold]
    pub(super) fn handler_enter(&mut self) {
        let from = self.byref_sync.last().copied().unwrap_or(1);
        let n = self.frames.len();
        self.sync_frames(from, n, true);
        self.byref_sync.push(n.max(from));
    }

    /// The handler [`Vm::handler_enter`] started goes back into the procedures.
    #[cold]
    pub(super) fn handler_leave(&mut self) {
        if let Some(to) = self.byref_sync.pop() {
            let from = self.byref_sync.last().copied().unwrap_or(1);
            self.sync_frames(from, to, false);
        }
    }

    /// Writes the BYREF copies of frames `lo..hi` to their arguments (`out`,
    /// innermost first) or reads them back (outermost first).
    ///
    /// Strings are moved both ways, as at a call: the suspended procedures cannot
    /// read their copies while the handler runs, and copying made every event or
    /// error under a deep recursion cost the length of every BYREF string twice.
    /// The debugger shows the main module's variables during a call, so with it
    /// they are copied, as `bind_ref` does.
    pub(super) fn sync_frames(&mut self, lo: usize, hi: usize, out: bool) {
        let m = self.m;
        let moved = !cfg!(feature = "debug");
        let hi = hi.min(self.frames.len());
        for k in lo..hi {
            let fr = self.frames[if out { hi - 1 - (k - lo) } else { k }];
            let cx = self.ctx(fr.caller_view);
            let func = &m.funcs[fr.func as usize];
            for (arg, &slot) in m.calls[fr.desc as usize].args.iter().zip(&func.params) {
                let Arg::Ref(p) = *arg else { continue };
                let p = m.places[p as usize];
                match (slot, out) {
                    (Slot::N(r), true) => {
                        let _ = self.place_put(p, cx, PVal::N(self.nums[fr.nb + r as usize]));
                    }
                    (Slot::S(r), true) => {
                        let s = &mut self.strs[fr.sb + r as usize];
                        let v = if moved { std::mem::take(s) } else { s.clone() };
                        let _ = self.place_put(p, cx, PVal::S(v));
                    }
                    (Slot::N(r), false) => {
                        if let Ok(PVal::N(x)) = self.place_take(p, cx, false) {
                            self.nums[fr.nb + r as usize] = x;
                        }
                    }
                    (Slot::S(r), false) => {
                        if let Ok(PVal::S(s)) = self.place_take(p, cx, moved) {
                            self.strs[fr.sb + r as usize] = s;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) fn call(&mut self, f: u32, desc: u32, ret: u32) -> Result<u32, i32> {
        let m = self.m;
        let func = &m.funcs[f as usize];
        let cd = &m.calls[desc as usize];
        let cx = self.cur_ctx();
        let (nb, sb, ab) = (self.nums.len(), self.str_top, self.arrs.len());
        if self.frames.len() > MAX_FRAMES {
            return Err(7); // out of stack space (QB: error 7 / 28)
        }
        self.nums.extend_from_slice(&func.num_init);
        self.push_strs(func.n_str);
        self.arrs.resize_with(ab + func.n_arr() as usize, || None);
        let fr = Frame { owned: self.owned.len(), func: f, ret, nb, sb, ab, caller_view: self.view, desc, refs: self.refs.len() };
        for (k, (arg, &slot)) in cd.args.iter().zip(&func.params).enumerate() {
            let r = match *arg {
                // the common cases first: a number, a numeric variable passed BYREF
                Arg::N(r) if let Slot::N(d) = slot => {
                    self.nums[nb + d as usize] = self.nums[cx.nb + r as usize];
                    continue;
                }
                Arg::Ref(p) if let (Place::N(q, _), Slot::N(d)) = (m.places[p as usize], slot) => {
                    self.nums[nb + d as usize] = self.nums[cx.nb + q as usize];
                    continue;
                }
                // a string variable: the two registers swap their buffers (the callee's is
                // empty), so no text is copied and no buffer made or freed
                Arg::Ref(p) if let (Some(q), Slot::S(d)) = (str_register(m.places[p as usize], cx), slot) => {
                    self.strs.swap(q, sb + d as usize);
                    continue;
                }
                Arg::N(r) => self.slot_put(slot, nb, sb, PVal::N(self.nums[cx.nb + r as usize])),
                // a string by value: copied into the buffer the callee's register kept
                Arg::S(r) if let Slot::S(d) = slot => {
                    let mut buf = std::mem::take(&mut self.strs[sb + d as usize]);
                    refill(&mut buf, self.sget_in(cx.sb, r));
                    self.strs[sb + d as usize] = buf;
                    continue;
                }
                Arg::S(r) => {
                    let v = PVal::S(self.sget_in(cx.sb, r).to_vec());
                    self.slot_put(slot, nb, sb, v)
                }
                Arg::SMove(r) => {
                    let v = PVal::S(std::mem::take(&mut self.strs[cx.sb + r as usize]));
                    self.slot_put(slot, nb, sb, v)
                }
                Arg::Ref(p) => self.bind_ref(m.places[p as usize], slot, cx, (nb, sb, ab)),
            };
            if let Err(e) = r {
                // the call does not happen: what earlier arguments moved out of the
                // caller goes back
                self.unbind_args(&fr, cx, k);
                self.drop_window(&fr);
                return Err(e);
            }
        }
        self.frames.push(fr);
        self.set_view(self.frames.len() - 1);
        if let Some(p) = self.profile.as_deref_mut() {
            p.calls[f as usize] += 1;
            *p.edges.entry((cx.func, f)).or_default() += 1;
        }
        Ok(func.entry)
    }

    /// Frees the bytes of arrays redimensioned or erased inside a SUB/FUNCTION
    /// ([`crate::mem::Mem::keep_freed`]) once no register of an active procedure holds
    /// an address into them. An address is a plain number in a register; a number
    /// that only looks like one keeps the bytes a little longer, nothing else.
    pub(super) fn prune_retired(&mut self) {
        if !self.mem.has_retired() {
            return;
        }
        // the main module passes addresses but keeps none across statements
        let from = self.frames.get(1).map_or(self.nums.len(), |f| f.nb);
        if rt::dosx::holds_addresses(&self.rt) {
            for (lo, hi) in self.mem.retired_spans() {
                if !self.nums[from..].iter().any(|&v| v >= lo && v < hi) {
                    self.end_storage(lo, hi);
                }
            }
        }
        let regs = &self.nums[from..];
        self.mem.prune_retired(|lo, hi| regs.iter().any(|&v| v >= lo && v < hi));
    }

    pub(super) fn ret(&mut self) -> Result<u32, i32> {
        let m = self.m;
        if self.frames.len() < 2 {
            return Err(51);
        }
        let fr = self.frames.pop().unwrap();
        let func = &m.funcs[fr.func as usize];
        let cd = &m.calls[fr.desc as usize];
        let cx = self.ctx(fr.caller_view);
        if self.frames.len() == self.cb.depth {
            self.callback_result(&fr);
        }
        if let (Some(d), Some((slot, rty))) = (cd.dest, func.ret) {
            match slot {
                Slot::N(r) => {
                    self.nums[cx.nb + d as usize] = self.nums[fr.nb + r as usize];
                    if rty == Ty::F80 {
                        self.nums[cx.nb + d as usize + 1] = self.nums[fr.nb + r as usize + 1];
                    }
                }
                // the caller's former buffer goes to the callee's register (kept by drop_window)
                Slot::S(r) => self.strs.swap(cx.sb + d as usize, fr.sb + r as usize),
                Slot::A(_) | Slot::R(_) => {}
            }
        }
        self.unbind_args(&fr, cx, usize::MAX);
        self.drop_window(&fr);
        if self.mem.has_retired() {
            self.prune_retired();
        }
        let depth = self.frames.len();
        if !self.try_stack.is_empty() {
            self.try_unwind(depth);
        }
        // depths only grow toward the top of the stack (an entry is pushed at the current
        // frame count): popping the deeper ones is enough, no scan of a deep stack
        while self.gosub.last().is_some_and(|g| g.depth > depth) {
            self.gosub.pop();
        }
        self.set_view(fr.caller_view);
        Ok(fr.ret)
    }

    pub(super) fn free_owned(&mut self, from: usize) {
        while self.owned.len() > from {
            let p = self.owned.pop().unwrap();
            if rt::dosx::holds_addresses(&self.rt)
                && let Some((lo, hi)) = self.mem.var_range(p)
            {
                self.end_storage(lo, hi);
            }
            self.mem.free_var(p);
        }
    }

    /// The storage `lo..hi` is about to be freed: nothing the runtime keeps for PEEK, POKE
    /// and FIELD refers to it any more.
    #[cold]
    fn end_storage(&mut self, lo: u64, hi: u64) {
        rt::dosx::keep_last(self, lo, hi);
        rt::dosx::end_storage(&mut self.rt, lo, hi);
    }

    /// Runs `change`, a DIM, REDIM or ERASE of the array `desc` (`keep`: REDIM _PRESERVE).
    pub(super) fn change_array(&mut self, desc: u64, keep: bool, change: impl FnOnce(&mut crate::mem::Mem) -> Result<(), i32>) -> Result<(), i32> {
        self.mem.keep_freed = self.frames.len() > 1;
        let r = if rt::dosx::holds_addresses(&self.rt) {
            let (lo, n) = self.mem.array_extent(desc).unwrap_or_default();
            rt::dosx::keep_last(self, lo, lo + n);
            let r = change(&mut self.mem);
            let (new, len) = self.mem.array_extent(desc).unwrap_or_default();
            if new != lo {
                if keep {
                    // the FIELD variables that are kept have moved
                    for f in &mut self.rt.field_vars {
                        let at = f.0.wrapping_sub(lo);
                        if at < n.min(len) {
                            f.0 = new + at;
                        }
                    }
                }
                rt::dosx::end_storage(&mut self.rt, lo, lo + n);
            }
            r
        } else {
            change(&mut self.mem)
        };
        self.prune_retired();
        r
    }
}
