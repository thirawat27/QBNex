//! Callbacks: C function pointers that library code calls and that run Rust
//! code (the runner turns `_OFFSET(SubName)` into one of these).
//!
//! The trampolines are assembled into the crate, not generated at run time:
//! [`CALLBACK_SLOTS`] small entry points (`qb_ffi_cb_slots` + `k * SLOT`) that
//! each load their number and jump to one common handler. The handler saves
//! every argument register (8 integer, 8 vector registers in full) and the
//! address of the caller's stack arguments in a [`CbFrame`], and calls
//! [`dispatch`], which reads the arguments with the ABI rules of `abi.rs`
//! (the callee's side of the same placement the call thunk uses), runs the
//! registered [`CallbackFn`] and puts its result into the return registers
//! (`st(0)` for an x87 `long double` on SysV x86-64). So the same code works
//! in the VM, under the JIT and in native executables, needs no writable and
//! executable memory (macOS hardened runtime), and costs nothing at start-up.

use crate::abi::{self, Mty};
use crate::{Signature, Ty, Value};
use std::ffi::c_void;
use std::fmt;
use std::sync::{Arc, Mutex};

/// How many different callbacks can exist at the same time.
pub const CALLBACK_SLOTS: usize = 1024;

/// Code run by a callback: `data` as given to [`make_callback`], the
/// arguments decoded with the callback's signature. The result is converted
/// to the signature's return type (`Value::Void` gives 0).
pub type CallbackFn = fn(data: usize, args: &[Value]) -> Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallbackError {
    /// All [`CALLBACK_SLOTS`] slots are in use.
    Full,
    /// A callback cannot have a `...` parameter list.
    Variadic,
    /// `Ty::Void` used as a parameter type.
    VoidArgument(usize),
    /// No trampolines for this processor (only x86-64 and AArch64 have them).
    Unsupported,
}

impl fmt::Display for CallbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallbackError::Full => write!(f, "more than {CALLBACK_SLOTS} callbacks"),
            CallbackError::Variadic => write!(f, "a callback cannot take a variable number of arguments"),
            CallbackError::VoidArgument(i) => write!(f, "argument {} has no type", i + 1),
            CallbackError::Unsupported => write!(f, "callbacks are not supported on this processor"),
        }
    }
}

impl std::error::Error for CallbackError {}

struct Entry {
    sig: Signature,
    tys: Vec<Mty>,
    f: CallbackFn,
    data: usize,
}

static TABLE: Mutex<Vec<Option<Arc<Entry>>>> = Mutex::new(Vec::new());

/// Distance between two slots.
#[cfg(target_arch = "x86_64")]
const SLOT: usize = 16;
#[cfg(not(target_arch = "x86_64"))]
const SLOT: usize = 8;

fn slots_base() -> Option<usize> {
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        unsafe extern "C" {
            fn qb_ffi_cb_slots();
        }
        Some(qb_ffi_cb_slots as *const () as usize)
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    None
}

/// A C function pointer with signature `sig` that calls `f(data, args)`.
/// It stays valid until [`free_callback`].
///
/// # Errors
/// [`CallbackError`]: no free slot, a variadic or `Void` parameter, or a
/// processor without trampolines.
pub fn make_callback(sig: Signature, f: CallbackFn, data: usize) -> Result<*const c_void, CallbackError> {
    let base = slots_base().ok_or(CallbackError::Unsupported)?;
    if sig.variadic_from.is_some() {
        return Err(CallbackError::Variadic);
    }
    if let Some(i) = sig.args.iter().position(|&t| t == Ty::Void) {
        return Err(CallbackError::VoidArgument(i));
    }
    let tys = sig.args.iter().map(|&t| abi::mty(abi::NATIVE, t)).collect();
    let mut t = TABLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if t.is_empty() {
        t.resize_with(CALLBACK_SLOTS, || None);
    }
    let k = t.iter().position(Option::is_none).ok_or(CallbackError::Full)?;
    t[k] = Some(Arc::new(Entry { sig, tys, f, data }));
    Ok((base + k * SLOT) as *const c_void)
}

/// Frees a callback made by [`make_callback`] (other pointers are ignored).
/// Library code must not call it any more.
pub fn free_callback(p: *const c_void) {
    let Some(base) = slots_base() else { return };
    let off = (p as usize).wrapping_sub(base);
    if off % SLOT != 0 || off / SLOT >= CALLBACK_SLOTS {
        return;
    }
    let mut t = TABLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(e) = t.get_mut(off / SLOT) {
        *e = None;
    }
}

/// What the common handler saves (see the assembly below for the offsets).
#[repr(C)]
pub(crate) struct CbFrame {
    gpr: [u64; 8],    // 0
    stack: *const u8, // 64: first stack argument of the caller
    ret_gpr: u64,     // 72
    /// SysV x86-64: `ret_fpr` holds an x87 value to load into st(0)
    ret_x87: u64, // 80
    _pad: u64,        // 88
    fpr: [u128; 8],   // 96
    ret_fpr: u128,    // 224
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    // the four blocks of 256 slots `all_slots!` lays out
    assert!(CALLBACK_SLOTS == 4 * 256);
    assert!(core::mem::offset_of!(CbFrame, stack) == 64);
    assert!(core::mem::offset_of!(CbFrame, ret_gpr) == 72);
    assert!(core::mem::offset_of!(CbFrame, ret_x87) == 80);
    assert!(core::mem::offset_of!(CbFrame, fpr) == 96);
    assert!(core::mem::offset_of!(CbFrame, ret_fpr) == 224);
    assert!(core::mem::size_of::<CbFrame>() == 240);
};

/// Runs callback `slot` on the arguments saved in `frame` and stores its result there.
#[allow(dead_code)]
extern "C" fn dispatch(slot: usize, frame: *mut CbFrame) {
    // SAFETY: the common handler passes its own frame on the stack.
    let frame = unsafe { &mut *frame };
    frame.ret_gpr = 0;
    frame.ret_fpr = 0;
    frame.ret_x87 = 0;
    // a poisoned table is still consistent (every change is one assignment), as in
    // `make_callback` and `free_callback`
    let entry = TABLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(slot).cloned().flatten();
    let Some(e) = entry else { return };
    let stack = frame.stack;
    let read = |off: usize, size: usize| {
        let mut b = [0u8; 16];
        // SAFETY: the caller placed the arguments of this signature there.
        unsafe { core::ptr::copy_nonoverlapping(stack.add(off), b.as_mut_ptr(), size.min(16)) };
        u128::from_le_bytes(b)
    };
    let imgs = abi::read_args(abi::NATIVE, &e.tys, &frame.gpr, &frame.fpr, &read);
    let args: Vec<Value> = e.sig.args.iter().zip(&e.tys).zip(imgs).map(|((&t, &m), b)| crate::decode(t, m, b)).collect();
    // No unwinding here: the workspace builds with `panic = "abort"`, and a panic
    // leaving an `extern "C"` function aborts anyway, so it never reaches the
    // library's frames. A `CallbackFn` reports failure through its result.
    let r = (e.f)(e.data, &args);
    let ret = e.sig.ret;
    if ret == Ty::Void {
        return;
    }
    let m = abi::mty(abi::NATIVE, ret);
    let r = if r == Value::Void { Value::I(0) } else { r };
    let bits = crate::encode(ret, m, r, 0).unwrap_or(0);
    if ret.is_float() {
        frame.ret_fpr = bits;
        frame.ret_x87 = u64::from(m == Mty::X87);
    } else {
        frame.ret_gpr = bits as u64;
    }
}

#[cfg(all(any(target_arch = "x86_64", target_arch = "aarch64"), target_vendor = "apple"))]
macro_rules! slots_name {
    () => {
        "_qb_ffi_cb_slots"
    };
}
#[cfg(all(any(target_arch = "x86_64", target_arch = "aarch64"), not(target_vendor = "apple")))]
macro_rules! slots_name {
    () => {
        "qb_ffi_cb_slots"
    };
}

/// x86-64 slots `hi * 256 + k`: `mov eax, <slot>` / `jmp` to the common handler,
/// 16 bytes apart (EAX is free at entry: not an argument register of a
/// fixed-argument call).
#[cfg(target_arch = "x86_64")]
macro_rules! cb_slots {
    ($hi:literal; $($k:literal)*) => {
        concat!($(".balign 16\n", "mov eax, ", stringify!($hi), "*256+", stringify!($k), "\n", "jmp 3f\n",)*)
    };
}

/// AArch64 slots `hi * 256 + k`: `mov x16, #<slot>` / `b` to the common handler,
/// 8 bytes apart (X16 is the intra-procedure-call scratch register).
#[cfg(target_arch = "aarch64")]
macro_rules! cb_slots {
    ($hi:literal; $($k:literal)*) => {
        concat!($(".balign 8\n", "mov x16, #(", stringify!($hi), "*256+", stringify!($k), ")\n", "b 3f\n",)*)
    };
}

/// The `CALLBACK_SLOTS` slots: four blocks of 256 (the slot number is an
/// assembler expression, so no number needs a leading zero).
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
macro_rules! all_slots {
    () => {
        concat!(
            cb_slots!(0; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120 121 122 123 124 125 126 127 128 129 130 131 132 133 134 135 136 137 138 139 140 141 142 143 144 145 146 147 148 149 150 151 152 153 154 155 156 157 158 159 160 161 162 163 164 165 166 167 168 169 170 171 172 173 174 175 176 177 178 179 180 181 182 183 184 185 186 187 188 189 190 191 192 193 194 195 196 197 198 199 200 201 202 203 204 205 206 207 208 209 210 211 212 213 214 215 216 217 218 219 220 221 222 223 224 225 226 227 228 229 230 231 232 233 234 235 236 237 238 239 240 241 242 243 244 245 246 247 248 249 250 251 252 253 254 255),
            cb_slots!(1; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120 121 122 123 124 125 126 127 128 129 130 131 132 133 134 135 136 137 138 139 140 141 142 143 144 145 146 147 148 149 150 151 152 153 154 155 156 157 158 159 160 161 162 163 164 165 166 167 168 169 170 171 172 173 174 175 176 177 178 179 180 181 182 183 184 185 186 187 188 189 190 191 192 193 194 195 196 197 198 199 200 201 202 203 204 205 206 207 208 209 210 211 212 213 214 215 216 217 218 219 220 221 222 223 224 225 226 227 228 229 230 231 232 233 234 235 236 237 238 239 240 241 242 243 244 245 246 247 248 249 250 251 252 253 254 255),
            cb_slots!(2; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120 121 122 123 124 125 126 127 128 129 130 131 132 133 134 135 136 137 138 139 140 141 142 143 144 145 146 147 148 149 150 151 152 153 154 155 156 157 158 159 160 161 162 163 164 165 166 167 168 169 170 171 172 173 174 175 176 177 178 179 180 181 182 183 184 185 186 187 188 189 190 191 192 193 194 195 196 197 198 199 200 201 202 203 204 205 206 207 208 209 210 211 212 213 214 215 216 217 218 219 220 221 222 223 224 225 226 227 228 229 230 231 232 233 234 235 236 237 238 239 240 241 242 243 244 245 246 247 248 249 250 251 252 253 254 255),
            cb_slots!(3; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120 121 122 123 124 125 126 127 128 129 130 131 132 133 134 135 136 137 138 139 140 141 142 143 144 145 146 147 148 149 150 151 152 153 154 155 156 157 158 159 160 161 162 163 164 165 166 167 168 169 170 171 172 173 174 175 176 177 178 179 180 181 182 183 184 185 186 187 188 189 190 191 192 193 194 195 196 197 198 199 200 201 202 203 204 205 206 207 208 209 210 211 212 213 214 215 216 217 218 219 220 221 222 223 224 225 226 227 228 229 230 231 232 233 234 235 236 237 238 239 240 241 242 243 244 245 246 247 248 249 250 251 252 253 254 255),
        )
    };
}


// Win64: register arguments RCX RDX R8 R9 / XMM0-3, stack arguments after the
// return address and 32 bytes of shadow space.
#[cfg(all(target_arch = "x86_64", windows))]
core::arch::global_asm!(
    concat!(".globl ", slots_name!()),
    ".balign 16",
    concat!(slots_name!(), ":"),
    all_slots!(),
    "3:",
    "push rbp",
    "mov rbp, rsp",
    "sub rsp, 272",
    "mov [rsp + 32], rcx",
    "mov [rsp + 40], rdx",
    "mov [rsp + 48], r8",
    "mov [rsp + 56], r9",
    "movq qword ptr [rsp + 128], xmm0",
    "movq qword ptr [rsp + 144], xmm1",
    "movq qword ptr [rsp + 160], xmm2",
    "movq qword ptr [rsp + 176], xmm3",
    "lea rcx, [rbp + 48]",
    "mov [rsp + 96], rcx",
    "mov ecx, eax",
    "lea rdx, [rsp + 32]",
    "call {d}",
    "mov rax, [rsp + 104]",
    "movq xmm0, qword ptr [rsp + 256]",
    "mov rsp, rbp",
    "pop rbp",
    "ret",
    d = sym dispatch,
);

// SysV x86-64: RDI RSI RDX RCX R8 R9 / XMM0-7, stack arguments after the return address.
#[cfg(all(target_arch = "x86_64", not(windows)))]
core::arch::global_asm!(
    concat!(".globl ", slots_name!()),
    ".balign 16",
    concat!(slots_name!(), ":"),
    all_slots!(),
    "3:",
    "push rbp",
    "mov rbp, rsp",
    "sub rsp, 240",
    "mov [rsp], rdi",
    "mov [rsp + 8], rsi",
    "mov [rsp + 16], rdx",
    "mov [rsp + 24], rcx",
    "mov [rsp + 32], r8",
    "mov [rsp + 40], r9",
    "movq qword ptr [rsp + 96], xmm0",
    "movq qword ptr [rsp + 112], xmm1",
    "movq qword ptr [rsp + 128], xmm2",
    "movq qword ptr [rsp + 144], xmm3",
    "movq qword ptr [rsp + 160], xmm4",
    "movq qword ptr [rsp + 176], xmm5",
    "movq qword ptr [rsp + 192], xmm6",
    "movq qword ptr [rsp + 208], xmm7",
    "lea rcx, [rbp + 16]",
    "mov [rsp + 64], rcx",
    "mov edi, eax",
    "mov rsi, rsp",
    "call {d}",
    "mov rax, [rsp + 72]",
    "movq xmm0, qword ptr [rsp + 224]",
    "cmp qword ptr [rsp + 80], 0",
    "je 4f",
    "fld tbyte ptr [rsp + 224]",
    "4:",
    "mov rsp, rbp",
    "pop rbp",
    "ret",
    d = sym dispatch,
);

// AAPCS64: X0-X7 / Q0-Q7, stack arguments at the caller's SP.
#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(
    concat!(".globl ", slots_name!()),
    ".balign 16",
    concat!(slots_name!(), ":"),
    all_slots!(),
    "3:",
    "stp x29, x30, [sp, #-16]!",
    "mov x29, sp",
    "sub sp, sp, #240",
    "stp x0, x1, [sp, #0]",
    "stp x2, x3, [sp, #16]",
    "stp x4, x5, [sp, #32]",
    "stp x6, x7, [sp, #48]",
    "add x9, x29, #16",
    "str x9, [sp, #64]",
    "stp q0, q1, [sp, #96]",
    "stp q2, q3, [sp, #128]",
    "stp q4, q5, [sp, #160]",
    "stp q6, q7, [sp, #192]",
    "mov x0, x16",
    "mov x1, sp",
    "bl {d}",
    "ldr x0, [sp, #72]",
    "ldr q0, [sp, #224]",
    "mov sp, x29",
    "ldp x29, x30, [sp], #16",
    "ret",
    d = sym dispatch,
);

#[cfg(all(test, any(target_arch = "x86_64", target_arch = "aarch64")))]
mod tests {
    use super::*;

    fn plus(data: usize, args: &[Value]) -> Value {
        match args {
            [Value::I(v)] => Value::I(v + data as i64),
            _ => Value::Void,
        }
    }

    /// Every block of slots dispatches to its own number, up to the last one
    /// (the numbers are assembler expressions `hi * 256 + k`).
    #[test]
    fn high_slots_dispatch_to_their_own_entry() {
        let base = slots_base().unwrap();
        let sig = Signature::new(vec![Ty::I64], Ty::I64);
        let tys: Vec<Mty> = sig.args.iter().map(|&t| abi::mty(abi::NATIVE, t)).collect();
        for k in [255, 256, 300, 513, 800, CALLBACK_SLOTS - 1] {
            {
                let mut t = TABLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if t.is_empty() {
                    t.resize_with(CALLBACK_SLOTS, || None);
                }
                // (slots this high are free: the other tests use a handful)
                assert!(t[k].is_none(), "slot {k} in use");
                t[k] = Some(Arc::new(Entry { sig: sig.clone(), tys: tys.clone(), f: plus, data: k }));
            }
            // SAFETY: slot `k` takes one 64-bit integer and returns one (`sig`).
            let f: extern "C" fn(i64) -> i64 = unsafe { core::mem::transmute(base + k * SLOT) };
            assert_eq!(f(1000), 1000 + k as i64, "slot {k}");
            free_callback((base + k * SLOT) as *const c_void);
        }
    }
}
