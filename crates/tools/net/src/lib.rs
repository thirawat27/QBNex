//! What `qbit` and `qb-update` share: HTTPS with ureq and rustls (on the TLS provider in
//! `tls`, built from RustCrypto's crates: pure Rust, no C or C++), downloads hashed as they arrive, `sha256sum` lists and the
//! signature that vouches for them, GitHub release data, versions, the progress line of a
//! download, yes/no questions, where this copy of QBNex lives, the file the update checks
//! keep their answer in, and writing files and starting helpers the same way on every
//! system.
//!
//! The HTTPS client is the `http` feature (on by default). The installer uses this crate
//! without it, for the install manifest and folder helpers only. The `tls` feature alone
//! gives the TLS provider to a crate with its own HTTPS client (qb-ext).
//!
//! The only thing sent with a request is the tool's generic User-Agent (and, to
//! api.github.com only, a `GITHUB_TOKEN` when the tool passes one): no id, no path,
//! nothing about the computer.

pub mod cache;
pub mod file;
mod hash;
#[cfg(feature = "http")]
mod http;
pub mod place;
pub mod release;
pub mod sign;
mod term;
#[cfg(feature = "tls")]
pub mod tls;
pub mod version;

pub use hash::{copy_hashed, hex, is_sha256, parse_sums, sha256_hex};
#[cfg(feature = "http")]
pub use http::{Client, NetError, check_url};
pub use term::{Progress, confirm, is_yes};

/// The most bytes a download may write when the release or the registry does not say its
/// size (GitHub gives 0 when it does not know). It bounds what a server that sends without
/// end can put on the disk before the hash check refuses it; QBNex installers and package
/// zips with native libraries for one system are far below it.
pub const DOWNLOAD_CAP: u64 = 1 << 30;
