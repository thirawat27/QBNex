//! Argument classification and the call thunks.
//!
//! Every ABI uses one [`Frame`]: up to 8 integer and 8 vector registers, a block
//! of stack words, and the function pointer. The thunk (assembly below) copies
//! the stack words to an aligned outgoing area, loads the registers, calls,
//! and stores the integer and float return registers back into the frame.
//!
//! | ABI | integer regs | float regs | stack |
//! | --- | --- | --- | --- |
//! | Win64 | RCX RDX R8 R9 by position | XMM0-3 by position (also copied to the integer register, for `...`) | 8-byte slots after 32 bytes of shadow space |
//! | SysV x86-64 | RDI RSI RDX RCX R8 R9 | XMM0-7 (AL = count) | 8-byte slots; `long double` in a 16-byte aligned slot |
//! | AAPCS64 | X0-X7 | V0-V7 (S, D, or Q for `long double`) | 8-byte slots (16 for `long double`); Apple: packed by size and every variadic argument on the stack; Windows: variadic floats in X registers |
//!
//! `long double` (`_FLOAT`, [`Ty::F80`]) differs per ABI ([`mty`]): the x87
//! 80-bit format on SysV x86-64 (always in memory, returned in `st(0)`), IEEE
//! quad precision on AArch64 Linux (a Q register), and plain `double` on
//! Windows (MSVC) and on Apple AArch64.

use crate::Ty;
use qb_float80::F80;
use std::ffi::c_void;

#[repr(C)]
pub(crate) struct Frame {
    func: usize,       // 0
    gpr: [u64; 8],     // 8
    stack: *const u64, // 72
    nstack: usize,     // 80
    nfpr: u64,         // 88
    ret_gpr: u64,      // 96
    ret_gpr2: u64,     // 104
    /// SysV x86-64: the result is a `long double` in `st(0)`, stored at `ret_fpr`
    ret_x87: u64, // 112
    _pad: u64,         // 120
    fpr: [u128; 8],    // 128
    ret_fpr: u128,     // 256
}

// the offsets the thunks use (only 64-bit targets have thunks)
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(core::mem::offset_of!(Frame, stack) == 72);
    assert!(core::mem::offset_of!(Frame, ret_gpr) == 96);
    assert!(core::mem::offset_of!(Frame, ret_x87) == 112);
    assert!(core::mem::offset_of!(Frame, fpr) == 128);
    assert!(core::mem::offset_of!(Frame, ret_fpr) == 256);
};

/// Register/stack layout of one call, before it runs.
#[cfg(test)]
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Layout {
    pub gpr: [u64; 8],
    pub fpr: [u128; 8],
    pub nfpr: u64,
    pub stack: Vec<u64>,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Abi {
    Win64,
    SysV,
    Aapcs,
    AapcsApple,
    AapcsWindows,
}

#[allow(dead_code)]
pub(crate) const NATIVE: Abi = if cfg!(all(target_arch = "x86_64", windows)) {
    Abi::Win64
} else if cfg!(target_arch = "x86_64") {
    Abi::SysV
} else if cfg!(all(target_arch = "aarch64", target_vendor = "apple")) {
    Abi::AapcsApple
} else if cfg!(all(target_arch = "aarch64", windows)) {
    Abi::AapcsWindows
} else {
    Abi::Aapcs
};

/// Machine class of a value: an integer of `n` bytes, a float, an x87
/// `long double` (SysV) or an IEEE quad `long double` (AArch64 Linux).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mty {
    Int(u8),
    F32,
    F64,
    X87,
    Quad,
}

impl Mty {
    fn is_float(self) -> bool {
        !matches!(self, Mty::Int(_))
    }
    fn size(self) -> usize {
        match self {
            Mty::Int(n) => n as usize,
            Mty::F32 => 4,
            Mty::F64 => 8,
            Mty::X87 | Mty::Quad => 16,
        }
    }
}

/// How `ty` is passed under `abi`.
pub(crate) fn mty(abi: Abi, ty: Ty) -> Mty {
    match ty {
        Ty::I8 | Ty::U8 => Mty::Int(1),
        Ty::I16 | Ty::U16 => Mty::Int(2),
        Ty::I32 | Ty::U32 => Mty::Int(4),
        Ty::F32 => Mty::F32,
        Ty::F64 => Mty::F64,
        Ty::F80 => match abi {
            Abi::SysV => Mty::X87,
            Abi::Aapcs => Mty::Quad,
            // MSVC and Apple AArch64: `long double` is `double`
            Abi::Win64 | Abi::AapcsApple | Abi::AapcsWindows => Mty::F64,
        },
        Ty::Void | Ty::I64 | Ty::U64 | Ty::Ptr => Mty::Int(8),
    }
}

/// Where one argument goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loc {
    Gpr(usize),
    Fpr(usize),
    /// Win64: the vector register and the integer register of the same position
    Both(usize),
    /// `size` bytes at byte offset `off` of the stack argument area
    Stack { off: usize, size: usize },
}

/// Places arguments of the classes `tys` for `abi`: their locations, the size
/// of the stack argument area in bytes, and the number of vector registers used.
pub(crate) fn locations(abi: Abi, tys: &[Mty], variadic_from: usize) -> (Vec<Loc>, usize, u64) {
    let mut locs = Vec::with_capacity(tys.len());
    let mut so = 0usize;
    let mut stack = |size: usize, align: usize| {
        so = (so + align - 1) & !(align - 1);
        let off = so;
        so += size;
        Loc::Stack { off, size }
    };
    let nfpr = match abi {
        Abi::Win64 => {
            for (i, &m) in tys.iter().enumerate() {
                locs.push(if i >= 4 {
                    stack(8, 8)
                } else if m.is_float() {
                    Loc::Both(i)
                } else {
                    Loc::Gpr(i)
                });
            }
            4
        }
        Abi::SysV => {
            let (mut ng, mut nf) = (0, 0);
            for &m in tys {
                locs.push(match m {
                    Mty::X87 | Mty::Quad => stack(16, 16),
                    Mty::F32 | Mty::F64 if nf < 8 => {
                        nf += 1;
                        Loc::Fpr(nf - 1)
                    }
                    Mty::Int(_) if ng < 6 => {
                        ng += 1;
                        Loc::Gpr(ng - 1)
                    }
                    _ => stack(8, 8),
                });
            }
            nf as u64
        }
        Abi::Aapcs | Abi::AapcsWindows => {
            let (mut ng, mut nf) = (0, 0);
            for (i, &m) in tys.iter().enumerate() {
                let float_in_gpr = abi == Abi::AapcsWindows && i >= variadic_from;
                locs.push(if m.is_float() && !float_in_gpr {
                    if nf < 8 {
                        nf += 1;
                        Loc::Fpr(nf - 1)
                    } else if m == Mty::Quad {
                        stack(16, 16)
                    } else {
                        stack(8, 8)
                    }
                } else if ng < 8 {
                    ng += 1;
                    Loc::Gpr(ng - 1)
                } else {
                    stack(8, 8)
                });
            }
            nf as u64
        }
        Abi::AapcsApple => {
            // Named arguments: registers, then the stack packed by natural size
            // and alignment. Variadic arguments: all on the stack, 8-byte slots.
            let (mut ng, mut nf) = (0, 0);
            for (i, &m) in tys.iter().enumerate() {
                locs.push(if i >= variadic_from {
                    stack(8, 8)
                } else if m.is_float() && nf < 8 {
                    nf += 1;
                    Loc::Fpr(nf - 1)
                } else if !m.is_float() && ng < 8 {
                    ng += 1;
                    Loc::Gpr(ng - 1)
                } else {
                    if m.is_float() {
                        nf = 8;
                    } else {
                        ng = 8;
                    }
                    stack(m.size(), m.size())
                });
            }
            nf as u64
        }
    };
    (locs, so, nfpr)
}

/// Puts the value image `v` (see [`crate::encode`]) of one argument at `loc`. The words
/// of `stack` start at zero; an argument never crosses a word unless it fills two
/// ([`locations`] aligns each one to its size).
pub(crate) fn place(loc: Loc, v: u128, gpr: &mut [u64; 8], fpr: &mut [u128; 8], stack: &mut [u64]) {
    match loc {
        Loc::Gpr(i) => gpr[i] = v as u64,
        Loc::Fpr(i) => fpr[i] = v,
        Loc::Both(i) => {
            gpr[i] = v as u64;
            fpr[i] = v;
        }
        Loc::Stack { off, size: 16 } => {
            stack[off / 8] = v as u64;
            stack[off / 8 + 1] = (v >> 64) as u64;
        }
        Loc::Stack { off, size } => {
            let bits = (v as u64) & (u64::MAX >> (64 - 8 * size));
            stack[off / 8] |= bits << (off % 8 * 8);
        }
    }
}

/// Places the arguments (class and value image, see [`crate::encode`]) for `abi`.
#[cfg(test)]
pub(crate) fn layout(abi: Abi, args: &[(Mty, u128)], variadic_from: usize) -> Layout {
    let tys: Vec<Mty> = args.iter().map(|a| a.0).collect();
    let (locs, nbytes, nfpr) = locations(abi, &tys, variadic_from);
    let mut l = Layout { nfpr, stack: vec![0; nbytes.div_ceil(8)], ..Layout::default() };
    for (&loc, &(_, v)) in locs.iter().zip(args) {
        place(loc, v, &mut l.gpr, &mut l.fpr, &mut l.stack);
    }
    l
}

/// The callee's view of [`layout`]: reads the arguments of a (non-variadic)
/// function back from the registers and the stack argument area.
pub(crate) fn read_args(abi: Abi, tys: &[Mty], gpr: &[u64; 8], fpr: &[u128; 8], stack: &dyn Fn(usize, usize) -> u128) -> Vec<u128> {
    let (locs, _, _) = locations(abi, tys, usize::MAX);
    locs.iter()
        .map(|loc| match *loc {
            Loc::Gpr(i) => u128::from(gpr[i]),
            Loc::Fpr(i) | Loc::Both(i) => fpr[i],
            Loc::Stack { off, size } => stack(off, size),
        })
        .collect()
}

/// IEEE quad precision image of an x87 value (exact).
pub(crate) fn f80_to_quad(x: F80) -> u128 {
    let sign = u128::from(x.se >> 15) << 127;
    let mut e = u128::from(x.se & 0x7FFF);
    let int_bit = x.mant >> 63 != 0;
    if e == 0 && int_bit {
        // pseudo-denormal: the value of exponent 1
        e = 1;
    } else if e != 0 && e != 0x7FFF && !int_bit {
        // unnormal: no value; the x87 unit reads it as the indefinite NaN
        return sign | (0x7FFF << 112) | (1 << 111);
    }
    sign | (e << 112) | (u128::from(x.mant & !(1 << 63)) << 49)
}

/// x87 value of an IEEE quad (rounded to nearest, ties to even).
pub(crate) fn quad_to_f80(q: u128) -> F80 {
    let sign = ((q >> 127) as u16) << 15;
    let e = ((q >> 112) & 0x7FFF) as u16;
    let frac = q & ((1u128 << 112) - 1);
    if e == 0x7FFF {
        let mut m = (frac >> 49) as u64;
        if frac != 0 && m == 0 {
            // a NaN whose payload is all in the dropped bits stays a NaN
            m = 1 << 62;
        }
        return F80 { mant: (1 << 63) | m, se: sign | 0x7FFF };
    }
    let sig = if e == 0 { frac } else { frac | (1u128 << 112) };
    let (mut m, rem, half) = ((sig >> 49) as u64, sig & ((1u128 << 49) - 1), 1u128 << 48);
    let mut e = e;
    if rem > half || (rem == half && m & 1 == 1) {
        m = m.wrapping_add(1);
        if m == 0 {
            m = 1 << 63;
            e += 1;
        }
    }
    if e == 0 && m >> 63 != 0 {
        // a subnormal rounded up to the smallest normal
        e = 1;
    }
    F80 { mant: m, se: sign | e }
}

/// Runs the call; returns the integer return register and the float/vector
/// return register (for an x87 `long double`, its 10 bytes).
///
/// # Safety
/// See [`crate::call`].
pub(crate) unsafe fn invoke(func: *const c_void, gpr: [u64; 8], fpr: [u128; 8], stack: &[u64], nfpr: u64, ret: Mty) -> (u64, u128) {
    let mut f = Frame {
        func: func as usize,
        gpr,
        stack: stack.as_ptr(),
        nstack: stack.len(),
        nfpr,
        ret_gpr: 0,
        ret_gpr2: 0,
        ret_x87: u64::from(ret == Mty::X87),
        _pad: 0,
        fpr,
        ret_fpr: 0,
    };
    // SAFETY: the frame is fully initialised; the thunk follows the platform
    // ABI; the callee contract is the caller's.
    unsafe { qb_ffi_thunk(&raw mut f) };
    let _ = (f.ret_gpr2, f._pad);
    (f.ret_gpr, f.ret_fpr)
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
unsafe extern "C" {
    fn qb_ffi_thunk(frame: *mut Frame);
}

/// No native thunk (wasm32, qb-web): nothing can be called, because no library
/// loads there (`loader::sys::open` always fails), so this is never reached.
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
unsafe fn qb_ffi_thunk(_frame: *mut Frame) {}

/// Symbol name of the thunk: Mach-O prefixes an underscore.
#[cfg(all(any(target_arch = "aarch64", target_arch = "x86_64"), target_vendor = "apple"))]
macro_rules! thunk_name {
    () => {
        "_qb_ffi_thunk"
    };
}
#[cfg(all(any(target_arch = "aarch64", all(target_arch = "x86_64", not(windows))), not(target_vendor = "apple")))]
macro_rules! thunk_name {
    () => {
        "qb_ffi_thunk"
    };
}

#[cfg(all(target_arch = "x86_64", windows))]
core::arch::global_asm!(
    ".globl qb_ffi_thunk",
    ".p2align 4",
    "qb_ffi_thunk:",
    "push rbp",
    "mov rbp, rsp",
    "push rbx",
    "push rsi",
    "push rdi",
    "push r12",
    "mov rbx, rcx",
    "and rsp, -16",
    "mov rcx, [rbx + 80]",
    "lea rax, [rcx*8 + 47]",
    "and rax, -16",
    "sub rsp, rax",
    "mov rsi, [rbx + 72]",
    "lea rdi, [rsp + 32]",
    "cld",
    "rep movsq",
    "mov rcx, [rbx + 8]",
    "mov rdx, [rbx + 16]",
    "mov r8, [rbx + 24]",
    "mov r9, [rbx + 32]",
    "movq xmm0, qword ptr [rbx + 128]",
    "movq xmm1, qword ptr [rbx + 144]",
    "movq xmm2, qword ptr [rbx + 160]",
    "movq xmm3, qword ptr [rbx + 176]",
    "call qword ptr [rbx]",
    "mov [rbx + 96], rax",
    "movq qword ptr [rbx + 256], xmm0",
    "mov [rbx + 104], rdx",
    "lea rsp, [rbp - 32]",
    "pop r12",
    "pop rdi",
    "pop rsi",
    "pop rbx",
    "pop rbp",
    "ret",
);

#[cfg(all(target_arch = "x86_64", not(windows)))]
core::arch::global_asm!(
    concat!(".globl ", thunk_name!()),
    ".p2align 4",
    concat!(thunk_name!(), ":"),
    "push rbp",
    "mov rbp, rsp",
    "push rbx",
    "push r12",
    "mov rbx, rdi",
    "and rsp, -16",
    "mov rcx, [rbx + 80]",
    "lea rax, [rcx*8 + 15]",
    "and rax, -16",
    "sub rsp, rax",
    "mov rsi, [rbx + 72]",
    "mov rdi, rsp",
    "cld",
    "rep movsq",
    "mov rdi, [rbx + 8]",
    "mov rsi, [rbx + 16]",
    "mov rdx, [rbx + 24]",
    "mov rcx, [rbx + 32]",
    "mov r8, [rbx + 40]",
    "mov r9, [rbx + 48]",
    "movq xmm0, qword ptr [rbx + 128]",
    "movq xmm1, qword ptr [rbx + 144]",
    "movq xmm2, qword ptr [rbx + 160]",
    "movq xmm3, qword ptr [rbx + 176]",
    "movq xmm4, qword ptr [rbx + 192]",
    "movq xmm5, qword ptr [rbx + 208]",
    "movq xmm6, qword ptr [rbx + 224]",
    "movq xmm7, qword ptr [rbx + 240]",
    "mov rax, [rbx + 88]",
    "call qword ptr [rbx]",
    "mov [rbx + 96], rax",
    "movq qword ptr [rbx + 256], xmm0",
    "mov [rbx + 104], rdx",
    // a `long double` result is in st(0): store (and pop) its 10 bytes
    "cmp qword ptr [rbx + 112], 0",
    "je 2f",
    "fstp tbyte ptr [rbx + 256]",
    "2:",
    "lea rsp, [rbp - 16]",
    "pop r12",
    "pop rbx",
    "pop rbp",
    "ret",
);

#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(
    concat!(".globl ", thunk_name!()),
    ".p2align 4",
    concat!(thunk_name!(), ":"),
    "stp x29, x30, [sp, #-32]!",
    "mov x29, sp",
    "str x19, [sp, #16]",
    "mov x19, x0",
    "ldr x9, [x19, #80]",
    "lsl x10, x9, #3",
    "add x10, x10, #15",
    "and x10, x10, #-16",
    "sub sp, sp, x10",
    "ldr x11, [x19, #72]",
    "mov x12, sp",
    "cbz x9, 2f",
    "1:",
    "ldr x13, [x11], #8",
    "str x13, [x12], #8",
    "subs x9, x9, #1",
    "b.ne 1b",
    "2:",
    "ldp x0, x1, [x19, #8]",
    "ldp x2, x3, [x19, #24]",
    "ldp x4, x5, [x19, #40]",
    "ldp x6, x7, [x19, #56]",
    "ldp q0, q1, [x19, #128]",
    "ldp q2, q3, [x19, #160]",
    "ldp q4, q5, [x19, #192]",
    "ldp q6, q7, [x19, #224]",
    "ldr x16, [x19]",
    "blr x16",
    "str x0, [x19, #96]",
    "str q0, [x19, #256]",
    "str x1, [x19, #104]",
    "mov sp, x29",
    "ldr x19, [sp, #16]",
    "ldp x29, x30, [sp], #32",
    "ret",
);

#[cfg(test)]
mod tests {
    use super::*;

    fn f(v: f64) -> (Mty, u128) {
        (Mty::F64, u128::from(v.to_bits()))
    }
    fn i(v: u64) -> (Mty, u128) {
        (Mty::Int(8), u128::from(v))
    }
    fn b(v: f64) -> u128 {
        u128::from(v.to_bits())
    }

    #[test]
    fn win64_assigns_by_position() {
        let l = layout(Abi::Win64, &[i(1), f(2.0), i(3), f(4.0), i(5), f(6.0)], usize::MAX);
        assert_eq!(l.gpr[..4], [1, 2f64.to_bits(), 3, 4f64.to_bits()]);
        assert_eq!(l.fpr[1], b(2.0));
        assert_eq!(l.fpr[0], 0);
        assert_eq!(l.stack, vec![5, 6f64.to_bits()]);
    }

    #[test]
    fn sysv_fills_classes_independently() {
        let args: Vec<_> = (0..8).map(i).chain((0..10).map(|k| f(k as f64))).collect();
        let l = layout(Abi::SysV, &args, usize::MAX);
        assert_eq!(l.gpr[..6], [0, 1, 2, 3, 4, 5]);
        assert_eq!(l.nfpr, 8);
        assert_eq!(l.stack, vec![6, 7, 8f64.to_bits(), 9f64.to_bits()]);
    }

    #[test]
    fn aapcs_variants() {
        let args: Vec<_> = (0..9).map(i).collect();
        assert_eq!(layout(Abi::Aapcs, &args, usize::MAX).stack, vec![8]);
        // Apple packs named stack arguments by size.
        let mut named: Vec<_> = (0..8).map(i).collect();
        named.push((Mty::Int(4), 0x1111_1111));
        named.push((Mty::Int(4), 0x2222_2222));
        assert_eq!(layout(Abi::AapcsApple, &named, usize::MAX).stack, vec![0x2222_2222_1111_1111]);
        // Apple variadics go to the stack even when registers are free.
        let v = layout(Abi::AapcsApple, &[i(1), f(2.0)], 1);
        assert_eq!((v.gpr[0], v.nfpr, v.stack.clone()), (1, 0, vec![2f64.to_bits()]));
        // Windows on ARM: variadic floats in X registers.
        let w = layout(Abi::AapcsWindows, &[i(1), f(2.0)], 1);
        assert_eq!((w.gpr[1], w.nfpr), (2f64.to_bits(), 0));
    }

    /// A variadic call (printf("%d %f %s", ...)) on every ABI.
    #[test]
    fn variadic_calls() {
        let args = [i(0xF0), i(7), f(1.5), i(0x5A)];
        // SysV: like a named call; AL (nfpr) counts the vector registers.
        let s = layout(Abi::SysV, &args, 1);
        assert_eq!((s.gpr[..3].to_vec(), s.fpr[0], s.nfpr), (vec![0xF0, 7, 0x5A], b(1.5), 1));
        // Win64: the double is in XMM2 and in R8.
        let w = layout(Abi::Win64, &args, 1);
        assert_eq!((w.gpr[..4].to_vec(), w.fpr[2]), (vec![0xF0, 7, 1.5f64.to_bits(), 0x5A], b(1.5)));
        // Apple: the format in X0, the rest on the stack in 8-byte slots.
        let a = layout(Abi::AapcsApple, &args, 1);
        assert_eq!((a.gpr[0], a.gpr[1], a.stack.clone()), (0xF0, 0, vec![7, 1.5f64.to_bits(), 0x5A]));
        // AAPCS64 (Linux): as a named call.
        let l = layout(Abi::Aapcs, &args, 1);
        assert_eq!((l.gpr[..3].to_vec(), l.fpr[0], l.stack.len()), (vec![0xF0, 7, 0x5A], b(1.5), 0));
        // Windows on ARM: the variadic double goes to X2.
        let r = layout(Abi::AapcsWindows, &args, 1);
        assert_eq!((r.gpr[..4].to_vec(), r.nfpr), (vec![0xF0, 7, 1.5f64.to_bits(), 0x5A], 0));
    }

    #[test]
    fn long_double_per_abi() {
        assert_eq!(mty(Abi::SysV, Ty::F80), Mty::X87);
        assert_eq!(mty(Abi::Aapcs, Ty::F80), Mty::Quad);
        assert_eq!(mty(Abi::Win64, Ty::F80), Mty::F64);
        assert_eq!(mty(Abi::AapcsApple, Ty::F80), Mty::F64);
        assert_eq!(mty(Abi::AapcsWindows, Ty::F80), Mty::F64);
        // SysV: memory, 16-byte aligned, after the 8-byte stack slots before it;
        // the integer and vector registers stay free for later arguments.
        let x = F80::ONE;
        let img = u128::from(x.mant) | (u128::from(x.se) << 64);
        let mut args: Vec<_> = (0..7).map(i).collect();
        args.push((Mty::X87, img));
        args.push(f(2.0));
        let l = layout(Abi::SysV, &args, usize::MAX);
        assert_eq!(l.stack, vec![6, 0, x.mant, u64::from(x.se)]);
        assert_eq!((l.fpr[0], l.nfpr), (b(2.0), 1));
        // AAPCS64: a Q register, then 16-byte aligned stack slots.
        let q = f80_to_quad(x);
        let mut args: Vec<_> = (0..8).map(|k| (Mty::Quad, f80_to_quad(F80::from_i64(k)))).collect();
        args.push(i(5));
        args.push((Mty::Quad, q));
        let l = layout(Abi::Aapcs, &args, usize::MAX);
        assert_eq!(l.fpr[3], f80_to_quad(F80::from_i64(3)));
        assert_eq!(l.gpr[0], 5);
        assert_eq!(l.stack, vec![q as u64, (q >> 64) as u64]);
    }

    #[test]
    fn quad_conversion() {
        assert_eq!(f80_to_quad(F80::ONE), 0x3FFFu128 << 112);
        assert_eq!(f80_to_quad(F80::from_i64(-3)), (1u128 << 127) | (0x4000u128 << 112) | (1u128 << 111));
        for v in [0.0, -0.0, 1.0, -2.5, 1e300, 1e-300, 5e-324, f64::INFINITY, f64::MIN_POSITIVE] {
            let x = F80::from_f64(v);
            assert_eq!(quad_to_f80(f80_to_quad(x)), x, "{v}");
        }
        for x in [F80::MAX, F80::MIN_POSITIVE, F80::MIN_DENORMAL, F80::NAN, F80::NEG_INFINITY] {
            assert_eq!(quad_to_f80(f80_to_quad(x)), x);
        }
        // 1 + 2^-64 is a tie between 1 and 1 + 2^-63: to even (1)
        assert_eq!(quad_to_f80((0x3FFFu128 << 112) | (1u128 << 48)), F80::ONE);
        // just above the tie rounds up
        assert_eq!(quad_to_f80((0x3FFFu128 << 112) | (1u128 << 48) | 1), F80 { mant: (1 << 63) | 1, se: 0x3FFF });
        // the largest quad below 2 rounds to 2
        assert_eq!(quad_to_f80((0x3FFFu128 << 112) | ((1u128 << 112) - 1)), F80::from_i64(2));
    }

    /// What a caller lays out, a callback reads back, on every ABI.
    #[test]
    fn callee_reads_what_the_caller_placed() {
        for abi in [Abi::Win64, Abi::SysV, Abi::Aapcs, Abi::AapcsApple, Abi::AapcsWindows] {
            let tys = [Ty::I8, Ty::F32, Ty::I64, Ty::F64, Ty::U16, Ty::F80, Ty::Ptr, Ty::I32, Ty::F64, Ty::I64, Ty::F32, Ty::I64, Ty::I64, Ty::F80, Ty::U8];
            let args: Vec<(Mty, u128)> = tys
                .iter()
                .enumerate()
                .map(|(k, &t)| {
                    let m = mty(abi, t);
                    let v = match m {
                        Mty::Int(n) => u128::from(0x0102_0304_0506_0708u64.wrapping_mul(k as u64 + 1)) & ((1u128 << (n * 8)) - 1),
                        Mty::F32 => u128::from((k as f32 + 0.5).to_bits()),
                        Mty::F64 => b(k as f64 + 0.25),
                        Mty::X87 => {
                            let x = F80::from_i64(k as i64);
                            u128::from(x.mant) | (u128::from(x.se) << 64)
                        }
                        Mty::Quad => f80_to_quad(F80::from_i64(k as i64)),
                    };
                    (m, v)
                })
                .collect();
            let l = layout(abi, &args, usize::MAX);
            let bytes: Vec<u8> = l.stack.iter().flat_map(|w| w.to_le_bytes()).collect();
            let read = |off: usize, size: usize| {
                let mut b = [0u8; 16];
                b[..size].copy_from_slice(&bytes[off..off + size]);
                u128::from_le_bytes(b)
            };
            let ms: Vec<Mty> = args.iter().map(|a| a.0).collect();
            let back = read_args(abi, &ms, &l.gpr, &l.fpr, &read);
            for (k, ((m, v), got)) in args.iter().zip(&back).enumerate() {
                let mask = if m.size() >= 16 { u128::MAX } else { (1u128 << (m.size() * 8)) - 1 };
                let mask = if *m == Mty::X87 { (1u128 << 80) - 1 } else { mask };
                assert_eq!(got & mask, *v, "{abi:?} argument {k}");
            }
        }
    }
}
