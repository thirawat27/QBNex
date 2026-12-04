//! Real calls of variadic C functions, `long double` arguments and results,
//! and callbacks (C calling back through the qb-ffi trampolines).

#![allow(clippy::pedantic)] // test code: casts and short names on purpose

use qb_ffi::{F80, Signature, Ty, Value, call, find_default_symbol, free_callback, make_callback};
use std::ffi::{CStr, c_void};

fn cstr(b: &[u8]) -> String {
    CStr::from_bytes_until_nul(b).unwrap().to_string_lossy().into_owned()
}

/// `sprintf(buf, fmt, ...)` with integers, doubles (more than fit in
/// registers), a SINGLE (promoted to double) and a string.
#[test]
fn sprintf_with_variadic_arguments() {
    let f = find_default_symbol("sprintf").expect("sprintf");
    let mut buf = [0u8; 256];
    let fmt = b"%d|%.2f|%s|%lld|%.1f %.1f %.1f %.1f %.1f %.1f %.1f %.1f %.1f|%d\0";
    let text = b"abc\0";
    let mut tys = vec![Ty::Ptr, Ty::Ptr, Ty::I32, Ty::F32, Ty::Ptr, Ty::I64];
    let mut args = vec![
        Value::Ptr(buf.as_mut_ptr() as usize),
        Value::Ptr(fmt.as_ptr() as usize),
        Value::I(-42),
        Value::F32(1.25),
        Value::Ptr(text.as_ptr() as usize),
        Value::I(1 << 40),
    ];
    for k in 1..=9 {
        tys.push(Ty::F64);
        args.push(Value::F64(k as f64));
    }
    tys.push(Ty::I16);
    args.push(Value::I(-7));
    let n = unsafe { call(f, &Signature::variadic(tys, Ty::I32, 2), &args) }.unwrap();
    let want = "-42|1.25|abc|1099511627776|1.0 2.0 3.0 4.0 5.0 6.0 7.0 8.0 9.0|-7";
    assert_eq!(cstr(&buf), want);
    assert_eq!(n, Value::I(want.len() as i64));
}

fn compare(_data: usize, args: &[Value]) -> Value {
    let (Value::Ptr(a), Value::Ptr(b)) = (args[0], args[1]) else { panic!("{args:?}") };
    let (a, b) = unsafe { (*(a as *const i32), *(b as *const i32)) };
    Value::I(a.cmp(&b) as i64)
}

/// `qsort` of the C runtime calls a Rust comparison through a trampoline.
#[test]
fn qsort_calls_back() {
    let qsort = find_default_symbol("qsort").expect("qsort");
    let cb = make_callback(Signature::new(vec![Ty::Ptr, Ty::Ptr], Ty::I32), compare, 0).unwrap();
    let mut v = [5i32, -3, 99, 0, 7, 7, -100, 42];
    let r = unsafe {
        call(
            qsort,
            &Signature::new(vec![Ty::Ptr, Ty::U64, Ty::U64, Ty::Ptr], Ty::Void),
            &[Value::Ptr(v.as_mut_ptr() as usize), Value::U(v.len() as u64), Value::U(4), Value::Ptr(cb as usize)],
        )
    };
    free_callback(cb);
    assert_eq!(r.unwrap(), Value::Void);
    assert_eq!(v, [-100, -3, 0, 5, 7, 7, 42, 99]);
}

fn sum_all(data: usize, args: &[Value]) -> Value {
    let mut s = data as f64;
    for (k, a) in args.iter().enumerate() {
        let x = match *a {
            Value::I(x) => x as f64,
            Value::U(x) => x as f64,
            Value::F32(x) => x as f64,
            Value::F64(x) => x,
            Value::F80(x) => x.to_f64(),
            Value::Ptr(x) => x as f64,
            Value::Void => 0.0,
        };
        s += x * (k + 1) as f64;
    }
    Value::F64(s)
}

/// A callback with more arguments than registers (every kind, some on the
/// stack), called through the call thunk: the callee side reads what the
/// caller side placed.
#[test]
fn callback_with_stack_arguments() {
    let tys = vec![
        Ty::I8, Ty::F32, Ty::I16, Ty::F64, Ty::U8, Ty::F80, Ty::I32, Ty::F64, Ty::I64, Ty::F32, Ty::U16, Ty::F64, Ty::I64, Ty::F64,
        Ty::I64, Ty::F64, Ty::F80, Ty::I64, Ty::F64, Ty::U32, Ty::F32, Ty::I64,
    ];
    let sig = Signature::new(tys.clone(), Ty::F64);
    let cb = make_callback(sig.clone(), sum_all, 1000).unwrap();
    let args: Vec<Value> = tys
        .iter()
        .enumerate()
        .map(|(k, &t)| {
            let v = (k as i64 + 1) * if k % 3 == 0 { -1 } else { 1 };
            match t {
                Ty::F32 => Value::F32(v as f32 + 0.5),
                Ty::F64 => Value::F64(v as f64 + 0.25),
                Ty::F80 => Value::F80(F80::from_f64(v as f64 + 0.125)),
                Ty::U8 | Ty::U16 | Ty::U32 => Value::U(v.unsigned_abs()),
                _ => Value::I(v),
            }
        })
        .collect();
    let want = sum_all(1000, &args);
    let got = unsafe { call(cb, &sig, &args) }.unwrap();
    free_callback(cb);
    assert_eq!(got, want);
}

fn halve(_data: usize, args: &[Value]) -> Value {
    let Value::F80(x) = args[0] else { panic!("{args:?}") };
    Value::F80(F80::from_f64(x.to_f64() / 2.0))
}

/// `long double` argument and result through a callback and back.
#[test]
fn long_double_through_a_callback() {
    let sig = Signature::new(vec![Ty::F80], Ty::F80);
    let cb = make_callback(sig.clone(), halve, 0).unwrap();
    let r = unsafe { call(cb, &sig, &[Value::F80(F80::from_f64(5.0))]) }.unwrap();
    free_callback(cb);
    assert_eq!(r, Value::F80(F80::from_f64(2.5)));
}

/// `sqrtl` of the C math library (on Windows `long double` is `double`, so
/// `sqrt` is the same function).
#[test]
fn sqrtl_of_the_math_library() {
    let f = find_default_symbol("sqrtl").or_else(|| if cfg!(windows) { find_default_symbol("sqrt") } else { None }).expect("sqrtl");
    let r = unsafe { call(f, &Signature::new(vec![Ty::F80], Ty::F80), &[Value::F80(F80::from_i64(2))]) }.unwrap();
    let Value::F80(x) = r else { panic!("{r:?}") };
    if cfg!(all(target_arch = "x86_64", not(windows))) {
        // x87 extended: all 64 significand bits of sqrt(2)
        assert_eq!(x, F80 { mant: 0xB504_F333_F9DE_6484, se: 0x3FFF });
    } else {
        assert_eq!(x.to_f64(), 2f64.sqrt());
    }
    // a variadic long double: printf's %Lf (Windows: %f, long double is double)
    let sp = find_default_symbol("sprintf").expect("sprintf");
    let mut buf = [0u8; 64];
    let fmt = b"%.3Lf\0";
    unsafe {
        call(
            sp,
            &Signature::variadic(vec![Ty::Ptr, Ty::Ptr, Ty::F80], Ty::I32, 2),
            &[Value::Ptr(buf.as_mut_ptr() as usize), Value::Ptr(fmt.as_ptr() as usize), Value::F80(F80::from_f64(0.125))],
        )
    }
    .unwrap();
    assert_eq!(cstr(&buf), "0.125");
}

#[test]
fn callback_slots_are_reused_and_checked() {
    assert!(make_callback(Signature::variadic(vec![Ty::Ptr], Ty::Void, 1), compare, 0).is_err());
    assert!(make_callback(Signature::new(vec![Ty::Void], Ty::Void), compare, 0).is_err());
    let a = make_callback(Signature::new(vec![], Ty::I32), |d, _| Value::I(d as i64), 7).unwrap();
    assert_eq!(unsafe { call(a, &Signature::new(vec![], Ty::I32), &[]) }.unwrap(), Value::I(7));
    free_callback(a);
    free_callback(std::ptr::null::<c_void>());
}
