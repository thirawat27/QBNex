//! What `qbit` and `qb-update` share: HTTPS with ureq and rustls (RustCrypto provider:
//! pure Rust, no C or C++), downloads hashed as they arrive, `sha256sum` lists, the
//! progress line of a download, yes/no questions, and where this copy of QBNex lives.
//!
//! The only thing sent with a request is the tool's generic User-Agent (and, to
//! api.github.com only, a `GITHUB_TOKEN` when the tool passes one): no id, no path,
//! nothing about the computer.

mod hash;
mod http;
pub mod place;
mod term;

pub use hash::{copy_hashed, hex, is_sha256, parse_sums, sha256_hex};
pub use http::{Client, NetError, check_url};
pub use term::{Progress, confirm, is_yes};
