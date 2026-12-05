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

fn handle(mut s: TcpStream, root: &Path, index: &str) -> io::Result<()> {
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
    match resolve(root, index, target) {
        None => respond(&mut s, "404 Not Found", "text/plain", b"not found", head_only),
        Some(file) => match fs::read(&file) {
            Ok(body) => respond(&mut s, "200 OK", mime(&file), &body, head_only),
            Err(_) => respond(&mut s, "404 Not Found", "text/plain", b"not found", head_only),
        },
    }
}

/// Serves `root` (the page is `index` at `/`) on `listener` until the process ends.
pub fn serve(listener: TcpListener, root: PathBuf, index: String) {
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        let (root, index) = (root.clone(), index.clone());
        std::thread::spawn(move || {
            let _ = handle(stream, &root, &index);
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
    fn decode() {
        assert_eq!(percent_decode("a%20b").as_deref(), Some("a b"));
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%2"), None);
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
