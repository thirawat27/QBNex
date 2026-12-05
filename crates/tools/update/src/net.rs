//! HTTPS with ureq and rustls (RustCrypto provider: pure Rust, no C or C++). The only
//! thing sent is a generic User-Agent: no id, no path, no version of anything but this tool.

use std::io::{Read, Write};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

pub const USER_AGENT: &str = concat!("qbnex-update/", env!("CARGO_PKG_VERSION"));

/// Largest answer of the API or `SHA256SUMS.txt` that is read.
const TEXT_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Debug)]
pub enum NetError {
    /// GitHub refused because the anonymous request budget is used up; the reset time
    /// (seconds since 1970) when it told.
    RateLimited(Option<u64>),
    Status(u16),
    Other(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::RateLimited(Some(reset)) => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let minutes = reset.saturating_sub(now).div_ceil(60).max(1);
                write!(f, "GitHub has limited the requests from this network; try again in about {minutes} min")
            }
            NetError::RateLimited(None) => write!(f, "GitHub has limited the requests from this network; try again later"),
            NetError::Status(404) => write!(f, "not found (HTTP 404)"),
            NetError::Status(code) => write!(f, "the server answered HTTP {code}"),
            NetError::Other(e) => f.write_str(e),
        }
    }
}

fn tls_config() -> ureq::tls::TlsConfig {
    static PROVIDER: OnceLock<Arc<rustls::crypto::CryptoProvider>> = OnceLock::new();
    let provider = PROVIDER.get_or_init(|| Arc::new(rustls_rustcrypto::provider()));
    ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(provider.clone())
        .build()
}

/// `total` bounds the whole request; `None` for a download, which is bounded by what the
/// connection delivers (a stalled one ends after the receive timeout).
fn agent(total: Option<Duration>) -> ureq::Agent {
    let b = ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .http_status_as_error(false)
        // check_url only sees the first URL; this also refuses a redirect to plain HTTP
        .https_only(true)
        .tls_config(tls_config())
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)));
    match total {
        Some(d) => b.timeout_global(Some(d)).build().into(),
        None => b.build().into(),
    }
}

fn check_url(url: &str) -> Result<(), NetError> {
    if url.starts_with("https://") { Ok(()) } else { Err(NetError::Other(format!("refusing a download that is not HTTPS: {url}"))) }
}

fn header(resp: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

/// Turns a refused request into the error that tells why.
fn refuse(resp: &ureq::http::Response<ureq::Body>) -> NetError {
    let code = resp.status().as_u16();
    if code == 429 || (code == 403 && (header(resp, "x-ratelimit-remaining").as_deref() == Some("0") || header(resp, "retry-after").is_some())) {
        return NetError::RateLimited(header(resp, "x-ratelimit-reset").and_then(|s| s.parse().ok()));
    }
    NetError::Status(code)
}

/// GET a small text answer (JSON or `SHA256SUMS.txt`).
pub fn get_text(url: &str, timeout: Duration) -> Result<String, NetError> {
    check_url(url)?;
    let mut resp = agent(Some(timeout))
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| NetError::Other(format!("cannot reach {url}: {e}")))?;
    if !resp.status().is_success() {
        return Err(refuse(&resp));
    }
    resp.body_mut().with_config().limit(TEXT_LIMIT).read_to_string().map_err(|e| NetError::Other(format!("cannot read the answer: {e}")))
}

/// Downloads `url` into `out`; returns the SHA-256 of what was written (lower-case hex).
/// `progress(done, total)` is called as data arrives.
pub fn download(url: &str, out: &mut dyn Write, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<String, NetError> {
    check_url(url)?;
    let resp = agent(None)
        .get(url)
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|e| NetError::Other(format!("cannot reach {url}: {e}")))?;
    if !resp.status().is_success() {
        return Err(refuse(&resp));
    }
    let total = resp.body().content_length();
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    progress(0, total);
    loop {
        let n = reader.read(&mut buf).map_err(|e| NetError::Other(format!("the download broke off: {e}")))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| NetError::Other(format!("cannot write the download: {e}")))?;
        done += n as u64;
        progress(done, total);
    }
    if let Some(t) = total
        && done != t
    {
        return Err(NetError::Other(format!("the download is incomplete ({done} of {t} bytes)")));
    }
    Ok(hex(&hasher.finalize()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a byte slice as lower-case hex.
#[cfg(test)]
pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_of_a_known_string() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn only_https_is_fetched() {
        assert!(matches!(get_text("http://example.invalid/x", Duration::from_secs(1)), Err(NetError::Other(_))));
        assert!(check_url("https://github.com/x").is_ok());
        assert!(check_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn rate_limit_message_names_the_wait() {
        let soon = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 600;
        let text = NetError::RateLimited(Some(soon)).to_string();
        assert!(text.contains("about 10 min") || text.contains("about 11 min"), "{text}");
        assert!(NetError::RateLimited(None).to_string().contains("later"));
    }
}
