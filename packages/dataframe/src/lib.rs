//! The native library of the `dataframe` package (`qb_dataframe.dll`, `libqb_dataframe.so`,
//! `libqb_dataframe.dylib`).
//!
//! - [`frame`]: tables of named columns (numbers or text), like a pandas `DataFrame`.
//! - [`ffi`]: the `qb_df_*` functions the BASIC module `bas/dataframe.bas` reaches with
//!   `DECLARE DYNAMIC LIBRARY "qb_dataframe"`.
//!
//! The library stands alone: it needs neither the `ai` package nor qb-ml. Numbers travel to
//! and from tensors as text (see [`values`]), which the `dfai` module of the `ai` package
//! passes between the two libraries, so no handle ever crosses from one library to the other.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod ffi;
pub mod frame;
pub mod values;

/// An error with a message for the BASIC program (it becomes `LastError`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DfError(pub String);

impl std::fmt::Display for DfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DfError {}

pub type Result<T> = std::result::Result<T, DfError>;

/// `Err(DfError(format!(...)))`.
#[macro_export]
macro_rules! bail {
    ($($t:tt)*) => {
        return Err($crate::DfError(format!($($t)*)))
    };
}

/// The version of the package interface this library keeps (package.toml `abi`).
#[unsafe(no_mangle)]
pub extern "C" fn qb_dataframe_abi() -> i32 {
    1
}
