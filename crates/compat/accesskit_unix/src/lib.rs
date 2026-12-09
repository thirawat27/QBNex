#![cfg(all(unix, not(any(target_vendor = "apple", target_os = "android"))))]

pub use nexaccess_unix::*;