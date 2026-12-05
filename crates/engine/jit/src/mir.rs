//! MIR: the typed, block-structured form the JIT compiles.
//!
//! It mirrors QIR (typed registers, labels resolved to blocks) one level
//! lower: every register is an 8-byte *slot* of the frame the VM and the JIT
//! share, so leaving native code at any resume point is just "store the
//! registers back and tell the VM which pc to continue at".
//!
//! Slot encoding (shared with the VM): integers sign-extended to 64 bits,
//! SINGLE = its `f32` bits in the low 32 bits, DOUBLE = its `f64` bits,
//! STRING / array / BYREF pointer = an opaque 64-bit handle.
//!
//! Semantics (the same as the qb-exec VM):
//! * `+ - *` on integers wrap in the operand width (truncating cast);
//! * `\` and `MOD` by zero raise error 11, `/` by 0.0 raises error 11;
//! * float -> integer conversion rounds half to even exactly like
//!   `qb_runtime::round::qb_qbr_f64` and raises error 6 when the result does
//!   not fit an INTEGER/LONG target;
//! * integer -> SINGLE goes through DOUBLE (the VM holds SINGLE values at
//!   double precision until they are stored);
//! * comparisons yield -1 / 0.

/// Frame slot index.
pub type Reg = u32;
/// Block index inside a function.
pub type BlockId = u32;
/// Function index inside a module.
pub type FuncId = u32;
/// Index into the host function table of the module.
pub type HostId = u32;

/// Sentinel "entry pc" meaning a normal call (start at block 0).
pub const ENTRY_CALL: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ty {
    I16,
    I32,
    I64,
    F32,
    F64,
    /// Opaque 64-bit handle: string, array descriptor, BYREF pointer.
    Ptr,
}

impl Ty {
    pub fn is_int(self) -> bool {
        matches!(self, Ty::I16 | Ty::I32 | Ty::I64 | Ty::Ptr)
    }
    pub fn is_float(self) -> bool {
        matches!(self, Ty::F32 | Ty::F64)
    }
    /// Size of an array element of this type.
    pub fn size(self) -> u32 {
        match self {
            Ty::I16 => 2,
            Ty::I32 | Ty::F32 => 4,
            Ty::I64 | Ty::F64 | Ty::Ptr => 8,
        }
    }
}

/// Type of a value in addressable memory (TYPE fields, `STRING * n` neighbours,
/// `_MEM` blocks), read by [`Inst::MLoad`] and written by [`Inst::MStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemTy {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    F32,
    F64,
}

impl MemTy {
    pub fn is_float(self) -> bool {
        matches!(self, MemTy::F32 | MemTy::F64)
    }
    pub fn size(self) -> u32 {
        match self {
            MemTy::I8 | MemTy::U8 => 1,
            MemTy::I16 | MemTy::U16 => 2,
            MemTy::I32 | MemTy::U32 | MemTy::F32 => 4,
            MemTy::I64 | MemTy::F64 => 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Imm {
    I(i64),
    F(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    /// Float only; divisor 0 raises error 11 (`/` in the VM).
    Div,
    /// Float only; IEEE division (QIR `div`).
    FDiv,
    /// Float only.
    Pow,
    /// Integer only.
    IDiv,
    /// Integer only.
    Mod,
    And,
    Or,
    Xor,
    Eqv,
    Imp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MathOp {
    /// Same type in/out (int: wrapping).
    Abs,
    /// Result: any int type (-1/0/1).
    Sgn,
    /// INT(): floor, float in/out.
    Floor,
    /// FIX(): truncate, float in/out.
    Fix,
    /// SQR: float; negative raises error 5.
    Sqrt,
    /// F64 -> F64 rounded through f32 (store into SINGLE held as double).
    RoundF32,
    /// I64 -> I64 wrapped to 16 / 32 bits and sign-extended back.
    Wrap16,
    Wrap32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cc {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Argument of a JIT-to-JIT call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    /// Copy this slot's value into the callee parameter slot.
    Val(Reg),
    /// Pass the address of this caller slot (BYREF); the callee slot holds a pointer.
    Ref(Reg),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inst {
    /// Statement start: records line/pc for errors and polls events.
    Line { line: u32, pc: u32 },
    /// Records the pc reported by the next error (no event poll).
    At { pc: u32 },
    /// Reinterprets the bits of an I64 slot as F64 or back.
    Bitcast { dst: Reg, src: Reg },
    Const { dst: Reg, imm: Imm },
    Mov { dst: Reg, src: Reg },
    /// Conversion between the slot types of `src` and `dst`.
    Conv { dst: Reg, src: Reg },
    /// `a`, `b`, `dst` share one type.
    Bin { op: BinOp, dst: Reg, a: Reg, b: Reg },
    /// `a`, `b` share one numeric type; `dst` is an integer slot (-1/0).
    Cmp { cc: Cc, dst: Reg, a: Reg, b: Reg },
    Neg { dst: Reg, src: Reg },
    Not { dst: Reg, src: Reg },
    /// `dst = if cond != 0 { a } else { b }`; `cond` is an integer slot, `dst`, `a`
    /// and `b` share one type.
    Select { dst: Reg, cond: Reg, a: Reg, b: Reg },
    /// Module-level (SHARED) variable access; `ty` is the slot type.
    GLoad { dst: Reg, slot: u32 },
    GStore { slot: u32, src: Reg },
    /// Address of a frame slot (makes the slot memory-resident).
    AddrOf { dst: Reg, slot: Reg },
    /// Address of a global slot.
    GAddrOf { dst: Reg, slot: u32 },
    /// Load through a pointer slot; type = type of `dst`.
    LoadPtr { dst: Reg, ptr: Reg },
    /// Store through a pointer slot; type = type of `src`.
    StorePtr { ptr: Reg, src: Reg },
    /// Array element load; `arr` holds a `*mut ArrDesc`, element type = type of `dst`.
    ALoad { dst: Reg, arr: Reg, idx: Vec<Reg> },
    AStore { arr: Reg, idx: Vec<Reg>, src: Reg },
    /// Call another function of the same module. `pc` = VM pc of the call:
    /// recorded in the deopt chain when the callee leaves abnormally, and
    /// where native code leaves (DEOPT) when the call cannot be made natively
    /// (frame arena full or `Ctx::call_budget` used up). After a normal
    /// return, `back` copies callee slots into caller slots (BYREF copy-out).
    Call { func: FuncId, args: Vec<Arg>, dst: Option<Reg>, pc: u32, back: Vec<(Reg, Reg)> },
    /// Call a host (runtime) function: `extern "C" fn(*mut Ctx, args...) -> ret`.
    Host { f: HostId, args: Vec<Reg>, dst: Option<Reg> },
    /// Raise QB error `code` (ERROR n).
    Raise { code: Reg },
    /// Float -> integer: QB rounding then a truncating cast to the target width (no
    /// overflow check; QIR `cvt`). Int sources: same as `Conv`.
    ConvWrap { dst: Reg, src: Reg },
    /// Float -> integer truncating toward zero, saturating (QIR `trunc`).
    Trunc { dst: Reg, src: Reg },
    /// Unary math; types per [`MathOp`].
    Math { op: MathOp, dst: Reg, src: Reg },
    /// Let the VM execute its instruction `op` on this frame (anything the
    /// JIT does not compile natively). `reads` are flushed to the frame before,
    /// `writes` reloaded after. The VM callback returns a status; non-OK
    /// leaves native code with that status (ctx fields set by the VM).
    /// The callback must store the current frame and globals in
    /// `Ctx::frame` / `Ctx::globals` (native code reloads both).
    VmOp { op: u32, reads: Vec<Reg>, writes: Vec<Reg> },
    /// Element `idx` (or `idx, idx2` of a 2-D array) of a numeric array kept by
    /// the embedder: `p = ctx.tables[table][index]`; when `p` is non-null,
    /// `p + view_off` holds an [`crate::ctx::ArrView`] and in-bounds accesses are
    /// done inline. Everything else calls host `slow(index, idx[, idx2][, bits])`,
    /// which has the embedder's full semantics (auto-DIM, error 9). `reg` (I64
    /// for integer elements, F64 for float) is the destination (`load`) or source.
    VAElem { load: bool, reg: Reg, table: u32, index: u32, view_off: u32, elem: Ty, idx: Reg, idx2: Option<Reg>, slow: HostId },
    /// Load the `mem` value at address `ptr + off` (unaligned allowed). Integers are
    /// sign- or zero-extended into an I64 slot, floats widened into an F64 slot. A
    /// pointer that is null or has its top bit set (an array descriptor reference,
    /// never a real address) raises error 5, like the VM.
    MLoad { dst: Reg, ptr: Reg, off: u32, mem: MemTy },
    /// Store to address `ptr + off`: the low bytes of an I64 slot, or an F64 slot
    /// (rounded to single precision for F32). Pointer check as [`Inst::MLoad`].
    MStore { ptr: Reg, off: u32, mem: MemTy, src: Reg },
    /// Address of element `idx` (or `idx, idx2`) of the array in addressable
    /// memory whose descriptor reference is in `desc`. Computed inline from
    /// `ctx.mviews` when the array has a view of that many dimensions and the
    /// subscripts are in range; anything else calls host `slow(desc, idx[, idx2])`
    /// (implicit DIM, error 9). `dst` is an I64 slot.
    MAddr { dst: Reg, desc: Reg, idx: Reg, idx2: Option<Reg>, slow: HostId },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    /// Jump; an edge back to a resumable block (index <= current, `pc` set)
    /// is an event safe point.
    Jmp(BlockId),
    /// Conditional jump; back-edges are event safe points like `Jmp`.
    Br { cond: Reg, then: BlockId, els: BlockId },
    /// Jump that is never an event safe point.
    Goto(BlockId),
    /// Conditional jump that is never an event safe point.
    BrNoPoll { cond: Reg, then: BlockId, els: BlockId },
    /// Leave the function normally (END SUB / END FUNCTION / EXIT SUB).
    Ret,
    /// `GOSUB target`; `ret` continues after RETURN. `ret_pc` = VM pc of `ret`
    /// (what goes on the shared GOSUB stack). Stack full: deopt at `ret_pc - 1`
    /// (the GOSUB itself), so the VM makes it.
    Gosub { target: BlockId, ret: BlockId, ret_pc: u32 },
    /// `RETURN`; `pc` = VM pc of the RETURN (deopt point if the return pc is unknown).
    Return { pc: u32 },
    /// END / SYSTEM.
    End,
    /// Leave native code: the VM continues at `pc` (status DEOPT).
    Exit { pc: u32 },
    /// Continue at the block whose case value equals `val` (an integer
    /// slot); any other value leaves native code with the VM continuing at
    /// pc `val` (status DEOPT). Never polls events.
    Dispatch { val: Reg, cases: Vec<(u32, BlockId)> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// VM pc of the block start, if the VM can resume here (OSR entry / exit target).
    pub pc: Option<u32>,
    pub insts: Vec<Inst>,
    pub term: Term,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Func {
    pub name: String,
    /// Type of every frame slot.
    pub slots: Vec<Ty>,
    /// Parameter slots, in order (filled by the caller).
    pub params: Vec<Reg>,
    /// Slot holding the FUNCTION result, copied to the caller's `dst`.
    pub ret: Option<Reg>,
    pub blocks: Vec<Block>,
    /// Slots backed by the frame memory; slots from here on are temporaries
    /// that live only in native registers (start at 0, never written back).
    /// `None` = every slot is in the frame.
    pub frame_len: Option<u32>,
    /// Frame slots from here on (below `frame_len`) are the VM's statement
    /// temporaries: the VM reads one only inside the statement that wrote it, and
    /// every `Term::Exit` hands over to the VM at a statement start. A
    /// temporary written and read inside one block, with no `Line`, `Call` or
    /// `VmOp` between, is then kept in a register only. `None` = every frame slot
    /// goes to memory at every write.
    pub temps_from: Option<u32>,
}

impl Func {
    pub fn frame_len(&self) -> usize {
        self.frame_len.map_or(self.slots.len(), |n| n as usize)
    }
}

/// Host function signature.
#[derive(Debug, Clone, PartialEq)]
pub struct HostSig {
    pub name: String,
    pub params: Vec<Ty>,
    pub ret: Option<Ty>,
    /// The function may set `Ctx::err`; checked after the call.
    pub may_error: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostFn {
    pub sig: HostSig,
    pub addr: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Module {
    pub funcs: Vec<Func>,
    pub hosts: Vec<HostFn>,
    /// Type of every global slot.
    pub globals: Vec<Ty>,
    /// VM callback for `VmOp`: `extern "C" fn(*mut Ctx, frame: *mut u64, op: u32) -> u32`.
    pub vm_op: usize,
}

/// Validation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirError(pub String);

impl Module {
    /// Checks the type rules the code generator relies on.
    pub fn validate(&self) -> Result<(), MirError> {
        for (fi, f) in self.funcs.iter().enumerate() {
            let e = |m: String| MirError(format!("{} (func {fi} {}): {m}", "mir", f.name));
            let ty = |r: Reg| f.slots.get(r as usize).copied().ok_or_else(|| e(format!("slot {r} out of range")));
            if f.blocks.is_empty() {
                return Err(e("no blocks".into()));
            }
            let nb = f.blocks.len() as u32;
            // Parameters and the result are passed in the frame: a temporary (a slot
            // past `frame_len`, which lives in a register only) cannot hold one.
            for p in &f.params {
                ty(*p)?;
                if *p as usize >= f.frame_len() {
                    return Err(e(format!("parameter slot {p} is a temporary")));
                }
            }
            if let Some(r) = f.ret {
                ty(r)?;
                if r as usize >= f.frame_len() {
                    return Err(e(format!("result slot {r} is a temporary")));
                }
            }
            for (bi, b) in f.blocks.iter().enumerate() {
                for i in &b.insts {
                    match i {
                        Inst::Line { .. } | Inst::At { .. } => {}
                        Inst::Bitcast { dst, src } => {
                            let ok = matches!((ty(*dst)?, ty(*src)?), (Ty::I64, Ty::F64) | (Ty::F64, Ty::I64));
                            if !ok {
                                return Err(e("Bitcast is I64 <-> F64".into()));
                            }
                        }
                        Inst::Const { dst, imm } => {
                            let t = ty(*dst)?;
                            if matches!(imm, Imm::F(_)) && !t.is_float() {
                                return Err(e(format!("block {bi}: float constant into int slot")));
                            }
                        }
                        Inst::Mov { dst, src } => {
                            if ty(*dst)? != ty(*src)? {
                                return Err(e(format!("block {bi}: Mov type mismatch")));
                            }
                        }
                        Inst::Conv { dst, src } => {
                            ty(*dst)?;
                            ty(*src)?;
                        }
                        Inst::Bin { op, dst, a, b } => {
                            let t = ty(*dst)?;
                            if ty(*a)? != t || ty(*b)? != t || t == Ty::Ptr {
                                return Err(e(format!("block {bi}: Bin operand types")));
                            }
                            let float_only = matches!(op, BinOp::Div | BinOp::FDiv | BinOp::Pow);
                            let int_only = !float_only && !matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul);
                            if (float_only && !t.is_float()) || (int_only && t.is_float()) {
                                return Err(e(format!("block {bi}: {op:?} on {t:?}")));
                            }
                        }
                        Inst::Cmp { dst, a, b, .. } => {
                            if ty(*a)? != ty(*b)? || !ty(*dst)?.is_int() {
                                return Err(e(format!("block {bi}: Cmp types")));
                            }
                        }
                        Inst::Neg { dst, src } | Inst::Not { dst, src } => {
                            if ty(*dst)? != ty(*src)? {
                                return Err(e(format!("block {bi}: unary types")));
                            }
                            if matches!(i, Inst::Not { .. }) && !ty(*dst)?.is_int() {
                                return Err(e(format!("block {bi}: NOT on float")));
                            }
                        }
                        Inst::Select { dst, cond, a, b } => {
                            if !ty(*cond)?.is_int() || ty(*a)? != ty(*dst)? || ty(*b)? != ty(*dst)? {
                                return Err(e(format!("block {bi}: Select types")));
                            }
                        }
                        Inst::GLoad { dst, slot } => {
                            let g = self.globals.get(*slot as usize).ok_or_else(|| e("global out of range".into()))?;
                            if *g != ty(*dst)? {
                                return Err(e(format!("block {bi}: GLoad type")));
                            }
                        }
                        Inst::GStore { slot, src } => {
                            let g = self.globals.get(*slot as usize).ok_or_else(|| e("global out of range".into()))?;
                            if *g != ty(*src)? {
                                return Err(e(format!("block {bi}: GStore type")));
                            }
                        }
                        Inst::AddrOf { dst, slot } => {
                            ty(*slot)?;
                            if ty(*dst)? != Ty::Ptr {
                                return Err(e("AddrOf dst must be Ptr".into()));
                            }
                        }
                        Inst::GAddrOf { dst, slot } => {
                            if *slot as usize >= self.globals.len() || ty(*dst)? != Ty::Ptr {
                                return Err(e("GAddrOf".into()));
                            }
                        }
                        Inst::LoadPtr { dst, ptr } | Inst::StorePtr { ptr, src: dst } => {
                            ty(*dst)?;
                            if ty(*ptr)? != Ty::Ptr {
                                return Err(e("pointer slot must be Ptr".into()));
                            }
                        }
                        Inst::ALoad { dst: v, arr, idx } | Inst::AStore { arr, idx, src: v } => {
                            ty(*v)?;
                            if ty(*arr)? != Ty::Ptr || idx.is_empty() || idx.len() > crate::ctx::MAX_DIMS {
                                return Err(e("array access".into()));
                            }
                            for r in idx {
                                if !ty(*r)?.is_int() {
                                    return Err(e("array index must be integer".into()));
                                }
                            }
                        }
                        Inst::Call { func, args, dst, back, .. } => {
                            let callee = self.funcs.get(*func as usize).ok_or_else(|| e("call target".into()))?;
                            for (cs, r) in back {
                                if callee.slots.get(*cs as usize) != Some(&ty(*r)?) {
                                    return Err(e("call copy-back types".into()));
                                }
                            }
                            if callee.params.len() != args.len() {
                                return Err(e(format!("call {}: arity", callee.name)));
                            }
                            for (a, p) in args.iter().zip(&callee.params) {
                                // the callee may not be validated yet: its slots are looked up, not indexed
                                let pt = *callee.slots.get(*p as usize).ok_or_else(|| e(format!("call {}: param slot", callee.name)))?;
                                match a {
                                    Arg::Val(r) if ty(*r)? != pt => return Err(e("call arg type".into())),
                                    Arg::Ref(r) => {
                                        ty(*r)?;
                                        if pt != Ty::Ptr {
                                            return Err(e("BYREF param must be Ptr".into()));
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            match (dst, callee.ret) {
                                (Some(d), Some(r)) if Some(&ty(*d)?) != callee.slots.get(r as usize) => {
                                    return Err(e("call result type".into()))
                                }
                                (Some(_), None) => return Err(e("call result of a SUB".into())),
                                _ => {}
                            }
                        }
                        Inst::Host { f: h, args, dst } => {
                            let hf = self.hosts.get(*h as usize).ok_or_else(|| e("host id".into()))?;
                            if hf.sig.params.len() != args.len() {
                                return Err(e(format!("host {}: arity", hf.sig.name)));
                            }
                            for (a, t) in args.iter().zip(&hf.sig.params) {
                                if ty(*a)? != *t {
                                    return Err(e(format!("host {}: arg type", hf.sig.name)));
                                }
                            }
                            match (dst, hf.sig.ret) {
                                (Some(d), Some(t)) if ty(*d)? != t => return Err(e("host ret type".into())),
                                (Some(_), None) => return Err(e("host has no result".into())),
                                _ => {}
                            }
                        }
                        Inst::ConvWrap { dst, src } | Inst::Trunc { dst, src } => {
                            ty(*dst)?;
                            ty(*src)?;
                            if matches!(i, Inst::Trunc { .. }) && !(ty(*src)?.is_float() && ty(*dst)? != Ty::Ptr && !ty(*dst)?.is_float()) {
                                return Err(e("Trunc is float -> int".into()));
                            }
                        }
                        Inst::Math { op, dst, src } => {
                            let (d, s) = (ty(*dst)?, ty(*src)?);
                            let ok = match op {
                                MathOp::Abs => d == s && d != Ty::Ptr,
                                MathOp::Sgn => d.is_int() && d != Ty::Ptr && s != Ty::Ptr,
                                MathOp::Floor | MathOp::Fix | MathOp::Sqrt => d == s && d.is_float(),
                                MathOp::RoundF32 => d == Ty::F64 && s == Ty::F64,
                                MathOp::Wrap16 | MathOp::Wrap32 => d == Ty::I64 && s == Ty::I64,
                            };
                            if !ok {
                                return Err(e(format!("block {bi}: Math {op:?} types")));
                            }
                        }
                        Inst::VmOp { reads, writes, .. } => {
                            if self.vm_op == 0 {
                                return Err(e("VmOp without a VM callback".into()));
                            }
                            for r in reads.iter().chain(writes) {
                                ty(*r)?;
                            }
                        }
                        Inst::VAElem { load, reg, table, elem, idx, idx2, slow, .. } => {
                            let rt = ty(*reg)?;
                            let ok_reg = if elem.is_float() { rt == Ty::F64 } else { rt == Ty::I64 };
                            let hf = self.hosts.get(*slow as usize).ok_or_else(|| e("VAElem slow host".into()))?;
                            let n_args = 2 + usize::from(idx2.is_some()) + usize::from(!*load);
                            let ok_slow = hf.sig.params.len() == n_args
                                && hf.sig.params.iter().all(|t| *t == Ty::I64)
                                && hf.sig.ret == load.then_some(Ty::I64);
                            let ok_idx2 = match idx2 {
                                Some(j) => ty(*j)?.is_int(),
                                None => true,
                            };
                            if !ok_reg || *elem == Ty::Ptr || *table > 1 || !ok_slow || !ty(*idx)?.is_int() || !ok_idx2 {
                                return Err(e(format!("block {bi}: VAElem")));
                            }
                        }
                        Inst::MLoad { dst: v, ptr, mem, .. } | Inst::MStore { ptr, mem, src: v, .. } => {
                            let want = if mem.is_float() { Ty::F64 } else { Ty::I64 };
                            if ty(*v)? != want || !matches!(ty(*ptr)?, Ty::I64 | Ty::Ptr) {
                                return Err(e(format!("block {bi}: memory access types")));
                            }
                        }
                        Inst::MAddr { dst, desc, idx, idx2, slow } => {
                            let hf = self.hosts.get(*slow as usize).ok_or_else(|| e("MAddr slow host".into()))?;
                            let n = 2 + usize::from(idx2.is_some());
                            let ok_slow =
                                hf.sig.params.len() == n && hf.sig.params.iter().all(|t| *t == Ty::I64) && hf.sig.ret == Some(Ty::I64);
                            let mut ok = ok_slow && ty(*dst)? == Ty::I64 && ty(*desc)?.is_int() && ty(*idx)?.is_int();
                            if let Some(j) = idx2 {
                                ok &= ty(*j)?.is_int();
                            }
                            if !ok {
                                return Err(e(format!("block {bi}: MAddr")));
                            }
                        }
                        Inst::Raise { code } => {
                            if !ty(*code)?.is_int() {
                                return Err(e("Raise code must be int".into()));
                            }
                        }
                    }
                }
                let chk = |t: BlockId| if t < nb { Ok(()) } else { Err(e(format!("block {bi}: bad target {t}"))) };
                match &b.term {
                    Term::Jmp(t) | Term::Goto(t) => chk(*t)?,
                    Term::BrNoPoll { cond, then, els } => {
                        if !ty(*cond)?.is_int() {
                            return Err(e("branch on float".into()));
                        }
                        chk(*then)?;
                        chk(*els)?;
                    }
                    Term::Br { cond, then, els } => {
                        if !ty(*cond)?.is_int() {
                            return Err(e("branch on float".into()));
                        }
                        chk(*then)?;
                        chk(*els)?;
                    }
                    Term::Gosub { target, ret, .. } => {
                        chk(*target)?;
                        chk(*ret)?;
                    }
                    Term::Ret | Term::Return { .. } | Term::End | Term::Exit { .. } => {}
                    Term::Dispatch { val, cases } => {
                        if !ty(*val)?.is_int() {
                            return Err(e("Dispatch on float".into()));
                        }
                        let mut seen = std::collections::HashSet::new();
                        for (v, t) in cases {
                            chk(*t)?;
                            if !seen.insert(*v) {
                                return Err(e(format!("block {bi}: duplicate Dispatch case {v}")));
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
