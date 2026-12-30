//! HTTP/HTTPS client (ureq + rustls with the Mozilla root store; no
//! OpenSSL). Non-2xx statuses are normal results, not errors.

use std::time::Duration;

/// A finished request.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// "Name: value" lines joined with CR LF, in the order received, as the
    /// bytes received (a value need not be UTF-8).
    pub headers: Vec<u8>,
    pub body: Vec<u8>,
}

/// Upper bound for a response body (larger bodies are an error).
pub const MAX_BODY: u64 = 512 * 1024 * 1024;

/// Sends one request. `headers` holds "Name: value" lines (CR/LF or LF
/// separated, blank lines ignored). `timeout_ms` <= 0 means 30 seconds; it
/// bounds the whole request (connect, send, receive). Redirects (up to 10)
/// are followed, but a body or a method other than GET and HEAD is not
/// repeated to another server: the redirect is then the answer.
#[cfg(target_arch = "wasm32")]
pub fn request(_method: &str, _url: &str, _headers: &str, _body: &[u8], _timeout_ms: i64) -> Result<Response, String> {
    let _ = Duration::ZERO;
    Err("HTTP is not available in a browser build".into())
}

/// Like [`request`], but hands the response body to `on_chunk` piece by piece
/// as it arrives (`false` from `on_chunk` stops reading) and returns the status
/// and the headers. `timeout_ms` bounds reaching the server and each wait for
/// more data, not the whole answer, so a long stream is not cut off.
#[cfg(target_arch = "wasm32")]
pub fn request_stream(
    _method: &str,
    _url: &str,
    _headers: &str,
    _body: &[u8],
    _timeout_ms: i64,
    _on_chunk: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(u16, Vec<u8>), String> {
    Err("HTTP is not available in a browser build".into())
}

/// Like [`request_stream`], but first hands the status and the headers to
/// `on_head` (`false` leaves the body unread) and reads at most `limit` body
/// bytes. For downloads larger than [`MAX_BODY`].
#[cfg(target_arch = "wasm32")]
#[allow(clippy::too_many_arguments)]
pub fn request_stream_head(
    _method: &str,
    _url: &str,
    _headers: &str,
    _body: &[u8],
    _timeout_ms: i64,
    _limit: u64,
    _on_head: &mut dyn FnMut(u16, &[u8]) -> bool,
    _on_chunk: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(u16, Vec<u8>), String> {
    Err("HTTP is not available in a browser build".into())
}

/// qb-net's TLS provider (RustCrypto, pure Rust: no ring or aws-lc), which HTTP and
/// WebSocket connections share.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn tls_provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    use std::sync::{Arc, OnceLock};
    static PROVIDER: OnceLock<Arc<rustls::crypto::CryptoProvider>> = OnceLock::new();
    PROVIDER.get_or_init(|| Arc::new(qb_net::tls::provider())).clone()
}

/// TLS through rustls with [`tls_provider`] and the Mozilla roots.
#[cfg(not(target_arch = "wasm32"))]
fn tls_config(extra_roots: Option<&[u8]>) -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(match extra_roots {
            // Tests: trust exactly the given PEM certificate(s).
            Some(pem) => ureq::tls::RootCerts::new_with_certs(
                &ureq::tls::parse_pem(pem)
                    .filter_map(|i| match i {
                        Ok(ureq::tls::PemItem::Certificate(c)) => Some(c),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            None => ureq::tls::RootCerts::WebPki,
        })
        .unversioned_rustls_crypto_provider(tls_provider())
        .build()
}

/// See the browser variant above for the signature contract.
#[cfg(not(target_arch = "wasm32"))]
pub fn request(method: &str, url: &str, headers: &str, body: &[u8], timeout_ms: i64) -> Result<Response, String> {
    request_with_roots(method, url, headers, body, timeout_ms, None)
}

/// [`request`] that trusts only the PEM certificates in `extra_roots`
/// instead of the Mozilla roots (`None`: the Mozilla roots). For tests.
#[cfg(not(target_arch = "wasm32"))]
pub fn request_with_roots(
    method: &str,
    url: &str,
    headers: &str,
    body: &[u8],
    timeout_ms: i64,
    extra_roots: Option<&[u8]>,
) -> Result<Response, String> {
    let mut resp = open(method, url, headers, body, timeout_ms, extra_roots, false)?;
    let status = resp.status().as_u16();
    let head = head_of(&resp);
    let body = resp.body_mut().with_config().limit(MAX_BODY).read_to_vec().map_err(|e| e.to_string())?;
    Ok(Response { status, headers: head, body })
}

/// See the browser variant above for the contract.
#[cfg(not(target_arch = "wasm32"))]
pub fn request_stream(
    method: &str,
    url: &str,
    headers: &str,
    body: &[u8],
    timeout_ms: i64,
    on_chunk: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(u16, Vec<u8>), String> {
    request_stream_head(method, url, headers, body, timeout_ms, MAX_BODY, &mut |_, _| true, on_chunk)
}

/// See the browser variant above for the contract.
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
pub fn request_stream_head(
    method: &str,
    url: &str,
    headers: &str,
    body: &[u8],
    timeout_ms: i64,
    limit: u64,
    on_head: &mut dyn FnMut(u16, &[u8]) -> bool,
    on_chunk: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(u16, Vec<u8>), String> {
    use std::io::Read;
    let mut resp = open(method, url, headers, body, timeout_ms, None, true)?;
    let status = resp.status().as_u16();
    let head = head_of(&resp);
    if !on_head(status, &head) {
        return Ok((status, head));
    }
    let mut reader = resp.body_mut().with_config().limit(limit).reader();
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 || !on_chunk(&buf[..n]) {
            break;
        }
    }
    Ok((status, head))
}

/// The response headers as "Name: value" lines joined with CR LF.
#[cfg(not(target_arch = "wasm32"))]
fn head_of(resp: &ureq::http::Response<ureq::Body>) -> Vec<u8> {
    let mut head: Vec<u8> = Vec::new();
    for (k, v) in resp.headers() {
        if !head.is_empty() {
            head.extend_from_slice(b"\r\n");
        }
        head.extend_from_slice(k.as_str().as_bytes());
        head.extend_from_slice(b": ");
        head.extend_from_slice(v.as_bytes());
    }
    head
}

/// Sends the request and follows redirects; the body is left unread. With
/// `streaming` the timeout covers connecting, each write, the response head and each
/// read rather than the whole exchange.
#[cfg(not(target_arch = "wasm32"))]
fn open(
    method: &str,
    url: &str,
    headers: &str,
    body: &[u8],
    timeout_ms: i64,
    extra_roots: Option<&[u8]>,
    streaming: bool,
) -> Result<ureq::http::Response<ureq::Body>, String> {
    let timeout = Duration::from_millis(if timeout_ms <= 0 { 30_000 } else { timeout_ms as u64 });
    // the timeout is for the whole request: every redirect gets what is left of it
    let deadline = std::time::Instant::now() + timeout;
    // Redirects are followed here, not by ureq: ureq does not send a body again, so a
    // POST answered with 307 or 308 failed ("redirect failed") instead of being repeated.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent("QBNex")
        .allow_non_standard_methods(true)
        .tls_config(tls_config(extra_roots))
        .build()
        .into();
    let mut method = method.to_ascii_uppercase();
    let mut url = url.to_string();
    let mut body = body;
    let mut redirects = 0;
    // false once a redirect has left the server the caller named
    let mut same_origin = true;
    let mut body_dropped = false;
    // a macro, not a closure: the request builders of the two body kinds are different types
    macro_rules! timed {
        ($c:expr, $left:expr) => {
            if streaming {
                $c.timeout_connect(Some($left))
                    .timeout_send_request(Some($left))
                    .timeout_per_write(Some(timeout))
                    .timeout_recv_response(Some($left))
                    .timeout_per_read(Some(timeout))
            } else {
                $c.timeout_global(Some($left))
            }
        };
    }
    let resp = loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err("timeout".into());
        }
        let b = ureq::http::Request::builder().method(method.as_str()).uri(url.as_str());
        let b = with_headers(b, headers, same_origin, body_dropped)?;
        let resp = if body.is_empty() && !matches!(method.as_str(), "POST" | "PUT" | "PATCH") {
            let req = b.body(()).map_err(|e| e.to_string())?;
            agent.run(timed!(agent.configure_request(req), left).build())
        } else {
            let req = b.body(body).map_err(|e| e.to_string())?;
            agent.run(timed!(agent.configure_request(req), left).build())
        }
        .map_err(|e| e.to_string())?;
        let code = resp.status().as_u16();
        let location = resp.headers().get("location").map(|v| location_text(v.as_bytes()));
        let (true, Some(location)) = (matches!(code, 301 | 302 | 303 | 307 | 308), location) else { break resp };
        redirects += 1;
        if redirects > 10 {
            return Err("too many redirects".into());
        }
        let next = join_url(&url, &location);
        // an encrypted request is not repeated in clear text
        if scheme_of(&url) == "https" && scheme_of(&next) != "https" {
            return Err("redirect from https to an unencrypted address refused".into());
        }
        // 307 and 308 repeat the request, 303 goes on as GET without a body. 301 and 302
        // turn only POST into GET, as browsers do: a PUT or DELETE answered as if it had
        // been done while a GET was sent.
        let as_get = match code {
            303 => true,
            301 | 302 => method == "POST",
            _ => false,
        };
        if origin_of(&url) != origin_of(&next) {
            // a body, or a request that changes something, is not repeated to another
            // server than the one it was sent to: the caller gets the redirect itself
            if !as_get && (!matches!(method.as_str(), "GET" | "HEAD") || !body.is_empty()) {
                break resp;
            }
            same_origin = false;
        }
        url = next;
        if as_get && method != "HEAD" {
            method = "GET".into();
            body = &[];
            body_dropped = true;
        }
    };
    Ok(resp)
}

/// Adds the caller's `headers` (lines of `Name: value`) to a request: without its
/// credentials and `Host` once a redirect left the server it named (`same_origin`
/// false), and without the `Content-*` lines once a redirect dropped the body.
#[cfg(not(target_arch = "wasm32"))]
fn with_headers(mut b: ureq::http::request::Builder, headers: &str, same_origin: bool, body_dropped: bool) -> Result<ureq::http::request::Builder, String> {
    for line in headers.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            return Err(format!("bad header line: {line}"));
        };
        // the caller's credentials and Host are for the server it named, not for one
        // a redirect leads to
        if !same_origin && (is_credential_header(k.trim()) || k.trim().eq_ignore_ascii_case("host")) {
            continue;
        }
        // the body was dropped by a redirect, and with it what described it
        if body_dropped && k.trim().get(..8).is_some_and(|p| p.eq_ignore_ascii_case("content-")) {
            continue;
        }
        b = b.header(k.trim(), v.trim());
    }
    Ok(b)
}

/// The value of header `name` in "Name: value" lines.
pub(crate) fn header(head: &[u8], name: &str) -> Option<String> {
    String::from_utf8_lossy(head).split(['\r', '\n']).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
    })
}

/// Headers that carry the caller's credentials: the standard ones, and by the end of their
/// name those services make up (`X-Api-Key`, `api-key`, `X-Auth-Token`, `PRIVATE-TOKEN`).
#[cfg(not(target_arch = "wasm32"))]
fn is_credential_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(name.as_str(), "authorization" | "cookie" | "proxy-authorization")
        || ["api-key", "apikey", "access-key", "auth-key", "subscription-key", "token", "secret", "auth"].iter().any(|end| name.ends_with(end))
}

/// True when `url` starts with `<scheme>://`. A relative address can hold `://` later on
/// (`/login?next=https://x`), which does not make it absolute.
#[cfg(not(target_arch = "wasm32"))]
fn has_scheme(url: &str) -> bool {
    url.split_once("://").is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// The scheme of `url`, in lower case.
#[cfg(not(target_arch = "wasm32"))]
fn scheme_of(url: &str) -> String {
    url.split_once("://").map_or(String::new(), |(s, _)| s.to_ascii_lowercase())
}

/// Scheme, host and port of `url` (what a redirect must keep for the caller's
/// credentials to go along), in lower case and without the port the scheme has anyway.
#[cfg(not(target_arch = "wasm32"))]
fn origin_of(url: &str) -> String {
    let scheme_end = url.find("://").map_or(0, |p| p + 3);
    let rest = &url[scheme_end..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    // user:password@host is the same server as host
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let scheme = url[..scheme_end].to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "https://" => ":443",
        "http://" => ":80",
        _ => "",
    };
    format!("{scheme}{}", host.strip_suffix(default_port).unwrap_or(host).to_ascii_lowercase())
}

/// The value of a `Location` header as a URL: bytes a URL cannot hold as they are
/// (spaces, UTF-8 text) percent-encoded.
#[cfg(not(target_arch = "wasm32"))]
fn location_text(value: &[u8]) -> String {
    value.trim_ascii().iter().map(|&b| if b.is_ascii_graphic() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `location` of a redirect, made absolute against the URL that was asked for.
#[cfg(not(target_arch = "wasm32"))]
fn join_url(base: &str, location: &str) -> String {
    without_dots(&join_raw(base, location))
}

/// `url` with the "." and ".." parts of its path worked out (RFC 3986 section 5.2.4).
#[cfg(not(target_arch = "wasm32"))]
fn without_dots(url: &str) -> String {
    let scheme_end = url.find("://").map_or(0, |p| p + 3);
    let end = url[scheme_end..].find(['?', '#']).map_or(url.len(), |p| p + scheme_end);
    let Some(start) = url[scheme_end..end].find('/').map(|p| p + scheme_end) else { return url.to_string() };
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = url[start + 1..end].split('/').peekable();
    while let Some(part) = rest.next() {
        if !matches!(part, "." | "..") {
            parts.push(part);
            continue;
        }
        if part == ".." {
            parts.pop();
        }
        // at the end they name a folder
        if rest.peek().is_none() {
            parts.push("");
        }
    }
    format!("{}/{}{}", &url[..start], parts.join("/"), &url[end..])
}

/// [`join_url`] with the dot parts still in it.
#[cfg(not(target_arch = "wasm32"))]
fn join_raw(base: &str, location: &str) -> String {
    if has_scheme(location) {
        return location.to_string();
    }
    // only a query or a fragment: the same path with it
    if location.starts_with(['?', '#']) {
        let keep = base.find(if location.starts_with('?') { &['?', '#'][..] } else { &['#'][..] }).unwrap_or(base.len());
        return format!("{}{location}", &base[..keep]);
    }
    let scheme_end = base.find("://").map_or(0, |p| p + 3);
    // the host ends at the path, or at a query or fragment when there is no path
    let path_start = base[scheme_end..].find(['/', '?', '#']).map_or(base.len(), |p| p + scheme_end);
    if let Some(rest) = location.strip_prefix("//") {
        return format!("{}{rest}", &base[..scheme_end]);
    }
    if location.starts_with('/') {
        return format!("{}{location}", &base[..path_start]);
    }
    // relative to the folder of the path (query and fragment cut off)
    let path = &base[path_start..];
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    let dir = &path[..path.rfind('/').map_or(0, |p| p + 1)];
    let dir = if dir.is_empty() { "/" } else { dir };
    format!("{}{dir}{location}", &base[..path_start])
}

#[doc(hidden)]
pub mod testserver {
    //! A tiny in-process HTTP/1.1 server for tests (no internet needed),
    //! also reachable from BASIC through `qb_ext_test_http_server`.
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// Serves `count` requests on 127.0.0.1 in a thread; each response
    /// echoes the method, path, a request header and the body. Returns the
    /// base URL ("http://127.0.0.1:port").
    /// An empty string when no port can be bound. Malformed requests are
    /// dropped: the server thread never panics (with panic=abort that
    /// would end the BASIC program).
    pub fn start(count: usize) -> String {
        let Ok(l) = TcpListener::bind("127.0.0.1:0") else { return String::new() };
        let Ok(port) = l.local_addr().map(|a| a.port()) else { return String::new() };
        std::thread::spawn(move || {
            for _ in 0..count {
                let Ok((s, _)) = l.accept() else { return };
                let Ok(clone) = s.try_clone() else { continue };
                let mut r = BufReader::new(clone);
                let mut line = String::new();
                if r.read_line(&mut line).is_err() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("").to_string();
                let (mut len, mut xtest) = (0usize, String::new());
                let mut bad = false;
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).is_err() {
                        bad = true;
                        break;
                    }
                    let h = h.trim_end();
                    if h.is_empty() {
                        break;
                    }
                    let (k, v) = h.split_once(':').unwrap_or((h, ""));
                    if k.eq_ignore_ascii_case("content-length") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    if k.eq_ignore_ascii_case("x-test") {
                        xtest = v.trim().to_string();
                    }
                }
                if bad {
                    continue;
                }
                let mut body = vec![0; len.min(64 * 1024 * 1024)];
                if r.read_exact(&mut body).is_err() {
                    continue;
                }
                let mut s = s;
                if path == "/redirect" {
                    let _ = s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                if path == "/slow" {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                }
                let status = if path == "/missing" { "404 Not Found" } else { "200 OK" };
                let mut payload = format!("{method} {path} x-test={xtest} body=").into_bytes();
                payload.extend_from_slice(&body);
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nX-Server: qb-test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&payload);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    /// A request as the scripted server received it (header names in lower case).
    #[derive(Debug, Clone, Default)]
    pub struct Seen {
        pub method: String,
        pub path: String,
        pub headers: Vec<(String, String)>,
        pub body: Vec<u8>,
    }

    impl Seen {
        /// The value of header `name` (any case), if it was sent.
        pub fn header(&self, name: &str) -> Option<&str> {
            self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
        }
    }

    /// One scripted answer: status, content type, body pieces (each written and
    /// flushed on its own, `gap` apart) and whether to drop the connection after
    /// the first piece although more was announced.
    pub struct Script {
        pub status: u16,
        pub content_type: String,
        pub pieces: Vec<Vec<u8>>,
        pub cut: bool,
        pub gap: std::time::Duration,
    }

    /// Answers the given replies in order, one per request, and sends every
    /// request it received back through the channel. Returns the base URL
    /// ("http://127.0.0.1:port"; empty when no port can be bound).
    pub fn start_scripted(replies: Vec<(u16, String, Vec<Vec<u8>>, bool)>) -> (String, std::sync::mpsc::Receiver<Seen>) {
        let count = replies.len();
        let mut replies = replies.into_iter();
        serve(count, move |_| {
            let (status, content_type, pieces, cut) = replies.next().unwrap_or_default();
            Script { status, content_type, pieces, cut, gap: std::time::Duration::ZERO }
        })
    }

    /// Serves `count` requests in a thread, answering each with what `answer`
    /// makes of it. Malformed requests are dropped without an answer; the thread
    /// never panics (with panic=abort that would end the BASIC program).
    pub fn serve(count: usize, mut answer: impl FnMut(&Seen) -> Script + Send + 'static) -> (String, std::sync::mpsc::Receiver<Seen>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let Ok(l) = TcpListener::bind("127.0.0.1:0") else { return (String::new(), rx) };
        let Ok(port) = l.local_addr().map(|a| a.port()) else { return (String::new(), rx) };
        std::thread::spawn(move || {
            for _ in 0..count {
                let Ok((s, _)) = l.accept() else { return };
                let Some(seen) = read_request(&s) else { continue };
                let script = answer(&seen);
                let _ = tx.send(seen);
                let _ = write_script(s, &script);
            }
        });
        (format!("http://127.0.0.1:{port}"), rx)
    }

    fn read_request(s: &std::net::TcpStream) -> Option<Seen> {
        let mut r = BufReader::new(s.try_clone().ok()?);
        let mut line = String::new();
        r.read_line(&mut line).ok()?;
        let mut parts = line.split_whitespace();
        let mut seen = Seen { method: parts.next()?.to_string(), path: parts.next()?.to_string(), ..Seen::default() };
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).ok()? == 0 {
                return None;
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            let (k, v) = h.split_once(':').unwrap_or((h, ""));
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            }
            seen.headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
        seen.body = vec![0; len.min(64 * 1024 * 1024)];
        r.read_exact(&mut seen.body).ok()?;
        Some(seen)
    }

    fn write_script(mut s: std::net::TcpStream, script: &Script) -> std::io::Result<()> {
        let reason = match script.status {
            200 => "OK",
            400..=499 => "Client Error",
            _ => "Server Error",
        };
        let total: usize = script.pieces.iter().map(Vec::len).sum();
        // a cut answer announces more than it sends, so the client sees it end early
        let announced = if script.cut { total + 1 } else { total };
        let head = format!(
            "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {announced}\r\nConnection: close\r\n\r\n",
            script.status, script.content_type
        );
        s.write_all(head.as_bytes())?;
        s.flush()?;
        for (i, piece) in script.pieces.iter().enumerate() {
            if i > 0 {
                if script.cut {
                    break;
                }
                std::thread::sleep(script.gap);
            }
            s.write_all(piece)?;
            s.flush()?;
        }
        s.shutdown(std::net::Shutdown::Write)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn get_post_status_headers_redirect() {
        let base = testserver::start(5);
        let r = request("GET", &format!("{base}/hello?a=1"), "X-Test: yes\n", b"", 5000).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"GET /hello?a=1 x-test=yes body=");
        assert!(String::from_utf8_lossy(&r.headers).contains("x-server: qb-test"));
        let r = request("post", &format!("{base}/p"), "Content-Type: text/plain\r\n", b"data\x00\xff", 5000).unwrap();
        assert_eq!(r.body, b"POST /p x-test= body=data\x00\xff");
        let r = request("GET", &format!("{base}/missing"), "", b"", 5000).unwrap();
        assert_eq!(r.status, 404);
        let r = request("GET", &format!("{base}/redirect"), "", b"", 5000).unwrap();
        assert_eq!((r.status, r.body.as_slice()), (200, &b"GET /target x-test= body="[..]));
        assert!(request("GET", &format!("{base}/x"), "no colon", b"", 5000).unwrap_err().contains("bad header"));
    }

    #[test]
    fn a_moved_put_is_repeated_and_a_moved_post_becomes_get() {
        let base = testserver::start(6);
        let send = |method: &str| request(method, &format!("{base}/redirect"), "", b"new", 5000).unwrap().body;
        assert_eq!(send("PUT"), b"PUT /target x-test= body=new");
        assert_eq!(send("DELETE"), b"DELETE /target x-test= body=new");
        assert_eq!(send("POST"), b"GET /target x-test= body=");
    }

    /// The test server is reachable from BASIC; a malformed request
    /// (non-UTF-8 request line, early close) must not kill it (with
    /// panic=abort a panic in its thread aborts the whole program).
    #[test]
    fn test_server_survives_malformed_requests() {
        use std::io::Write;
        let base = testserver::start(3);
        let addr = base.trim_start_matches("http://").to_string();
        let mut s = std::net::TcpStream::connect(&addr).unwrap();
        s.write_all(b"\xff\xfe GET / HTTP/1.1\r\n\r\n").unwrap();
        drop(s);
        let s = std::net::TcpStream::connect(&addr).unwrap();
        drop(s); // connect and close without a request
        let r = request("GET", &format!("{base}/after"), "", b"", 5000).unwrap();
        assert_eq!(r.body, b"GET /after x-test= body=");
    }

    #[test]
    fn timeout_and_refused() {
        let base = testserver::start(1);
        let e = request("GET", &format!("{base}/slow"), "", b"", 300).unwrap_err();
        assert!(e.to_lowercase().contains("timeout") || e.to_lowercase().contains("timed out"), "{e}");
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        assert!(request("GET", &format!("http://127.0.0.1:{port}/"), "", b"", 2000).is_err());
        assert!(request("GET", "not a url", "", b"", 2000).is_err());
    }

    #[test]
    fn a_server_that_stops_reading_ends_a_streamed_request() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        // accepts and never reads: the socket buffers fill up long before 64 MB
        let server = std::thread::spawn(move || l.accept().map(|(s, _)| s));
        let start = std::time::Instant::now();
        let e = open("POST", &url, "", &vec![b'x'; 64 << 20], 500, None, true).unwrap_err();
        assert!(e.to_lowercase().contains("timeout"), "{e}");
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
        drop(server.join());
    }

    #[test]
    fn credential_headers_are_known_by_their_names() {
        for h in ["Authorization", "cookie", "X-Api-Key", "x-goog-api-key", "api-key", "X-Auth-Token", "PRIVATE-TOKEN", "X-Client-Secret", "X-Auth-Key", "Ocp-Apim-Subscription-Key"] {
            assert!(is_credential_header(h), "{h}");
        }
        for h in ["Accept", "Content-Type", "User-Agent", "X-Request-Id", "Idempotency-Key", "Author"] {
            assert!(!is_credential_header(h), "{h}");
        }
    }

    /// The test server's key: qb-net's provider verifies only, so the server signs with
    /// the P-256 key of tests_data/ here.
    #[derive(Debug)]
    struct ServerKeys;

    #[derive(Clone, Debug)]
    struct ServerKey(p256::ecdsa::SigningKey);

    impl rustls::crypto::KeyProvider for ServerKeys {
        fn load_private_key(
            &self,
            key: rustls::pki_types::PrivateKeyDer<'static>,
        ) -> Result<std::sync::Arc<dyn rustls::sign::SigningKey>, rustls::Error> {
            use p256::pkcs8::DecodePrivateKey;
            let k = p256::ecdsa::SigningKey::from_pkcs8_der(key.secret_der()).map_err(|e| rustls::Error::General(e.to_string()))?;
            Ok(std::sync::Arc::new(ServerKey(k)))
        }
    }

    impl rustls::sign::SigningKey for ServerKey {
        fn choose_scheme(&self, offered: &[rustls::SignatureScheme]) -> Option<Box<dyn rustls::sign::Signer>> {
            offered
                .contains(&rustls::SignatureScheme::ECDSA_NISTP256_SHA256)
                .then(|| Box::new(self.clone()) as Box<dyn rustls::sign::Signer>)
        }

        fn algorithm(&self) -> rustls::SignatureAlgorithm {
            rustls::SignatureAlgorithm::ECDSA
        }
    }

    impl rustls::sign::Signer for ServerKey {
        fn sign(&self, message: &[u8]) -> Result<Vec<u8>, rustls::Error> {
            use p256::ecdsa::signature::Signer as _;
            let sig: p256::ecdsa::Signature = self.0.sign(message);
            Ok(sig.to_der().as_bytes().to_vec())
        }

        fn scheme(&self) -> rustls::SignatureScheme {
            rustls::SignatureScheme::ECDSA_NISTP256_SHA256
        }
    }

    /// The self-signed P-256 certificate for 127.0.0.1 of [`server_config`].
    pub(crate) const CERT: &[u8] = include_bytes!("../tests_data/cert.pem");

    /// A TLS server with qb-net's provider, for tests.
    pub(crate) fn server_config() -> std::sync::Arc<rustls::ServerConfig> {
        use rustls::pki_types::pem::PemObject;
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        use std::sync::Arc;

        let key_pem = include_bytes!("../tests_data/key.pem");
        let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(CERT).map(Result::unwrap).collect();
        let key = PrivateKeyDer::from_pem_slice(key_pem).unwrap();
        static SERVER_KEYS: ServerKeys = ServerKeys;
        let provider = Arc::new(rustls::crypto::CryptoProvider { key_provider: &SERVER_KEYS, ..qb_net::tls::provider() });
        Arc::new(
            rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(certs, key)
                .unwrap(),
        )
    }

    /// HTTPS end to end with qb-net's provider on both sides.
    #[test]
    fn https_with_qb_net_provider() {
        use std::io::{Read, Write};

        let config = server_config();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((tcp, _)) = l.accept() else { return };
                let Ok(conn) = rustls::ServerConnection::new(config.clone()) else { return };
                let mut tls = rustls::StreamOwned::new(conn, tcp);
                let mut req = Vec::new();
                let mut buf = [0u8; 1024];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match tls.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => req.extend_from_slice(&buf[..n]),
                    }
                }
                let body = b"secure hello";
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = tls.write_all(head.as_bytes());
                let _ = tls.write_all(body);
                tls.conn.send_close_notify();
                let _ = tls.flush();
            }
        });
        let url = format!("https://127.0.0.1:{port}/");
        let r = request_with_roots("GET", &url, "", b"", 10_000, Some(CERT)).unwrap();
        assert_eq!((r.status, r.body.as_slice()), (200, &b"secure hello"[..]));
        // With the public roots the self-signed server is rejected.
        let e = request("GET", &url, "", b"", 10_000).unwrap_err();
        assert!(e.to_lowercase().contains("certificate") || e.to_lowercase().contains("issuer"), "{e}");
    }

    /// Real certificate chain against the Mozilla roots (needs internet;
    /// run by hand: cargo test -p qb-ext public_https -- --ignored).
    #[test]
    #[ignore]
    fn public_https() {
        let r = request("GET", "https://example.com/", "", b"", 15_000).unwrap();
        assert_eq!(r.status, 200);
        assert!(String::from_utf8_lossy(&r.body).contains("Example Domain"));
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod redirect_tests {
    use super::{is_credential_header, join_url, origin_of, request_with_roots};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// Answers one request with `response` and returns the request's head.
    fn one_shot(response: String) -> (u16, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut head = String::new();
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line.trim_end().is_empty() {
                    break;
                }
                head.push_str(&line);
            }
            // Read the request body too: closing a socket with unread data makes
            // Windows reset the connection, and the client may then lose the
            // response (os error 10053) before it reads it.
            let len = head
                .lines()
                .find_map(|h| h.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse::<u64>().ok()))
                .unwrap_or(0);
            let _ = std::io::copy(&mut std::io::Read::take(&mut r, len), &mut std::io::sink());
            s.write_all(response.as_bytes()).unwrap();
            let _ = s.shutdown(std::net::Shutdown::Write);
            head
        });
        (port, t)
    }

    #[test]
    fn credentials_and_body_stay_with_the_server_they_were_sent_to() {
        let (other, seen_by_other) = one_shot("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into());
        // another port is another origin
        let (first, _) = one_shot(format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:{other}/t\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ));
        let headers = "Authorization: Bearer SECRET\nCookie: id=1\nX-Api-Key: SECRET\nx-goog-api-key: SECRET\nHost: named.example\nX-Test: kept";
        // the body may not go along, so the program gets the redirect itself
        let r = request_with_roots("POST", &format!("http://127.0.0.1:{first}/a"), headers, b"private body", 5000, None).unwrap();
        assert_eq!(r.status, 307);
        assert!(String::from_utf8_lossy(&r.headers).contains(&format!("location: http://127.0.0.1:{other}/t")));
        // a POST that goes on as GET does reach the other server, without either
        let (first, _) = one_shot(moved(302, other));
        let r = request_with_roots("POST", &format!("http://127.0.0.1:{first}/a"), headers, b"private body", 5000, None).unwrap();
        assert_eq!(r.status, 200);
        let head = seen_by_other.join().unwrap().to_ascii_lowercase();
        assert!(head.starts_with("get /t "), "{head}");
        assert!(!head.contains("authorization") && !head.contains("cookie") && !head.contains("secret"), "{head}");
        assert!(!head.contains("named.example"), "{head}");
        assert!(head.contains("x-test: kept"), "{head}");
        assert!(!head.contains("content-length: 12"), "{head}");
    }

    /// The answer of a server that has moved to port `to`.
    fn moved(code: u16, to: u16) -> String {
        format!("HTTP/1.1 {code} Moved\r\nLocation: http://127.0.0.1:{to}/t\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    }

    /// A request that changes something is not turned into a GET of another server,
    /// which would report success for what was never done.
    #[test]
    fn a_change_is_not_followed_to_another_server() {
        for (method, code) in [("DELETE", 307), ("DELETE", 301), ("PUT", 302), ("PUT", 308), ("PATCH", 301), ("POST", 308), ("DELETE", 303)] {
            let (first, _) = one_shot(moved(code, 1));
            let r = request_with_roots(method, &format!("http://127.0.0.1:{first}/a"), "", b"", 5000, None);
            if code == 303 {
                // 303: done, the answer to read is over there
                assert!(r.is_err(), "{method} {code}");
            } else {
                assert_eq!(r.unwrap().status, code, "{method}");
            }
        }
        for method in ["GET", "HEAD"] {
            let (other, seen) = one_shot("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into());
            let (first, _) = one_shot(moved(307, other));
            assert_eq!(request_with_roots(method, &format!("http://127.0.0.1:{first}/a"), "", b"", 5000, None).unwrap().status, 200);
            assert!(seen.join().unwrap().starts_with(&format!("{method} /t ")));
        }
    }

    #[test]
    fn origins_and_credential_headers() {
        assert_eq!(origin_of("HTTPS://Example.com:8443/a?b"), "https://example.com:8443");
        assert_eq!(origin_of("http://user:pw@h/x"), "http://h");
        assert_ne!(origin_of("http://h/x"), origin_of("https://h/x"));
        assert_ne!(origin_of("http://h/x"), origin_of("http://h:81/x"));
        // the port of the scheme, written out, is the same server
        assert_eq!(origin_of("https://h:443/x"), origin_of("https://h/x"));
        assert_eq!(origin_of("HTTP://h:80"), origin_of("http://h/x"));
        assert_eq!(origin_of("https://[::1]:443/x"), origin_of("https://[::1]/x"));
        assert_ne!(origin_of("https://h:80/x"), origin_of("https://h/x"));
        assert_ne!(origin_of("http://h:443/x"), origin_of("http://h/x"));
        assert!(is_credential_header("authorization") && is_credential_header("COOKIE") && is_credential_header("Proxy-Authorization"));
        assert!(is_credential_header("X-API-Key") && is_credential_header("x-goog-api-key"));
        assert!(!is_credential_header("Accept"));
    }

    #[test]
    fn redirect_locations_become_absolute() {
        assert_eq!(join_url("http://h:8/a/b?q", "/x"), "http://h:8/x");
        assert_eq!(join_url("http://h:8/a/b?q", "c"), "http://h:8/a/c");
        assert_eq!(join_url("http://h", "c"), "http://h/c");
        assert_eq!(join_url("https://h/a", "//o/p"), "https://o/p");
        assert_eq!(join_url("http://h/a", "https://o/p"), "https://o/p");
        assert_eq!(join_url("https://h/a", "/login?next=https://o/x"), "https://h/login?next=https://o/x");
        // only a query or a fragment: the same path
        assert_eq!(join_url("http://h/a/b?x=1", "?page=2"), "http://h/a/b?page=2");
        assert_eq!(join_url("http://h/a/b?x=1#top", "#end"), "http://h/a/b?x=1#end");
        assert_eq!(join_url("http://h", "?q"), "http://h?q");
        // a base with a query or fragment but no path: the host ends there
        assert_eq!(join_url("http://h?x=1", "c"), "http://h/c");
        assert_eq!(join_url("http://h#f", "/c"), "http://h/c");
        assert_eq!(join_url("http://h:8?x=/y", "c"), "http://h:8/c");
        // "." and ".." are worked out (RFC 3986 section 5.4), but not in the query
        assert_eq!(join_url("http://h/b/c/d?q", "../x/./e?a=../b"), "http://h/b/x/e?a=../b");
        assert_eq!(join_url("http://h/b/c/d", "../../../g"), "http://h/g");
        assert_eq!(join_url("http://h/b/c/d", ".."), "http://h/b/");
        assert_eq!(join_url("http://h/b/c/d", "."), "http://h/b/c/");
        assert_eq!(join_url("http://h/b", "/./g/../x//y"), "http://h/x//y");
        assert_eq!(join_url("http://h/b", "http://o/a/../g#../f"), "http://o/g#../f");
        assert_eq!(join_url("http://h/b", "http://o"), "http://o");
        assert_eq!(join_url("http://h/b", "..g/g..h/g."), "http://h/..g/g..h/g.");
    }

    /// A Location with bytes a URL may not hold as they are is followed, encoded.
    #[test]
    fn a_redirect_to_utf8_text_is_followed() {
        let (other, seen) = one_shot("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into());
        let (first, _) = one_shot(format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{other}/\u{e01} b%20\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
        assert_eq!(request_with_roots("GET", &format!("http://127.0.0.1:{first}/a"), "", b"", 5000, None).unwrap().status, 200);
        let head = seen.join().unwrap();
        assert!(head.starts_with("GET /%E0%B8%81%20b%20 "), "{head}");
    }
}
