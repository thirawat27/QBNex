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

/// The most bytes a download of an asset of `size` bytes may write: its size, when the
/// release says it, else `qb_net::DOWNLOAD_CAP` (GitHub gives 0 when it does not know).
/// A mirror that sends more is stopped there, before it fills the disk, not after when
/// the hash fails.
fn limit_for(size: u64) -> u64 {
    if size > 0 { size } else { qb_net::DOWNLOAD_CAP }
}

/// Downloads `url`, an asset of `size` bytes, into `out`; returns the SHA-256 of what was
/// written (lower-case hex). `progress(done, total)` is called as data arrives.
pub fn download(url: &str, size: u64, out: &mut dyn Write, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<String, NetError> {
    client().download(url, out, Some(limit_for(size)), progress).map(|(sha, _)| sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_is_held_to_the_size_the_release_gives() {
        assert_eq!(limit_for(1234), 1234);
        assert_eq!(limit_for(0), qb_net::DOWNLOAD_CAP, "an unknown size still has a cap");
    }

    #[test]
    fn only_https_is_fetched() {
        assert!(matches!(get_text("http://example.invalid/x", Duration::from_secs(1)), Err(NetError::Other(_))));
    }
}
