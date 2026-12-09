//! HTTPS for qbit, on the client it shares with qb-update (`qb-net`). The only thing sent
//! is a generic User-Agent (and `GITHUB_TOKEN` to api.github.com when it is set): no id,
//! no path, nothing about the computer.

use std::io::Write;
use std::time::Duration;

use qb_net::{Client, NetError};

pub use qb_net::{check_url, copy_hashed, hex, sha256_hex};

pub const USER_AGENT: &str = concat!("qbnex-qbit/", env!("CARGO_PKG_VERSION"));

/// Largest registry index that is read.
const TEXT_LIMIT: u64 = 32 * 1024 * 1024;

fn describe(url: &str, e: NetError) -> String {
    match e {
        NetError::Status(404) => format!("{url} was not found (HTTP 404)"),
        NetError::Status(code) => format!("{url} answered HTTP {code}"),
        NetError::RateLimited { .. } => format!("{url} refused the request: {e}"),
        NetError::Other(e) => e,
    }
}

/// GET a text answer (a registry file); `None` when the server says it does not exist.
pub fn get_text(url: &str, timeout: Duration) -> Result<Option<String>, String> {
    let token = std::env::var("GITHUB_TOKEN").ok();
    match Client::new(USER_AGENT).get_text(url, timeout, TEXT_LIMIT, token.as_deref()) {
        Ok(text) => Ok(Some(text)),
        Err(NetError::Status(404)) => Ok(None),
        Err(e) => Err(describe(url, e)),
    }
}

/// Downloads `url` into `out`, refusing more than `limit` bytes; returns (SHA-256, bytes).
pub fn download(url: &str, out: &mut dyn Write, limit: u64, progress: &mut dyn FnMut(u64)) -> Result<(String, u64), String> {
    Client::new(USER_AGENT).download(url, out, Some(limit), &mut |done, _| progress(done)).map_err(|e| describe(url, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_is_fetched() {
        assert!(get_text("http://example.invalid/x", Duration::from_secs(1)).is_err());
        assert!(check_url("https://github.com/x").is_ok());
        assert!(check_url("file:///etc/passwd").is_err());
    }
}
