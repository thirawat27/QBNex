//! `DECLARE LIBRARY` and `DECLARE DYNAMIC LIBRARY` for the QIR backend.
//!
//! QB64 compiles a prototype for every declared function and links the
//! library. The runner instead resolves symbols at run time and calls them
//! through hand-written call thunks (`global_asm!`, no libffi):
//!
//! - [`Library::open_dynamic`] finds the library file the way QB64
//!   does for `DECLARE DYNAMIC LIBRARY "name"` (and for
//!   `DECLARE LIBRARY "name"`, whose static `.a`/`.lib`/`.o` cannot be loaded
//!   at run time) and loads it with `LoadLibraryW` / `dlopen`;
//! - [`find_default_symbol`] serves a header-less `DECLARE LIBRARY` with no
//!   name: the system runtime, the program itself and the system libraries a
//!   QB64 program links (kernel32, user32, gdi32, ... / libc, libm);
//! - [`call`] calls any function pointer with a [`Signature`] of QB types on
//!   Win64, `SysV` x86-64 and `AArch64` (AAPCS64, including Apple's variant);
//!   [`CallPlan`] is the same for a call site that runs many times.
//!
//! `DECLARE LIBRARY "name"` where QB64 would find a header (`name.h` /
//! `name.hpp`) is rejected by the BASIC compiler (`compiler/qbnex.bas`, a
//! documented deviation): header files are not compiled, and the macros and
//! inline functions they may hold are not library symbols.
//!
//! See `docs/dev/ffi-float80.md` for the API contract used by the
//! emitter and the VM.

#![cfg_attr(not(test), deny(clippy::unwrap_used))]
// clippy::pedantic is clean except for the lints below. Bit-level x87
// emulation and call glue cast between integer widths on purpose (every cast
// is a deliberate truncation, sign reinterpretation or widening of a field),
// and the one-letter names follow the instruction manuals (a, b, m, e, x, y).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_lossless,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    // long literals and x87 constants are kept digit for digit
    clippy::unreadable_literal,
    // match arms mirror the x87 special-case tables row by row
    clippy::match_same_arms,
    clippy::items_after_statements
)]
mod abi;
mod callback;
mod loader;

pub use callback::{CALLBACK_SLOTS, CallbackError, CallbackFn, free_callback, make_callback};
#[cfg(windows)]
pub use loader::keep_system_libraries;
pub use loader::{Library, LibraryError, Os, default_modules, find_default_symbol, library_candidates, program_dir, set_program_dir};
pub use qb_float80::F80;

use std::ffi::c_void;
use std::fmt;

/// Machine type of one argument or of the return value.
///
/// QB mapping: `_BYTE` I8, `_UNSIGNED _BYTE` U8, `INTEGER` I16,
/// `_UNSIGNED INTEGER` U16, `LONG` I32, `_UNSIGNED LONG` U32, `_INTEGER64` I64,
/// `_UNSIGNED _INTEGER64` U64, `SINGLE` F32, `DOUBLE` F64, `_FLOAT` F80 (C
/// `long double`: x87 extended on SysV x86-64, IEEE quad on AArch64 Linux,
/// `double` on Windows and Apple AArch64), `_OFFSET` and every `BYREF`
/// parameter and `BYVAL ... AS STRING` (pointer to the bytes) Ptr, `SUB` Void.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Void,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    F80,
    Ptr,
}

impl Ty {
    #[must_use]
    pub fn is_float(self) -> bool {
        matches!(self, Ty::F32 | Ty::F64 | Ty::F80)
    }

    /// The type a C caller passes for an argument of this type in the `...`
    /// part of a variadic call (default argument promotions: `float` becomes
    /// `double`, integers narrower than `int` become `int`).
    #[must_use]
    pub fn promoted(self) -> Ty {
        match self {
            Ty::F32 => Ty::F64,
            Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 => Ty::I32,
            t => t,
        }
    }
}

/// A function type: parameter types, return type, and the index of the first
/// variadic argument (the `...` of a variadic function), if any.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Signature {
    pub args: Vec<Ty>,
    pub ret: Ty,
    pub variadic_from: Option<usize>,
}

impl Signature {
    #[must_use]
    pub fn new(args: Vec<Ty>, ret: Ty) -> Signature {
        Signature { args, ret, variadic_from: None }
    }

    /// A variadic function with `fixed` named parameters; `args` lists the
    /// types of one call, the named ones first.
    #[must_use]
    pub fn variadic(args: Vec<Ty>, ret: Ty, fixed: usize) -> Signature {
        Signature { args, ret, variadic_from: Some(fixed) }
    }
}

/// An argument or result. Integers are converted to the declared width
/// (truncated, then sign- or zero-extended); `I`/`U` are interchangeable on
/// input. Results come back as `I` for signed types, `U` for unsigned, `Ptr`,
/// `F32`, `F64`, `F80` or `Void`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Void,
    I(i64),
    U(u64),
    F32(f32),
    F64(f64),
    F80(F80),
    Ptr(usize),
}

impl Value {
    /// Register image of an integer-like value (floats are converted by `arg_bits`).
    fn bits(self) -> u64 {
        match self {
            Value::I(v) => v as u64,
            Value::U(v) => v,
            Value::Ptr(p) => p as u64,
            Value::Void | Value::F32(_) | Value::F64(_) | Value::F80(_) => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// Number of arguments differs from the signature.
    ArgCount { expected: usize, got: usize },
    /// `Ty::Void` used as a parameter type.
    VoidArgument(usize),
    /// A float slot was given a non-float value or the other way round.
    Mismatch(usize),
    /// Null function pointer.
    NullFunction,
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallError::ArgCount { expected, got } => write!(f, "expected {expected} arguments, got {got}"),
            CallError::VoidArgument(i) => write!(f, "argument {} has no type", i + 1),
            CallError::Mismatch(i) => write!(f, "argument {} has the wrong kind of value", i + 1),
            CallError::NullFunction => write!(f, "null function pointer"),
        }
    }
}

impl std::error::Error for CallError {}

/// Converts an argument to the 64-bit register image of its declared type
/// (`F80`: use [`encode`]).
fn arg_bits(ty: Ty, v: Value, i: usize) -> Result<u64, CallError> {
    // QB passes the value converted to the parameter type; accept it. A float goes
    // straight to the parameter's own type (rounded, held to its range): through i64
    // first, 2^63 and up given to an unsigned 64-bit parameter stuck at i64::MAX, and a
    // negative one given to a narrow unsigned parameter wrapped around to a large number.
    let rounded = match v {
        Value::F32(x) => Some(f64::from(x).round_ties_even()),
        Value::F64(x) => Some(x.round_ties_even()),
        Value::F80(x) => Some(x.to_f64().round_ties_even()),
        Value::I(_) | Value::U(_) | Value::Ptr(_) | Value::Void => None,
    };
    if let Some(r) = rounded {
        return Ok(match ty {
            Ty::Void => return Err(CallError::VoidArgument(i)),
            Ty::I8 => r as i8 as i64 as u64,
            Ty::U8 => u64::from(r as u8),
            Ty::I16 => r as i16 as i64 as u64,
            Ty::U16 => u64::from(r as u16),
            Ty::I32 => r as i32 as i64 as u64,
            Ty::U32 => u64::from(r as u32),
            Ty::I64 | Ty::Ptr => r as i64 as u64,
            Ty::U64 => r as u64,
            // a float parameter keeps the value as it is, not rounded
            Ty::F32 => (float(v, i)? as f32).to_bits() as u64,
            Ty::F64 | Ty::F80 => float(v, i)?.to_bits(),
        });
    }
    // integers keep C's conversion: the low bits of the value
    let int = |v: Value| -> Result<u64, CallError> {
        match v {
            Value::I(_) | Value::U(_) | Value::Ptr(_) => Ok(v.bits()),
            _ => Err(CallError::Mismatch(i)),
        }
    };
    Ok(match ty {
        Ty::Void => return Err(CallError::VoidArgument(i)),
        Ty::I8 => int(v)? as i8 as i64 as u64,
        Ty::U8 => int(v)? as u8 as u64,
        Ty::I16 => int(v)? as i16 as i64 as u64,
        Ty::U16 => int(v)? as u16 as u64,
        Ty::I32 => int(v)? as i32 as i64 as u64,
        Ty::U32 => int(v)? as u32 as u64,
        Ty::I64 | Ty::U64 | Ty::Ptr => int(v)?,
        Ty::F32 => (float(v, i)? as f32).to_bits() as u64,
        Ty::F64 | Ty::F80 => float(v, i)?.to_bits(),
    })
}

fn float(v: Value, i: usize) -> Result<f64, CallError> {
    match v {
        Value::F32(x) => Ok(x as f64),
        Value::F64(x) => Ok(x),
        Value::F80(x) => Ok(x.to_f64()),
        Value::I(x) => Ok(x as f64),
        Value::U(x) => Ok(x as f64),
        Value::Ptr(_) | Value::Void => Err(CallError::Mismatch(i)),
    }
}

fn f80_of(v: Value, i: usize) -> Result<F80, CallError> {
    match v {
        Value::F80(x) => Ok(x),
        Value::F32(x) => Ok(F80::from_f32(x)),
        Value::F64(x) => Ok(F80::from_f64(x)),
        Value::I(x) => Ok(F80::from_i64(x)),
        Value::U(x) => Ok(F80::from_u64(x)),
        Value::Ptr(_) | Value::Void => Err(CallError::Mismatch(i)),
    }
}

/// Image of argument `v` of type `ty` in its machine class `m` (see `abi::mty`).
fn encode(ty: Ty, m: abi::Mty, v: Value, i: usize) -> Result<u128, CallError> {
    Ok(match m {
        abi::Mty::X87 => {
            let x = f80_of(v, i)?;
            u128::from(x.mant) | (u128::from(x.se) << 64)
        }
        abi::Mty::Quad => abi::f80_to_quad(f80_of(v, i)?),
        abi::Mty::F64 if ty == Ty::F80 => u128::from(f80_of(v, i)?.to_f64().to_bits()),
        _ => u128::from(arg_bits(ty, v, i)?),
    })
}

/// Value of a result (or of a callback argument) of type `ty` from its image.
fn decode(ty: Ty, m: abi::Mty, bits: u128) -> Value {
    let gpr = bits as u64;
    match ty {
        Ty::Void => Value::Void,
        Ty::I8 => Value::I(gpr as i8 as i64),
        Ty::U8 => Value::U(gpr as u8 as u64),
        Ty::I16 => Value::I(gpr as i16 as i64),
        Ty::U16 => Value::U(gpr as u16 as u64),
        Ty::I32 => Value::I(gpr as i32 as i64),
        Ty::U32 => Value::U(gpr as u32 as u64),
        Ty::I64 => Value::I(gpr as i64),
        Ty::U64 => Value::U(gpr),
        Ty::Ptr => Value::Ptr(gpr as usize),
        Ty::F32 => Value::F32(f32::from_bits(gpr as u32)),
        Ty::F64 => Value::F64(f64::from_bits(gpr)),
        Ty::F80 => Value::F80(match m {
            abi::Mty::X87 => F80 { mant: gpr, se: (bits >> 64) as u16 },
            abi::Mty::Quad => abi::quad_to_f80(bits),
            _ => F80::from_f64(f64::from_bits(gpr)),
        }),
    }
}

fn ret_value(ty: Ty, gpr: u64, fpr: u128) -> Value {
    let m = abi::mty(abi::NATIVE, ty);
    if ty.is_float() { decode(ty, m, fpr) } else { decode(ty, m, u128::from(gpr)) }
}

/// Stack argument words a call keeps in its own frame; a call with more of them (over
/// twenty arguments) allocates.
const STACK_WORDS: usize = 24;

/// A [`Signature`] worked out for this machine: which register or stack word each
/// argument goes to. Made once for a call site, then used for every call from it
/// ([`CallPlan::call`]), which allocates nothing.
#[derive(Clone, Debug)]
pub struct CallPlan {
    args: Box<[(Ty, abi::Mty, abi::Loc)]>,
    stack_words: usize,
    nfpr: u64,
    ret: Ty,
}

impl CallPlan {
    #[must_use]
    pub fn new(sig: &Signature) -> CallPlan {
        let variadic_from = sig.variadic_from.unwrap_or(usize::MAX);
        let tys: Vec<Ty> = sig.args.iter().enumerate().map(|(i, &ty)| if i >= variadic_from { ty.promoted() } else { ty }).collect();
        let classes: Vec<abi::Mty> = tys.iter().map(|&ty| abi::mty(abi::NATIVE, ty)).collect();
        let (locs, bytes, nfpr) = abi::locations(abi::NATIVE, &classes, variadic_from);
        let args = tys.into_iter().zip(classes).zip(locs).map(|((ty, m), loc)| (ty, m, loc)).collect();
        CallPlan { args, stack_words: bytes.div_ceil(8), nfpr, ret: sig.ret }
    }

    /// Calls `func` with `args`; see [`call`].
    ///
    /// # Errors
    /// As [`call`].
    ///
    /// # Safety
    /// As [`call`], for the signature this plan was made from.
    pub unsafe fn call(&self, func: *const c_void, args: &[Value]) -> Result<Value, CallError> {
        if func.is_null() {
            return Err(CallError::NullFunction);
        }
        if args.len() != self.args.len() {
            return Err(CallError::ArgCount { expected: self.args.len(), got: args.len() });
        }
        let (mut gpr, mut fpr) = ([0u64; 8], [0u128; 8]);
        let mut own = [0u64; STACK_WORDS];
        let mut many = Vec::new();
        let stack = match own.get_mut(..self.stack_words) {
            Some(s) => s,
            None => {
                many.resize(self.stack_words, 0);
                many.as_mut_slice()
            }
        };
        for (i, (&(ty, m, loc), &v)) in self.args.iter().zip(args).enumerate() {
            abi::place(loc, encode(ty, m, v, i)?, &mut gpr, &mut fpr, stack);
        }
        // SAFETY: forwarded caller contract.
        let (gpr, fpr) = unsafe { abi::invoke(func, gpr, fpr, stack, self.nfpr, abi::mty(abi::NATIVE, self.ret)) };
        Ok(ret_value(self.ret, gpr, fpr))
    }
}

/// Calls `func` with `args` as described by `sig`.
///
/// The arguments of the variadic part of `sig` get the C default promotions
/// ([`Ty::promoted`]) whatever type the signature gives them.
///
/// # Errors
/// [`CallError`] for a null pointer, a wrong argument count or a value of the
/// wrong kind for its slot; nothing is called then.
///
/// # Safety
/// `func` must point to a function with exactly this signature, and every
/// pointer argument must be valid for what the function does with it.
pub unsafe fn call(func: *const c_void, sig: &Signature, args: &[Value]) -> Result<Value, CallError> {
    // SAFETY: forwarded caller contract.
    unsafe { CallPlan::new(sig).call(func, args) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_arguments_are_narrowed_and_extended() {
        assert_eq!(arg_bits(Ty::I8, Value::I(255), 0).unwrap(), u64::MAX);
        assert_eq!(arg_bits(Ty::U8, Value::I(-1), 0).unwrap(), 255);
        assert_eq!(arg_bits(Ty::I16, Value::U(0x18000), 0).unwrap(), (-32768i64) as u64);
        assert_eq!(arg_bits(Ty::U32, Value::I(-1), 0).unwrap(), 0xFFFF_FFFF);
        assert_eq!(arg_bits(Ty::I32, Value::F64(2.5), 0).unwrap(), 2);
        assert_eq!(arg_bits(Ty::F32, Value::I(3), 0).unwrap(), 3.0f32.to_bits() as u64);
        assert_eq!(arg_bits(Ty::F64, Value::Ptr(1), 0), Err(CallError::Mismatch(0)));
        assert_eq!(arg_bits(Ty::Void, Value::I(1), 4), Err(CallError::VoidArgument(4)));
    }

    #[test]
    fn float_arguments_convert_to_the_parameter_type() {
        // 2^63 and above fit an unsigned 64-bit parameter
        assert_eq!(arg_bits(Ty::U64, Value::F64(1.5 * 2f64.powi(63)), 0).unwrap(), 3 << 62);
        assert_eq!(arg_bits(Ty::U64, Value::F64(2f64.powi(64)), 0).unwrap(), u64::MAX);
        // below the range of an unsigned parameter is 0, not a wrapped large number
        assert_eq!(arg_bits(Ty::U8, Value::F64(-1.0), 0).unwrap(), 0);
        assert_eq!(arg_bits(Ty::U32, Value::F32(-5.0), 0).unwrap(), 0);
        assert_eq!(arg_bits(Ty::U16, Value::F64(70000.0), 0).unwrap(), 0xFFFF);
        assert_eq!(arg_bits(Ty::I8, Value::F64(-300.0), 0).unwrap(), (-128i64) as u64);
        assert_eq!(arg_bits(Ty::I64, Value::F64(-2.5), 0).unwrap(), (-2i64) as u64);
        assert_eq!(arg_bits(Ty::U64, Value::F64(f64::NAN), 0).unwrap(), 0);
        // a float parameter is not rounded
        assert_eq!(arg_bits(Ty::F64, Value::F64(2.5), 0).unwrap(), 2.5f64.to_bits());
        assert_eq!(arg_bits(Ty::U8, Value::Void, 2), Err(CallError::Mismatch(2)));
        assert_eq!(arg_bits(Ty::F64, Value::Void, 2), Err(CallError::Mismatch(2)));
    }

    #[test]
    fn results_follow_the_declared_type() {
        assert_eq!(ret_value(Ty::I16, 0xFFFF_FFFF_0001_FFFF, 0), Value::I(-1));
        assert_eq!(ret_value(Ty::U8, 0x1FF, 0), Value::U(0xFF));
        assert_eq!(ret_value(Ty::F32, 0, 0xDEAD_0000_3FC0_0000), Value::F32(1.5));
    }

    #[test]
    fn long_double_images() {
        let x = F80::from_f64(1.5);
        assert_eq!(encode(Ty::F80, abi::Mty::X87, Value::F80(x), 0).unwrap(), u128::from(x.mant) | (0x3FFFu128 << 64));
        assert_eq!(encode(Ty::F80, abi::Mty::F64, Value::F80(x), 0).unwrap(), u128::from(1.5f64.to_bits()));
        assert_eq!(encode(Ty::F80, abi::Mty::Quad, Value::F64(1.5), 0).unwrap(), (0x3FFFu128 << 112) | (1u128 << 111));
        for m in [abi::Mty::X87, abi::Mty::Quad, abi::Mty::F64] {
            let img = encode(Ty::F80, m, Value::F80(x), 0).unwrap();
            assert_eq!(decode(Ty::F80, m, img), Value::F80(x), "{m:?}");
        }
    }

    #[test]
    fn variadic_promotions() {
        assert_eq!(Ty::F32.promoted(), Ty::F64);
        assert_eq!(Ty::U16.promoted(), Ty::I32);
        assert_eq!(Ty::F80.promoted(), Ty::F80);
        assert_eq!(Ty::Ptr.promoted(), Ty::Ptr);
    }
}
