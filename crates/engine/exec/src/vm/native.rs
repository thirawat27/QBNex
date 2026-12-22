//! Native code (JIT, AOT) and the VM: how one enters the other, and the functions native code calls.

use super::*;

/// VmOp callback for native code: executes the VM instruction `pc` on the
/// window `frame` (which is the VM's current one).
#[cfg_attr(feature = "native-syms", unsafe(export_name = qb_jit::vm_op_symbol!()))]
pub(super) extern "C" fn vm_op(ctx: *mut qb_jit::Ctx, frame: *mut u64, pc: u32) -> u32 {
    // The VM runs code that may enter native code again and reuse the context:
    // the context is only reached through `ctx` before and after that, no
    // reference to it is held across. SAFETY: `user` was set by `jit_enter` to
    // the VM that entered native code (which holds no reference to itself meanwhile).
    let vm = unsafe { &mut *((*ctx).user as *mut Vm<'static, 'static>) };
    debug_assert_eq!(frame, vm.np());
    let is_call = matches!(vm.m.code[pc as usize], Ins::Call { .. });
    // (a library call may call BASIC procedures back, see `callback`)
    let r = if is_call || matches!(vm.m.code[pc as usize], Ins::XCall { .. }) {
        // Hand the native GOSUB entries of this frame to the VM around the call.
        let (depth, view) = (vm.frames.len(), vm.view);
        // SAFETY: as above
        let base = unsafe { (*ctx).gosub_base };
        let js = vm.jit.as_deref_mut().expect("native code runs with a JIT state");
        let mine = js.gosub_take(base);
        let below = mine.first() == Some(&crate::jit::GOSUB_VM_BELOW);
        if below {
            js.gosub_push(crate::jit::GOSUB_VM_BELOW);
        }
        let moved: Vec<u32> = mine.into_iter().filter(|r| *r != crate::jit::GOSUB_VM_BELOW).collect();
        let count = moved.len();
        vm.gosub.extend(moved.into_iter().map(|ret| Gs { ev: -1, ret, depth, view }));
        let r = if is_call { vm.call_from_native(pc) } else { vm.step_one(pc) };
        // Back to native: the same entries are on top again after a normal return.
        let n = vm.gosub.len();
        let k = vm.gosub.iter().rev().take(count).take_while(|g| g.depth == depth && g.view == view).count();
        let js = vm.jit.as_deref_mut().expect("JIT state");
        for g in &vm.gosub[n - k..] {
            js.gosub_push(g.ret);
        }
        vm.gosub.truncate(n - k);
        // (ctx may have been reused by nested native code: restore this session's base)
        js.set_gosub_base(base);
        r
    } else {
        vm.step_one(pc)
    };
    // Nested native code may have reused the context; the register file may have moved.
    // SAFETY: as above; nothing else uses the context now
    let ctx = unsafe { &mut *ctx };
    ctx.user = vm as *mut Vm<'static, 'static> as *mut core::ffi::c_void;
    ctx.frame = vm.np();
    ctx.globals = vm.nums.as_mut_ptr();
    let arrs = vm.arrs.as_mut_ptr() as *mut u64;
    // SAFETY: `ab` is inside `arrs`.
    ctx.tables = [unsafe { arrs.add(vm.ab) }, arrs];
    ctx.strs = vm.str_tables();
    ctx.mviews = vm.mem.views().as_ptr();
    ctx.mviews_len = vm.mem.views().len() as u64;
    ctx.ev_ptr = &vm.ev.pending;
    ctx.ev_mask = vm.poll_mask;
    ctx.forget();
    match r {
        Ok(next) if next == pc + 1 => {
            ctx.err = 0;
            qb_jit::status::OK
        }
        Ok(u32::MAX) => {
            ctx.exit_pc = 0;
            qb_jit::status::END
        }
        Ok(next) => {
            ctx.exit_pc = next;
            qb_jit::status::DEOPT
        }
        Err((code, at)) => {
            ctx.err = code;
            ctx.exit_pc = at;
            qb_jit::status::ERROR
        }
    }
}

pub(super) fn host_vm<'a>(ctx: *mut qb_jit::Ctx) -> (&'a mut qb_jit::Ctx, &'a mut Vm<'static, 'static>) {
    // SAFETY: called only by native code entered through `jit_enter`, which set `user`.
    let ctx = unsafe { &mut *ctx };
    let vm = unsafe { &mut *(ctx.user as *mut Vm<'static, 'static>) };
    (ctx, vm)
}

/// Native `ld_e1` (numeric element of a 1-D array) as register bits.
pub(crate) extern "C" fn jit_lde1(ctx: *mut qb_jit::Ctx, a: i64, i: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 1).and_then(|arr| arr.off1(i).map(|o| (arr.get(o), arr.view.count != 0))) {
        Ok((v, new)) => {
            vm.arrays_changed(new);
            v as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

pub(crate) extern "C" fn jit_ste1(ctx: *mut qb_jit::Ctx, a: i64, i: i64, v: i64) {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 1).and_then(|arr| arr.off1(i).map(|o| (arr.set(o, v as u64), arr.view.count != 0))) {
        Ok(((), new)) => vm.arrays_changed(new),
        Err(c) => ctx.err = c,
    }
}

pub(crate) extern "C" fn jit_lde2(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 2).and_then(|arr| arr.off([i, j].into_iter(), 2).map(|o| (arr.get(o), arr.view.len2[0] != 0))) {
        Ok((v, new)) => {
            vm.arrays_changed(new);
            v as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

pub(crate) extern "C" fn jit_ste2(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64, v: i64) {
    let (ctx, vm) = host_vm(ctx);
    match vm.arr(a as R, 2).and_then(|arr| arr.off([i, j].into_iter(), 2).map(|o| (arr.set(o, v as u64), arr.view.len2[0] != 0))) {
        Ok(((), new)) => vm.arrays_changed(new),
        Err(c) => ctx.err = c,
    }
}

/// An array that native code passed to a native function (`mir::Arg::Arr`).
pub(super) fn jit_array<'a>(p: i64) -> &'a mut Arr {
    // SAFETY: the address comes from the VM's array table; only the VM frees or replaces
    // an array, and native code leaves to the VM first (its frames are VM frames then)
    unsafe { &mut *(p as *mut Arr) }
}

pub(super) fn jit_array_get(ctx: *mut qb_jit::Ctx, p: i64, at: &[i64]) -> i64 {
    let arr = jit_array(p);
    match arr.off(at.iter().copied(), at.len()) {
        Ok(o) => arr.get(o) as i64,
        Err(c) => {
            host_vm(ctx).0.err = c;
            0
        }
    }
}

pub(super) fn jit_array_set(ctx: *mut qb_jit::Ctx, p: i64, at: &[i64], v: i64) {
    let arr = jit_array(p);
    match arr.off(at.iter().copied(), at.len()) {
        Ok(o) => arr.set(o, v as u64),
        Err(c) => host_vm(ctx).0.err = c,
    }
}

pub(crate) extern "C" fn jit_lde1p(ctx: *mut qb_jit::Ctx, p: i64, i: i64) -> i64 {
    jit_array_get(ctx, p, &[i])
}

pub(crate) extern "C" fn jit_ste1p(ctx: *mut qb_jit::Ctx, p: i64, i: i64, v: i64) {
    jit_array_set(ctx, p, &[i], v)
}

pub(crate) extern "C" fn jit_lde2p(ctx: *mut qb_jit::Ctx, p: i64, i: i64, j: i64) -> i64 {
    jit_array_get(ctx, p, &[i, j])
}

pub(crate) extern "C" fn jit_ste2p(ctx: *mut qb_jit::Ctx, p: i64, i: i64, j: i64, v: i64) {
    jit_array_set(ctx, p, &[i, j], v)
}

/// LBOUND / UBOUND (`upper`) of dimension `dim` of array operand `a`.
pub(crate) extern "C" fn jit_bound(ctx: *mut qb_jit::Ctx, a: i64, dim: i64, upper: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let i = vm.arr_index(a as R, vm.ab);
    host_bound(ctx, vm.arrs[i].as_deref(), dim, upper)
}

/// The same for an array parameter of a native function.
pub(crate) extern "C" fn jit_boundp(ctx: *mut qb_jit::Ctx, p: i64, dim: i64, upper: i64) -> i64 {
    host_bound(host_vm(ctx).0, Some(jit_array(p)), dim, upper)
}

pub(super) fn host_bound(ctx: &mut qb_jit::Ctx, arr: Option<&Arr>, dim: i64, upper: i64) -> i64 {
    match arr.map_or(Err(9), |a| a.bound(dim, upper != 0)) {
        Ok(v) => v,
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

pub(crate) extern "C" fn jit_lde1g(ctx: *mut qb_jit::Ctx, a: i64, i: i64) -> i64 {
    jit_lde1(ctx, a | G as i64, i)
}

pub(crate) extern "C" fn jit_ste1g(ctx: *mut qb_jit::Ctx, a: i64, i: i64, v: i64) {
    jit_ste1(ctx, a | G as i64, i, v)
}

pub(crate) extern "C" fn jit_lde2g(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) -> i64 {
    jit_lde2(ctx, a | G as i64, i, j)
}

pub(crate) extern "C" fn jit_ste2g(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64, v: i64) {
    jit_ste2(ctx, a | G as i64, i, j, v)
}

// Native code reads `Option<ArrBox>` table entries as plain pointers
// (no native code in a browser build, where pointers are 4 bytes).
#[cfg(not(target_arch = "wasm32"))]
const _: () = assert!(core::mem::size_of::<Option<ArrBox>>() == 8);

/// The VM entry points native code calls (same addresses for JIT and AOT code
/// of this executable).
pub(crate) fn vm_hosts() -> crate::jit::Hosts {
    crate::jit::Hosts { vm_op, view_off: core::mem::offset_of!(Arr, view) as u32, strs: str_layout(), plot: crate::rt::display::PLOT }
}

/// Where a `Vec<u8>` keeps the address and the number of its bytes: Rust does not
/// fix the order of its fields, so one with three different values is looked at.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn str_layout() -> qb_jit::mir::StrLayout {
    static LAYOUT: std::sync::OnceLock<qb_jit::mir::StrLayout> = std::sync::OnceLock::new();
    const _: () = assert!(core::mem::size_of::<Vec<u8>>() == 24);
    *LAYOUT.get_or_init(|| {
        let mut v: Vec<u8> = Vec::with_capacity(64);
        v.extend_from_slice(b"abc");
        // SAFETY: a Vec is three initialised 8-byte words (checked above)
        let w = unsafe { core::ptr::read((&raw const v).cast::<[u64; 3]>()) };
        let at = |x: u64| w.iter().position(|&y| y == x).expect("a Vec holds its address and length") as u32 * 8;
        qb_jit::mir::StrLayout { stride: 24, ptr: at(v.as_ptr() as u64), len: at(v.len() as u64) }
    })
}

/// (no native code in a browser)
#[cfg(target_arch = "wasm32")]
pub(super) fn str_layout() -> qb_jit::mir::StrLayout {
    qb_jit::mir::StrLayout::default()
}

impl Vm<'_, '_> {
    /// Native code asked the host for an element it can reach itself (`new`): the array
    /// was made after it read its view, so it has to leave once and read it again.
    pub(super) fn arrays_changed(&self, new: bool) {
        if new {
            self.ev.pending.fetch_or(1 << ARRAYS_EV, Ordering::Release);
        }
    }

    /// String operand `r` of native code; `addr` is where a string in memory is (its
    /// register is not in the VM's window).
    pub(super) fn native_str(&self, r: i64, addr: i64) -> &[u8] {
        let r = r as R;
        if r & K == 0 && r & M != 0 { self.mem.peek_str(addr as u64) } else { self.sget(r) }
    }
}

/// `r` as a host function's result: the error goes to the context.
pub(super) fn host_try(ctx: &mut qb_jit::Ctx, r: Result<(), i32>) {
    if let Err(c) = r {
        ctx.err = c;
    }
}

/// Native `Ins::Concat`.
pub(crate) extern "C" fn jit_concat(ctx: *mut qb_jit::Ctx, d: i64, a: i64, b: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.concat(d as R, a as R, b as R));
}

/// Native `Ins::MovS` and `Ins::GetGS` (`s` is the module-level string then).
pub(crate) extern "C" fn jit_movs(ctx: *mut qb_jit::Ctx, d: i64, s: i64) {
    let (_, vm) = host_vm(ctx);
    let src: *const [u8] = vm.sget(s as R);
    let dst = vm.sdst(d as R);
    if !std::ptr::eq(dst.as_ptr(), src.cast()) {
        // SAFETY: distinct buffers (checked above; empty ones hold nothing)
        refill(dst, unsafe { &*src });
    }
}

/// Native `Ins::TakeS`.
pub(crate) extern "C" fn jit_takes(ctx: *mut qb_jit::Ctx, d: i64, s: i64) {
    host_vm(ctx).1.take_s(d as R, s as R);
}

/// Native `Ins::SetGS`.
pub(crate) extern "C" fn jit_setgs(ctx: *mut qb_jit::Ctx, g: i64, s: i64) {
    host_vm(ctx).1.set_gs(g as R, s as R);
}

/// Native `Ins::AppGS`.
pub(crate) extern "C" fn jit_appgs(ctx: *mut qb_jit::Ctx, g: i64, a: i64, b: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.app_gs(g as R, a as R, b as R));
}

/// Native `Ins::Chr`.
pub(crate) extern "C" fn jit_chr(ctx: *mut qb_jit::Ctx, d: i64, c: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.chr(d as R, c));
}

/// Native `Ins::Mid` (without a length: the largest) and `Ins::Left` (from 1).
pub(crate) extern "C" fn jit_mids(ctx: *mut qb_jit::Ctx, d: i64, s: i64, start: i64, n: i64) {
    let (_, vm) = host_vm(ctx);
    let (d, s) = (d as R, s as R);
    let (from, to) = rt::builtins::mid_range(vm.sget(s).len(), start, (n != i64::MAX).then_some(n));
    vm.ssub(d, s, from, to);
}

/// Native `Ins::Right`.
pub(crate) extern "C" fn jit_rights(ctx: *mut qb_jit::Ctx, d: i64, s: i64, n: i64) {
    let (_, vm) = host_vm(ctx);
    let (d, s) = (d as R, s as R);
    let len = vm.sget(s).len();
    vm.ssub(d, s, len - n.clamp(0, len as i64) as usize, len);
}

/// Native `Ins::LdE1S`.
pub(crate) extern "C" fn jit_lde1s(ctx: *mut qb_jit::Ctx, d: i64, a: i64, i: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.ld_e1s(d as R, a as R, i));
}

/// Native `Ins::StE1S`.
pub(crate) extern "C" fn jit_ste1s(ctx: *mut qb_jit::Ctx, a: i64, i: i64, s: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.st_e1s(a as R, i, s as R));
}

/// Native `Ins::AppE1S`.
pub(crate) extern "C" fn jit_appe1s(ctx: *mut qb_jit::Ctx, a: i64, i: i64, s: i64) {
    let (ctx, vm) = host_vm(ctx);
    host_try(ctx, vm.app_e1s(a as R, i, s as R));
}

/// Native `Ins::Asc`.
pub(crate) extern "C" fn jit_asc(ctx: *mut qb_jit::Ctx, s: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.sget(s as R).first() {
        Some(&c) => i64::from(c),
        None => {
            ctx.err = 5;
            0
        }
    }
}

/// Native `Ins::Instr`; `how`: 1 = a start was given, 2 = _INSTRREV.
pub(crate) extern "C" fn jit_instr(ctx: *mut qb_jit::Ctx, start: i64, a: i64, b: i64, how: i64) -> i64 {
    let (_, vm) = host_vm(ctx);
    let find = if how & 2 != 0 { rt::builtins::qb_instrrev } else { rt::builtins::qb_instr };
    i64::from(find(start as i32, vm.sget(a as R), vm.sget(b as R), how & 1 != 0))
}

/// `a(i) c s` for an element of a string array: `Ins::LdE1S` and the comparison after it.
pub(crate) extern "C" fn jit_cmpes(ctx: *mut qb_jit::Ctx, c: i64, a: i64, i: i64, s: i64, sa: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let e: *const [u8] = match vm.arr(a as R, 1).and_then(|arr| arr.off1(i).map(|o| arr.strs()[o].as_slice())) {
        Ok(e) => e,
        Err(c) => {
            ctx.err = c;
            return 0;
        }
    };
    // SAFETY: looking up the other operand moves no string
    let t = crate::jit::cmp_of(c).test(unsafe { &*e }, vm.native_str(s, sa));
    if t { -1 } else { 0 }
}

/// `SWAP a(i), a(j)` in a string array.
pub(crate) extern "C" fn jit_swapes(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) {
    let (ctx, vm) = host_vm(ctx);
    let r = vm.arr(a as R, 1).and_then(|arr| {
        let (i, j) = (arr.off1(i)?, arr.off1(j)?);
        arr.strs().swap(i, j);
        Ok(())
    });
    host_try(ctx, r);
}

/// Native `LEN` of a string that is not a register.
pub(crate) extern "C" fn jit_slen(ctx: *mut qb_jit::Ctx, r: i64, a: i64) -> i64 {
    host_vm(ctx).1.native_str(r, a).len() as i64
}

/// Native `ASC(s, i)` of a string that is not a register, as `Ins::AscAt`.
pub(crate) extern "C" fn jit_sbyte(ctx: *mut qb_jit::Ctx, r: i64, a: i64, i: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match usize::try_from(i.wrapping_sub(1)).ok().and_then(|k| vm.native_str(r, a).get(k)) {
        Some(&c) => i64::from(c),
        None => {
            ctx.err = qb_runtime::error::code::ILLEGAL_FUNCTION_CALL;
            0
        }
    }
}

/// Native `RND`, as bits of a DOUBLE.
pub(crate) extern "C" fn jit_rnd(ctx: *mut qb_jit::Ctx) -> i64 {
    f64::from(host_vm(ctx).1.rt.rnd.rnd(None)).to_bits() as i64
}

/// The value of a host function that can fail: an error goes to the context.
pub(super) fn host_result<T: Default>(ctx: &mut qb_jit::Ctx, r: Result<T, Stop>) -> T {
    r.unwrap_or_else(|Stop::Err(code)| {
        ctx.err = code;
        T::default()
    })
}

/// Native `PSET` / `PRESET`; the coordinates are bits of DOUBLEs.
pub(crate) extern "C" fn jit_pset(ctx: *mut qb_jit::Ctx, preset: i64, x: i64, y: i64, c: i64, passed: i64) {
    let (ctx, vm) = host_vm(ctx);
    let (x, y) = (f64::from_bits(x as u64) as f32, f64::from_bits(y as u64) as f32);
    let r = rt::display::pset(&mut vm.rt, preset != 0, x, y, c as u32, passed as i32);
    if r.is_ok() {
        rt::display::plot_target(&vm.rt, ctx);
    }
    host_result(ctx, r)
}

/// Native `POINT`, as bits of a DOUBLE.
pub(crate) extern "C" fn jit_point(ctx: *mut qb_jit::Ctx, x: i64, y: i64, passed: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let (x, y) = (f64::from_bits(x as u64) as f32, f64::from_bits(y as u64) as f32);
    let r = rt::display::point(&mut vm.rt, x, y, passed as i32);
    host_result(ctx, r).to_bits() as i64
}

/// Native `_MEMGET` / `_MEMPUT`: the address of `n` bytes at `o` in the block at `m`.
pub(crate) extern "C" fn jit_memgetp(ctx: *mut qb_jit::Ctx, m: i64, o: i64, n: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    let r = rt::memx::getp(vm, m as u64, o, n);
    if r.is_ok()
        && let Ok(b) = rt::memx::blk(vm, m as u64)
    {
        (ctx.blk, ctx.blk_lock) = (m as u64, b.lock_offset as u64);
    }
    host_result(ctx, r) as i64
}

/// Native string compare: `a c b` on string operands (constants allowed), -1 / 0
/// like `Ins::CmpS`. `aa`, `ba`: see [`Vm::native_str`].
pub(crate) extern "C" fn jit_cmps(ctx: *mut qb_jit::Ctx, c: i64, a: i64, aa: i64, b: i64, ba: i64) -> i64 {
    let (_, vm) = host_vm(ctx);
    let t = crate::jit::cmp_of(c).test(vm.native_str(a, aa), vm.native_str(b, ba));
    if t {
        -1
    } else {
        0
    }
}

/// Native `ld.ref`: what reference `t` (a reference register's value, see
/// [`REF_TABLE`]) refers to, as register bits.
pub(crate) extern "C" fn jit_ldr(ctx: *mut qb_jit::Ctx, t: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.ref_of(t as u64).and_then(|x| vm.ref_ld(x)) {
        Ok(v) => v as i64,
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

/// Native `st.ref`.
pub(crate) extern "C" fn jit_str(ctx: *mut qb_jit::Ctx, t: i64, v: i64) {
    let (ctx, vm) = host_vm(ctx);
    if let Err(c) = vm.ref_of(t as u64).and_then(|x| vm.ref_st(x, v as u64)) {
        ctx.err = c;
    }
}

/// Native `aaddr` with one subscript: the address of an element of an array in
/// addressable memory (`a` = its descriptor reference), as `Ins::AAddrM`.
pub(crate) extern "C" fn jit_aaddr1(ctx: *mut qb_jit::Ctx, a: i64, i: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.mem.aaddr(a as u64, &[i]) {
        Ok(p) => {
            vm.arrays_changed(vm.mem.has_view(a as u64));
            p as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

/// Native `aaddr` with two subscripts.
pub(crate) extern "C" fn jit_aaddr2(ctx: *mut qb_jit::Ctx, a: i64, i: i64, j: i64) -> i64 {
    let (ctx, vm) = host_vm(ctx);
    match vm.mem.aaddr(a as u64, &[i, j]) {
        Ok(p) => {
            vm.arrays_changed(vm.mem.has_view(a as u64));
            p as i64
        }
        Err(c) => {
            ctx.err = c;
            0
        }
    }
}

impl Vm<'_, '_> {
    /// Runs native code for the function containing `pc`, entered at `pc`
    /// (a back-edge target) on the current register window. `None` = not
    /// compiled (yet); `Ok((pc, event))` = continue interpreting at `pc`
    /// (dispatch events first when `event`).
    #[inline(never)]
    pub(super) fn jit_enter(&mut self, pc: u32, np: *mut u64) -> Option<Result<(u32, bool), (i32, u32)>> {
        if !self.jit.as_deref()?.wants(pc) {
            return None;
        }
        let me = self as *mut Self as *mut core::ffi::c_void;
        let globals = self.nums.as_mut_ptr();
        let ev: *const AtomicU32 = &self.ev.pending;
        let mask = self.poll_mask;
        let js: &mut crate::jit::JitState = self.jit.as_deref_mut()?;
        // SAFETY: native code works on the current window `np` and calls back
        // into this VM only through `vm_op` (one non-control instruction).
        let hosts = vm_hosts();
        let arrs = self.arrs.as_mut_ptr() as *mut u64;
        // SAFETY: `ab` + the frame's array count is inside `arrs`; Option<ArrBox> is one nullable pointer.
        let tables = [unsafe { arrs.add(self.ab) }, arrs];
        // This frame's GOSUB entries move to the native stack for the native session.
        let base = js.gosub_len();
        let (depth, view) = (self.frames.len(), self.view);
        let n = self.gosub.len();
        let k = self.gosub.iter().rev().take_while(|g| g.depth == depth && g.view == view).count();
        if (base + k as u32 + 1) >= crate::jit::GOSUB_CAP {
            return None;
        }
        // an ON TIMER/KEY handler's GOSUB keeps its slot (done() at RETURN): stay in the VM
        if self.gosub[n - k..].iter().any(|g| g.ev != -1) {
            return None;
        }
        if self.gosub[..n - k].last().is_some_and(|g| g.depth == depth) {
            js.gosub_push(crate::jit::GOSUB_VM_BELOW);
        }
        for g in &self.gosub[n - k..] {
            js.gosub_push(g.ret);
        }
        self.gosub.truncate(n - k);
        js.set_gosub_base(base);
        let js: *mut crate::jit::JitState = js;
        // SAFETY: as above; no reference into the JIT state is held across native code
        // (the views stay where they are for the whole run: native code may keep the pointer)
        let mviews: *const [qb_jit::ctx::MemView] = self.mem.views();
        let strs = self.str_tables();
        let st = unsafe { crate::jit::JitState::enter(js, pc, np, globals, ev, mask, me, &hosts, tables, &*mviews, strs) };
        let js: &mut crate::jit::JitState = self.jit.as_deref_mut()?;
        for r in js.gosub_take(base) {
            if r != crate::jit::GOSUB_VM_BELOW {
                self.gosub.push(Gs { ev: -1, ret: r, depth, view });
            }
        }
        let st = st?;
        let frames = js.take_frames();
        if !frames.is_empty() {
            self.push_native_frames(frames);
        }
        Some(st)
    }

    /// The string registers of the current frame and of the module, for native code.
    pub(super) fn str_tables(&self) -> [*const u8; 2] {
        let p = self.strs.as_ptr();
        // SAFETY: the window of the frame starts inside `strs` (or at its end)
        [unsafe { p.add(self.sb) }.cast(), p.cast()]
    }

    /// Rebuilds the VM frames of native calls that were still active when
    /// native code stopped (error, event, deopt), so the VM continues inside
    /// the innermost callee exactly as if it had made the calls itself.
    #[cold]
    pub(super) fn push_native_frames(&mut self, frames: Vec<(u32, Vec<u64>, u32)>) {
        for (f, regs, call_pc) in frames {
            let Ins::Call { desc, .. } = self.m.code[call_pc as usize] else { unreachable!("chain points at a CALL") };
            let func = &self.m.funcs[f as usize];
            let (nb, sb, ab) = (self.nums.len(), self.str_top, self.arrs.len());
            // registers no instruction writes: native code keeps them out of the frame
            let written = crate::jit::written_regs(self.m, f as usize);
            let keep = |r: usize| written[r] || func.params.iter().any(|p| matches!(*p, Slot::N(q) | Slot::R(q) if q as usize == r));
            self.nums.extend((0..func.n_num() as usize).map(|r| if keep(r) { regs[r] } else { func.num_init[r] }));
            self.push_strs(func.n_str);
            self.arrs.resize_with(ab + func.n_arr() as usize, || None);
            let cx = self.cur_ctx();
            for (arg, &slot) in self.m.calls[desc as usize].args.iter().zip(&func.params) {
                if let (Arg::Ref(p), Slot::A(_)) = (*arg, slot) {
                    // (an array argument cannot fail)
                    let _ = self.bind_ref(self.m.places[p as usize], slot, cx, (nb, sb, ab));
                }
            }
            self.frames.push(Frame { owned: self.owned.len(), func: f, ret: call_pc + 1, nb, sb, ab, caller_view: self.view, desc, refs: self.refs.len() });
            self.set_view(self.frames.len() - 1);
        }
    }

    /// CALL at `pc` made from native code: the VM pushes the frame and runs
    /// the callee to its RET (entering native code again for its loops).
    /// `Ok(next)`: back in the caller; `Ok(u32::MAX)`: END inside the callee.
    /// Deep native/VM nesting is left to the VM (`Ok(pc)`: not executed).
    pub(super) fn call_from_native(&mut self, pc: u32) -> Result<u32, (i32, u32)> {
        if self.jit_nest >= 16 {
            return Ok(pc);
        }
        let depth = self.frames.len();
        // the CALL itself; an event waiting to be handled at it is the interpreter's
        let entry = match self.m.code[pc as usize] {
            Ins::Call { f, desc } if self.ev.pending.load(Ordering::Relaxed) & self.poll_mask == 0 => self.call(f, desc, pc + 1).map_err(|c| (c, pc))?,
            _ => self.step_one(pc)?,
        };
        // u32::MAX: the program ended at the CALL's event poll (window closed), with
        // the callee's frame already pushed; there is nothing to run
        if self.frames.len() == depth || entry == u32::MAX {
            return Ok(entry);
        }
        let saved = self.stop_depth;
        self.stop_depth = depth;
        self.jit_nest += 1;
        let r = self.exec_impl::<false>(entry);
        self.jit_nest -= 1;
        self.stop_depth = saved;
        r
    }
}
