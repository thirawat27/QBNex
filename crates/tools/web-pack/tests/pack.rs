//! Runs the real `qb-web-pack` binary against a stand-in runtime folder and a stand-in
//! `qb` that copies the source to the QIR output (the packer does not read the QIR).

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_qb-web-pack");

struct Env {
    _t: tempfile::TempDir,
    root: PathBuf,
    runtime: PathBuf,
    qb: PathBuf,
}

#[cfg(unix)]
fn make_executable(p: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}
#[cfg(not(unix))]
fn make_executable(_: &std::path::Path) {}

fn env() -> Env {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().to_path_buf();
    let runtime = root.join("runtime");
    fs::create_dir_all(&runtime).unwrap();
    fs::write(runtime.join("qb_web.wasm"), b"\0asm\x01\0\0\0").unwrap();
    fs::write(runtime.join("qbnex.js"), "export const QBNex = {};\n").unwrap();
    fs::write(runtime.join("worker.js"), "import { QBNex } from './qbnex.js';\nfetch('qb_web.wasm');\n").unwrap();
    fs::write(runtime.join("player.js"), "import { QBNex } from './qbnex.js';\nconsole.log('player');\n").unwrap();
    fs::write(
        runtime.join("template.html"),
        "<!doctype html><html><head><title>{{TITLE}}</title></head><body>\
<qbnex-player src=\"{{BUNDLE}}\"></qbnex-player><script type=\"module\" src=\"player.js\"></script></body></html>",
    )
    .unwrap();
    // the stand-in compiler is called as: qb <source> --emit-ir -o <out> --quiet
    let qb = if cfg!(windows) {
        let p = root.join("fake_qb.cmd");
        fs::write(&p, "@echo off\r\ncopy /y %1 %4 >nul\r\n").unwrap();
        p
    } else {
        let p = root.join("fake_qb.sh");
        fs::write(&p, "#!/bin/sh\ncp \"$1\" \"$4\"\n").unwrap();
        make_executable(&p);
        p
    };
    Env { _t: t, root, runtime, qb }
}

fn pack(e: &Env, args: &[&str]) -> Output {
    Command::new(BIN)
        .arg("--qb")
        .arg(&e.qb)
        .arg("--runtime")
        .arg(&e.runtime)
        .args(args)
        .current_dir(&e.root)
        .env_remove("QBNEX_SUBCOMMAND")
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn program(e: &Env) -> PathBuf {
    let p = e.root.join("game.bas");
    fs::write(&p, "OPEN \"levels/l1.dat\" FOR INPUT AS #1\nOPEN \"save.txt\" FOR OUTPUT AS #2\nOPEN \"gone.dat\" FOR INPUT AS #3\n").unwrap();
    fs::create_dir_all(e.root.join("levels")).unwrap();
    fs::write(e.root.join("levels/l1.dat"), "LEVEL ONE").unwrap();
    p
}

/// `--data .` names the folder the output goes to: a second run must not take the first
/// one's output for data.
#[test]
fn a_second_run_does_not_pack_the_first_output() {
    let e = env();
    let dir = e.root.join("proj");
    fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("game.bas");
    fs::write(&prog, "CLS\n").unwrap();
    fs::write(dir.join("a.dat"), "x").unwrap();
    let run = |extra: &[&str]| {
        let mut args = vec![prog.to_str().unwrap(), "-d", dir.to_str().unwrap()];
        args.extend(extra);
        let o = pack(&e, &args);
        assert!(o.status.success(), "{}", text(&o.stderr));
    };
    let files = || fs::read_to_string(dir.join("game_web/qbnex.json")).unwrap();
    run(&[]);
    let first = files();
    run(&[]);
    assert_eq!(files(), first);
    // one page, twice: the same size, without the folder made before
    run(&["-s"]);
    let page = fs::read(dir.join("game.html")).unwrap();
    assert!(page.len() < 20_000, "{}", page.len());
    run(&["-s"]);
    assert_eq!(fs::read(dir.join("game.html")).unwrap().len(), page.len());
    // and the folder without the page
    run(&[]);
    assert_eq!(files(), first);
}

#[test]
fn folder_output() {
    let e = env();
    let prog = program(&e);
    let o = pack(&e, &[prog.to_str().unwrap(), "-d", "levels", "-t", "My <Game>"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let out = e.root.join("game_web");
    for f in ["index.html", "prog.qir", "qbnex.json", "qb_web.wasm", "qbnex.js", "worker.js", "player.js", "files/levels/l1.dat"] {
        assert!(out.join(f).is_file(), "missing {f}");
    }
    assert!(!out.join("template.html").exists());
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("<title>My &lt;Game&gt;</title>"), "{index}");
    assert!(index.contains("src=\"qbnex.json\""));
    let j: serde_json::Value = serde_json::from_str(&fs::read_to_string(out.join("qbnex.json")).unwrap()).unwrap();
    assert_eq!(j["format"], 1);
    assert_eq!(j["program"], "prog.qir");
    assert_eq!(j["title"], "My <Game>");
    assert_eq!(j["persist"], "game");
    assert_eq!(j["files"][0]["path"], "levels/l1.dat");
    assert_eq!(j["files"][0]["url"], "files/levels/l1.dat");
    assert_eq!(j["files"][0]["size"], 9);
    assert!(fs::read_to_string(out.join("prog.qir")).unwrap().contains("OPEN"));
    // the data file that exists is not reported; the missing one and only it is
    let err = text(&o.stderr);
    assert!(err.contains("gone.dat") && !err.contains("l1.dat") && !err.contains("save.txt"), "{err}");
}

#[test]
fn folder_output_rerun_drops_stale_data() {
    let e = env();
    let prog = program(&e);
    let a = pack(&e, &[prog.to_str().unwrap(), "-d", "levels", "-o", "site", "--no-persist"]);
    assert!(a.status.success(), "{}", text(&a.stderr));
    assert!(e.root.join("site/files/levels/l1.dat").is_file());
    let b = pack(&e, &[prog.to_str().unwrap(), "-o", "site"]);
    assert!(b.status.success());
    assert!(!e.root.join("site/files").exists());
    let j: serde_json::Value = serde_json::from_str(&fs::read_to_string(e.root.join("site/qbnex.json")).unwrap()).unwrap();
    assert!(j["persist"].is_string());
    assert_eq!(j["files"].as_array().unwrap().len(), 0);
}

#[test]
fn refuses_a_folder_that_is_not_its_own() {
    let e = env();
    let prog = program(&e);
    fs::create_dir_all(e.root.join("mine")).unwrap();
    fs::write(e.root.join("mine/notes.txt"), "keep").unwrap();
    let o = pack(&e, &[prog.to_str().unwrap(), "-o", "mine"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(e.root.join("mine/notes.txt").exists());
    assert!(!e.root.join("mine/index.html").exists());
}

/// `game.html` next to `game.bas` may be a page someone wrote: only a page this tool made
/// is replaced without being asked for by name.
#[test]
fn a_page_of_someone_else_is_not_overwritten() {
    let e = env();
    let prog = program(&e);
    let page = e.root.join("game.html");
    fs::write(&page, "<h1>my own page</h1>").unwrap();
    let o = pack(&e, &[prog.to_str().unwrap(), "-s"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o.stderr));
    assert!(text(&o.stderr).contains("game.html") && text(&o.stderr).contains("-o"), "{}", text(&o.stderr));
    assert_eq!(fs::read_to_string(&page).unwrap(), "<h1>my own page</h1>");
    // named with -o it is replaced, and from then on it is this tool's page
    for args in [&["-o", "game.html"][..], &["-s"]] {
        let mut all = vec![prog.to_str().unwrap()];
        all.extend(args);
        let o = pack(&e, &all);
        assert!(o.status.success(), "{}", text(&o.stderr));
    }
    assert!(fs::read_to_string(&page).unwrap().contains("QBNEX_INLINE"));
}

/// The output's `files/` is emptied by every run, so what this run reads must not be there.
#[test]
fn data_inside_the_output_is_not_deleted() {
    let e = env();
    let prog = program(&e);
    let o = pack(&e, &[prog.to_str().unwrap(), "-d", "levels"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let data = e.root.join("game_web/files/levels/l1.dat");
    for dir in ["game_web/files/levels", "game_web/../game_web/files", "game_web"] {
        let o = pack(&e, &[prog.to_str().unwrap(), "-d", dir]);
        assert_eq!(o.status.code(), Some(1), "{dir}: {}", text(&o.stderr));
        assert!(text(&o.stderr).contains("every run empties"), "{dir}: {}", text(&o.stderr));
        assert_eq!(fs::read_to_string(&data).unwrap(), "LEVEL ONE", "{dir}");
    }
    // the program itself
    let inside = e.root.join("game_web/files/levels/game.bas");
    fs::copy(&prog, &inside).unwrap();
    let o = pack(&e, &[inside.to_str().unwrap(), "-o", "game_web"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o.stderr));
    assert!(inside.is_file());
}

#[test]
fn single_file_output() {
    let e = env();
    let prog = program(&e);
    let o = pack(&e, &[prog.to_str().unwrap(), "-s", "-d", "levels", "--no-persist"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let page = fs::read_to_string(e.root.join("game.html")).unwrap();
    assert!(!page.contains("src=\"player.js\""));
    assert!(page.contains("console.log('player')"));
    assert!(page.contains("AGFzbQEAAAA="), "wasm base64");
    assert!(page.contains("Blob"));
    assert!(page.contains("src=\"data:application/json;base64,"));
    // the bundle in the data URL holds the QIR and the file inline
    let b64 = page.split("src=\"data:application/json;base64,").nth(1).unwrap().split('"').next().unwrap();
    let json = decode(b64);
    let j: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert!(j["qir"].as_str().unwrap().contains("OPEN"));
    assert!(j["persist"].is_null());
    assert_eq!(j["files"][0]["data"], "TEVWRUwgT05F");
    assert!(j["files"][0].get("url").is_none());
    // no other file next to it
    assert!(!e.root.join("game_web").exists());
}

#[test]
fn html_output_name_means_single_file() {
    let e = env();
    let prog = program(&e);
    let o = pack(&e, &[prog.to_str().unwrap(), "-o", "out/page.html"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(e.root.join("out/page.html").is_file());
}

#[test]
fn clear_errors() {
    let e = env();
    let prog = program(&e);
    // no such source
    let o = pack(&e, &["nothing.bas"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o.stderr).contains("no such file"));
    // no such data folder
    let o = pack(&e, &[prog.to_str().unwrap(), "-d", "nope"]);
    assert_eq!(o.status.code(), Some(1));
    // runtime folder without player.js
    fs::remove_file(e.runtime.join("player.js")).unwrap();
    let o = pack(&e, &[prog.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o.stderr).contains("player.js"), "{}", text(&o.stderr));
    // bad command line (the long forms of the old spelling are gone)
    for bad in ["--bogus", "--single-file", "--serve"] {
        let o = pack(&e, &[bad]);
        assert_eq!(o.status.code(), Some(2), "{bad}");
    }
}

#[test]
fn compiler_failure_writes_nothing() {
    let e = env();
    let prog = program(&e);
    let bad = if cfg!(windows) { e.root.join("bad_qb.cmd") } else { e.root.join("bad_qb.sh") };
    fs::write(&bad, if cfg!(windows) { "@echo off\r\nexit /b 1\r\n" } else { "#!/bin/sh\nexit 1\n" }).unwrap();
    make_executable(&bad);
    let o = Command::new(BIN)
        .args(["--qb", bad.to_str().unwrap(), "--runtime", e.runtime.to_str().unwrap(), prog.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(!e.root.join("game_web").exists());
}

fn get(port: u16, request: &str) -> String {
    // Once, on a heavily loaded Windows machine, a connection was reset before the reply
    // (os error 10054). It did not happen again in 30 runs, so a reset gets one more try;
    // any other error, or a second reset, still fails the test.
    let once = || -> std::io::Result<Vec<u8>> {
        let mut s = TcpStream::connect(("127.0.0.1", port))?;
        s.write_all(request.as_bytes())?;
        let mut r = Vec::new();
        s.read_to_end(&mut r)?;
        Ok(r)
    };
    let r = match once() {
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => once().unwrap(),
        other => other.unwrap(),
    };
    String::from_utf8_lossy(&r).into_owned()
}

/// The server under test; killed on drop so a failed assertion cannot leave it running
/// (a live server keeps `cargo test` waiting).
struct Server(std::process::Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts `qb-web-pack ... -r` (the browser is not opened) and returns the server and the port.
fn start_run(e: &Env, args: &[&str]) -> (Server, u16) {
    let mut child = Command::new(BIN)
        .args(["--qb", e.qb.to_str().unwrap(), "--runtime", e.runtime.to_str().unwrap()])
        .args(args)
        .current_dir(&e.root)
        .env("QB_WEB_NO_BROWSER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    let mut port = 0u16;
    for _ in 0..5 {
        let mut l = String::new();
        if lines.read_line(&mut l).unwrap() == 0 {
            break;
        }
        if let Some(rest) = l.strip_prefix("Serving http://127.0.0.1:") {
            port = rest.split('/').next().unwrap().parse().unwrap();
            break;
        }
    }
    assert_ne!(port, 0, "the server did not announce itself");
    // The pipe closes when the reader is dropped; the server must keep serving after that
    // (it prints one more line when there is no browser to open).
    drop(lines);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut server = Server(child);
    assert!(server.0.try_wait().unwrap().is_none(), "the server stopped once its output was no longer read");
    (server, port)
}

#[test]
fn run_serves_with_isolation_headers_and_stays_in_the_folder() {
    let e = env();
    let prog = program(&e);
    fs::write(e.root.join("secret.txt"), "TOPSECRET").unwrap();
    let (_server, port) = start_run(&e, &[prog.to_str().unwrap(), "-o", "site", "-r", "-p", "0"]);

    let r = get(port, "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 200 OK"), "{r}");
    let lower = r.to_ascii_lowercase();
    assert!(lower.contains("cross-origin-opener-policy: same-origin"));
    assert!(lower.contains("cross-origin-embedder-policy: require-corp"));
    assert!(lower.contains("content-type: text/html"));
    assert!(r.contains("qbnex-player"));

    let w = get(port, "GET /qb_web.wasm HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(w.to_ascii_lowercase().contains("content-type: application/wasm"), "{w}");
    let j = get(port, "GET /qbnex.json HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(j.to_ascii_lowercase().contains("content-type: application/json"));
    let h = get(port, "HEAD /index.html HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200") && !h.contains("qbnex-player"));

    for bad in ["/../secret.txt", "/%2e%2e/secret.txt", "/..%5csecret.txt", "/nope"] {
        let r = get(port, &format!("GET {bad} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 404"), "{bad}: {r}");
        assert!(!r.contains("TOPSECRET"));
    }
    let r = get(port, "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 405"));
    // a page on another site that points at this port (DNS rebinding) is refused
    let r = get(port, "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    assert!(!r.contains("qbnex-player"));
}

#[test]
fn run_with_single_file_serves_that_file_and_takes_the_next_free_port() {
    let e = env();
    let prog = program(&e);
    // hold a port, then ask for it
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let want = held.local_addr().unwrap().port();
    let (_server, port) = start_run(&e, &[prog.to_str().unwrap(), "-sr", "-p", &want.to_string()]);
    assert_ne!(port, want, "the port was taken");
    let r = get(port, "GET /game.html HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 200 OK"), "{r}");
    assert!(r.contains("AGFzbQEAAAA="));
    // only the page itself is served, not the folder around it
    let r = get(port, "GET /game.bas HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 404"), "{r}");
}

fn decode(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => 0,
    };
    let b: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::new();
    for ch in b.chunks(4) {
        let n = ch.iter().fold(0u32, |a, &c| (a << 6) | u32::from(val(c))) << (6 * (4 - ch.len()));
        out.push((n >> 16) as u8);
        if ch.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if ch.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}