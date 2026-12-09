//! The native library of the `{{name}}` package: `qb_{{lib}}.dll`, `libqb_{{lib}}.so` or
//! `libqb_{{lib}}.dylib`. Its `extern "C"` functions with unmangled names are what
//! `DECLARE DYNAMIC LIBRARY "qb_{{lib}}"` in bas/{{name}}.bas reaches.
//!
//! BASIC types: LONG is i32, _INTEGER64 is i64, DOUBLE is f64, _OFFSET is a pointer.

/// The version of the package interface this library keeps (package.toml `abi`).
#[unsafe(no_mangle)]
pub extern "C" fn qb_{{lib}}_abi() -> i32 {
    1
}

/// a + b (wrapping, as LONG arithmetic on the machine does).
#[unsafe(no_mangle)]
pub extern "C" fn qb_{{lib}}_add(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

#[cfg(test)]
mod tests {
    #[test]
    fn adds() {
        assert_eq!(super::qb_{{lib}}_add(2, 3), 5);
        assert_eq!(super::qb_{{lib}}_abi(), 1);
    }
}
