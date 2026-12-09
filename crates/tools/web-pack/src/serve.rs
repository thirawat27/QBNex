//! A small static file server for `qb web --serve`. It listens on 127.0.0.1 only, sends
//! the cross-origin isolation headers the page needs (live keyboard and mouse use a
//! SharedArrayBuffer), and never leaves the folder it serves.

use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn mime(path: &Path) -> &'static str {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "txt" | "qir" | "bas" | "md" => "text/plain; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = hex(*b.get(i + 1)?)?;
            let l = hex(*b.get(i + 2)?)?;
            out.push(h * 16 + l);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The address the browser opens for a page served on `port`. The page name is a file name
/// the user chose, so it is percent-encoded: `#`, `?` and `%` would otherwise cut or change
/// the path `resolve` sees, and `&` or quotes must never reach a shell as text.
pub fn page_url(port: u16, page: &str) -> String {
    let page = if page == "index.html" { String::new() } else { crate::bundle::url_path(page) };
    format!("http://127.0.0.1:{port}/{page}")
}

/// Maps a request target to a file inside `root`. `None` for anything that could leave it.
pub fn resolve(root: &Path, index: &str, target: &str) -> Option<PathBuf> {
    let path = target.split(['?', '#']).next().unwrap_or("");
    let decoded = percent_decode(path)?;
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut p = root.to_path_buf();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            // a drive or stream name (C:, name:stream) is not a plain file name
            x if x.contains(':') => return None,
            x => p.push(x),
        }
    }
    if p == root {
        p.push(index);
    } else if p.is_dir() {
        p.push("index.html");
    }
    // a link inside the folder must not lead out of it
    let real = fs::canonicalize(&p).ok()?;
    let real_root = fs::canonicalize(root).ok()?;
    real.starts_with(real_root).then_some(real)
}

fn respond(s: &mut TcpStream, status: &str, ctype: &str, body: &[u8], head_only: bool) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
Cross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Embedder-Policy: require-corp\r\n\
Cross-Origin-Resource-Policy: same-origin\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
Connection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    if !head_only {
        s.write_all(body)?;
    }
    s.flush()
}

/// Which files the server hands out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// Everything in the folder (the `qb web` output folder holds only the bundle).
    Folder,
    /// Only the page itself: a single HTML file is written next to the sources, and the
    /// rest of that folder is the user's project, not part of the site.
    PageOnly,
}

/// True when the `Host` header names this machine. A page on another site can point its
/// own host name at 127.0.0.1 (DNS rebinding) and would otherwise read what is served here.
fn local_host(head: &str) -> bool {
    let Some(value) = head
        .lines()
        .skip(1)
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("host")).map(|(_, v)| v.trim()))
    else {
        return false;
    };
    let host = if let Some(rest) = value.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        value.rsplit_once(':').map_or(value, |(h, _)| h)
    };
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

fn handle(mut s: TcpStream, root: &Path, index: &str, scope: Scope) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16 * 1024 {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let text = String::from_utf8_lossy(&buf);
    let line = text.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let head_only = method == "HEAD";
    if method != "GET" && !head_only {
        return respond(&mut s, "405 Method Not Allowed", "text/plain", b"method not allowed", head_only);
    }
    if !local_host(&text) {
        return respond(&mut s, "403 Forbidden", "text/plain", b"forbidden", head_only);
    }
    let page = || fs::canonicalize(root.join(index)).ok();
    match resolve(root, index, target).filter(|f| scope == Scope::Folder || Some(f) == page().as_ref()) {
        None => respond(&mut s, "404 Not Found", "text/plain", b"not found", head_only),
        Some(file) => match fs::read(&file) {
            Ok(body) => respond(&mut s, "200 OK", mime(&file), &body, head_only),
            Err(_) => respond(&mut s, "404 Not Found", "text/plain", b"not found", head_only),
        },
    }
}

/// Serves `root` (the page is `index` at `/`) on `listener` until the process ends.
pub fn serve(listener: TcpListener, root: PathBuf, index: String, scope: Scope) {
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        let (root, index) = (root.clone(), index.clone());
        std::thread::spawn(move || {
            let _ = handle(stream, &root, &index, scope);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_types() {
        assert_eq!(mime(Path::new("a/qb_web.wasm")), "application/wasm");
        assert_eq!(mime(Path::new("a.JS")), "text/javascript; charset=utf-8");
        assert_eq!(mime(Path::new("a.unknown")), "application/octet-stream");
    }

    #[test]
    fn only_local_hosts() {
        assert!(local_host("GET / HTTP/1.1\r\nHost: 127.0.0.1:8080\r\n\r\n"));
        assert!(local_host("GET / HTTP/1.1\r\nhost: localhost:8080\r\n\r\n"));
        assert!(local_host("GET / HTTP/1.1\r\nHost: [::1]:8080\r\n\r\n"));
        assert!(local_host("GET / HTTP/1.1\r\nHost: localhost\r\n\r\n"));
        assert!(!local_host("GET / HTTP/1.1\r\nHost: evil.example:8080\r\n\r\n"));
        assert!(!local_host("GET / HTTP/1.1\r\nHost: 127.0.0.1.evil.example\r\n\r\n"));
        assert!(!local_host("GET / HTTP/1.1\r\n\r\n"));
    }

    #[test]
    fn decode() {
        assert_eq!(percent_decode("a%20b").as_deref(), Some("a b"));
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%2"), None);
    }

    #[test]
    fn page_urls_are_encoded_and_resolve() {
        assert_eq!(page_url(80, "index.html"), "http://127.0.0.1:80/");
        let url = page_url(8080, "x&calc&.html");
        assert_eq!(url, "http://127.0.0.1:8080/x%26calc%26.html");
        assert!(!url.contains('&'));

        let t = tempfile::tempdir().unwrap();
        let canon = fs::canonicalize(t.path()).unwrap();
        for name in ["x&calc&.html", "a#b.html", "q?x.html", "100%.html", "two words.html", "\u{e01}.html"] {
            if fs::write(t.path().join(name), "x").is_err() {
                continue; // '?' is not a legal file name on Windows
            }
            let url = page_url(1, name);
            let target = &url["http://127.0.0.1:1".len()..];
            assert_eq!(resolve(t.path(), name, target), Some(canon.join(name)), "{name}");
        }
    }

    #[test]
    fn paths_stay_inside() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("site");
        fs::create_dir_all(root.join("files/d")).unwrap();
        fs::write(root.join("index.html"), "x").unwrap();
        fs::write(root.join("files/d/a b.txt"), "x").unwrap();
        fs::write(t.path().join("secret.txt"), "s").unwrap();
        let canon = fs::canonicalize(&root).unwrap();

        assert_eq!(resolve(&root, "index.html", "/"), Some(canon.join("index.html")));
        assert_eq!(resolve(&root, "index.html", "/index.html?x=1"), Some(canon.join("index.html")));
        assert_eq!(resolve(&root, "index.html", "/files/d/a%20b.txt"), Some(canon.join("files/d/a b.txt")));
        for bad in [
            "/../secret.txt",
            "/files/../../secret.txt",
            "/%2e%2e/secret.txt",
            "/%2E%2E%2Fsecret.txt",
            "/files%2F..%2F..%2Fsecret.txt",
            "/..\\secret.txt",
            "/files\\..\\..\\secret.txt",
            "/C:/Windows/win.ini",
            "/index.html:stream",
            "/%00",
            "/missing.txt",
            "/%",
        ] {
            assert_eq!(resolve(&root, "index.html", bad), None, "{bad}");
        }
    }
}
