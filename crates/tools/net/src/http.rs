//! GET over HTTPS: a small text answer, or a download hashed as it arrives.

use std::io::Write;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::hash::copy_hashed;

/// Looking up the server's name.
pub const RESOLVE_TIMEOUT: Duration = Duration::from_secs(15);
/// Opening the connection, TLS included.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// From the request to the last header of the answer.
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest wait for the next bytes of an answer. A download has no limit on its whole
/// time (a large one on a slow line takes long but keeps moving); one that stops sending
/// ends after this.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub enum NetError {
    /// The server refused because the request budget of this network is used up; the
    /// reset time (seconds since 1970) when it told.
    RateLimited { host: String, reset: Option<u64> },
    Status(u16),
    Other(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::RateLimited { host, reset: Some(reset) } => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let minutes = reset.saturating_sub(now).div_ceil(60).max(1);
                write!(f, "{host} has limited the requests from this network; try again in about {minutes} min")
            }
            NetError::RateLimited { host, reset: None } => write!(f, "{host} has limited the requests from this network; try again later"),
            NetError::Status(404) => write!(f, "not found (HTTP 404)"),
            NetError::Status(code) => write!(f, "the server answered HTTP {code}"),
            NetError::Other(e) => f.write_str(e),
        }
    }
}

pub fn check_url(url: &str) -> Result<(), String> {
    if url.starts_with("https://") { Ok(()) } else { Err(format!("refusing a download that is not HTTPS: {url}")) }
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

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

fn header(resp: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

/// Turns a refused request into the error that tells why.
fn refuse(url: &str, resp: &ureq::http::Response<ureq::Body>) -> NetError {
    let code = resp.status().as_u16();
    if code == 429 || (code == 403 && (header(resp, "x-ratelimit-remaining").as_deref() == Some("0") || header(resp, "retry-after").is_some())) {
        return NetError::RateLimited { host: host(url).to_string(), reset: header(resp, "x-ratelimit-reset").and_then(|s| s.parse().ok()) };
    }
    NetError::Status(code)
}

/// The HTTPS client of one tool: its User-Agent and its timeouts.
pub struct Client {
    user_agent: String,
    idle: Duration,
    https_only: bool,
}

impl Client {
    pub fn new(user_agent: &str) -> Client {
        Client { user_agent: user_agent.to_string(), idle: IDLE_TIMEOUT, https_only: true }
    }

    /// `total` bounds the whole request; `None` for a download, which runs as long as data
    /// keeps coming (a stalled one ends after the idle timeout).
    fn agent(&self, total: Option<Duration>) -> ureq::Agent {
        ureq::Agent::config_builder()
            .user_agent(self.user_agent.as_str())
            .http_status_as_error(false)
            // check_url only sees the first URL; this also refuses a redirect to plain HTTP
            .https_only(self.https_only)
            .tls_config(tls_config())
            .timeout_resolve(Some(RESOLVE_TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(RESPONSE_TIMEOUT))
            .timeout_per_read(Some(self.idle))
            .timeout_global(total)
            .build()
            .into()
    }

    fn check(&self, url: &str) -> Result<(), NetError> {
        if self.https_only { check_url(url).map_err(NetError::Other) } else { Ok(()) }
    }

    /// GET a text answer of at most `limit` bytes within `timeout`. Requests to
    /// api.github.com carry the API's headers, and `github_token` when one is given (it
    /// raises the API's request limit; no other host ever sees it).
    pub fn get_text(&self, url: &str, timeout: Duration, limit: u64, github_token: Option<&str>) -> Result<String, NetError> {
        self.check(url)?;
        let mut req = self.agent(Some(timeout)).get(url);
        if url.starts_with("https://api.github.com/") {
            req = req.header("Accept", "application/vnd.github+json").header("X-GitHub-Api-Version", "2022-11-28");
            if let Some(t) = github_token.map(str::trim).filter(|t| !t.is_empty()) {
                req = req.header("Authorization", format!("Bearer {t}"));
            }
        } else {
            req = req.header("Accept", "application/json, text/plain, */*");
        }
        let mut resp = req.call().map_err(|e| NetError::Other(format!("cannot reach {url}: {e}")))?;
        if !resp.status().is_success() {
            return Err(refuse(url, &resp));
        }
        resp.body_mut().with_config().limit(limit).read_to_string().map_err(|e| NetError::Other(format!("cannot read {url}: {e}")))
    }

    /// Downloads `url` into `out`, refusing more than `limit` bytes; returns (SHA-256 as
    /// lower-case hex, bytes). `progress(done, total)` is called as data arrives; `total`
    /// is the size the server announced.
    pub fn download(&self, url: &str, out: &mut dyn Write, limit: Option<u64>, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<(String, u64), NetError> {
        self.check(url)?;
        let resp = self.agent(None).get(url).header("Accept", "application/octet-stream").call().map_err(|e| NetError::Other(format!("cannot reach {url}: {e}")))?;
        if !resp.status().is_success() {
            return Err(refuse(url, &resp));
        }
        // a compressed answer announces the compressed size, not what is written
        let encoded = header(&resp, "content-encoding").is_some_and(|v| !v.trim().eq_ignore_ascii_case("identity"));
        let total = resp.body().content_length().filter(|_| !encoded);
        let limit = limit.unwrap_or(u64::MAX);
        if let Some(t) = total
            && t > limit
        {
            return Err(NetError::Other(format!("the download is larger than the {limit} bytes expected ({t} bytes)")));
        }
        let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
        let (sha, done) = copy_hashed(&mut reader, out, limit, &mut |d| progress(d, total)).map_err(NetError::Other)?;
        if let Some(t) = total
            && done != t
        {
            return Err(NetError::Other(format!("the download is incomplete ({done} of {t} bytes)")));
        }
        Ok((sha, done))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[test]
    fn only_https_is_fetched() {
        let c = Client::new("test");
        assert!(matches!(c.get_text("http://example.invalid/x", Duration::from_secs(1), 10, None), Err(NetError::Other(_))));
        assert!(matches!(c.download("file:///etc/passwd", &mut std::io::sink(), None, &mut |_, _| {}), Err(NetError::Other(_))));
        assert!(check_url("https://github.com/x").is_ok());
    }

    #[test]
    fn rate_limit_message_names_the_wait() {
        let soon = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 600;
        let text = NetError::RateLimited { host: "api.github.com".into(), reset: Some(soon) }.to_string();
        assert!(text.starts_with("api.github.com has limited"), "{text}");
        assert!(text.contains("about 10 min") || text.contains("about 11 min"), "{text}");
        assert!(NetError::RateLimited { host: "h".into(), reset: None }.to_string().contains("later"));
        assert_eq!(host("https://api.github.com/repos/x?y"), "api.github.com");
    }

    /// A plain-HTTP server on this computer that answers one request with `head`, then
    /// sends `chunks` with `gap` between them, then waits `hold` before closing.
    fn serve(head: String, chunks: Vec<Vec<u8>>, gap: Duration, hold: Duration) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let Ok((mut s, _)) = listener.accept() else { return };
            let mut seen = Vec::new();
            let mut b = [0u8; 1024];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut b) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => seen.extend_from_slice(&b[..n]),
                }
            }
            let _ = s.write_all(head.as_bytes());
            for c in chunks {
                let _ = s.write_all(&c);
                let _ = s.flush();
                std::thread::sleep(gap);
            }
            std::thread::sleep(hold);
        });
        format!("http://{addr}/file")
    }

    fn plain(idle: Duration) -> Client {
        Client { user_agent: "test".into(), idle, https_only: false }
    }

    /// Runs a download in a thread; `None` when it has not ended within `within`.
    fn download_within(client: Client, url: String, within: Duration) -> Option<Result<(String, u64), NetError>> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = tx.send(client.download(&url, &mut out, None, &mut |_, _| {}));
        });
        rx.recv_timeout(within).ok()
    }

    #[test]
    fn a_stalled_download_ends() {
        let url = serve("HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n".into(), vec![b"0123456789".to_vec()], Duration::ZERO, Duration::from_secs(60));
        let got = download_within(plain(Duration::from_millis(300)), url, Duration::from_secs(10)).expect("a download that stops sending must end");
        assert!(got.is_err(), "{got:?}");
    }

    #[test]
    fn a_slow_download_that_keeps_moving_is_not_cut() {
        let chunks: Vec<Vec<u8>> = (0..12).map(|i| vec![b'a' + i as u8]).collect();
        let url = serve("HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n".into(), chunks, Duration::from_millis(100), Duration::ZERO);
        let got = download_within(plain(Duration::from_millis(600)), url, Duration::from_secs(20)).expect("ends");
        let (sha, n) = got.unwrap();
        assert_eq!((sha, n), (crate::sha256_hex(b"abcdefghijkl"), 12));
    }

    #[test]
    fn a_short_download_is_incomplete() {
        let url = serve("HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\n".into(), vec![b"0123456789".to_vec()], Duration::ZERO, Duration::ZERO);
        let got = download_within(plain(Duration::from_secs(5)), url, Duration::from_secs(10)).expect("ends");
        assert!(got.is_err(), "{got:?}");
    }
}
