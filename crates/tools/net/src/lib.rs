//! What `qbit` and `qb-update` share: HTTPS with ureq and rustls (RustCrypto provider:
//! pure Rust, no C or C++), downloads hashed as they arrive, `sha256sum` lists, the
//! progress line of a download, yes/no questions, where this copy of QBNex lives, and the
//! file the update checks keep their answer in.
//!
//! The HTTPS client is the `http` feature (on by default). The installer uses this crate
//! without it, for the install manifest and folder helpers only.
//!
//! The only thing sent with a request is the tool's generic User-Agent (and, to
//! api.github.com only, a `GITHUB_TOKEN` when the tool passes one): no id, no path,
//! nothing about the computer.

pub mod cache;
mod hash;
#[cfg(feature = "http")]
mod http;
pub mod place;
mod term;

pub use hash::{copy_hashed, hex, is_sha256, parse_sums, sha256_hex};
#[cfg(feature = "http")]
pub use http::{Client, NetError, check_url};
pub use term::{Progress, confirm, is_yes};
