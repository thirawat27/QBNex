//! HTTPS for qb-update, on the client qbit shares (`qb-net`). The only thing sent is a
//! generic User-Agent: no id, no path, no version of anything but this tool.

use std::io::Write;
use std::time::Duration;

pub use qb_net::NetError;

pub const USER_AGENT: &str = concat!("qbnex-update/", env!("CARGO_PKG_VERSION"));

/// Largest answer of the API or `SHA256SUMS.txt` that is read.
const TEXT_LIMIT: u64 = 8 * 1024 * 1024;

fn client() -> qb_net::Client {
    qb_net::Client::new(USER_AGENT)
}

/// GET a small text answer (JSON or `SHA256SUMS.txt`).
pub fn get_text(url: &str, timeout: Duration) -> Result<String, NetError> {
    client().get_text(url, timeout, TEXT_LIMIT, None)
}

/// Downloads `url` into `out`; returns the SHA-256 of what was written (lower-case hex).
/// `progress(done, total)` is called as data arrives.
pub fn download(url: &str, out: &mut dyn Write, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<String, NetError> {
    client().download(url, out, None, progress).map(|(sha, _)| sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_is_fetched() {
        assert!(matches!(get_text("http://example.invalid/x", Duration::from_secs(1)), Err(NetError::Other(_))));
    }
}
