//! The native library of the `ai` package (`qb_ai.dll`, `libqb_ai.so`, `libqb_ai.dylib`).
//!
//! Every `qb_ml_*` function of qb-ml is an `extern "C"` function with an unmangled name, and
//! a cdylib exports those of the crates it links: the package's BASIC modules reach them with
//! `DECLARE DYNAMIC LIBRARY "qb_ai"`. The tensors, models and the GPU live in this library,
//! so a program that does not import the package carries none of it.

pub use qb_ml;

/// The version of the package interface this library keeps (package.toml `abi`).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ai_abi() -> i32 {
    1
}
