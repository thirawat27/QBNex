//! `qb-web-pack`: the tool behind `qb web` (see the library for what it does).

use std::net::TcpListener;
use std::process::{Command, ExitCode, Stdio};

use qb_web_pack::cli::{self, DEFAULT_PORT, Parsed};
use qb_web_pack::pack;
use qb_web_pack::runtime::Search;
use qb_web_pack::serve;

/// Opens `url` in the default browser. `QB_WEB_NO_BROWSER` (any value) skips it.
fn open_browser(url: &str) -> bool {
    if std::env::var_os("QB_WEB_NO_BROWSER").is_some() {
        return false;
    }
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        // the empty title keeps `start` from taking the URL for one
        c.args(["/c", "start", ""]);
        c
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    c.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

/// Binds `first`, or the next free port above it.
fn listen(first: u16) -> std::io::Result<TcpListener> {
    let mut last = None;
    for p in first..=first.saturating_add(100) {
        match TcpListener::bind(("127.0.0.1", p)) {
            Ok(l) => return Ok(l),
            Err(e) => last = Some(e),
        }
        if first == 0 {
            break;
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no free port")))
}

fn main() -> ExitCode {
    let opts = match cli::parse(std::env::args_os().skip(1).collect()) {
        Ok(Parsed::Help) => {
            println!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Run(o)) => o,
        Err(e) => {
            eprintln!("qb web: {e}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };

    let search = Search {
        exe_dir: std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf)),
        cwd: std::env::current_dir().ok(),
        cargo_target_dir: std::env::var_os("CARGO_TARGET_DIR").map(Into::into),
        ..Search::default()
    };
    let out = match pack::run(&opts, &search) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("qb web: {e}");
            return ExitCode::from(1);
        }
    };
    for w in &out.warnings {
        eprintln!("warning: {w}");
    }
    println!(
        "qb web: wrote {} ({} data file{}, {} KB)",
        out.path.display(),
        out.data_files,
        if out.data_files == 1 { "" } else { "s" },
        out.bytes.div_ceil(1024)
    );

    if !opts.run {
        return ExitCode::SUCCESS;
    }
    let want = opts.port.unwrap_or(DEFAULT_PORT);
    let listener = match listen(want) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("qb web: cannot listen on port {want}: {e}");
            return ExitCode::from(1);
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let note = if want != 0 && port != want { format!(" (port {want} is in use)") } else { String::new() };
    let page = if out.serve_index == "index.html" { String::new() } else { out.serve_index.clone() };
    let url = format!("http://127.0.0.1:{port}/{page}");
    // Not println!: once whoever reads the output has stopped (`qb web -r | head`, a test
    // that has the port), a write fails, and println! would panic and take the server down.
    let say = |line: String| {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}").and_then(|()| out.flush());
    };
    say(format!("Serving {url}{note}  (Ctrl+C stops)"));
    // the listener is bound, so the browser's first request waits in its queue
    if !open_browser(&url) {
        say(format!("Open {url} in a browser."));
    }
    serve::serve(listener, out.serve_root, out.serve_index);
    ExitCode::SUCCESS
}