//! Several turns of a loop for one check, one after the other.
//!
//! What cannot be done side by side still gains from everything being checked once, before
//! the first turn: sums of floating-point numbers, a column of a table, every n-th element,
//! an element that depends on the one before. The turns are done in groups of 4, in their
//! order and with their loads and stores in order, so places may overlap. Subscripts,
//! events and the copies of variables in memory are seen to once for a group or once for
//! the loop, where the ordinary code does it in every turn.

use super::*;

/// Most values of a loop done 4 turns at a time, and at all.
const SMALL: usize = 40;
const LARGE: usize = 100;
/// Most things under an IF: all of them are worked out, whether they are used or not.
const MAX_CHOICES: usize = 6;

/// How far a place moves every turn, in bytes.
#[derive(Clone, Copy)]
enum Dist {
    Const(i64),
    Var(Value),
}

impl<'a, M: cranelift_module::Module> Gen<'a, M> {
    pub(super) fn plan_ordered(&self, head: usize, latch: usize) -> R<Plan> {
        let (mut body, mut env, mut cond, mut go, first) = self.body(head, latch, None)?;
        if let Some(r) = Self::sign_of(&body, cond) {
            (body, env, cond, go, _) = self.body(head, latch, Some((r, false)))?;
        }
        let mut steps = HashMap::new();
        let mut carried = Vec::new();
        let mut roots = Vec::new();
        let mut regs: Vec<(Reg, N)> = env.iter().map(|(r, n)| (*r, *n)).collect();
        regs.sort_unstable();
        for (r, e) in regs {
            let Some(phi) = body.nodes.iter().position(|o| *o == Op::Phi(r)).map(|p| p as N) else {
                self.set_every_turn(r)?;
                continue;
            };
            if e == phi {
                steps.insert(r, 0);
            } else if let Some(k) = Self::step_of(&body, e, r) {
                steps.insert(r, k);
                roots.push(e);
            } else if matches!(self.ty(r), Ty::I64 | Ty::F64) {
                carried.push((r, phi, e));
            } else {
                return None;
            }
        }
        if carried.is_empty() && body.stores == 0 {
            return None;
        }
        let choices = body.nodes.iter().filter(|o| matches!(o, Op::Sel(..))).count()
            + body.items.iter().filter(|i| matches!(i, Item::Store { mask: Some(_), .. })).count();
        if choices > MAX_CHOICES {
            return None;
        }
        let singles = HashSet::new();
        let lw = Lower { body: &mut body, steps, singles: &singles, code: vec![], known: HashMap::new(), fits: vec![] };
        let (test, limit, by, strict) = lw.goes_on(cond, go)?;
        let lins: Vec<Option<i64>> = (0..lw.body.nodes.len() as N).map(|n| lw.lin(n)).collect();
        let steps = lw.steps;
        let lin = |n: N| lins[n as usize];

        roots.extend([test, limit]);
        for p in 0..body.places.len() {
            let at = body.address(p);
            let even = |n: &N| match body.at(*n) {
                Op::MAddr(d, i, j) => lin(d) == Some(0) && lin(i).is_some() && j.is_none_or(|j| lin(j).is_some()),
                Op::MemAt(m, o, n) => lin(m) == Some(0) && lin(o).is_some() && lin(n) == Some(0),
                _ if matches!(body.places[p], Place::Mem { .. }) => lin(*n) == Some(0),
                _ => lin(*n).is_some(),
            };
            if !at.iter().all(even) {
                return None;
            }
            roots.extend(at);
        }

        // what is worked out in a turn
        let mut needed = vec![false; body.nodes.len()];
        let mut todo: Vec<N> = carried.iter().map(|c| c.2).collect();
        for i in &body.items {
            match *i {
                Item::Load(_) => {}
                Item::Store { val, mask, .. } => todo.extend([Some(val), mask].into_iter().flatten()),
                Item::Guard(c) => todo.push(c),
            }
        }
        while let Some(n) = todo.pop() {
            if std::mem::replace(&mut needed[n as usize], true) || lin(n) == Some(0) {
                continue;
            }
            match body.at(n) {
                Op::Undef | Op::MAddr(..) | Op::MemAt(..) | Op::Bin(BinOp::Pow, ..) => return None,
                Op::Bin(BinOp::IDiv | BinOp::Mod | BinOp::UDiv | BinOp::UMod, _, c) if matches!(body.cint(c), None | Some(0 | -1)) => {
                    return None;
                }
                Op::Load(..) => {}
                _ => todo.extend(body.args(n)),
            }
        }
        let size = needed.iter().filter(|n| **n).count();
        if size > LARGE {
            return None;
        }
        let moving: Vec<bool> = lins.iter().map(|k| k.is_some_and(|k| k != 0)).collect();
        let wraps = body.wraps(roots, &moving);
        Some(Plan {
            step: None,
            steps,
            accs: vec![],
            code: vec![],
            live: vec![],
            fits: vec![],
            wraps,
            test,
            limit,
            by,
            strict,
            first,
            turns: if size <= SMALL { 4 } else { 2 },
            strides: HashMap::new(),
            lins,
            carried,
            needed,
            body,
        })
    }
}

/// The values of one turn.
struct Turn<'p> {
    p: &'p Plan,
    /// its number: what is in a register, and how many after that
    t: Value,
    after: i64,
    vals: HashMap<N, Value>,
}

impl Emit {
    /// How far place `k` moves every turn.
    fn distance<M: cranelift_module::Module>(&self, g: &mut Gen<M>, p: &Plan, k: usize) -> Dist {
        let lin = |n: N| p.lins[n as usize].unwrap_or(0);
        let even = |g: &mut Gen<M>, k: i64, size: i64| match parts(k) {
            (c, 0) => Dist::Const(c * size),
            _ => {
                let v = self.grow(g, p, k);
                Dist::Var(g.b.ins().imul_imm_s(v, size))
            }
        };
        // `rows` times the length of a row, and `k`, in elements of `size` bytes
        let table = |g: &mut Gen<M>, rows: i64, row: Value, k: i64, size: Value| {
            let (r, c) = (self.grow(g, p, rows), self.grow(g, p, k));
            let r = g.b.ins().imul(r, row);
            let e = g.b.ins().iadd(r, c);
            Dist::Var(g.b.ins().imul(e, size))
        };
        let elem = i64::from(p.body.places[k].elem().size());
        match p.body.places[k] {
            Place::View { table: t, index, view_off, i, j: Some(j), .. } if lin(i) != 0 => {
                let Some(v) = g.views.iter().find(|v| (v.table, v.index, v.view_off, v.two) == (t, index, view_off, true)).copied() else {
                    return Dist::Const(0);
                };
                let (row, size) = (g.b.use_var(v.len[1]), g.b.ins().iconst(types::I64, elem));
                table(g, lin(i), row, lin(j), size)
            }
            Place::View { i, j, .. } => even(g, lin(j.unwrap_or(i)), elem),
            Place::Str { i, .. } => even(g, lin(i), 1),
            Place::Plot { x, y } if lin(y) == 0 => even(g, lin(x), elem),
            Place::Plot { x, y } => {
                let (w, size) = (g.ctx_load(types::I64, OFF_PLOT_W), g.b.ins().iconst(types::I64, elem));
                table(g, lin(y), w, lin(x), size)
            }
            Place::Mem { ptr, .. } => match p.body.at(ptr) {
                Op::MAddr(_, i, j) if lin(i) == 0 && j.is_none_or(|j| lin(j) == 0) => Dist::Const(0),
                Op::MAddr(d, i, j) => {
                    let tl = MemFlagsData::trusted();
                    let d = self.first[&d];
                    let id = g.b.ins().band_imm_s(d, i64::MAX);
                    let all = g.b.use_var(g.v_mviews);
                    let o = g.b.ins().ishl_imm_s(id, i64::from(MEM_VIEW_SHIFT));
                    let v = g.b.ins().iadd(all, o);
                    let size = g.b.ins().load(types::I64, tl, v, OFF_MV_ESIZE);
                    let len = g.b.ins().load(types::I64, tl, v, OFF_MV_LEN);
                    table(g, j.map_or(0, lin), len, lin(i), size)
                }
                Op::MemAt(_, o, _) => even(g, lin(o), 1),
                _ => Dist::Const(0),
            },
        }
    }

    /// Condition `n` in turn `t`: not zero where it holds.
    fn holds<M: cranelift_module::Module>(&mut self, g: &mut Gen<M>, t: &mut Turn, n: N) -> Value {
        let b = &t.p.body;
        if t.p.lins[n as usize] == Some(0) || !b.is_mask(n) {
            return self.value(g, t, n);
        }
        match b.at(n) {
            Op::Cmp(cc, x, y) => {
                let ty = if b.is_float(x) { Ty::F64 } else { Ty::I64 };
                let (x, y) = (self.value(g, t, x), self.value(g, t, y));
                g.holds(cc, ty, x, y)
            }
            Op::Not(a) => {
                let v = self.holds(g, t, a);
                g.b.ins().icmp_imm_s(IntCC::Equal, v, 0)
            }
            Op::Bin(op, x, y) => {
                // (a condition that stays the same is all ones or none, another 1 or 0)
                let [x, y] = [x, y].map(|n| {
                    let v = self.holds(g, t, n);
                    if g.b.func.dfg.value_type(v) == types::I8 { v } else { g.b.ins().icmp_imm_s(IntCC::NotEqual, v, 0) }
                });
                match op {
                    BinOp::And => g.b.ins().band(x, y),
                    BinOp::Or => g.b.ins().bor(x, y),
                    _ => g.b.ins().bxor(x, y),
                }
            }
            _ => self.value(g, t, n),
        }
    }

    /// Value `n` in turn `t`.
    fn value<M: cranelift_module::Module>(&mut self, g: &mut Gen<M>, t: &mut Turn, n: N) -> Value {
        if t.p.lins[n as usize] == Some(0) {
            return self.eval(g, t.p, n, false);
        }
        if let Some(&v) = t.vals.get(&n) {
            return v;
        }
        let b = &t.p.body;
        let v = match b.at(n) {
            Op::Phi(r) => {
                // (the others are in `vals` from the start)
                let k = t.p.steps.get(&r).copied().unwrap_or(0);
                let first = self.eval(g, t.p, n, false);
                let by = self.grow(g, t.p, k);
                let d = g.b.ins().imul(t.t, by);
                let v = g.b.ins().iadd(first, d);
                let d = g.b.ins().imul_imm_s(by, t.after);
                g.b.ins().iadd(v, d)
            }
            Op::Bin(op, x, y) => {
                let (x, y) = (self.value(g, t, x), self.value(g, t, y));
                g.bin(op, if b.is_float(n) { Ty::F64 } else { Ty::I64 }, x, y)
            }
            Op::Cmp(cc, x, y) => {
                let ty = if b.is_float(x) { Ty::F64 } else { Ty::I64 };
                let (x, y) = (self.value(g, t, x), self.value(g, t, y));
                g.compare(cc, ty, types::I64, x, y)
            }
            Op::Neg(a) => {
                let v = self.value(g, t, a);
                if b.is_float(a) { g.b.ins().fneg(v) } else { g.b.ins().ineg(v) }
            }
            Op::Not(a) => {
                let v = self.value(g, t, a);
                g.b.ins().bnot(v)
            }
            Op::Sel(c, x, y) => {
                let (c, x, y) = (self.holds(g, t, c), self.value(g, t, x), self.value(g, t, y));
                g.b.ins().select(c, x, y)
            }
            Op::Math(op, a) => {
                let v = self.value(g, t, a);
                g.math(op, v)
            }
            Op::ToF(a) => {
                let v = self.value(g, t, a);
                g.conv(Ty::I64, Ty::F64, v)
            }
            Op::ToI(a) => {
                let v = self.value(g, t, a);
                let v = g.b.ins().nearest(v);
                g.b.ins().fcvt_to_sint_sat(types::I64, v)
            }
            // (loads are in `vals`; the rest is even, or `plan_ordered` gave up)
            Op::Load(..) | Op::Int(_) | Op::Flt(_) | Op::Inv(_) | Op::Undef | Op::Glob(_) | Op::SLen(..) | Op::MAddr(..) | Op::MemAt(..) => {
                g.fail.get_or_insert_with(|| "a value of a loop in order".into());
                g.b.ins().iconst(types::I64, 0)
            }
        };
        t.vals.insert(n, v);
        v
    }

    pub(super) fn run_ordered<M: cranelift_module::Module>(mut self, g: &mut Gen<M>, p: &Plan) {
        let i64t = types::I64;
        let n = self.start(g, p);
        let places = p.body.places.len();
        for k in 0..places {
            self.base(g, p, k);
        }
        if g.fail.is_some() {
            g.b.ins().jump(self.skip, &[]);
            let dead = g.b.create_block();
            g.b.switch_to_block(dead);
            return;
        }
        let dist: Vec<Dist> = (0..places).map(|k| self.distance(g, p, k)).collect();
        // what stays the same, and where everything starts
        for (k, _) in p.needed.iter().enumerate().filter(|(_, n)| **n) {
            if p.lins[k] == Some(0) || matches!(p.body.at(k as N), Op::Phi(_)) {
                self.eval(g, p, k as N, false);
            }
        }

        // the loop: the turns done so far, what they hand on, and the addresses that move by
        // a distance only known now
        let (top, body, done) = (g.b.create_block(), g.b.create_block(), g.b.create_block());
        let zero = g.b.ins().iconst(i64t, 0);
        let mut args: Vec<ir::BlockArg> = vec![zero.into()];
        let mut types = vec![i64t];
        for &(r, phi, _) in &p.carried {
            let v = self.eval(g, p, phi, false);
            args.push(v.into());
            types.push(if g.ty(r).is_float() { types::F64 } else { i64t });
        }
        let moved: Vec<usize> = (0..places).filter(|k| matches!(dist[*k], Dist::Var(_))).collect();
        for k in &moved {
            args.push(self.bases[k].into());
            types.push(i64t);
        }
        for &t in &types {
            g.b.append_block_param(top, t);
            g.b.append_block_param(done, t);
        }
        g.b.ins().jump(top, &args);
        g.b.switch_to_block(top);
        let params = g.b.block_params(top).to_vec();
        let t = params[0];
        let mut now: Vec<Value> = params[1..].to_vec();
        let list = |t: Value, now: &[Value]| -> Vec<ir::BlockArg> { std::iter::once(t).chain(now.iter().copied()).map(Into::into).collect() };
        let ev = g.event_word();
        g.b.ins().brif(ev, done, &list(t, &now), body, &[]);
        g.to(body);
        for after in 0..p.turns {
            let mut turn = Turn { p, t, after, vals: HashMap::new() };
            for (c, v) in p.carried.iter().zip(&now) {
                turn.vals.insert(c.1, *v);
            }
            let place = |s: &Self, g: &mut Gen<M>, k: usize, now: &[Value]| match dist[k] {
                Dist::Var(_) => now[p.carried.len() + moved.iter().position(|m| *m == k).unwrap_or(0)],
                Dist::Const(0) => s.bases[&k],
                Dist::Const(c) => {
                    let o = g.b.ins().imul_imm_s(t, c);
                    let a = g.b.ins().iadd(s.bases[&k], o);
                    g.b.ins().iadd_imm_s(a, c * after)
                }
            };
            for i in &p.body.items {
                match *i {
                    Item::Load(n) => {
                        if p.needed[n as usize]
                            && let Op::Load(k, _) = p.body.at(n)
                        {
                            let a = place(&self, g, k, &now);
                            let v = g.mem_load(p.body.places[k].elem(), a);
                            turn.vals.insert(n, v);
                        }
                    }
                    Item::Store { place: k, val, mask } => {
                        let mut v = self.value(g, &mut turn, val);
                        let a = place(&self, g, k, &now);
                        let elem = p.body.places[k].elem();
                        if let Some(m) = mask {
                            let m = self.holds(g, &mut turn, m);
                            let old = g.mem_load(elem, a);
                            v = g.b.ins().select(m, v, old);
                        }
                        g.mem_store(elem, v, a);
                    }
                    Item::Guard(c) => {
                        let c = self.holds(g, &mut turn, c);
                        let t = g.b.ins().iadd_imm_s(t, after);
                        let next = g.b.create_block();
                        g.b.ins().brif(c, done, &list(t, &now), next, &[]);
                        g.to(next);
                    }
                }
            }
            let mut new: Vec<Value> = p.carried.iter().map(|c| self.value(g, &mut turn, c.2)).collect();
            for (k, at) in moved.iter().zip(&now[p.carried.len()..]) {
                if let Dist::Var(d) = dist[*k] {
                    new.push(g.b.ins().iadd(*at, d));
                }
            }
            now = new;
        }
        let t = g.b.ins().iadd_imm_s(t, p.turns);
        let more = g.b.ins().icmp(IntCC::UnsignedLessThan, t, n);
        let args = list(t, &now);
        g.b.ins().brif(more, top, &args, done, &args);
        g.b.seal_block(top);

        // the slots as they are after so many turns
        g.to(done);
        let params = g.b.block_params(done).to_vec();
        let mut steps: Vec<(Reg, i64)> = p.steps.iter().map(|(r, k)| (*r, *k)).filter(|s| s.1 != 0).collect();
        steps.sort_unstable();
        for (r, k) in steps {
            let v = g.get_i64(r);
            let by = self.grow(g, p, k);
            let d = g.b.ins().imul(params[0], by);
            let v = g.b.ins().iadd(v, d);
            let v = if g.ty(r) == Ty::I32 { g.b.ins().ireduce(types::I32, v) } else { v };
            g.set(r, v);
        }
        for (c, v) in p.carried.iter().zip(&params[1..]) {
            g.set(c.0, *v);
        }
    }
}