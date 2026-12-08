//! HTTPS with ureq and rustls (RustCrypto provider: pure Rust, no C or C++), as qb-update
//! does. The only thing sent is a generic User-Agent: no id, no path, nothing about the
//! computer.

use std::io::{Read, Write};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub const USER_AGENT: &str = concat!("qbnex-qbit/", env!("CARGO_PKG_VERSION"));

/// Largest registry index that is read.
const TEXT_LIMIT: u64 = 32 * 1024 * 1024;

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

pub fn check_url(url: &str) -> Result<(), String> {
    if url.starts_with("https://") { Ok(()) } else { Err(format!("refusing a download that is not HTTPS: {url}")) }
}

fn status_error(url: &str, code: u16) -> String {
    match code {
        404 => format!("{url} was not found (HTTP 404)"),
        403 | 429 => format!("{url} refused the request (HTTP {code}); the server may limit requests from this network, try again later"),
        _ => format!("{url} answered HTTP {code}"),
    }
}

/// GET a text answer (a registry file); `None` when the server says it does not exist.
pub fn get_text(url: &str, timeout: Duration) -> Result<Option<String>, String> {
    check_url(url)?;
    let mut req = agent(Some(timeout)).get(url);
    if url.starts_with("https://api.github.com/") {
        req = req.header("Accept", "application/vnd.github+json").header("X-GitHub-Api-Version", "2022-11-28");
        // the token raises the API's request limit; it is sent to the API host only
        if let Some(t) = std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.trim().is_empty()) {
            req = req.header("Authorization", format!("Bearer {}", t.trim()));
        }
    } else {
        req = req.header("Accept", "application/json, text/plain");
    }
    let mut resp = req.call().map_err(|e| format!("cannot reach {url}: {e}"))?;
    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(status_error(url, resp.status().as_u16()));
    }
    resp.body_mut().with_config().limit(TEXT_LIMIT).read_to_string().map(Some).map_err(|e| format!("cannot read {url}: {e}"))
}

/// Copies `reader` into `out`, at most `limit` bytes; returns (SHA-256 hex, bytes).
pub fn copy_hashed(reader: &mut dyn Read, out: &mut dyn Write, limit: u64, progress: &mut dyn FnMut(u64)) -> Result<(String, u64), String> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    progress(0);
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("the download broke off: {e}"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > limit {
            return Err(format!("the download is larger than the {limit} bytes the registry gives"));
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| format!("cannot write the download: {e}"))?;
        progress(done);
    }
    Ok((hex(&hasher.finalize()), done))
}

/// Downloads `url` into `out`, refusing more than `limit` bytes; returns (SHA-256, bytes).
pub fn download(url: &str, out: &mut dyn Write, limit: u64, progress: &mut dyn FnMut(u64)) -> Result<(String, u64), String> {
    check_url(url)?;
    let resp = agent(None).get(url).header("Accept", "application/octet-stream").call().map_err(|e| format!("cannot reach {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(status_error(url, resp.status().as_u16()));
    }
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    copy_hashed(&mut reader, out, limit, progress)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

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
        assert!(get_text("http://example.invalid/x", Duration::from_secs(1)).is_err());
        assert!(check_url("https://github.com/x").is_ok());
        assert!(check_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn a_copy_stops_at_the_limit() {
        let mut out = Vec::new();
        assert!(copy_hashed(&mut &b"abcdef"[..], &mut out, 3, &mut |_| {}).unwrap_err().contains("larger"));
        let mut out = Vec::new();
        let (sum, n) = copy_hashed(&mut &b"abc"[..], &mut out, 3, &mut |_| {}).unwrap();
        assert_eq!((sum.as_str(), n), ("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", 3));
    }
}
