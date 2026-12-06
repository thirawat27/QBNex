//! `qb-ml` — machine learning for QBNex programs.
//!
//! What Python programs get from NumPy, PyTorch, scikit-learn and OpenCV, in one
//! pure-Rust library linked into the runner:
//!
//! - [`tensor`]: n-dimensional `f32` arrays with broadcasting, reductions,
//!   matrix products, slicing, `.npy` and CSV files.
//! - [`autograd`]: a graph of tensors that records operations and computes
//!   gradients (reverse mode), so any model built from the operations trains.
//! - [`nn`]: layers (linear, convolution, pooling, normalization, dropout,
//!   embedding), losses, optimizers (SGD, Adam, AdamW, RMSprop), and weights
//!   saved as safetensors with PyTorch's names.
//! - [`classic`]: regression, classification, clustering, PCA, scaling and
//!   metrics.
//! - [`vision`]: images as tensors, resizing, filters, edges, morphology,
//!   augmentation and dataset loaders.
//! - [`gpu`]: matrix products on the GPU through wgpu compute shaders (feature
//!   `gpu`), used automatically for large products; the CPU is the fallback.
//!
//! [`ffi`] exports everything as `qb_ml_*` functions for the BASIC modules
//! `compiler/stdlib/{tensor,nn,ml,vision}.bas`.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod autograd;
pub mod backend;
pub mod classic;
pub mod cpu;
pub mod detect;
pub mod ffi;
pub mod frame;
pub mod gemm;
pub mod gpu;
pub mod io;
pub mod llm;
pub mod nn;
pub mod onnx;
pub mod pool;
pub mod rng;
pub mod tensor;
pub mod vision;

pub use tensor::Tensor;

/// An error with a message for the BASIC program (it becomes `LastError`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MlError(pub String);

impl std::fmt::Display for MlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MlError {}

pub type Result<T> = std::result::Result<T, MlError>;

/// `Err(MlError(format!(...)))`.
#[macro_export]
macro_rules! bail {
    ($($t:tt)*) => {
        return Err($crate::MlError(format!($($t)*)))
    };
}
