//! MIR -> Cranelift IR -> native code (in memory, no linker).
//!
//! Every native function has the signature
//! `extern "C" fn(ctx: *mut Ctx, frame: *mut u64, entry: u32) -> u32`
//! (`entry` = `ENTRY_CALL` or the VM pc of a block to enter: OSR).
//!
//! Frame slots are read from Cranelift variables (registers) and every write
//! also stores to the frame, so the VM sees the exact frame state at any exit
//! pc without a write-back; a slot whose address is taken (`AddrOf`, BYREF
//! argument) stays in memory only.
//!
//! The IR of each function is built on the calling thread; the functions are
//! then compiled to machine code on a pool of threads (`QB_JIT_THREADS`
//! overrides the size; `QB_JIT_STATS=1` prints the compile times).

#[path = "vector.rs"]
mod vector;

use crate::ctx::*;
use crate::mir::*;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{self, types, AbiParam, Block as CBlock, InstBuilder, MemFlagsData, Signature, Value};
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::isa::{CallConv, OwnedTargetIsa, TargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Switch, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, FuncId as CFuncId, Linkage, Module as _, ModuleReloc};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Functions with more slots than this keep every slot in memory (keeps
/// SSA construction cheap for huge module-level code).
const MAX_REG_SLOTS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Host,
    /// Cross targets: code is generated (not run) to check the lowering.
    X86_64,
    Aarch64,
    /// macOS (Mach-O objects).
    X86_64Darwin,
    Aarch64Darwin,
}

#[doc(hidden)] // (the tests' host-call trampolines)
pub fn make_isa(t: Target) -> Result<OwnedTargetIsa, CompileError> {
    make_isa_for(t, false, true)
}

/// False on a machine Cranelift has no back end for (only x86-64 and AArch64 are
/// built in): callers then stay with the interpreter instead of failing in
/// [`compile`].
pub fn host_supported() -> bool {
    cfg!(target_pointer_width = "64") && cranelift_native::builder().is_ok()
}

/// `this_cpu`: use every instruction set extension of the CPU this runs on (AVX,
/// FMA, ...). Right for code that runs here and now (the JIT); code built ahead of
/// time runs on other machines and gets the baseline of the architecture, or a
/// program built on a new CPU stops with an illegal instruction on an older one.
///
/// `pic`: position-independent code (calls and data through the GOT), for
/// objects a system linker links into a PIE (ELF) or any Mach-O executable.
pub(crate) fn make_isa_for(t: Target, pic: bool, this_cpu: bool) -> Result<OwnedTargetIsa, CompileError> {
    let err = |what: &str, e: &dyn std::fmt::Display| CompileError(format!("{what}: {e}"));
    let mut fb = settings::builder();
    let opts = [
        ("opt_level", "speed"),
        // the IR verifier only checks this crate's own output: debug builds keep it
        ("enable_verifier", if cfg!(debug_assertions) { "true" } else { "false" }),
        ("is_pic", if pic { "true" } else { "false" }),
        ("use_colocated_libcalls", "false"),
    ];
    for (k, v) in opts {
        fb.set(k, v).map_err(|e| err(k, &e))?;
    }
    let flags = settings::Flags::new(fb);
    let builder = match t {
        Target::Host => cranelift_native::builder_with_options(this_cpu).map_err(|e| err("this processor", &e))?,
        _ => {
            let triple = match t {
                Target::X86_64 => "x86_64-unknown-linux-gnu",
                Target::Aarch64 => "aarch64-unknown-linux-gnu",
                Target::X86_64Darwin => "x86_64-apple-darwin",
                _ => "aarch64-apple-darwin",
            };
            cranelift_codegen::isa::lookup_by_name(triple).map_err(|e| err(triple, &e))?
        }
    };
    builder.finish(flags).map_err(|e| err("target", &e))
}

/// Whether the target has the vector instructions `vector` uses: every AArch64 does, and
/// the x86-64 processors since 2008 (programs compiled ahead of time are made for older
/// ones too). `QB_JIT_SIMD=off` turns it off.
fn has_simd(isa: &dyn TargetIsa) -> bool {
    let flag = |name: &str| isa.isa_flags().iter().any(|f| f.name == name && f.as_bool() == Some(true));
    std::env::var_os("QB_JIT_SIMD").is_none_or(|v| v != "off") && (isa.name() != "x64" || flag("has_sse41") && flag("has_ssse3"))
}

/// Cranelift parameter of a MIR type (narrow integers sign-extended, as the
/// platform calling conventions want).
#[doc(hidden)]
pub fn abi(t: Ty) -> AbiParam {
    let p = AbiParam::new(clif_ty(t));
    match t {
        Ty::I16 | Ty::I32 => p.sext(),
        _ => p,
    }
}

#[doc(hidden)]
pub fn clif_ty(t: Ty) -> ir::Type {
    match t {
        Ty::I16 => types::I16,
        Ty::I32 => types::I32,
        Ty::I64 | Ty::Ptr => types::I64,
        Ty::F32 => types::F32,
        Ty::F64 => types::F64,
    }
}

pub type NativeFn = unsafe extern "C" fn(*mut Ctx, *mut u64, u32) -> u32;

/// Compiled module: owns the code memory (released on drop).
pub struct Compiled {
    jit: Option<JITModule>,
    /// Code memory owned elsewhere (an AOT image loaded by `qb-link`).
    _owner: Option<Box<dyn std::any::Any>>,
    /// The code of each function of the module; `None`: not compiled yet.
    pub fns: Vec<Option<NativeFn>>,
}

impl Compiled {
    /// Native code that was compiled ahead of time and loaded by the embedder;
    /// `owner` keeps its memory alive.
    ///
    /// # Safety
    /// Every pointer must be a function compiled from the same MIR module with
    /// the native signature, resolved against this process.
    pub unsafe fn from_loaded(fns: Vec<NativeFn>, owner: Box<dyn std::any::Any>) -> Compiled {
        Compiled { jit: None, _owner: Some(owner), fns: fns.into_iter().map(Some).collect() }
    }
}

impl Drop for Compiled {
    fn drop(&mut self) {
        if let Some(j) = self.jit.take() {
            // SAFETY: the function pointers die with `self`; nothing can call them afterwards.
            unsafe { j.free_memory() };
        }
    }
}

#[derive(Debug)]
pub struct CompileError(pub String);

fn entry_sig(cc: CallConv) -> Signature {
    let mut s = Signature::new(cc);
    s.params.push(AbiParam::new(types::I64));
    s.params.push(AbiParam::new(types::I64));
    s.params.push(AbiParam::new(types::I32));
    s.returns.push(AbiParam::new(types::I32));
    s
}

/// Every external function native code calls, by stable name: runtime
/// helpers, the module's host functions (`qb_host_<index>`) and the VM
/// callback (`qb_vm_op`). JIT code resolves them to these addresses; AOT
/// objects carry relocations against the names.
pub fn symbols(m: &Module) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = runtime_symbols().iter().map(|&(n, a)| (n.to_string(), a)).collect();
    v.extend([
        // Cranelift's libcalls for a baseline CPU (no SSE4.1 / FMA): code built ahead
        // of time calls these by name, and a native image has no libm to find them in
        ("floor".into(), lc_floor as *const () as usize),
        ("floorf".into(), lc_floorf as *const () as usize),
        ("ceil".into(), lc_ceil as *const () as usize),
        ("ceilf".into(), lc_ceilf as *const () as usize),
        ("trunc".into(), lc_trunc as *const () as usize),
        ("truncf".into(), lc_truncf as *const () as usize),
        ("nearbyint".into(), lc_nearbyint as *const () as usize),
        ("nearbyintf".into(), lc_nearbyintf as *const () as usize),
        ("fma".into(), lc_fma as *const () as usize),
        ("fmaf".into(), lc_fmaf as *const () as usize),
    ]);
    for (i, h) in m.hosts.iter().enumerate() {
        v.push((host_symbol(i as u32), h.addr));
    }
    if m.vm_op != 0 {
        v.push((SYM_VM_OP.into(), m.vm_op));
    }
    v
}

/// Cranelift's math libcalls: the system linker finds them in libm (or the kit's
/// list); only a native image needs the addresses from [`symbols`].
pub const LIBCALL_SYMBOLS: [&str; 10] = ["floor", "floorf", "ceil", "ceilf", "trunc", "truncf", "nearbyint", "nearbyintf", "fma", "fmaf"];

extern "C" fn lc_floor(x: f64) -> f64 {
    x.floor()
}
extern "C" fn lc_floorf(x: f32) -> f32 {
    x.floor()
}
extern "C" fn lc_ceil(x: f64) -> f64 {
    x.ceil()
}
extern "C" fn lc_ceilf(x: f32) -> f32 {
    x.ceil()
}
extern "C" fn lc_trunc(x: f64) -> f64 {
    x.trunc()
}
extern "C" fn lc_truncf(x: f32) -> f32 {
    x.trunc()
}
extern "C" fn lc_nearbyint(x: f64) -> f64 {
    x.round_ties_even()
}
extern "C" fn lc_nearbyintf(x: f32) -> f32 {
    x.round_ties_even()
}
extern "C" fn lc_fma(a: f64, b: f64, c: f64) -> f64 {
    a.mul_add(b, c)
}
extern "C" fn lc_fmaf(a: f32, b: f32, c: f32) -> f32 {
    a.mul_add(b, c)
}

/// Exported name of function `i` of a module.
pub fn func_symbol(i: usize) -> String {
    format!("qb_func_{i}")
}

/// Declares every function of `m` in `module` and defines those that have blocks (the
/// others are imports: compiled before, see [`compile_part`]).
pub(crate) fn define_all<M: cranelift_module::Module>(
    module: &mut M,
    m: &Module,
    linkage: Linkage,
) -> Result<Vec<CFuncId>, CompileError> {
    m.validate_part().map_err(|e| CompileError(e.0))?;
    let isa = module.isa();
    if isa.pointer_bits() != 64 {
        return Err(CompileError("64-bit targets only".into()));
    }
    let cc = isa.default_call_conv();
    let frontend = isa.frontend_config();
    let sig = entry_sig(cc);
    let ids: Vec<CFuncId> = m
        .funcs
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let linkage = if f.blocks.is_empty() { Linkage::Import } else { linkage };
            module.declare_function(&func_symbol(i), linkage, &sig).map_err(|e| CompileError(e.to_string()))
        })
        .collect::<Result<_, _>>()?;
    let stats = std::env::var_os("QB_JIT_STATS").is_some();
    let n = m.funcs.len();
    let t0 = std::time::Instant::now();
    // Owned copies of the target for the compiler threads (the module stays borrowed
    // by the IR builder); a function bigger than `BIG_FUNC` gets no optimization pass.
    let fast = variant(module.isa(), None)?;
    let cheap = variant(module.isa(), Some("none"))?;
    let big = BIG_FUNC;
    let simd = has_simd(module.isa());
    // `QB_JIT_LOOPS=off`: every loop is done turn by turn, with its checks in each of them
    let loops = std::env::var_os("QB_JIT_LOOPS").is_none_or(|v| v != "off");
    // biggest first: the longest compile starts at once and the small ones fill the gaps
    let mut order: Vec<usize> = (0..n).filter(|&i| !m.funcs[i].blocks.is_empty()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(func_size(&m.funcs[i])));
    let done: Vec<Mutex<Option<Result<Code, String>>>> = Vec::from_fn(n, |_| Mutex::new(None));
    let (tx, rx) = std::sync::mpsc::channel::<(usize, ir::Function)>();
    let rx = Mutex::new(rx);
    let work = || loop {
        // the lock is held only while waiting for the next job
        let job = rx.lock().unwrap_or_else(|p| p.into_inner()).recv();
        let Ok((i, func)) = job else { break };
        let isa: &dyn TargetIsa = if func_size(&m.funcs[i]) > big { &*cheap } else { &*fast };
        let code = compile_one(isa, func, ids[i]);
        *done[i].lock().unwrap_or_else(|p| p.into_inner()) = Some(code);
    };
    let k = threads(order.len(), order.iter().map(|&i| func_size(&m.funcs[i])).sum());
    let mut tb = vec![std::time::Duration::ZERO; n];
    let mut t1 = t0;
    let mut emit_err = None;
    std::thread::scope(|s| {
        for _ in 1..k {
            // a thread that cannot start leaves its share to the others
            let _ = std::thread::Builder::new().name("qb-jit-cg".into()).stack_size(8 << 20).spawn_scoped(s, work);
        }
        // Cranelift IR on this thread (declaring callees and imports needs the module),
        // machine code on the others as soon as each function's IR is ready
        let mut fctx = FunctionBuilderContext::new();
        for &i in &order {
            let start = std::time::Instant::now();
            let mut func = ir::Function::new();
            func.signature = sig.clone();
            let b = FunctionBuilder::new(&mut func, &mut fctx);
            let mut g = Gen::new(m, &m.funcs[i], b, cc, frontend, module);
            // callees are declared in this function when a call to them is emitted: declaring
            // every function in every function made a module of N functions cost N * N
            g.fids = &ids[..];
            g.frefs = vec![None; ids.len()];
            g.simd = simd;
            g.unrolled = loops && func_size(&m.funcs[i]) <= big;
            if let Err(e) = g.emit() {
                emit_err = Some(CompileError(format!("{}: {}", m.funcs[i].name, e.0)));
                break;
            }
            tb[i] = start.elapsed();
            // the receiver lives until this scope ends
            let _ = tx.send((i, func));
        }
        drop(tx);
        t1 = std::time::Instant::now();
        work();
    });
    if let Some(e) = emit_err {
        return Err(e);
    }
    let t2 = std::time::Instant::now();
    let codes: Vec<(usize, Code)> = done
        .into_iter()
        .enumerate()
        .filter(|&(i, _)| !m.funcs[i].blocks.is_empty())
        .map(|(i, d)| match d.into_inner().unwrap_or_else(|p| p.into_inner()) {
            Some(r) => r.map(|c| (i, c)).map_err(|e| CompileError(format!("{}: {e}", m.funcs[i].name))),
            None => Err(CompileError(format!("{}: not compiled", m.funcs[i].name))),
        })
        .collect::<Result<_, _>>()?;
    for (i, c) in &codes {
        let i = *i;
        module
            .define_function_bytes(ids[i], c.align, &c.bytes, &c.relocs)
            .map_err(|e| CompileError(format!("{}: {e:?}", m.funcs[i].name)))?;
    }
    if stats {
        let cpu: std::time::Duration = codes.iter().map(|(_, c)| c.time).sum();
        eprintln!(
            "qb-jit: {} of {n} functions on {k} threads: IR {:?}, all done {:?} (machine code {:?} of CPU), define {:?}",
            codes.len(),
            t1 - t0,
            t2 - t0,
            cpu,
            t2.elapsed()
        );
        let mut per: Vec<&(usize, Code)> = codes.iter().collect();
        per.sort_by_key(|(i, c)| std::cmp::Reverse(c.time + tb[*i]));
        for (i, c) in per.into_iter().take(8) {
            let i = *i;
            let f = &m.funcs[i];
            eprintln!(
                "  {:>10?} {:>10?} insts {:>6} blocks {:>5} slots {:>5} frame {:>5} {}",
                tb[i],
                c.time,
                func_size(f),
                f.blocks.len(),
                f.slots.len(),
                f.frame_len(),
                f.name
            );
        }
    }
    Ok(ids)
}

/// Functions with more MIR instructions than this are compiled without
/// Cranelift's optimization passes: compile time grows faster than linearly
/// with function size, and such code is mostly straight-line module-level code.
const BIG_FUNC: usize = 20_000;

/// Machine code of one function, ready for `define_function_bytes`.
struct Code {
    bytes: Vec<u8>,
    align: u64,
    relocs: Vec<ModuleReloc>,
    time: std::time::Duration,
}

/// Instructions of `f` (what its compile time grows with).
fn func_size(f: &Func) -> usize {
    f.blocks.iter().map(|b| b.insts.len() + 1).sum()
}

/// Instructions that are worth another compiler thread (some 20 ms of work), and the most
/// threads: each keeps the code generator's working memory.
const THREAD_INSTS: usize = 1000;
const MAX_THREADS: usize = 8;

/// Compiler threads for `n` functions of `insts` instructions together (`QB_JIT_THREADS`
/// overrides).
fn threads(n: usize, insts: usize) -> usize {
    let want = std::env::var("QB_JIT_THREADS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |p| p.get()).min(MAX_THREADS).min(1 + insts / THREAD_INSTS));
    want.clamp(1, n.max(1))
}

/// An owned copy of `isa`, with optimization level `opt` when given.
fn variant(isa: &dyn TargetIsa, opt: Option<&str>) -> Result<OwnedTargetIsa, CompileError> {
    let mut fb = settings::builder();
    for v in isa.flags().iter() {
        let _ = fb.set(v.name, &v.value_string());
    }
    if let Some(o) = opt {
        fb.set("opt_level", o).map_err(|e| CompileError(format!("opt_level: {e}")))?;
    }
    let mut ib = cranelift_codegen::isa::lookup(isa.triple().clone()).map_err(|e| CompileError(format!("{}: {e}", isa.triple())))?;
    for v in isa.isa_flags() {
        let _ = ib.set(v.name, &v.value_string());
    }
    ib.finish(settings::Flags::new(fb)).map_err(|e| CompileError(format!("target: {e}")))
}

fn compile_one(isa: &dyn TargetIsa, func: ir::Function, id: CFuncId) -> Result<Code, String> {
    let start = std::time::Instant::now();
    let mut ctx = cranelift_codegen::Context::for_function(func);
    // QB_JIT_DUMP=<dir>: the optimized IR and the machine code of each function,
    // for working on the code generator.
    let dump = std::env::var_os("QB_JIT_DUMP").filter(|d| !d.is_empty()).map(std::path::PathBuf::from);
    ctx.set_disasm(dump.is_some());
    let align = ctx.compile(isa, &mut ControlPlane::default()).map_err(|e| format!("{:?}", e.inner))?.buffer.min_alignment;
    let Some(code) = ctx.compiled_code() else { return Err("no machine code".into()) };
    if let Some(dir) = dump {
        let text = format!("{}\n{}", ctx.func.display(), code.vcode.as_deref().unwrap_or(""));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("f{}.txt", id.as_u32())), text);
    }
    let relocs = code.buffer.relocs().iter().map(|r| ModuleReloc::from_mach_reloc(r, &ctx.func, id)).collect();
    Ok(Code { bytes: code.code_buffer().to_vec(), align: u64::from(align), relocs, time: start.elapsed() })
}

pub fn compile(m: &Module, target: Target) -> Result<Compiled, CompileError> {
    m.validate().map_err(|e| CompileError(e.0))?;
    compile_part(m, &[], target)
}

/// Compiles the functions of `m` that have blocks. One without is only called: by its
/// index in `known` it has the code of an earlier part, which must outlive this one.
pub fn compile_part(m: &Module, known: &[Option<NativeFn>], target: Target) -> Result<Compiled, CompileError> {
    let isa = make_isa(target)?;
    let mut jb = JITBuilder::with_isa(isa, default_libcall_names());
    for (name, addr) in symbols(m) {
        jb.symbol(name, addr as *const u8);
    }
    let known = |i: usize| known.get(i).copied().flatten();
    for i in 0..m.funcs.len() {
        if let Some(f) = known(i) {
            jb.symbol(func_symbol(i), f as *const u8);
        }
    }
    let mut jit = JITModule::new(jb);
    let ids = define_all(&mut jit, m, Linkage::Local)?;
    jit.finalize_definitions().map_err(|e| CompileError(e.to_string()))?;
    let fns = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            if m.funcs[i].blocks.is_empty() {
                return known(i);
            }
            let p = jit.get_finalized_function(*id);
            // SAFETY: every function was defined with `entry_sig`.
            Some(unsafe { core::mem::transmute::<*const u8, NativeFn>(p) })
        })
        .collect();
    Ok(Compiled { jit: Some(jit), _owner: None, fns })
}

/// First and last block of a loop, and the slots written in it once they were asked for.
type LoopBlocks = (usize, usize, Option<std::rc::Rc<HashSet<Reg>>>);

struct Gen<'a, M: cranelift_module::Module> {
    module: &'a mut M,
    /// imports declared in this function: name -> (signature, reference)
    imported: HashMap<String, Vec<(Signature, ir::FuncRef)>>,
    m: &'a Module,
    f: &'a Func,
    b: FunctionBuilder<'a>,
    cc: CallConv,
    /// the module's functions, and those declared in this function so far
    fids: &'a [CFuncId],
    frefs: Vec<Option<ir::FuncRef>>,
    /// Slots kept in memory.
    resident: Vec<bool>,
    /// Slots written to the frame at every write (see `store_through`).
    thru: Vec<bool>,
    blocks: Vec<CBlock>,
    /// For a loop header, the block its entries go through. Only the back-edges go to the
    /// header itself, so a value the loop does not change has one definition before it
    /// however many ways lead in (an entry from the VM is one), and work that depends on
    /// such values alone leaves the loop.
    pads: Vec<Option<CBlock>>,
    /// What [`Gen::varies`] knows: the slots written in the loop around the current block,
    /// and of those written in this block so far, whether their value changes in it.
    looped: std::rc::Rc<HashSet<Reg>>,
    fresh: HashMap<Reg, bool>,
    loops: Vec<LoopBlocks>,
    /// The processor has the vector instructions `vector` needs.
    simd: bool,
    /// Loops may get a version of several turns at all: not in a function so big that its
    /// code is made without optimization.
    unrolled: bool,
    /// Where the back-edges of a loop with a vector part go, by its header: now and then
    /// they try that part again (an array made by its first use, a subscript that was out
    /// of range at the start, an event).
    again: HashMap<BlockId, CBlock>,
    ctx: Value,
    v_frame: Variable,
    v_globals: Variable,
    v_evp: Variable,
    v_evm: Variable,
    /// `ctx.mviews` and their number, as the event word above
    v_mviews: Variable,
    v_mlen: Variable,
    v_pc: Variable,
    v_base: Variable,
    err_blk: CBlock,
    host_err_blk: CBlock,
    exit_blk: CBlock,
    event_blk: CBlock,
    deopt_blk: CBlock,
    cur: usize,
    vars: Vec<Variable>,
    frontend: cranelift_codegen::isa::TargetFrontendConfig,
    /// Event-poll edge blocks, emitted after the body: (poll block, pc, target).
    polls: Vec<(CBlock, u32, CBlock)>,
    /// see [`Gen::gosub_sites`]
    sites: Option<std::rc::Rc<Vec<(u32, BlockId)>>>,
    /// Element addresses already worked out in the current MIR block, by the
    /// values they came from. `p(i).x = p(i).x + p(i).vx` looks the element up
    /// once. Emptied at every block start and at every instruction that can run
    /// other code (a call, a host function, a VM operation), which could REDIM.
    addrs: Vec<(AddrKey, Value)>,
    /// The same for the elements of embedder arrays: in bounds, and the address then.
    elems: Vec<(AddrKey, (Value, Value))>,
    /// The embedder arrays this function reads and writes, with their views in registers.
    views: Vec<ViewRegs>,
    /// The first thing that went wrong while emitting (an import whose signature
    /// clashes): [`Gen::emit`] returns it, so the module is not compiled and the VM
    /// keeps interpreting.
    fail: Option<String>,
}

/// An embedder array whose view is kept in registers: loaded when the function is
/// entered and again after everything that can run other code, so a loop over an array
/// does not read five fields for each element.
#[derive(Clone, Copy)]
struct ViewRegs {
    table: u32,
    index: u32,
    view_off: u32,
    /// two subscripts
    two: bool,
    data: Variable,
    /// lower bound and length of each dimension (length 0: no fast path)
    lb: [Variable; 2],
    len: [Variable; 2],
}

/// Most arrays of a function kept in [`Gen::views`]; more would only fight for registers.
const MAX_VIEWS: usize = 10;

/// What an element address was computed from (see `Gen::addrs`).
#[derive(Clone, Copy, PartialEq)]
enum AddrKey {
    /// `Inst::MAddr`: descriptor, subscripts
    Mem(Value, Value, Option<Value>),
    /// `Inst::VAElem`: table, index, view offset, element size, subscripts
    View(u32, u32, u32, u32, Value, Option<Value>),
}



impl<'a, M: cranelift_module::Module> Gen<'a, M> {
    /// Reference to module function `func` in the function being built.
    fn fref(&mut self, func: u32) -> ir::FuncRef {
        let k = func as usize;
        if let Some(r) = self.frefs[k] {
            return r;
        }
        let r = self.module.declare_func_in_func(self.fids[k], self.b.func);
        self.frefs[k] = Some(r);
        r
    }

    fn new(
        m: &'a Module,
        f: &'a Func,
        b: FunctionBuilder<'a>,
        cc: CallConv,
        frontend: cranelift_codegen::isa::TargetFrontendConfig,
        module: &'a mut M,
    ) -> Gen<'a, M> {
        let n = f.slots.len();
        let nf = f.frame_len();
        let mut resident: Vec<bool> = Vec::from_fn(n, |r| r < nf && nf > MAX_REG_SLOTS);
        for blk in &f.blocks {
            for i in &blk.insts {
                match i {
                    Inst::AddrOf { slot, .. } => resident[*slot as usize] = true,
                    Inst::Call { args, .. } => {
                        for a in args {
                            if let Arg::Ref(r) = a {
                                resident[*r as usize] = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let thru = store_through(f, nf);
        let dummy = CBlock::from_u32(0);
        let z = Value::from_u32(0);
        Gen {
            module,
            imported: HashMap::new(),
            m,
            f,
            b,
            cc,
            fids: &[],
            frefs: Vec::new(),
            resident,
            thru,
            blocks: Vec::new(),
            pads: Vec::new(),
            looped: Default::default(),
            fresh: HashMap::new(),
            loops: Vec::new(),
            ctx: z,
            v_frame: Variable::from_u32(0),
            v_globals: Variable::from_u32(0),
            v_evp: Variable::from_u32(0),
            v_evm: Variable::from_u32(0),
            v_mviews: Variable::from_u32(0),
            v_mlen: Variable::from_u32(0),
            v_pc: Variable::from_u32(0),
            v_base: Variable::from_u32(0),
            err_blk: dummy,
            host_err_blk: dummy,
            exit_blk: dummy,
            event_blk: dummy,
            deopt_blk: dummy,
            cur: 0,
            vars: Vec::new(),
            frontend,
            polls: Vec::new(),
            sites: None,
            addrs: Vec::new(),
            elems: Vec::new(),
            views: Vec::new(),
            simd: false,
            unrolled: false,
            again: HashMap::new(),
            fail: None,
        }
    }

    fn ty(&self, r: Reg) -> Ty {
        self.f.slots[r as usize]
    }

    // ---------------------------------------------------------- memory helpers

    /// Integer slot `r` sign-extended to 64 bits.
    fn get_i64(&mut self, r: Reg) -> Value {
        let v = self.get(r);
        match self.ty(r) {
            Ty::I16 | Ty::I32 => self.b.ins().sextend(types::I64, v),
            _ => v,
        }
    }

    /// The `mem` value at `a`, as an I64 or F64 value.
    fn mem_load(&mut self, mem: MemTy, a: Value) -> Value {
        let fl = MemFlagsData::new().with_notrap();
        let i = self.b.ins();
        match mem {
            MemTy::I8 => i.sload8(types::I64, fl, a, 0),
            MemTy::U8 => i.uload8(types::I64, fl, a, 0),
            MemTy::I16 => i.sload16(types::I64, fl, a, 0),
            MemTy::U16 => i.uload16(types::I64, fl, a, 0),
            MemTy::I32 => i.sload32(fl, a, 0),
            MemTy::U32 => i.uload32(fl, a, 0),
            MemTy::I64 => i.load(types::I64, fl, a, 0),
            MemTy::F32 => {
                let f = i.load(types::F32, fl, a, 0);
                self.b.ins().fpromote(types::F64, f)
            }
            MemTy::F64 => i.load(types::F64, fl, a, 0),
        }
    }

    /// Stores the I64 or F64 value `v` as a `mem` value at `a`.
    fn mem_store(&mut self, mem: MemTy, v: Value, a: Value) {
        let fl = MemFlagsData::new().with_notrap();
        match mem {
            MemTy::I8 | MemTy::U8 => {
                self.b.ins().istore8(fl, v, a, 0);
            }
            MemTy::I16 | MemTy::U16 => {
                self.b.ins().istore16(fl, v, a, 0);
            }
            MemTy::I32 | MemTy::U32 => {
                self.b.ins().istore32(fl, v, a, 0);
            }
            MemTy::F32 => {
                let f = self.b.ins().fdemote(types::F32, v);
                self.b.ins().store(fl, f, a, 0);
            }
            MemTy::I64 | MemTy::F64 => {
                self.b.ins().store(fl, v, a, 0);
            }
        }
    }

    /// `ptr + off` for a memory access, after the VM's check of that address:
    /// null, or the top bit set (an array descriptor reference), raises error 5.
    /// Real addresses are below 2^63, so one signed compare covers both.
    fn checked_addr(&mut self, ptr: Reg, off: u32) -> Value {
        let p = self.get(ptr);
        let a = if off == 0 { p } else { self.b.ins().iadd_imm_s(p, i64::from(off)) };
        // an element address from `maddr`: checked when it was made
        let pr = self.b.func.dfg.resolve_aliases(p);
        if off < 1 << 30 && self.addrs.iter().any(|&(k, v)| v == pr && matches!(k, AddrKey::Mem(..))) {
            return a;
        }
        let bad = self.b.ins().icmp_imm_s(IntCC::SignedLessThanOrEqual, a, 0);
        self.guard(bad, qberr::ILLEGAL_CALL);
        a
    }


    /// Slot store: integers sign-extended to 8 bytes.
    fn slot_store(&mut self, t: Ty, v: Value, addr: Value, off: i32) {
        let v = match t {
            Ty::I16 | Ty::I32 => self.b.ins().sextend(types::I64, v),
            _ => v,
        };
        self.b.ins().store(MemFlagsData::trusted(), v, addr, off);
    }

    fn get(&mut self, r: Reg) -> Value {
        if self.resident[r as usize] {
            let t = self.ty(r);
            let fr = self.fr();
            self.b.ins().load(clif_ty(t), MemFlagsData::trusted(), fr, (r * 8) as i32)
        } else {
            self.b.use_var(self.vars[(r) as usize])
        }
    }

    fn set(&mut self, r: Reg, v: Value) {
        if self.resident[r as usize] {
            let t = self.ty(r);
            let fr = self.fr();
            self.slot_store(t, v, fr, (r * 8) as i32);
        } else {
            self.b.def_var(self.vars[(r) as usize], v);
            // Store-through: a frame slot also goes to memory at every write, so the
            // exits need not write anything back. Writing back at the exits kept every
            // slot live up to every guard and event check (slots x exits block
            // arguments), which made Cranelift time grow with the square of the function.
            if self.thru[r as usize] {
                let t = self.ty(r);
                let fr = self.fr();
                self.slot_store(t, v, fr, (r * 8) as i32);
            }
        }
    }

    /// Value of slot  with SSA aliases resolved, for comparing values: a join
    /// whose predecessors agree on a variable gives back an alias of it.
    fn val(&mut self, r: Reg) -> Value {
        let v = self.get(r);
        self.b.func.dfg.resolve_aliases(v)
    }

    fn fr(&mut self) -> Value {
        self.b.use_var(self.v_frame)
    }

    fn gl(&mut self) -> Value {
        self.b.use_var(self.v_globals)
    }

    fn ctx_load(&mut self, t: ir::Type, off: i32) -> Value {
        let c = self.ctx;
        self.b.ins().load(t, MemFlagsData::trusted(), c, off)
    }

    fn reload_events(&mut self) {
        let p = self.ctx_load(types::I64, OFF_EV_PTR);
        self.b.def_var(self.v_evp, p);
        let m = self.ctx_load(types::I32, OFF_EV_MASK);
        self.b.def_var(self.v_evm, m);
        let p = self.ctx_load(types::I64, OFF_MVIEWS);
        self.b.def_var(self.v_mviews, p);
        let n = self.ctx_load(types::I64, OFF_MVIEWS_LEN);
        self.b.def_var(self.v_mlen, n);
    }

    /// Declares the registers of [`Gen::views`].
    fn find_views(&mut self) {
        let mut v_: Vec<ViewRegs> = Vec::new();
        for i in self.f.blocks.iter().flat_map(|b| &b.insts) {
            if let Inst::VAElem { table, index, view_off, idx2, .. } = *i {
                let two = idx2.is_some();
                if v_.len() < MAX_VIEWS && !v_.iter().any(|v| (v.table, v.index, v.view_off, v.two) == (table, index, view_off, two)) {
                    let mut var = || self.b.declare_var(types::I64);
                    v_.push(ViewRegs { table, index, view_off, two, data: var(), lb: [var(), var()], len: [var(), var()] });
                }
            }
        }
        self.views = v_;
    }

    fn reload_views(&mut self) {
        for k in 0..self.views.len() {
            self.reload_view(k);
        }
    }

    /// Loads view `k` again. (Loads whose value is not used before the next ones cost
    /// nothing: they are dropped.)
    fn reload_view(&mut self, k: usize) {
        let ViewRegs { table, index, view_off, two, data, lb, len } = self.views[k];
        let vo = view_off as i32;
        let fl = MemFlagsData::trusted();
        let p = self.array_ptr(table, index);
        let p = if table == TABLE_PARAM {
            p
        } else {
            // no array yet: the empty view
            let none = self.b.ins().iadd_imm_s(self.ctx, i64::from(OFF_NO_VIEW - vo));
            self.b.ins().select(p, p, none)
        };
        let d = self.b.ins().load(types::I64, fl, p, vo + OFF_VIEW_DATA);
        self.b.def_var(data, d);
        let zero = self.b.ins().iconst(types::I64, 0);
        for j in 0..2 {
            let (l, n) = match (two, j) {
                (true, _) => (OFF_VIEW_LB2 + 8 * j as i32, OFF_VIEW_LEN2 + 8 * j as i32),
                (false, 0) => (OFF_VIEW_LB, OFF_VIEW_COUNT),
                _ => break,
            };
            let l = self.b.ins().load(types::I64, fl, p, vo + l);
            self.b.def_var(lb[j], l);
            let n = self.b.ins().load(types::I64, fl, p, vo + n);
            // without data every element is out of bounds here
            let n = self.b.ins().select(d, n, zero);
            self.b.def_var(len[j], n);
        }
    }

    /// Address of an embedder array (null: there is none yet).
    fn array_ptr(&mut self, table: u32, index: u32) -> Value {
        let at = if table == TABLE_PARAM { self.fr() } else { self.ctx_load(types::I64, OFF_TABLES + table as i32 * 8) };
        self.b.ins().load(types::I64, MemFlagsData::trusted(), at, (index * 8) as i32)
    }

    /// `*ctx.ev_ptr & ctx.ev_mask` (non-zero = event pending).
    fn event_word(&mut self) -> Value {
        // ev_ptr / ev_mask are cached in registers (reloaded after VM callbacks).
        let p = self.b.use_var(self.v_evp);
        let w = self.b.ins().load(types::I32, MemFlagsData::trusted(), p, 0);
        let m = self.b.use_var(self.v_evm);
        self.b.ins().band(w, m)
    }

    fn ctx_store(&mut self, v: Value, off: i32) {
        let c = self.ctx;
        self.b.ins().store(MemFlagsData::trusted(), v, c, off);
    }

    // ---------------------------------------------------------- control helpers

    /// Continues in `blk`, whose predecessors are all emitted already: sealing
    /// it now lets variable lookups resolve directly instead of through
    /// placeholder block parameters. (Blocks of MIR blocks are sealed at the end.)
    fn to(&mut self, blk: CBlock) {
        self.b.seal_block(blk);
        self.b.switch_to_block(blk);
    }

    /// Branches to the error exit with QB error `code` when `cond` is true.
    fn guard(&mut self, cond: Value, code: i32) {
        let ok = self.b.create_block();
        let bad = self.b.create_block();
        self.b.set_cold_block(bad);
        self.b.ins().brif(cond, bad, &[], ok, &[]);
        self.to(bad);
        let c = self.b.ins().iconst(types::I32, i64::from(code));
        self.b.ins().jump(self.err_blk, &[c.into()]);
        self.to(ok);
    }

    /// Edge `cur -> t`, polling events on back-edges to resumable blocks.
    fn edge(&mut self, t: BlockId) -> CBlock {
        let tb = &self.f.blocks[t as usize];
        match tb.pc {
            Some(pc) if (t as usize) <= self.cur => {
                let poll = self.b.create_block();
                let target = self.again.get(&t).copied().unwrap_or(self.blocks[t as usize]);
                self.polls.push((poll, pc, target));
                poll
            }
            _ => self.forward(t),
        }
    }

    /// Where an edge that is not a back-edge of `t` goes.
    fn forward(&self, t: BlockId) -> CBlock {
        self.pads[t as usize].filter(|_| t as usize > self.cur).unwrap_or(self.blocks[t as usize])
    }

    /// The loops of the function (by the order of its blocks) and their landing pads.
    fn find_loops(&mut self) {
        self.pads = vec![None; self.blocks.len()];
        for (i, b) in self.f.blocks.iter().enumerate() {
            let back = match b.term {
                Term::Jmp(t) => [Some(t), None],
                Term::Br { then, els, .. } => [Some(then), Some(els)],
                _ => [None, None],
            };
            for t in back.into_iter().flatten().map(|t| t as usize).filter(|&t| t <= i) {
                if self.f.blocks[t].pc.is_some() {
                    self.pads[t].get_or_insert_with(|| self.b.create_block());
                }
                self.loops.push((t, i, None));
            }
        }
        // (innermost first)
        self.loops.sort_by_key(|l| l.1 - l.0);
    }

    /// Starts MIR block `i`: which slots the loop around it writes.
    fn enter_block(&mut self, i: usize) {
        self.fresh.clear();
        self.looped = Default::default();
        // (only the choice between two forms of an address depends on it)
        if !self.f.blocks[i].insts.iter().any(|i| matches!(i, Inst::VAElem { idx2: Some(_), .. })) {
            return;
        }
        let f = self.f;
        if let Some((lo, hi, set)) = self.loops.iter_mut().find(|l| l.0 <= i && i <= l.1) {
            let set = set.get_or_insert_with(|| {
                let mut s = HashSet::new();
                for inst in f.blocks[*lo..=*hi].iter().flat_map(|b| &b.insts) {
                    written(inst, &mut |r| {
                        s.insert(r);
                    });
                }
                s.into()
            });
            self.looped = set.clone();
        }
    }

    /// Does slot `r` change from one turn of the innermost loop to the next? (A guess that
    /// only speed depends on.)
    fn varies(&self, r: Reg) -> bool {
        self.fresh.get(&r).copied().unwrap_or_else(|| self.looped.contains(&r))
    }

    fn note_writes(&mut self, inst: &Inst) {
        if self.looped.is_empty() {
            return;
        }
        let v = match inst {
            Inst::Const { .. } => false,
            Inst::Mov { src, .. } | Inst::Conv { src, .. } | Inst::Neg { src, .. } | Inst::Math { src, .. } => self.varies(*src),
            Inst::Bin { a, b, .. } => self.varies(*a) || self.varies(*b),
            _ => true,
        };
        let fresh = &mut self.fresh;
        written(inst, &mut |r| {
            fresh.insert(r, v);
        });
    }

    // ---------------------------------------------------------- function

    fn emit(mut self) -> Result<(), CompileError> {
        let entry = self.b.create_block();
        self.b.append_block_params_for_function_params(entry);
        self.to(entry);
        let p = self.b.block_params(entry).to_vec();
        self.ctx = p[0];
        self.v_frame = self.b.declare_var(types::I64);
        self.b.def_var(self.v_frame, p[1]);
        let entry_pc = p[2];

        self.v_pc = self.b.declare_var(types::I32);
        self.v_base = self.b.declare_var(types::I32);
        for r in 0..self.f.slots.len() as u32 {
            let v = self.b.declare_var(clif_ty(self.ty(r)));
            self.vars.push(v);
        }

        self.v_globals = self.b.declare_var(types::I64);
        let g = self.ctx_load(types::I64, OFF_GLOBALS);
        self.b.def_var(self.v_globals, g);
        self.v_evp = self.b.declare_var(types::I64);
        self.v_evm = self.b.declare_var(types::I32);
        self.v_mviews = self.b.declare_var(types::I64);
        self.v_mlen = self.b.declare_var(types::I64);
        self.reload_events();
        self.find_views();
        self.reload_views();
        // Load register slots; temporaries start at zero.
        let nf = self.f.frame_len();
        if let Some(n) = self.f.call_only {
            // the caller stored the parameters and nothing else
            let z = self.b.ins().iconst(types::I64, 0);
            for r in (0..nf as u32).filter(|r| *r < n && !self.f.params.contains(r)) {
                let fr = self.fr();
                self.b.ins().store(MemFlagsData::trusted(), z, fr, (r * 8) as i32);
            }
        }
        for r in 0..self.f.slots.len() as u32 {
            if !self.resident[r as usize] {
                let t = self.ty(r);
                let v = if (r as usize) < nf && (self.f.call_only.is_none() || self.f.params.contains(&r)) {
                    let fr = self.fr();
                    self.b.ins().load(clif_ty(t), MemFlagsData::trusted(), fr, (r * 8) as i32)
                } else {
                    match t {
                        Ty::F32 => self.b.ins().f32const(0.0),
                        Ty::F64 => self.b.ins().f64const(0.0),
                        _ => self.b.ins().iconst(clif_ty(t), 0),
                    }
                };
                self.b.def_var(self.vars[(r) as usize], v);
            }
        }
        let zero = self.b.ins().iconst(types::I32, 0);
        let is_call = self.b.ins().icmp_imm_s(IntCC::Equal, entry_pc, i64::from(ENTRY_CALL));
        let pc0 = if self.f.call_only.is_some() { zero } else { self.b.ins().select(is_call, zero, entry_pc) };
        self.b.def_var(self.v_pc, pc0);
        let glen = self.ctx_load(types::I32, OFF_GOSUB_LEN);
        let base = if self.f.call_only.is_some() {
            glen
        } else {
            let gbase = self.ctx_load(types::I32, OFF_GOSUB_BASE);
            self.b.ins().select(is_call, glen, gbase)
        };
        self.b.def_var(self.v_base, base);

        // Shared exit blocks.
        self.exit_blk = self.b.create_block();
        self.b.append_block_param(self.exit_blk, types::I32);
        self.err_blk = self.b.create_block();
        self.b.append_block_param(self.err_blk, types::I32);
        self.host_err_blk = self.b.create_block();
        self.event_blk = self.b.create_block();
        self.b.append_block_param(self.event_blk, types::I32);
        self.deopt_blk = self.b.create_block();
        self.b.append_block_param(self.deopt_blk, types::I32);
        for blk in [self.err_blk, self.host_err_blk, self.event_blk, self.deopt_blk, self.exit_blk] {
            self.b.set_cold_block(blk);
        }

        self.blocks = Vec::from_fn(self.f.blocks.len(), |_| self.b.create_block());
        self.find_loops();

        // Entry dispatch.
        let start = |g: &Self, i: usize| g.pads[i].unwrap_or(g.blocks[i]);
        let b0 = start(&self, 0);
        if self.f.call_only.is_some() {
            self.b.ins().jump(b0, &[]);
        } else {
            let osr = self.b.create_block();
            self.b.ins().brif(is_call, b0, &[], osr, &[]);
            self.to(osr);
            let mut sw = Switch::new();
            for (i, blk) in self.f.blocks.iter().enumerate() {
                if let Some(pc) = blk.pc
                    && pc != ENTRY_CALL
                    && self.f.entries.as_ref().is_none_or(|e| e.contains(&pc))
                    && !sw.entries().contains_key(&u128::from(pc)) {
                        sw.set_entry(u128::from(pc), start(&self, i));
                    }
            }
            let unknown = self.b.create_block();
            sw.emit(&mut self.b, entry_pc, unknown);
            self.to(unknown);
            self.b.ins().jump(self.deopt_blk, &[entry_pc.into()]);
        }

        for i in 0..self.f.blocks.len() {
            self.cur = i;
            let cb = self.blocks[i];
            if let Some(pad) = self.pads[i] {
                self.b.switch_to_block(pad);
                let mut ends = self.loops.iter().filter(|l| l.0 == i).map(|l| l.1);
                let latch = ends.next().filter(|_| ends.next().is_none());
                let step = latch.and_then(|l| self.vector_loop(i, l));
                self.b.ins().jump(cb, &[]);
                if let Some((r, _)) = step {
                    let again = self.b.create_block();
                    self.b.switch_to_block(again);
                    let at = self.get_i64(r);
                    let low = self.b.ins().band_imm_s(at, 1023);
                    self.b.ins().brif(low, cb, &[], pad, &[]);
                    self.again.insert(i as BlockId, again);
                }
            }
            self.b.switch_to_block(cb);
            self.enter_block(i);
            let blk = &self.f.blocks[i];
            self.addrs.clear();
            self.elems.clear();
            for inst in &blk.insts {
                if matches!(inst, Inst::Call { .. } | Inst::Host { .. } | Inst::VmOp { .. }) {
                    self.addrs.clear();
                    self.elems.clear();
                }
                self.inst(inst);
                self.note_writes(inst);
            }
            self.term(&blk.term);
        }

        self.emit_exits();
        self.b.seal_all_blocks();
        self.b.finalize(self.frontend);
        match self.fail {
            Some(e) => Err(CompileError(e)),
            None => Ok(()),
        }
    }

    fn emit_exits(&mut self) {
        for (poll, pc, target) in std::mem::take(&mut self.polls) {
            self.to(poll);
            let ev = self.event_word();
            let pcv = self.b.ins().iconst(types::I32, i64::from(pc));
            self.b.ins().brif(ev, self.event_blk, &[pcv.into()], target, &[]);
        }
        // err(code): set err, exit_pc.
        self.to(self.err_blk);
        let code = self.b.block_params(self.err_blk)[0];
        self.ctx_store(code, OFF_ERR);
        self.b.ins().jump(self.host_err_blk, &[]);

        // host_err: err already set.
        self.to(self.host_err_blk);
        let pc = self.b.use_var(self.v_pc);
        self.ctx_store(pc, OFF_EXIT_PC);
        let st = self.b.ins().iconst(types::I32, i64::from(status::ERROR));
        self.b.ins().jump(self.exit_blk, &[st.into()]);

        self.to(self.event_blk);
        let pc = self.b.block_params(self.event_blk)[0];
        self.ctx_store(pc, OFF_EXIT_PC);
        let st = self.b.ins().iconst(types::I32, i64::from(status::EVENT));
        self.b.ins().jump(self.exit_blk, &[st.into()]);

        self.to(self.deopt_blk);
        let pc = self.b.block_params(self.deopt_blk)[0];
        self.ctx_store(pc, OFF_EXIT_PC);
        let st = self.b.ins().iconst(types::I32, i64::from(status::DEOPT));
        self.b.ins().jump(self.exit_blk, &[st.into()]);

        // exit(status): the frame is already current (see `set`)
        self.to(self.exit_blk);
        let st = self.b.block_params(self.exit_blk)[0];
        self.b.ins().return_(&[st]);
    }

    fn term(&mut self, t: &Term) {
        match t {
            Term::Jmp(to) => {
                let e = self.edge(*to);
                self.b.ins().jump(e, &[]);
            }
            Term::Br { cond, then, els } => {
                let c = self.get(*cond);
                let t1 = self.edge(*then);
                let t2 = self.edge(*els);
                self.b.ins().brif(c, t1, &[], t2, &[]);
            }
            Term::Goto(to) => {
                let b = self.forward(*to);
                self.b.ins().jump(b, &[]);
            }
            Term::BrNoPoll { cond, then, els } => {
                let c = self.get(*cond);
                let (t1, t2) = (self.forward(*then), self.forward(*els));
                self.b.ins().brif(c, t1, &[], t2, &[]);
            }
            Term::Ret => {
                // The caller reads the result and the parameters (BYREF copy-out) from
                // the frame. `Module::validate` rejects a result or parameter in a
                // temporary slot, and frame slots are current already (see `set`).
                let st = self.b.ins().iconst(types::I32, i64::from(status::OK));
                self.b.ins().return_(&[st]);
            }
            Term::Exit { pc } => {
                let pcv = self.b.ins().iconst(types::I32, i64::from(*pc));
                self.b.ins().jump(self.deopt_blk, &[pcv.into()]);
            }
            Term::Gosub { target, ret_pc, .. } => {
                let len = self.ctx_load(types::I32, OFF_GOSUB_LEN);
                let cap = self.ctx_load(types::I32, OFF_GOSUB_CAP);
                let full = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, len, cap);
                // native stack full: the VM makes this GOSUB (deopt at its pc), as
                // deep as the VM's own GOSUB stack goes
                let ok = self.b.create_block();
                let deep = self.b.create_block();
                self.b.set_cold_block(deep);
                self.b.ins().brif(full, deep, &[], ok, &[]);
                self.to(deep);
                let gpc = self.b.ins().iconst(types::I32, i64::from(*ret_pc) - 1);
                self.b.ins().jump(self.deopt_blk, &[gpc.into()]);
                self.to(ok);
                let stack = self.ctx_load(types::I64, OFF_GOSUB);
                let len64 = self.b.ins().uextend(types::I64, len);
                let off = self.b.ins().ishl_imm_s(len64, 2);
                let addr = self.b.ins().iadd(stack, off);
                let rp = self.b.ins().iconst(types::I32, i64::from(*ret_pc));
                self.b.ins().store(MemFlagsData::trusted(), rp, addr, 0);
                let len1 = self.b.ins().iadd_imm_s(len, 1);
                self.ctx_store(len1, OFF_GOSUB_LEN);
                let e = self.blocks[*target as usize];
                self.b.ins().jump(e, &[]);
            }
            Term::Return { pc } => {
                let len = self.ctx_load(types::I32, OFF_GOSUB_LEN);
                let base = self.b.use_var(self.v_base);
                let empty = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, len, base);
                self.guard(empty, qberr::RETURN_WITHOUT_GOSUB);
                let stack = self.ctx_load(types::I64, OFF_GOSUB);
                let len1 = self.b.ins().iadd_imm_s(len, -1);
                let l64 = self.b.ins().uextend(types::I64, len1);
                let off = self.b.ins().ishl_imm_s(l64, 2);
                let addr = self.b.ins().iadd(stack, off);
                let to = self.b.ins().load(types::I32, MemFlagsData::trusted(), addr, 0);
                let sites = self.gosub_sites();
                let mut sw = Switch::new();
                let mut pending = Vec::new();
                for &(rpc, rblk) in sites.iter() {
                    let pop = self.b.create_block();
                    sw.set_entry(u128::from(rpc), pop);
                    pending.push((pop, rblk));
                }
                let unknown = self.b.create_block();
                self.b.set_cold_block(unknown);
                sw.emit(&mut self.b, to, unknown);
                for (pop, rblk) in pending {
                    self.to(pop);
                    self.ctx_store(len1, OFF_GOSUB_LEN);
                    let e = self.blocks[rblk as usize];
                    self.b.ins().jump(e, &[]);
                }
                self.to(unknown);
                let pcv = self.b.ins().iconst(types::I32, i64::from(*pc));
                self.b.ins().jump(self.deopt_blk, &[pcv.into()]);
            }
        }
    }

    /// Return sites of every GOSUB of the function, `(return pc, block)`, once per pc.
    /// Found once per function: every RETURN dispatches over all of them.
    fn gosub_sites(&mut self) -> std::rc::Rc<Vec<(u32, BlockId)>> {
        if let Some(s) = &self.sites {
            return s.clone();
        }
        let mut sites = Vec::new();
        let mut seen = HashSet::new();
        for blk in &self.f.blocks {
            if let Term::Gosub { ret, ret_pc, .. } = blk.term
                && seen.insert(ret_pc) {
                    sites.push((ret_pc, ret));
                }
        }
        let s = std::rc::Rc::new(sites);
        self.sites = Some(s.clone());
        s
    }

    fn inst(&mut self, i: &Inst) {
        match i {
            Inst::Const { dst, imm } => {
                let v = self.imm(self.ty(*dst), *imm);
                self.set(*dst, v);
            }
            Inst::Known { dst, imm } => {
                let v = self.imm(self.ty(*dst), *imm);
                if self.resident[*dst as usize] {
                    self.set(*dst, v);
                } else {
                    self.b.def_var(self.vars[*dst as usize], v);
                }
            }
            Inst::SLen { dst, table, index, layout } => {
                let s = self.str_at(*table, *index, *layout);
                let n = self.b.ins().load(types::I64, MemFlagsData::trusted(), s, layout.len as i32);
                self.set(*dst, n);
            }
            Inst::SByte { dst, table, index, layout, idx } => {
                let i = self.get(*idx);
                let s = self.str_at(*table, *index, *layout);
                let n = self.b.ins().load(types::I64, MemFlagsData::trusted(), s, layout.len as i32);
                let k = self.b.ins().iadd_imm_s(i, -1);
                let out = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, k, n);
                self.guard(out, qberr::ILLEGAL_CALL);
                let p = self.b.ins().load(types::I64, MemFlagsData::trusted(), s, layout.ptr as i32);
                let a = self.b.ins().iadd(p, k);
                let v = self.b.ins().uload8(types::I64, MemFlagsData::trusted(), a, 0);
                self.set(*dst, v);
            }
            Inst::Trap { cond, code } => {
                let c = self.get(*cond);
                self.guard(c, *code);
            }
            Inst::Mov { dst, src } => {
                let v = self.get(*src);
                self.set(*dst, v);
            }
            Inst::Conv { dst, src } => {
                let v = self.get(*src);
                let r = self.conv(self.ty(*src), self.ty(*dst), v);
                self.set(*dst, r);
            }
            Inst::Bin { op, dst, a, b } => {
                let x = self.get(*a);
                let y = self.get(*b);
                let r = self.bin(*op, self.ty(*dst), x, y);
                self.set(*dst, r);
            }
            Inst::Cmp { cc, dst, a, b } => {
                let x = self.get(*a);
                let y = self.get(*b);
                let t = self.ty(*a);
                                let dt = clif_ty(self.ty(*dst));
                let r = self.compare(*cc, t, dt, x, y);
self.set(*dst, r);
            }
            Inst::Neg { dst, src } => {
                let v = self.get(*src);
                let r = if self.ty(*src).is_float() { self.b.ins().fneg(v) } else { self.b.ins().ineg(v) };
                self.set(*dst, r);
            }
            Inst::Not { dst, src } => {
                let v = self.get(*src);
                let r = self.b.ins().bnot(v);
                self.set(*dst, r);
            }
            Inst::Select { dst, cond, a, b } => {
                let c = self.get(*cond);
                let (x, y) = (self.get(*a), self.get(*b));
                let r = self.b.ins().select(c, x, y);
                self.set(*dst, r);
            }
            Inst::GLoad { dst, slot } => {
                let t = self.ty(*dst);
                let g = self.gl();
                let v = self.b.ins().load(clif_ty(t), MemFlagsData::trusted(), g, (*slot * 8) as i32);
                self.set(*dst, v);
            }
            Inst::GStore { slot, src } => {
                let t = self.ty(*src);
                let v = self.get(*src);
                let g = self.gl();
                self.slot_store(t, v, g, (*slot * 8) as i32);
            }
            Inst::AddrOf { dst, slot } => {
                let fr = self.fr();
                let a = self.b.ins().iadd_imm_s(fr, i64::from(*slot) * 8);
                self.set(*dst, a);
            }
            Inst::Call { func, args, dst, pc, back } => self.call(*func, args, *dst, *pc, back),
            Inst::Host { f, args, dst } => {
                let h = &self.m.hosts[*f as usize];
                let mut sig = Signature::new(self.cc);
                sig.params.push(AbiParam::new(types::I64));
                let mut vals = vec![self.ctx];
                for (a, t) in args.iter().zip(&h.sig.params) {
                    sig.params.push(abi(*t));
                    let v = self.get(*a);
                    vals.push(v);
                }
                if let Some(t) = h.sig.ret {
                    sig.returns.push(abi(t));
                }
                let fref = self.import(&host_symbol(*f), sig);
                let call = self.b.ins().call(fref, &vals);
                if let Some(d) = dst {
                    let r = self.b.inst_results(call)[0];
                    self.set(*d, r);
                }
                if h.sig.may_error {
                    let e = self.ctx_load(types::I32, OFF_ERR);
                    let cont = self.b.create_block();
                    self.b.ins().brif(e, self.host_err_blk, &[], cont, &[]);
                    self.to(cont);
                }
            }
            Inst::At { pc } => {
                let p = self.b.ins().iconst(types::I32, i64::from(*pc));
                self.b.def_var(self.v_pc, p);
            }
            Inst::Bitcast { dst, src } => {
                let v = self.get(*src);
                let to = if self.ty(*dst) == Ty::F64 { types::F64 } else { types::I64 };
                let r = self.b.ins().bitcast(to, MemFlagsData::new(), v);
                self.set(*dst, r);
            }
            Inst::Math { op, dst, src } => {
                let v = self.get(*src);
                                let r = self.math(*op, v);
self.set(*dst, r);
            }
            Inst::VmOp { op, reads, writes } => {
                for r in reads.iter().chain(writes) {
                    // slots kept in registers only: the others are current already (see `set`)
                    if !self.resident[*r as usize] && !self.thru[*r as usize] {
                        let v = self.b.use_var(self.vars[(*r) as usize]);
                        let t = self.ty(*r);
                        let fr = self.fr();
                        self.slot_store(t, v, fr, (*r * 8) as i32);
                    }
                }
                let (ctx, fr) = (self.ctx, self.fr());
                let opv = self.b.ins().iconst(types::I32, i64::from(*op));
                let st = self.helper_value(SYM_VM_OP, &[types::I64, types::I64, types::I32], types::I32, &[ctx, fr, opv]);
                // The VM may have moved its register file (calls).
                let fr = self.ctx_load(types::I64, OFF_FRAME);
                self.b.def_var(self.v_frame, fr);
                let g = self.ctx_load(types::I64, OFF_GLOBALS);
                self.b.def_var(self.v_globals, g);
                self.reload_events();
                for w in writes {
                    if !self.resident[*w as usize] {
                        let t = self.ty(*w);
                        let v = self.b.ins().load(clif_ty(t), MemFlagsData::trusted(), fr, (*w * 8) as i32);
                        self.b.def_var(self.vars[(*w) as usize], v);
                    }
                }
                let cont = self.b.create_block();
                self.b.ins().brif(st, self.exit_blk, &[st.into()], cont, &[]);
                self.to(cont);
                self.reload_views();
            }
            Inst::VAElem { load, reg, table, index, view_off, elem, idx, idx2, slow } => {
                self.va_elem(*load, *reg, *table, *index, *view_off, *elem, *idx, *idx2, *slow)
            }
            Inst::MLoad { dst, ptr, off, mem } => {
                let a = self.checked_addr(*ptr, *off);
                let v = self.mem_load(*mem, a);
                self.set(*dst, v);
            }
            Inst::MStore { ptr, off, mem, src } => {
                let a = self.checked_addr(*ptr, *off);
                let v = self.get(*src);
                self.mem_store(*mem, v, a);
            }
            Inst::MAddr { dst, desc, idx, idx2, slow } => self.maddr(*dst, *desc, *idx, *idx2, *slow),
            Inst::Plot { x, y, color, layout, slow, args } => self.plot(*x, *y, *color, *layout, *slow, args),
            Inst::MemAt { dst, m, o, n, slow } => self.mem_at(*dst, *m, *o, *n, *slow),
        }
    }

    /// `x cc y` on two values of type `t`: -1 or 0 of type `dt`.
    fn compare(&mut self, cc: Cc, t: Ty, dt: ir::Type, x: Value, y: Value) -> Value {
        let c = self.holds(cc, t, x, y);
        let m1 = self.b.ins().iconst(dt, -1);
        let z = self.b.ins().iconst(dt, 0);
        self.b.ins().select(c, m1, z)
    }

    /// `x cc y` as a condition: 1 or 0 of type I8.
    fn holds(&mut self, cc: Cc, t: Ty, x: Value, y: Value) -> Value {
        if t.is_float() {
            let fc = match cc {
                Cc::Eq => FloatCC::Equal,
                Cc::Ne => FloatCC::NotEqual,
                Cc::Lt => FloatCC::LessThan,
                Cc::Le => FloatCC::LessThanOrEqual,
                Cc::Gt => FloatCC::GreaterThan,
                Cc::Ge => FloatCC::GreaterThanOrEqual,
                // unsigned compares of floats: `Module::validate` rejects them first
                Cc::ULt | Cc::ULe | Cc::UGt | Cc::UGe => FloatCC::Unordered,
            };
            self.b.ins().fcmp(fc, x, y)
        } else {
            let ic = match cc {
                Cc::Eq => IntCC::Equal,
                Cc::Ne => IntCC::NotEqual,
                Cc::Lt => IntCC::SignedLessThan,
                Cc::Le => IntCC::SignedLessThanOrEqual,
                Cc::Gt => IntCC::SignedGreaterThan,
                Cc::Ge => IntCC::SignedGreaterThanOrEqual,
                Cc::ULt => IntCC::UnsignedLessThan,
                Cc::ULe => IntCC::UnsignedLessThanOrEqual,
                Cc::UGt => IntCC::UnsignedGreaterThan,
                Cc::UGe => IntCC::UnsignedGreaterThanOrEqual,
            };
            self.b.ins().icmp(ic, x, y)
        }
    }

    fn math(&mut self, op: MathOp, v: Value) -> Value {
        match op {
            MathOp::RoundF32 => {
                let f = self.b.ins().fdemote(types::F32, v);
                self.b.ins().fpromote(types::F64, f)
            }
            MathOp::Wrap16 => {
                let n = self.b.ins().ireduce(types::I16, v);
                self.b.ins().sextend(types::I64, n)
            }
            MathOp::Wrap32 => {
                let n = self.low32(v, 0);
                self.b.ins().sextend(types::I64, n)
            }
            MathOp::Clamp255 => {
                let z = self.b.ins().iconst(types::I64, 0);
                let m = self.b.ins().iconst(types::I64, 255);
                let v = self.b.ins().smax(v, z);
                self.b.ins().smin(v, m)
            }
            MathOp::Clz => self.b.ins().clz(v),
            MathOp::Sqrt => self.b.ins().sqrt(v),
            MathOp::Floor => self.b.ins().floor(v),
            MathOp::Trunc => self.b.ins().trunc(v),
            MathOp::Abs => self.b.ins().fabs(v),
        }
    }

    fn imm(&mut self, t: Ty, imm: Imm) -> Value {
        match (imm, t) {
            (Imm::I(v), Ty::F64) => self.b.ins().f64const(v as f64),
            // integer -> SINGLE goes through DOUBLE, as Conv does
            (Imm::I(v), Ty::F32) => self.b.ins().f32const((v as f64) as f32),
            (Imm::F(v), Ty::F32) => self.b.ins().f32const(v as f32),
            (Imm::F(v), _) => self.b.ins().f64const(v),
            (Imm::I(v), t) => self.b.ins().iconst(clif_ty(t), wrap_imm(t, v)),
        }
    }

    /// Address of string object `index` of `ctx.strs[table]`.
    fn str_at(&mut self, table: u32, index: u32, layout: StrLayout) -> Value {
        let t = self.ctx_load(types::I64, OFF_STRS + table as i32 * 8);
        self.b.ins().iadd_imm_s(t, i64::from(index) * i64::from(layout.stride))
    }

    fn helper_call(&mut self, name: &str, params: &[ir::Type], ret: Option<ir::Type>, args: &[Value]) -> Option<Value> {
        let mut sig = Signature::new(self.cc);
        for p in params {
            sig.params.push(AbiParam::new(*p));
        }
        if let Some(r) = ret {
            sig.returns.push(AbiParam::new(r));
        }
        let fref = self.import(name, sig);
        let c = self.b.ins().call(fref, args);
        self.b.inst_results(c).first().copied()
    }

    /// [`Gen::helper_call`] of a helper that returns a value of type `ret`.
    fn helper_value(&mut self, name: &str, params: &[ir::Type], ret: ir::Type, args: &[Value]) -> Value {
        let mut sig = Signature::new(self.cc);
        sig.params.extend(params.iter().map(|p| AbiParam::new(*p)));
        sig.returns.push(AbiParam::new(ret));
        let fref = self.import(name, sig);
        let c = self.b.ins().call(fref, args);
        self.b.inst_results(c)[0]
    }

    /// Function reference for the external function `name` (one of [`symbols`]).
    ///
    /// By name, never by address: two host entries may share one address (a linker
    /// folds functions with identical code, or an embedder reuses one function) while
    /// their signatures differ, and keyed by address the second call got the first
    /// one's declaration. Every name has one signature, and the cache key holds both,
    /// so a reference is only reused for exactly the same declaration.
    fn import(&mut self, name: &str, sig: Signature) -> ir::FuncRef {
        if let Some(f) = self.imported.get(name).and_then(|v| v.iter().find(|(s, _)| *s == sig)) {
            return f.1;
        }
        let id = match self.module.declare_function(name, Linkage::Import, &sig) {
            Ok(id) => id,
            Err(e) => {
                // A second signature for one name. The function is never finished (see
                // `Gen::fail`); the call goes to a name of its own so emitting can go on.
                self.fail.get_or_insert_with(|| format!("{name}: {e}"));
                let alt = format!("{name}.clash{}", self.imported.values().map(Vec::len).sum::<usize>());
                match self.module.declare_function(&alt, Linkage::Import, &sig) {
                    Ok(id) => id,
                    Err(e) => {
                        self.fail.get_or_insert_with(|| format!("{alt}: {e}"));
                        // any reference will do: the code is thrown away
                        let sig = self.b.import_signature(sig);
                        return self.b.import_function(ir::ExtFuncData {
                            name: ir::ExternalName::testcase("clash"),
                            signature: sig,
                            colocated: false,
                            patchable: false,
                        });
                    }
                }
            }
        };
        let f = self.module.declare_func_in_func(id, self.b.func);
        self.imported.entry(name.to_string()).or_default().push((sig, f));
        f
    }

    fn conv(&mut self, from: Ty, to: Ty, v: Value) -> Value {
        if !from.is_float() {
            return match to {
                Ty::F64 => self.b.ins().fcvt_from_sint(types::F64, v),
                Ty::F32 => {
                    let d = self.b.ins().fcvt_from_sint(types::F64, v);
                    self.b.ins().fdemote(types::F32, d)
                }
                t => {
                    let (fb, tb) = (clif_ty(from).bits(), clif_ty(t).bits());
                    if fb == tb {
                        v
                    } else if fb < tb {
                        self.b.ins().sextend(clif_ty(t), v)
                    } else {
                        self.b.ins().ireduce(clif_ty(t), v)
                    }
                }
            };
        }
        let d = if from == Ty::F32 { self.b.ins().fpromote(types::F64, v) } else { v };
        match to {
            Ty::F64 => d,
            Ty::F32 => self.b.ins().fdemote(types::F32, d),
            Ty::I16 | Ty::I32 => {
                let (lo, hi) = if to == Ty::I16 { (-32768.0, 32767.0) } else { (-2147483648.0, 2147483647.0) };
                let r = self.b.ins().nearest(d);
                let lov = self.b.ins().f64const(lo);
                let hiv = self.b.ins().f64const(hi);
                let ge = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, r, lov);
                let le = self.b.ins().fcmp(FloatCC::LessThanOrEqual, r, hiv);
                let ok = self.b.ins().band(ge, le);
                let bad = self.b.ins().bxor_imm_s(ok, 1);
                self.guard(bad, qberr::OVERFLOW);
                let i = self.b.ins().fcvt_to_sint_sat(types::I32, r);
                if to == Ty::I16 {
                    self.b.ins().ireduce(types::I16, i)
                } else {
                    i
                }
            }
            _ => {
                // INTEGER64: inline when |rounded| < 2^63, else the exact runtime helper.
                let r = self.b.ins().nearest(d);
                let lim = self.b.ins().f64const(9223372036854775808.0);
                let neg = self.b.ins().f64const(-9223372036854775808.0);
                let lt = self.b.ins().fcmp(FloatCC::LessThan, r, lim);
                let ge = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, r, neg);
                let ok = self.b.ins().band(lt, ge);
                let fast = self.b.create_block();
                let slow = self.b.create_block();
                let join = self.b.create_block();
                self.b.append_block_param(join, types::I64);
                self.b.set_cold_block(slow);
                self.b.ins().brif(ok, fast, &[], slow, &[]);
                self.to(fast);
                let i = self.b.ins().fcvt_to_sint_sat(types::I64, r);
                self.b.ins().jump(join, &[i.into()]);
                self.to(slow);
                let s = self.helper_value(SYM_QBR_F64, &[types::F64], types::I64, &[d]);
                self.b.ins().jump(join, &[s.into()]);
                self.to(join);
                self.b.block_params(join)[0]
            }
        }
    }

    /// The value of `v` when it is an integer constant of this function.
    fn const_int(&self, v: Value) -> Option<i64> {
        let dfg = &self.b.func.dfg;
        let inst = dfg.value_def(v).inst()?;
        let bits = dfg.value_type(v).bits();
        let raw = match dfg.insts[inst] {
            ir::InstructionData::UnaryImm { opcode: ir::Opcode::Iconst, imm } => imm.bits(),
            // a constant narrowed or widened to the operation's width
            ir::InstructionData::Unary { opcode: ir::Opcode::Ireduce | ir::Opcode::Sextend, arg } => self.const_int(arg)?,
            _ => return None,
        };
        Some(if bits < 64 { (raw << (64 - bits)) >> (64 - bits) } else { raw })
    }

    /// The low 32 bits of `v`, as an I32. They depend only on the low halves of what `v`
    /// was added, subtracted or multiplied from, so `(a * b) AND mask` of values wrapped
    /// before needs no wrap in between.
    fn low32(&mut self, v: Value, depth: u32) -> Value {
        use ir::{InstructionData as D, Opcode as O};
        let dfg = &self.b.func.dfg;
        let v = dfg.resolve_aliases(v);
        if let Some(c) = self.const_int(v) {
            return self.b.ins().iconst(types::I32, i64::from(c as u32));
        }
        if let Some(inst) = dfg.value_def(v).inst() {
            match dfg.insts[inst] {
                D::Unary { opcode: O::Uextend | O::Sextend, arg } if dfg.value_type(arg) == types::I32 => return arg,
                D::Binary { opcode: op @ (O::Iadd | O::Isub | O::Imul), args: [a, b] } if depth < 4 => {
                    let (a, b) = (self.low32(a, depth + 1), self.low32(b, depth + 1));
                    return match op {
                        O::Iadd => self.b.ins().iadd(a, b),
                        O::Isub => self.b.ins().isub(a, b),
                        _ => self.b.ins().imul(a, b),
                    };
                }
                _ => {}
            }
        }
        self.b.ins().ireduce(types::I32, v)
    }

    /// An upper bound of the I64 value `v` taken as unsigned, when one is plain to see.
    fn max_unsigned(&self, v: Value, depth: u32) -> Option<u64> {
        use ir::{InstructionData as D, Opcode as O};
        let dfg = &self.b.func.dfg;
        let v = dfg.resolve_aliases(v);
        if let Some(c) = self.const_int(v) {
            return Some(c as u64);
        }
        match dfg.insts[dfg.value_def(v).inst()?] {
            D::Unary { opcode: O::Uextend, arg } => Some(u64::MAX >> (64 - dfg.value_type(arg).bits())),
            D::Binary { opcode: O::Band, args: [a, b] } if depth < 4 => {
                match (self.max_unsigned(a, depth + 1), self.max_unsigned(b, depth + 1)) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                }
            }
            D::Binary { opcode: O::Udiv | O::Urem | O::Ushr, args: [a, _] } if depth < 4 => self.max_unsigned(a, depth + 1),
            _ => None,
        }
    }

    fn bin(&mut self, op: BinOp, t: Ty, x: Value, y: Value) -> Value {
        use BinOp::*;
        if t.is_float() {
            return match op {
                Add => self.b.ins().fadd(x, y),
                Sub => self.b.ins().fsub(x, y),
                Mul => self.b.ins().fmul(x, y),
                FDiv => self.b.ins().fdiv(x, y),
                // SINGLE goes through the DOUBLE helper: one runtime function for both
                Pow if t == Ty::F32 => {
                    let (x, y) = (self.b.ins().fpromote(types::F64, x), self.b.ins().fpromote(types::F64, y));
                    let r = self.helper_value(SYM_POW_F64, &[types::F64, types::F64], types::F64, &[x, y]);
                    self.b.ins().fdemote(types::F32, r)
                }
                Pow => self.helper_value(SYM_POW_F64, &[types::F64, types::F64], types::F64, &[x, y]),
                // integer operators on a float: `Module::validate` rejects them first
                And | Or | Xor | IDiv | Mod | UDiv | UMod | Shl | Shr | UShr => {
                    self.fail.get_or_insert_with(|| format!("{op:?} on {t:?}"));
                    x
                }
            };
        }
        match op {
            Add => self.b.ins().iadd(x, y),
            Sub => self.b.ins().isub(x, y),
            Mul => self.b.ins().imul(x, y),
            And if t == Ty::I64 && self.const_int(y) == Some(0xFFFF_FFFF) => {
                if self.max_unsigned(x, 0).is_some_and(|m| m <= 0xFFFF_FFFF) {
                    return x;
                }
                let n = self.low32(x, 0);
                self.b.ins().uextend(types::I64, n)
            }
            And => self.b.ins().band(x, y),
            Or => self.b.ins().bor(x, y),
            Xor => self.b.ins().bxor(x, y),
            Shl => self.b.ins().ishl(x, y),
            Shr => self.b.ins().sshr(x, y),
            UShr => self.b.ins().ushr(x, y),
            UDiv | UMod => {
                if let Some(c) = self.const_int(y).filter(|&c| c != 0) {
                    // (as below: Cranelift sees a constant divisor, and no guard is needed)
                    let y = self.b.ins().iconst(types::I64, c);
                    return if op == UDiv { self.b.ins().udiv(x, y) } else { self.b.ins().urem(x, y) };
                }
                let isz = self.b.ins().icmp_imm_s(IntCC::Equal, y, 0);
                self.guard(isz, qberr::DIV_ZERO);
                if op == UDiv { self.b.ins().udiv(x, y) } else { self.b.ins().urem(x, y) }
            }
            IDiv | Mod if let Some(c) = self.const_int(y).filter(|&c| (t == Ty::I64 || t == Ty::I32) && c != 0 && c != -1) => {
                // A constant divisor needs neither guard, and Cranelift turns the
                // division into a multiply and shifts only when it sees the constant.
                let c = if t == Ty::I32 { i64::from(c as u32) } else { c }; // the immediate in the type's width
                let y = self.b.ins().iconst(clif_ty(t), c);
                if t == Ty::I64 && c > 0 && self.max_unsigned(x, 0).is_some_and(|m| m <= i64::MAX as u64) {
                    // neither is negative: the cheaper division gives the same
                    return if op == IDiv { self.b.ins().udiv(x, y) } else { self.b.ins().urem(x, y) };
                }
                if op == IDiv { self.b.ins().sdiv(x, y) } else { self.b.ins().srem(x, y) }
            }
            IDiv | Mod => {
                let isz = self.b.ins().icmp_imm_s(IntCC::Equal, y, 0);
                self.guard(isz, qberr::DIV_ZERO);
                if t == Ty::I64 || t == Ty::I32 {
                    // MIN / -1 traps in hardware; QB wraps. (32-bit division is much
                    // cheaper than 64-bit, so I32 divides in its own width.)
                    let ct = clif_ty(t);
                    let m1 = self.b.ins().icmp_imm_s(IntCC::Equal, y, -1);
                    let one = self.b.ins().iconst(ct, 1);
                    let ys = self.b.ins().select(m1, one, y);
                    if op == IDiv {
                        let q = self.b.ins().sdiv(x, ys);
                        let nx = self.b.ins().ineg(x);
                        self.b.ins().select(m1, nx, q)
                    } else {
                        let r = self.b.ins().srem(x, ys);
                        let z = self.b.ins().iconst(ct, 0);
                        self.b.ins().select(m1, z, r)
                    }
                } else {
                    // I16: widen to 32 bits (no overflow possible there).
                    let ct = clif_ty(t);
                    let x32 = self.b.ins().sextend(types::I32, x);
                    let y32 = self.b.ins().sextend(types::I32, y);
                    let r = if op == IDiv { self.b.ins().sdiv(x32, y32) } else { self.b.ins().srem(x32, y32) };
                    self.b.ins().ireduce(ct, r)
                }
            }
            // float operators on an integer: `Module::validate` rejects them first
            FDiv | Pow => {
                self.fail.get_or_insert_with(|| format!("{op:?} on {t:?}"));
                x
            }
        }
    }

    /// Calls host `slow` with the registers `args` and leaves when it raised an error.
    fn slow_host(&mut self, slow: HostId, args: &[Reg], ret: bool) -> Option<Value> {
        let mut vals = vec![self.ctx];
        for a in args {
            vals.push(self.get(*a));
        }
        let params = vec![types::I64; vals.len()];
        let r = self.helper_call(&host_symbol(slow), &params, ret.then_some(types::I64), &vals);
        let e = self.ctx_load(types::I32, OFF_ERR);
        let cont = self.b.create_block();
        self.b.ins().brif(e, self.host_err_blk, &[], cont, &[]);
        self.to(cont);
        r
    }

    /// Coordinate `r` of `Inst::Plot`: whether it is in `0..len`, and its value as an
    /// integer (right only when it is) and as the SINGLE the image remembers.
    fn coord(&mut self, r: Reg, len: Value) -> (Value, Value, Value) {
        let v = self.get(r);
        if self.ty(r) == Ty::F64 {
            let s = self.b.ins().fdemote(types::F32, v);
            let n = self.b.ins().nearest(s);
            let top = self.b.ins().fcvt_from_sint(types::F32, len);
            let z = self.b.ins().f32const(0.0);
            let lo = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, n, z);
            let hi = self.b.ins().fcmp(FloatCC::LessThan, n, top);
            (self.b.ins().band(lo, hi), self.b.ins().fcvt_to_sint_sat(types::I64, n), s)
        } else {
            let ok = self.b.ins().icmp(IntCC::UnsignedLessThan, v, len);
            (ok, v, self.b.ins().fcvt_from_sint(types::F32, v))
        }
    }

    /// `Inst::Plot`.
    fn plot(&mut self, x: Reg, y: Reg, color: Reg, at: PlotLayout, slow: HostId, args: &[Reg]) {
        let w = self.ctx_load(types::I64, OFF_PLOT_W);
        let h = self.ctx_load(types::I64, OFF_PLOT_H);
        let force = self.ctx_load(types::I64, OFF_PLOT_FORCE);
        let (okx, xi, xs) = self.coord(x, w);
        let (oky, yi, ys) = self.coord(y, h);
        let col = self.get(color);
        let seen = self.b.ins().bor(col, force);
        // (signed: the alpha byte is the top of the low half)
        let seen = self.b.ins().ireduce(types::I32, seen);
        let opaque = self.b.ins().icmp_imm_u(IntCC::UnsignedGreaterThanOrEqual, seen, 0xFF00_0000);
        let ok = self.b.ins().band(okx, oky);
        let ok = self.b.ins().band(ok, opaque);
        let (fast, slowb, join) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slowb);
        self.b.ins().brif(ok, fast, &[], slowb, &[]);
        self.to(fast);
        let fl = MemFlagsData::trusted();
        let px = self.ctx_load(types::I64, OFF_PLOT_PX);
        let im = self.ctx_load(types::I64, OFF_PLOT);
        let row = self.b.ins().imul(yi, w);
        let k = self.b.ins().iadd(row, xi);
        let k = self.b.ins().ishl_imm_s(k, 2);
        let a = self.b.ins().iadd(px, k);
        self.b.ins().istore32(fl, col, a, 0);
        self.b.ins().store(fl, xs, im, at.x as i32);
        self.b.ins().store(fl, ys, im, at.y as i32);
        self.b.ins().istore32(fl, col, im, at.color as i32);
        self.b.ins().jump(join, &[]);
        self.to(slowb);
        self.slow_host(slow, args, false);
        self.b.ins().jump(join, &[]);
        self.to(join);
    }

    /// `Inst::MemAt`.
    fn mem_at(&mut self, dst: Reg, m: Reg, o: Reg, n: Reg, slow: HostId) {
        let (look, fast, slowb, join) = (self.b.create_block(), self.b.create_block(), self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slowb);
        self.b.append_block_param(join, types::I64);
        let (mv, ov, nv) = (self.get(m), self.get(o), self.get(n));
        let blk = self.ctx_load(types::I64, OFF_BLK);
        let same = self.b.ins().icmp(IntCC::Equal, mv, blk);
        self.b.ins().brif(same, look, &[], slowb, &[]);
        self.to(look);
        let fl = MemFlagsData::new().with_notrap();
        let [start, size, id, lock] = BLOCK_FIELDS.map(|f| self.b.ins().load(types::I64, fl, mv, f));
        // the lock the host read: still a lock, whatever the variable holds by now
        let cached = self.ctx_load(types::I64, OFF_BLK_LOCK);
        let alive = self.b.ins().load(types::I64, MemFlagsData::trusted(), cached, 0);
        let lock_ok = self.b.ins().icmp(IntCC::Equal, lock, cached);
        let id_ok = self.b.ins().icmp(IntCC::Equal, alive, id);
        let d = self.b.ins().isub(ov, start);
        let room = self.b.ins().isub(size, nv);
        let lo = self.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, d, 0);
        let hi = self.b.ins().icmp(IntCC::SignedLessThanOrEqual, d, room);
        let ok = self.b.ins().band(lock_ok, id_ok);
        let ok = self.b.ins().band(ok, lo);
        let ok = self.b.ins().band(ok, hi);
        self.b.ins().brif(ok, fast, &[], slowb, &[]);
        self.to(fast);
        self.b.ins().jump(join, &[ov.into()]);
        self.to(slowb);
        if let Some(a) = self.slow_host(slow, &[m, o, n], true) {
            self.b.ins().jump(join, &[a.into()]);
        }
        self.to(join);
        let a = self.b.block_params(join)[0];
        self.set(dst, a);
    }

    /// Element address of a memory array (`Inst::MAddr`).
    fn maddr(&mut self, dst: Reg, desc: Reg, idx: Reg, idx2: Option<Reg>, slow: HostId) {
        let d = self.get_i64(desc);
        let i = self.get_i64(idx);
        let j = idx2.map(|r| self.get_i64(r));
        // keyed by the registers' values as they are (a widening makes a new value)
        let key = AddrKey::Mem(self.val(desc), self.val(idx), idx2.map(|r| self.val(r)));
        if let Some(&(_, a)) = self.addrs.iter().find(|(k, _)| *k == key) {
            self.set(dst, a);
            return;
        }
        // The table changes in a `VmOp` only, and its address is read again after one: so
        // these loads can go out of a loop without one, as can what is made of them.
        let tl = MemFlagsData::trusted().with_readonly(true).with_can_move(true);
        let fast = self.b.create_block();
        let slowb = self.b.create_block();
        let join = self.b.create_block();
        self.b.set_cold_block(slowb);
        self.b.append_block_param(join, types::I64);
        // a descriptor reference (top bit set) whose id has a view
        let id = self.b.ins().band_imm_s(d, i64::MAX);
        let tagged = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, d, 0);
        let n = self.b.use_var(self.v_mlen);
        let known = self.b.ins().icmp(IntCC::UnsignedLessThan, id, n);
        let ok0 = self.b.ins().band(tagged, known);
        let base = self.b.use_var(self.v_mviews);
        let off = self.b.ins().ishl_imm_s(id, i64::from(MEM_VIEW_SHIFT));
        let v = self.b.ins().iadd(base, off);
        // (no view: an empty one, so the loads are good wherever they are done)
        let none = self.b.ins().iadd_imm_s(self.ctx, i64::from(OFF_NO_MVIEW));
        let v = self.b.ins().select(ok0, v, none);
        let data = self.b.ins().load(types::I64, tl, v, OFF_MV_DATA);
        let esize = self.b.ins().load(types::I64, tl, v, OFF_MV_ESIZE);
        let ndim = self.b.ins().load(types::I64, tl, v, OFF_MV_NDIM);
        let lb0 = self.b.ins().load(types::I64, tl, v, OFF_MV_LB);
        let n0 = self.b.ins().load(types::I64, tl, v, OFF_MV_LEN);
        let nd = self.b.ins().icmp_imm_s(IntCC::Equal, ndim, if j.is_some() { 2 } else { 1 });
        // another number of dimensions: every subscript is out of bounds here
        let zero = self.b.ins().iconst(types::I64, 0);
        let m0 = self.b.ins().select(nd, n0, zero);
        let k0 = self.b.ins().isub(i, lb0);
        let in0 = self.b.ins().icmp(IntCC::UnsignedLessThan, k0, m0);
        let (k, ok) = match j {
            None => (k0, in0),
            Some(j) => {
                let lb1 = self.b.ins().load(types::I64, tl, v, OFF_MV_LB + 8);
                let n1 = self.b.ins().load(types::I64, tl, v, OFF_MV_LEN + 8);
                let k1 = self.b.ins().isub(j, lb1);
                let in1 = self.b.ins().icmp(IntCC::UnsignedLessThan, k1, n1);
                let col = self.b.ins().imul(k1, n0);
                (self.b.ins().iadd(k0, col), self.b.ins().band(in0, in1))
            }
        };
        self.b.ins().brif(ok, fast, &[], slowb, &[]);
        self.to(fast);
        let byte = self.b.ins().imul(k, esize);
        let a = self.b.ins().iadd(data, byte);
        self.b.ins().jump(join, &[a.into()]);
        // slow: the embedder's full semantics
        self.to(slowb);
        let name = host_symbol(slow);
        let mut args = vec![self.ctx, d, i];
        args.extend(j);
        let params = vec![types::I64; args.len()];
        let r = self.helper_value(&name, &params, types::I64, &args);
        let e = self.ctx_load(types::I32, OFF_ERR);
        let cont = self.b.create_block();
        self.b.ins().brif(e, self.host_err_blk, &[], cont, &[]);
        self.to(cont);
        // The address check of the loads and stores through this address, made
        // here once: they skip it (see `checked_addr`).
        let bad = self.b.ins().icmp_imm_s(IntCC::SignedLessThanOrEqual, r, 0);
        self.guard(bad, qberr::ILLEGAL_CALL);
        self.b.ins().jump(join, &[r.into()]);
        self.to(join);
        let a = self.b.block_params(join)[0];
        self.addrs.push((key, a));
        self.set(dst, a);
    }

    /// Element of an embedder array, `(in bounds, address)`: only where the first is
    /// true is the second one an address; the embedder's slow path takes the others (no
    /// array yet, a subscript out of range, more dimensions).
    #[allow(clippy::too_many_arguments)]
    fn va_addr(&mut self, view: ViewRegs, elem: MemTy, i: Value, j: Option<Value>, rows_vary: bool) -> (Value, Value) {
        let shift = i64::from(elem.size().trailing_zeros());
        let data = self.b.use_var(view.data);
        let lb = self.b.use_var(view.lb[0]);
        let len = self.b.use_var(view.len[0]);
        let k = self.b.ins().isub(i, lb);
        // What the loop does not change is added up (and checked) first, so it is done once
        // before the loop.
        let Some(j) = j else {
            let inb = self.b.ins().icmp(IntCC::UnsignedLessThan, k, len);
            // data - lb * size + i * size
            let o = self.b.ins().ishl_imm_s(lb, shift);
            let base = self.b.ins().isub(data, o);
            let off = self.b.ins().ishl_imm_s(i, shift);
            return (inb, self.b.ins().iadd(base, off));
        };
        // (i - lb1) * len2 + (j - lb2)
        let lb2 = self.b.use_var(view.lb[1]);
        let len2 = self.b.use_var(view.len[1]);
        let k2 = self.b.ins().isub(j, lb2);
        let row = self.b.ins().imul(k, len2);
        let row = self.b.ins().ishl_imm_s(row, shift);
        let o = self.b.ins().ishl_imm_s(lb2, shift);
        let base = self.b.ins().isub(data, o);
        let col = self.b.ins().ishl_imm_s(j, shift);
        let zero = self.b.ins().iconst(types::I64, 0);
        let ((x, n, first), (y, m, last)) = if rows_vary { ((k2, len2, col), (k, len, row)) } else { ((k, len, row), (k2, len2, col)) };
        let ok = self.b.ins().icmp(IntCC::UnsignedLessThan, x, n);
        let m = self.b.ins().select(ok, m, zero);
        let inb = self.b.ins().icmp(IntCC::UnsignedLessThan, y, m);
        let base = self.b.ins().iadd(base, first);
        (inb, self.b.ins().iadd(base, last))
    }

    #[allow(clippy::too_many_arguments)]
    fn va_elem(&mut self, load: bool, reg: Reg, table: u32, index: u32, view_off: u32, elem: MemTy, idx: Reg, idx2: Option<Reg>, slow: HostId) {
        let i = self.get_i64(idx);
        let j = idx2.map(|r| self.get_i64(r));
        let key = AddrKey::View(table, index, view_off, elem.size(), self.val(idx), idx2.map(|r| self.val(r)));
        // only the first of two subscripts changes in the loop
        let rows = self.varies(idx) && !idx2.is_some_and(|r| self.varies(r));
        let at = self.views.iter().position(|v| (v.table, v.index, v.view_off, v.two) == (table, index, view_off, j.is_some()));
        let (inb, ea) = match self.elems.iter().find(|(k, _)| *k == key) {
            Some(&(_, a)) => a,
            None => {
                let a = match at {
                    Some(k) => self.va_addr(self.views[k], elem, i, j, rows),
                    None => {
                        // (one of many arrays: its view is read here)
                        let mut var = || self.b.declare_var(types::I64);
                        let v = ViewRegs { table, index, view_off, two: j.is_some(), data: var(), lb: [var(), var()], len: [var(), var()] };
                        self.views.push(v);
                        self.reload_view(self.views.len() - 1);
                        self.views.pop();
                        self.va_addr(v, elem, i, j, rows)
                    }
                };
                self.elems.push((key, a));
                a
            }
        };
        let direct = self.b.create_block();
        let slowb = self.b.create_block();
        let join = self.b.create_block();
        self.b.set_cold_block(slowb);
        let rt = clif_ty(self.ty(reg));
        if load {
            self.b.append_block_param(join, rt);
        }
        self.b.ins().brif(inb, direct, &[], slowb, &[]);
        self.to(direct);
        if load {
            let v = self.mem_load(elem, ea);
            self.b.ins().jump(join, &[v.into()]);
        } else {
            let x = self.get(reg);
            self.mem_store(elem, x, ea);
            self.b.ins().jump(join, &[]);
        }
        // slow: the embedder's full semantics
        self.to(slowb);
        let name = host_symbol(slow);
        let ctx = self.ctx;
        let ix = if table == TABLE_PARAM { self.array_ptr(table, index) } else { self.b.ins().iconst(types::I64, i64::from(index)) };
        let mut args = vec![ctx, ix, i];
        let mut params = vec![types::I64, types::I64, types::I64];
        if let Some(j) = j {
            args.push(j);
            params.push(types::I64);
        }
        if !load {
            let x = self.get(reg);
            let bits = if rt == types::F64 { self.b.ins().bitcast(types::I64, MemFlagsData::new(), x) } else { x };
            args.push(bits);
            params.push(types::I64);
        }
        let r = self.helper_call(&name, &params, load.then_some(types::I64), &args);
        let e = self.ctx_load(types::I32, OFF_ERR);
        let cont = self.b.create_block();
        self.b.ins().brif(e, self.host_err_blk, &[], cont, &[]);
        // (The view stays as it was read, so that a loop can keep it in registers. An
        // array made by its first use raises an event: see `Inst::VAElem`.)
        self.to(cont);
        if let Some(bits) = r {
            let v = if rt == types::F64 { self.b.ins().bitcast(types::F64, MemFlagsData::new(), bits) } else { bits };
            self.b.ins().jump(join, &[v.into()]);
        } else {
            self.b.ins().jump(join, &[]);
        }
        self.to(join);
        if load {
            let v = self.b.block_params(join)[0];
            self.set(reg, v);
        }
    }

    fn call(&mut self, func: FuncId, args: &[Arg], dst: Option<Reg>, call_pc: u32, back: &[(Reg, Reg)]) {
        let callee = &self.m.funcs[func as usize];
        let need = callee.frame_len() as i64;
        let cap = self.ctx_load(types::I64, OFF_ARENA_END);
        // where the callee's frame goes: after this one when that is in the arena too
        let cf = if self.f.call_only.is_some() {
            let fr = self.fr();
            self.b.ins().iadd_imm_s(fr, self.f.arena_len() as i64 * 8)
        } else {
            self.ctx_load(types::I64, OFF_ARENA_TOP)
        };
        let end = self.b.ins().iadd_imm_s(cf, callee.arena_len() as i64 * 8);
        let mut no = self.b.ins().icmp(IntCC::UnsignedGreaterThan, end, cap);
        // (an array without a view goes through the VM too)
        let mut arrays = Vec::new();
        for a in args {
            if let Arg::Arr { table, index, view_off } = *a {
                let p = self.array_ptr(table, index);
                let none = self.b.ins().iadd_imm_s(self.ctx, i64::from(OFF_NO_VIEW - view_off as i32));
                let q = self.b.ins().select(p, p, none);
                let d = self.b.ins().load(types::I64, MemFlagsData::trusted(), q, view_off as i32 + OFF_VIEW_DATA);
                let bad = self.b.ins().icmp_imm_s(IntCC::Equal, d, 0);
                no = self.b.ins().bor(no, bad);
                arrays.push(p);
            }
        }
        let mut arrays = arrays.into_iter();
        // Too deep for native code: the VM makes this call.
        let go = self.b.create_block();
        let vm = self.b.create_block();
        self.b.set_cold_block(vm);
        self.b.ins().brif(no, vm, &[], go, &[]);
        self.to(vm);
        let pcv = self.b.ins().iconst(types::I32, i64::from(call_pc));
        self.b.ins().jump(self.deopt_blk, &[pcv.into()]);
        self.to(go);
        // (a callee that is not `call_only` reads where its callees' frames go)
        let old = callee.call_only.is_none().then(|| {
            let old = self.ctx_load(types::I64, OFF_ARENA_TOP);
            self.ctx_store(end, OFF_ARENA_TOP);
            old
        });
        if callee.call_only.is_some() {
            // (it sets up its own frame)
        } else if need <= 16 {
            let z = self.b.ins().iconst(types::I64, 0);
            for s in 0..need {
                self.b.ins().store(MemFlagsData::trusted(), z, cf, (s * 8) as i32);
            }
        } else {
            let n = self.b.ins().iconst(types::I64, need);
            self.helper_call(SYM_ZERO_SLOTS, &[types::I64, types::I64], None, &[cf, n]);
        }
        for (a, p) in args.iter().zip(&callee.params) {
            let pt = callee.slots[*p as usize];
            let v = match a {
                Arg::Val(r) => self.get(*r),
                Arg::Ref(r) => {
                    let fr = self.fr();
                    self.b.ins().iadd_imm_s(fr, i64::from(*r) * 8)
                }
                Arg::Arr { .. } => arrays.next().expect("read above"),
            };
            self.slot_store(pt, v, cf, (*p * 8) as i32);
        }
        let entry = self.b.ins().iconst(types::I32, i64::from(ENTRY_CALL));
        let ctx = self.ctx;
        let target = self.fref(func);
        let c = self.b.ins().call(target, &[ctx, cf, entry]);
        let st = self.b.inst_results(c)[0];
        let bad = self.b.create_block();
        let ok = self.b.create_block();
        self.b.set_cold_block(bad);
        self.b.ins().brif(st, bad, &[], ok, &[]);
        self.to(bad);
        let fid = self.b.ins().iconst(types::I32, i64::from(func));
        let rpc = self.b.ins().iconst(types::I32, i64::from(call_pc));
        let dv = self.b.ins().iconst(types::I32, i64::from(dst.unwrap_or(NO_DST)));
        self.helper_call(
            SYM_CHAIN_PUSH,
            &[types::I64, types::I32, types::I64, types::I32, types::I32],
            None,
            &[ctx, fid, cf, rpc, dv],
        );
        self.b.ins().jump(self.exit_blk, &[st.into()]);
        self.to(ok);
        if let (Some(d), Some(r)) = (dst, callee.ret) {
            let t = callee.slots[r as usize];
            let v = self.b.ins().load(clif_ty(t), MemFlagsData::trusted(), cf, (r * 8) as i32);
            self.set(d, v);
        }
        for &(cs, r) in back {
            let t = callee.slots[cs as usize];
            let v = self.b.ins().load(clif_ty(t), MemFlagsData::trusted(), cf, (cs * 8) as i32);
            self.set(r, v);
        }
        if let Some(old) = old {
            self.ctx_store(old, OFF_ARENA_TOP);
        }
    }
}

/// Which slots go to the frame at every write (`Gen::set`). Every frame slot does,
/// except a temporary (see `Func::temps_from`) that only its own block reads,
/// after writing it, with nothing in between that can leave to the VM in the
/// middle of the statement: a call (deopt at the call), a `VmOp`. Exits at
/// statement starts and errors (which resume at a statement start) cannot see
/// such a slot. Constants (`Const` into a frame slot) are always
/// written: the VM reads them anywhere.
fn store_through(f: &Func, nf: usize) -> Vec<bool> {
    let mut thru: Vec<bool> = Vec::from_fn(f.slots.len(), |r| r < nf);
    let Some(from) = f.temps_from else { return thru };
    let from = from as usize;
    let temp = |r: Reg| (from..nf).contains(&(r as usize));
    let mut local = vec![true; nf];
    let mut fresh: HashSet<Reg> = HashSet::new();
    let mut uses: Vec<Reg> = Vec::new();
    for blk in &f.blocks {
        fresh.clear();
        for i in &blk.insts {
            uses.clear();
            let mut defs: Vec<Reg> = Vec::new();
            let mut barrier = false;
            match i {
                Inst::At { .. } | Inst::Known { .. } => {}
                Inst::SLen { dst, .. } => defs.push(*dst),
                Inst::SByte { dst, idx, .. } => {
                    uses.push(*idx);
                    defs.push(*dst);
                }
                Inst::Trap { cond, .. } => uses.push(*cond),
                Inst::Const { dst, .. } => {
                    if temp(*dst) {
                        local[*dst as usize] = false;
                    }
                }
                Inst::Bitcast { dst, src }
                | Inst::Mov { dst, src }
                | Inst::Conv { dst, src }
                | Inst::Neg { dst, src }
                | Inst::Not { dst, src }
                | Inst::Math { dst, src, .. } => {
                    uses.push(*src);
                    defs.push(*dst);
                }
                Inst::Bin { dst, a, b, .. } | Inst::Cmp { dst, a, b, .. } => {
                    uses.extend([*a, *b]);
                    defs.push(*dst);
                }
                Inst::Select { dst, cond, a, b } => {
                    uses.extend([*cond, *a, *b]);
                    defs.push(*dst);
                }
                Inst::GLoad { dst, .. } => defs.push(*dst),
                Inst::GStore { src, .. } => uses.push(*src),
                Inst::AddrOf { dst, slot } => {
                    uses.push(*slot);
                    defs.push(*dst);
                }
                Inst::Call { args, dst, back, .. } => {
                    // the VM makes the call again after a deopt: its arguments are read
                    // from the frame
                    for a in args {
                        if let Arg::Val(r) | Arg::Ref(r) = *a
                            && temp(r)
                        {
                            local[r as usize] = false;
                        }
                    }
                    barrier = true;
                    defs.extend(dst);
                    defs.extend(back.iter().map(|&(_, r)| r));
                }
                Inst::Host { args, dst, .. } => {
                    uses.extend(args);
                    defs.extend(dst);
                }
                Inst::VmOp { reads, writes, .. } => {
                    // `reads` are flushed before the VM runs it (`Gen::inst`)
                    uses.extend(reads);
                    barrier = true;
                    defs.extend(writes);
                }
                Inst::VAElem { load, reg, idx, idx2, .. } => {
                    uses.push(*idx);
                    uses.extend(idx2);
                    if *load {
                        defs.push(*reg);
                    } else {
                        uses.push(*reg);
                    }
                }
                Inst::MLoad { dst, ptr, .. } => {
                    uses.push(*ptr);
                    defs.push(*dst);
                }
                Inst::MStore { ptr, src, .. } => uses.extend([*ptr, *src]),
                Inst::Plot { x, y, color, args, .. } => {
                    uses.extend([*x, *y, *color]);
                    uses.extend(args);
                }
                Inst::MemAt { dst, m, o, n, .. } => {
                    uses.extend([*m, *o, *n]);
                    defs.push(*dst);
                }
                Inst::MAddr { dst, desc, idx, idx2, .. } => {
                    uses.extend([*desc, *idx]);
                    uses.extend(idx2);
                    defs.push(*dst);
                }
            }
            for &u in &uses {
                if temp(u) && !fresh.contains(&u) {
                    local[u as usize] = false;
                }
            }
            if barrier {
                fresh.clear();
            }
            for d in defs {
                if temp(d) {
                    fresh.insert(d);
                }
            }
        }
        if let Term::Br { cond: u, .. } | Term::BrNoPoll { cond: u, .. } = &blk.term
            && temp(*u)
            && !fresh.contains(u)
        {
            local[*u as usize] = false;
        }
    }
    for r in from..nf {
        if local[r] {
            thru[r] = false;
        }
    }
    thru
}

/// The slots `i` writes.
fn written(i: &Inst, w: &mut dyn FnMut(Reg)) {
    match i {
        Inst::At { .. }
        | Inst::Known { .. }
        | Inst::Trap { .. }
        | Inst::GStore { .. }
        | Inst::MStore { .. }
        | Inst::Plot { .. }
        | Inst::VAElem { load: false, .. } => {}
        Inst::SLen { dst, .. }
        | Inst::SByte { dst, .. }
        | Inst::Const { dst, .. }
        | Inst::Bitcast { dst, .. }
        | Inst::Mov { dst, .. }
        | Inst::Conv { dst, .. }
        | Inst::Neg { dst, .. }
        | Inst::Not { dst, .. }
        | Inst::Math { dst, .. }
        | Inst::Bin { dst, .. }
        | Inst::Cmp { dst, .. }
        | Inst::Select { dst, .. }
        | Inst::GLoad { dst, .. }
        | Inst::AddrOf { dst, .. }
        | Inst::MLoad { dst, .. }
        | Inst::MemAt { dst, .. }
        | Inst::MAddr { dst, .. }
        | Inst::VAElem { reg: dst, .. } => w(*dst),
        Inst::Call { dst, back, .. } => {
            dst.iter().for_each(|&d| w(d));
            back.iter().for_each(|&(_, r)| w(r));
        }
        Inst::Host { dst, .. } => dst.iter().for_each(|&d| w(d)),
        Inst::VmOp { writes, .. } => writes.iter().for_each(|&d| w(d)),
    }
}

fn wrap_imm(t: Ty, v: i64) -> i64 {
    match t {
        Ty::I16 => i64::from(v as i16),
        Ty::I32 => i64::from(v as i32),
        _ => v,
    }
}
