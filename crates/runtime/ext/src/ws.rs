//! WebSocket client (RFC 6455) for `ws://` and `wss://`, on the same rustls
//! and Mozilla roots as [`crate::http`]. No extensions (no compression), no
//! subprotocol unless a header asks for one.
//!
//! [`connect`] does the opening handshake and returns a [`Conn`]; a thread then
//! owns the socket. It sends what the program queues, answers pings, joins
//! fragments and hands whole messages over a channel, so the program never
//! waits: [`Conn::receive`] returns `None` when nothing has come.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The largest message taken (a bigger one closes the connection with 1009).
pub const MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// Bytes of messages the program has not taken yet at which the socket is no longer read
/// (as in `net.rs` for sending). The server then waits, instead of filling the memory of a
/// program that is slower than it.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const MAX_WAITING: usize = 64 * 1024 * 1024;

/// What one waiting message counts for: its data, and a little for the message itself, so
/// a flood of empty messages has a limit too.
fn weight(m: &Message) -> usize {
    m.data.len() + 64
}

/// A whole message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub binary: bool,
    pub data: Vec<u8>,
}

/// How the connection ended.
#[derive(Debug, Default, Clone)]
struct Ended {
    closed: bool,
    code: u16,
    reason: String,
    error: String,
}

// a browser build only queues: no thread reads these there
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
enum Out {
    Data(bool, Vec<u8>),
    Close(u16, Vec<u8>),
}

/// An open connection. Dropping it closes the connection (code 1000).
pub struct Conn {
    tx: Sender<Out>,
    rx: Receiver<Message>,
    waiting: VecDeque<Message>,
    /// The [`weight`] of the messages received and not taken yet, shared with the thread.
    held: Arc<AtomicUsize>,
    ended: Arc<Mutex<Ended>>,
    close_sent: bool,
}

impl Conn {
    /// Queues a message. An error once the connection has ended or the program closed it.
    pub fn send(&mut self, binary: bool, data: &[u8]) -> Result<(), String> {
        if self.close_sent {
            return Err("the WebSocket is closed".into());
        }
        if let Some(why) = self.ended_why() {
            return Err(why);
        }
        self.tx.send(Out::Data(binary, data.to_vec())).map_err(|_| self.ended_why().unwrap_or_else(|| "the WebSocket is closed".into()))
    }

    fn pull(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.waiting.push_back(m);
        }
    }

    /// The next message, if one has come.
    pub fn receive(&mut self) -> Option<Message> {
        self.pull();
        let m = self.waiting.pop_front()?;
        self.held.fetch_sub(weight(&m), Ordering::AcqRel);
        Some(m)
    }

    /// Waits up to `ms` milliseconds for a message (it stays queued); true when one is there.
    pub fn wait(&mut self, ms: u64) -> bool {
        self.pull();
        if !self.waiting.is_empty() {
            return true;
        }
        if self.is_closed() {
            return false;
        }
        match self.rx.recv_timeout(Duration::from_millis(ms)) {
            Ok(m) => {
                self.waiting.push_back(m);
                true
            }
            Err(_) => false,
        }
    }

    /// Messages that have come and are not taken yet.
    pub fn pending(&mut self) -> usize {
        self.pull();
        self.waiting.len()
    }

    /// True once the connection has ended (closed by either side, or broken).
    pub fn is_closed(&self) -> bool {
        self.close_sent || self.ended.lock().map(|e| e.closed).unwrap_or(true)
    }

    /// The close code (1000 normal, 1006 no close frame...) and reason; (0, "") while open.
    pub fn close_info(&self) -> (u16, String) {
        let e = self.ended.lock().map(|e| e.clone()).unwrap_or_default();
        if !e.closed {
            return (0, String::new());
        }
        let reason = if e.error.is_empty() { e.reason } else { e.error };
        (e.code, reason)
    }

    fn ended_why(&self) -> Option<String> {
        let e = self.ended.lock().ok()?;
        if !e.closed {
            return None;
        }
        Some(if !e.error.is_empty() {
            e.error.clone()
        } else if e.reason.is_empty() {
            format!("the WebSocket was closed ({})", e.code)
        } else {
            format!("the WebSocket was closed ({} {})", e.code, e.reason)
        })
    }

    /// Starts the closing handshake. Messages already received can still be taken.
    pub fn close(&mut self, code: u16, reason: &str) {
        if !self.close_sent {
            let mut r = reason.as_bytes().to_vec();
            r.truncate(123);
            let _ = self.tx.send(Out::Close(code, r));
            self.close_sent = true;
        }
    }
}

impl std::fmt::Debug for Conn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Conn").field("closed", &self.is_closed()).finish()
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.close(1000, "");
    }
}

#[cfg(target_arch = "wasm32")]
pub fn connect(_url: &str, _headers: &str, _timeout_ms: i64) -> Result<Conn, String> {
    Err("WebSockets are not available in a browser build".into())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn connect(url: &str, headers: &str, timeout_ms: i64) -> Result<Conn, String> {
    imp::connect(url, headers, timeout_ms)
}

/// The value of Sec-WebSocket-Accept for a key.
pub fn accept_key(key: &str) -> String {
    use base64::Engine as _;
    use sha1::Digest as _;
    let mut h = sha1::Sha1::new();
    h.update(key.as_bytes());
    h.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64::engine::general_purpose::STANDARD.encode(h.finalize())
}

/// A frame [`parse_frame`] read: (fin, opcode, payload, bytes used).
pub type Frame = (bool, u8, Vec<u8>, usize);

/// One frame, as a client sends it (masked with `mask`).
pub fn frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut f = Vec::with_capacity(payload.len() + 14);
    f.push(0x80 | opcode);
    let n = payload.len();
    if n < 126 {
        f.push(0x80 | n as u8);
    } else if n <= 0xFFFF {
        f.push(0x80 | 126);
        f.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        f.push(0x80 | 127);
        f.extend_from_slice(&(n as u64).to_be_bytes());
    }
    f.extend_from_slice(&mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

/// A frame read from `buf`: (fin, opcode, payload, bytes used), `Ok(None)` when
/// more bytes are needed. Frames from a server must not be masked, but a masked
/// one is unmasked rather than refused.
pub fn parse_frame(buf: &[u8]) -> Result<Option<Frame>, (u16, String)> {
    if buf.len() < 2 {
        return Ok(None);
    }
    let fin = buf[0] & 0x80 != 0;
    if buf[0] & 0x70 != 0 {
        return Err((1002, "a frame has reserved bits set".into()));
    }
    let opcode = buf[0] & 0x0F;
    let masked = buf[1] & 0x80 != 0;
    let (len, mut at) = match buf[1] & 0x7F {
        126 => {
            if buf.len() < 4 {
                return Ok(None);
            }
            (u64::from(u16::from_be_bytes([buf[2], buf[3]])), 4)
        }
        127 => {
            if buf.len() < 10 {
                return Ok(None);
            }
            (u64::from_be_bytes(buf[2..10].try_into().unwrap_or([0; 8])), 10)
        }
        n => (u64::from(n), 2),
    };
    if len > MAX_MESSAGE as u64 {
        return Err((1009, "a message is too big".into()));
    }
    if opcode >= 8 && (len > 125 || !fin) {
        return Err((1002, "a control frame is too long or fragmented".into()));
    }
    let mut mask = [0u8; 4];
    if masked {
        if buf.len() < at + 4 {
            return Ok(None);
        }
        mask.copy_from_slice(&buf[at..at + 4]);
        at += 4;
    }
    let len = len as usize;
    if buf.len() < at + len {
        return Ok(None);
    }
    let mut payload = buf[at..at + len].to_vec();
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Ok(Some((fin, opcode, payload, at + len)))
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::{accept_key, frame, parse_frame, weight, Conn, Ended, Message, Out, MAX_MESSAGE, MAX_WAITING};
    use std::collections::VecDeque;
    use std::io::{ErrorKind, Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    enum Stream {
        Plain(TcpStream),
        Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
    }

    impl Stream {
        fn tcp(&self) -> &TcpStream {
            match self {
                Stream::Plain(s) => s,
                Stream::Tls(s) => &s.sock,
            }
        }
    }

    impl Read for Stream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self {
                Stream::Plain(s) => s.read(buf),
                Stream::Tls(s) => s.read(buf),
            }
        }
    }

    impl Write for Stream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            match self {
                Stream::Plain(s) => s.write(buf),
                Stream::Tls(s) => s.write(buf),
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            match self {
                Stream::Plain(s) => s.flush(),
                Stream::Tls(s) => s.flush(),
            }
        }
    }

    fn provider() -> Arc<rustls::crypto::CryptoProvider> {
        static P: OnceLock<Arc<rustls::crypto::CryptoProvider>> = OnceLock::new();
        P.get_or_init(|| Arc::new(qb_net::tls::provider())).clone()
    }

    fn random<const N: usize>() -> [u8; N] {
        let mut b = [0u8; N];
        if provider().secure_random.fill(&mut b).is_err() {
            // never expected; a predictable mask is still a valid frame
            let t = Instant::now().elapsed().as_nanos() as u64 ^ std::process::id() as u64;
            for (i, x) in b.iter_mut().enumerate() {
                *x = (t >> ((i % 8) * 8)) as u8 ^ i as u8;
            }
        }
        b
    }

    struct Target {
        tls: bool,
        host: String,
        port: u16,
        path: String,
    }

    fn parse_url(url: &str) -> Result<Target, String> {
        let bad = || format!("\"{url}\" is not a WebSocket URL (ws://host/path or wss://host/path)");
        let (tls, rest) = if let Some(r) = url.strip_prefix("wss://").or_else(|| url.strip_prefix("https://")) {
            (true, r)
        } else if let Some(r) = url.strip_prefix("ws://").or_else(|| url.strip_prefix("http://")) {
            (false, r)
        } else {
            return Err(bad());
        };
        let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(cut);
        let path = path.split('#').next().unwrap_or("");
        let path = if path.is_empty() { "/".to_string() } else if path.starts_with('?') { format!("/{path}") } else { path.to_string() };
        if authority.contains('@') || authority.is_empty() {
            return Err(bad());
        }
        let (host, port) = if let Some(h) = authority.strip_prefix('[') {
            let (h, after) = h.split_once(']').ok_or_else(bad)?;
            let port = match after.strip_prefix(':') {
                Some(p) => p.parse().map_err(|_| bad())?,
                None if after.is_empty() => {
                    if tls {
                        443
                    } else {
                        80
                    }
                }
                None => return Err(bad()),
            };
            (h.to_string(), port)
        } else if let Some((h, p)) = authority.rsplit_once(':') {
            (h.to_string(), p.parse().map_err(|_| bad())?)
        } else {
            (authority.to_string(), if tls { 443 } else { 80 })
        };
        if host.is_empty() || path.bytes().any(|b| b <= b' ' || b == 0x7F) {
            return Err(bad());
        }
        Ok(Target { tls, host, port, path })
    }

    fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
        let mut store = rustls::RootCertStore::empty();
        store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let cfg = rustls::ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(store)
            .with_no_client_auth();
        Ok(Arc::new(cfg))
    }

    fn io_err(e: std::io::Error, what: &str) -> String {
        match e.kind() {
            ErrorKind::WouldBlock | ErrorKind::TimedOut => format!("{what}: timed out"),
            _ => format!("{what}: {e}"),
        }
    }

    pub fn connect(url: &str, headers: &str, timeout_ms: i64) -> Result<Conn, String> {
        let t = parse_url(url)?;
        let timeout = Duration::from_millis(if timeout_ms <= 0 { 30_000 } else { timeout_ms as u64 });
        let deadline = Instant::now() + timeout;
        let addrs: Vec<_> = (t.host.as_str(), t.port).to_socket_addrs().map_err(|e| format!("cannot find {}: {e}", t.host))?.collect();
        let mut last = format!("cannot find {}", t.host);
        let mut tcp = None;
        for a in addrs {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                last = format!("cannot connect to {}: timed out", t.host);
                break;
            }
            match TcpStream::connect_timeout(&a, left) {
                Ok(s) => {
                    tcp = Some(s);
                    break;
                }
                Err(e) => last = io_err(e, &format!("cannot connect to {}", t.host)),
            }
        }
        let tcp = tcp.ok_or(last)?;
        let _ = tcp.set_nodelay(true);
        let left = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
        tcp.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
        tcp.set_write_timeout(Some(left)).map_err(|e| e.to_string())?;
        let mut stream = if t.tls {
            let name = rustls::pki_types::ServerName::try_from(t.host.clone()).map_err(|e| format!("{}: {e}", t.host))?;
            let conn = rustls::ClientConnection::new(tls_config()?, name).map_err(|e| e.to_string())?;
            Stream::Tls(Box::new(rustls::StreamOwned::new(conn, tcp)))
        } else {
            Stream::Plain(tcp)
        };

        use base64::Engine as _;
        let key = base64::engine::general_purpose::STANDARD.encode(random::<16>());
        let default_port = if t.tls { 443 } else { 80 };
        let host_header = match (t.host.contains(':'), t.port == default_port) {
            (true, true) => format!("[{}]", t.host),
            (true, false) => format!("[{}]:{}", t.host, t.port),
            (false, true) => t.host.clone(),
            (false, false) => format!("{}:{}", t.host, t.port),
        };
        let mut req = format!(
            "GET {} HTTP/1.1\r\nHost: {host_header}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nUser-Agent: QBNex\r\n",
            t.path
        );
        for line in headers.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()) {
            let Some((k, v)) = line.split_once(':') else { return Err(format!("\"{line}\" is not a header (Name: value)")) };
            let k = k.trim();
            if k.is_empty() || k.bytes().any(|b| !(b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))) {
                return Err(format!("\"{line}\" is not a header (Name: value)"));
            }
            req.push_str(&format!("{k}: {}\r\n", v.trim()));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).map_err(|e| io_err(e, "cannot send the WebSocket request"))?;
        stream.flush().map_err(|e| io_err(e, "cannot send the WebSocket request"))?;

        // the answer's head; bytes after it are already frames
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let end = loop {
            if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break p + 4;
            }
            if buf.len() > 64 * 1024 {
                return Err("the server's answer has too long a head".into());
            }
            match stream.read(&mut chunk) {
                Ok(0) => return Err("the server closed the connection before answering".into()),
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(io_err(e, "no answer from the WebSocket server")),
            }
        };
        let head = String::from_utf8_lossy(&buf[..end]).into_owned();
        let rest = buf[end..].to_vec();
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap_or("");
        let status: u16 = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        if status != 101 {
            return Err(format!("the server did not accept the WebSocket: {}", status_line.trim()));
        }
        let mut accept = String::new();
        let mut extensions = String::new();
        for l in lines {
            if let Some((k, v)) = l.split_once(':') {
                if k.trim().eq_ignore_ascii_case("sec-websocket-accept") {
                    accept = v.trim().to_string();
                } else if k.trim().eq_ignore_ascii_case("sec-websocket-extensions") {
                    extensions = v.trim().to_string();
                }
            }
        }
        if accept != accept_key(&key) {
            return Err("the server answered with a wrong Sec-WebSocket-Accept".into());
        }
        if !extensions.is_empty() {
            return Err(format!("the server turned on an extension that was not asked for: {extensions}"));
        }

        // the thread polls: a short read timeout lets it send between reads
        stream.tcp().set_read_timeout(Some(Duration::from_millis(5))).map_err(|e| e.to_string())?;
        stream.tcp().set_write_timeout(Some(Duration::from_secs(30))).map_err(|e| e.to_string())?;
        let (out_tx, out_rx) = mpsc::channel();
        let (in_tx, in_rx) = mpsc::channel();
        let ended = Arc::new(Mutex::new(Ended::default()));
        let e2 = ended.clone();
        let held = Arc::new(AtomicUsize::new(0));
        let h2 = held.clone();
        std::thread::Builder::new()
            .name("qb-websocket".into())
            .spawn(move || run(stream, rest, out_rx, in_tx, e2, &h2))
            .map_err(|e| e.to_string())?;
        Ok(Conn { tx: out_tx, rx: in_rx, waiting: VecDeque::new(), held, ended, close_sent: false })
    }

    fn finish(ended: &Mutex<Ended>, code: u16, reason: String, error: String) {
        if let Ok(mut e) = ended.lock()
            && !e.closed
        {
            *e = Ended { closed: true, code, reason, error };
        }
    }

    fn close_payload(code: u16, reason: &[u8]) -> Vec<u8> {
        let mut p = code.to_be_bytes().to_vec();
        p.extend_from_slice(reason);
        p
    }

    fn run(mut s: Stream, mut buf: Vec<u8>, out: Receiver<Out>, inbox: Sender<Message>, ended: Arc<Mutex<Ended>>, held: &AtomicUsize) {
        let mut chunk = vec![0u8; 64 * 1024];
        let mut partial: Option<(bool, Vec<u8>)> = None;
        let mut closing_since: Option<Instant> = None;
        let send = |s: &mut Stream, op: u8, payload: &[u8]| -> Result<(), String> {
            s.write_all(&frame(op, payload, random::<4>())).and_then(|_| s.flush()).map_err(|e| io_err(e, "cannot send on the WebSocket"))
        };
        loop {
            // what the program queued
            loop {
                match out.try_recv() {
                    Ok(Out::Data(binary, d)) if closing_since.is_none() => {
                        if let Err(e) = send(&mut s, if binary { 2 } else { 1 }, &d) {
                            return finish(&ended, 1006, String::new(), e);
                        }
                    }
                    Ok(Out::Data(..)) => {}
                    Ok(Out::Close(code, reason)) => {
                        if closing_since.is_none() {
                            let _ = send(&mut s, 8, &close_payload(code, &reason));
                            closing_since = Some(Instant::now());
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if closing_since.is_none() {
                            let _ = send(&mut s, 8, &close_payload(1000, b""));
                            closing_since = Some(Instant::now());
                        }
                        break;
                    }
                }
            }
            if closing_since.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) {
                return finish(&ended, 1006, "no answer to the close".into(), String::new());
            }
            // frames already read
            loop {
                match parse_frame(&buf) {
                    Ok(None) => break,
                    Err((code, why)) => {
                        let _ = send(&mut s, 8, &close_payload(code, why.as_bytes()));
                        return finish(&ended, code, String::new(), format!("the WebSocket was closed: {why}"));
                    }
                    Ok(Some((fin, op, payload, used))) => {
                        buf.drain(..used);
                        match op {
                            0 => match partial.as_mut() {
                                Some((_, d)) if d.len() + payload.len() <= MAX_MESSAGE => d.extend_from_slice(&payload),
                                Some(_) => {
                                    let _ = send(&mut s, 8, &close_payload(1009, b""));
                                    return finish(&ended, 1009, String::new(), "the WebSocket was closed: a message is too big".into());
                                }
                                None => {
                                    let _ = send(&mut s, 8, &close_payload(1002, b""));
                                    return finish(&ended, 1002, String::new(), "the WebSocket was closed: a continuation with no message".into());
                                }
                            },
                            1 | 2 => {
                                if partial.is_some() {
                                    let _ = send(&mut s, 8, &close_payload(1002, b""));
                                    return finish(&ended, 1002, String::new(), "the WebSocket was closed: a new message inside another".into());
                                }
                                partial = Some((op == 2, payload));
                            }
                            8 => {
                                let code = if payload.len() >= 2 { u16::from_be_bytes([payload[0], payload[1]]) } else { 1005 };
                                let reason = String::from_utf8_lossy(payload.get(2..).unwrap_or(&[])).into_owned();
                                if closing_since.is_none() {
                                    let echo = if payload.len() >= 2 { close_payload(code, b"") } else { Vec::new() };
                                    let _ = send(&mut s, 8, &echo);
                                }
                                if let Stream::Tls(t) = &mut s {
                                    t.conn.send_close_notify();
                                    let _ = t.flush();
                                }
                                return finish(&ended, code, reason, String::new());
                            }
                            9 => {
                                if closing_since.is_none()
                                    && let Err(e) = send(&mut s, 10, &payload)
                                {
                                    return finish(&ended, 1006, String::new(), e);
                                }
                            }
                            10 => {}
                            _ => {
                                let _ = send(&mut s, 8, &close_payload(1002, b""));
                                return finish(&ended, 1002, String::new(), format!("the WebSocket was closed: unknown opcode {op}"));
                            }
                        }
                        // the program may have dropped the receiving end: keep going to close cleanly
                        if fin
                            && matches!(op, 0..=2)
                            && let Some((binary, data)) = partial.take()
                        {
                            let m = Message { binary, data };
                            held.fetch_add(weight(&m), Ordering::AcqRel);
                            let _ = inbox.send(m);
                        }
                    }
                }
            }
            // the program is behind: leave the rest with the server (while closing, read on for
            // the answer to the close)
            if closing_since.is_none() && held.load(Ordering::Acquire) >= MAX_WAITING {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            // more bytes
            match s.read(&mut chunk) {
                Ok(0) => return finish(&ended, 1006, String::new(), if closing_since.is_some() { String::new() } else { "the server closed the connection".into() }),
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(e) => return finish(&ended, 1006, String::new(), io_err(e, "the WebSocket connection broke")),
            }
        }
    }
}

pub mod testserver {
    //! A WebSocket echo server for tests, also reachable from BASIC through
    //! `qb_ext_test_ws_server`. Each text message is answered with "echo: " and
    //! the message; a binary one with its bytes reversed; "close" closes with
    //! 4000 "bye"; "ping" sends a ping first; "split" answers with a message in
    //! three fragments. Serves `count` connections on 127.0.0.1.
    use super::{accept_key, parse_frame};
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    fn server_frame(op: u8, payload: &[u8], fin: bool) -> Vec<u8> {
        let mut f = vec![if fin { 0x80 } else { 0 } | op];
        let n = payload.len();
        if n < 126 {
            f.push(n as u8);
        } else if n <= 0xFFFF {
            f.push(126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            f.push(127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
        f.extend_from_slice(payload);
        f
    }

    fn serve(mut s: TcpStream) -> Option<()> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        let end = loop {
            if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break p + 4;
            }
            let n = s.read(&mut chunk).ok()?;
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
        };
        let head = String::from_utf8_lossy(&buf[..end]).into_owned();
        buf.drain(..end);
        let key = head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("sec-websocket-key")).map(|(_, v)| v.trim().to_string()))?;
        let token = head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("x-token")).map(|(_, v)| v.trim().to_string()));
        let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
        s.write_all(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", accept_key(&key)).as_bytes()).ok()?;
        // a greeting tells the client the path and a header it sent
        let hello = format!("hello {path} {}", token.unwrap_or_default());
        s.write_all(&server_frame(1, hello.trim_end().as_bytes(), true)).ok()?;
        loop {
            while let Ok(Some((_, op, payload, used))) = parse_frame(&buf) {
                buf.drain(..used);
                match op {
                    1 if payload == b"close" => {
                        let mut p = 4000u16.to_be_bytes().to_vec();
                        p.extend_from_slice(b"bye");
                        s.write_all(&server_frame(8, &p, true)).ok()?;
                    }
                    1 if payload == b"ping" => {
                        s.write_all(&server_frame(9, b"are you there", true)).ok()?;
                        s.write_all(&server_frame(1, b"pinged", true)).ok()?;
                    }
                    1 if payload == b"split" => {
                        s.write_all(&server_frame(1, b"one ", false)).ok()?;
                        s.write_all(&server_frame(9, b"", true)).ok()?;
                        s.write_all(&server_frame(0, b"two ", false)).ok()?;
                        s.write_all(&server_frame(0, b"three", true)).ok()?;
                    }
                    1 => {
                        let mut m = b"echo: ".to_vec();
                        m.extend_from_slice(&payload);
                        s.write_all(&server_frame(1, &m, true)).ok()?;
                    }
                    2 => {
                        let r: Vec<u8> = payload.iter().rev().copied().collect();
                        s.write_all(&server_frame(2, &r, true)).ok()?;
                    }
                    8 => {
                        let code = if payload.len() >= 2 { payload[..2].to_vec() } else { Vec::new() };
                        let _ = s.write_all(&server_frame(8, &code, true));
                        return Some(());
                    }
                    10 => {
                        s.write_all(&server_frame(1, &[b"pong: ".as_slice(), &payload].concat(), true)).ok()?;
                    }
                    _ => {}
                }
            }
            let n = s.read(&mut chunk).ok()?;
            if n == 0 {
                return Some(());
            }
            buf.extend_from_slice(&chunk[..n]);
        }
    }

    /// Starts the server; returns its port, or 0 when none can be bound.
    pub fn start(count: usize) -> u16 {
        let Ok(l) = TcpListener::bind("127.0.0.1:0") else { return 0 };
        let Ok(port) = l.local_addr().map(|a| a.port()) else { return 0 };
        std::thread::spawn(move || {
            for _ in 0..count {
                let Ok((s, _)) = l.accept() else { return };
                std::thread::spawn(move || serve(s));
            }
        });
        port
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn next(c: &mut Conn) -> Message {
        assert!(c.wait(5000), "no message; closed: {:?}", c.close_info());
        c.receive().unwrap()
    }

    fn text(m: Message) -> String {
        assert!(!m.binary);
        String::from_utf8(m.data).unwrap()
    }

    #[test]
    fn accept_key_matches_rfc() {
        // RFC 6455 section 1.3
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn frames_round_trip() {
        for n in [0usize, 5, 125, 126, 65535, 65536, 200_000] {
            let p: Vec<u8> = (0..n).map(|i| i as u8).collect();
            let f = frame(2, &p, [1, 2, 3, 4]);
            assert_eq!(parse_frame(&f[..f.len() - 1]).unwrap(), None);
            let (fin, op, back, used) = parse_frame(&f).unwrap().unwrap();
            assert!(fin);
            assert_eq!((op, back, used), (2, p, f.len()));
        }
        assert!(parse_frame(&[0x89, 126, 0, 200]).is_err());
        assert!(parse_frame(&[0xC1, 0]).is_err());
    }

    /// A server that sends faster than the program takes: what waits stops growing near
    /// the limit, and every message still comes, in order.
    #[test]
    fn a_fast_server_waits_for_the_program() {
        use std::io::{Read, Write};
        const SIZE: usize = 1 << 20;
        const COUNT: usize = 160;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut head, mut chunk) = (Vec::new(), [0u8; 4096]);
            while !head.ends_with(b"\r\n\r\n") {
                let n = s.read(&mut chunk).unwrap();
                head.extend_from_slice(&chunk[..n]);
            }
            let head = String::from_utf8(head).unwrap();
            let key = head.lines().find_map(|l| l.strip_prefix("Sec-WebSocket-Key: ")).unwrap();
            write!(s, "HTTP/1.1 101 Switching Protocols\r\nSec-WebSocket-Accept: {}\r\n\r\n", accept_key(key)).unwrap();
            for i in 0..COUNT {
                let mut f = vec![0x82, 127];
                f.extend_from_slice(&(SIZE as u64).to_be_bytes());
                f.resize(f.len() + SIZE, i as u8);
                if s.write_all(&f).is_err() {
                    return;
                }
            }
            let _ = s.read(&mut chunk);
        });
        let mut c = connect(&format!("ws://127.0.0.1:{port}/"), "", 5000).unwrap();
        // until nothing more comes for a while: the thread has stopped reading
        let (mut seen, mut quiet) = (0, 0);
        while quiet < 10 {
            std::thread::sleep(Duration::from_millis(50));
            let n = c.pending();
            quiet = if n == seen && n > 0 { quiet + 1 } else { 0 };
            seen = n;
        }
        assert!((MAX_WAITING / SIZE - 1..=MAX_WAITING / SIZE + 1).contains(&seen), "{seen} messages wait");
        for i in 0..COUNT {
            let m = next(&mut c);
            assert_eq!((m.data.len(), m.data[0]), (SIZE, i as u8));
        }
    }

    #[test]
    fn echo_server_end_to_end() {
        let port = testserver::start(2);
        let mut c = connect(&format!("ws://127.0.0.1:{port}/room?x=1"), "X-Token: abc", 5000).unwrap();
        assert_eq!(text(next(&mut c)), "hello /room?x=1 abc");
        c.send(false, "สวัสดี".as_bytes()).unwrap();
        assert_eq!(text(next(&mut c)), "echo: สวัสดี");
        let big = "x".repeat(100_000);
        c.send(false, big.as_bytes()).unwrap();
        assert_eq!(text(next(&mut c)).len(), 100_006);
        c.send(true, &[1, 2, 3, 0]).unwrap();
        let m = next(&mut c);
        assert!(m.binary);
        assert_eq!(m.data, vec![0, 3, 2, 1]);
        c.send(false, b"ping").unwrap();
        assert_eq!(text(next(&mut c)), "pinged");
        assert_eq!(text(next(&mut c)), "pong: are you there");
        c.send(false, b"split").unwrap();
        assert_eq!(text(next(&mut c)), "one two three");
        c.send(false, b"close").unwrap();
        for _ in 0..200 {
            if c.is_closed() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(c.close_info(), (4000, "bye".to_string()));
        assert!(c.send(false, b"late").is_err());

        // the program closes
        let mut c = connect(&format!("ws://127.0.0.1:{port}"), "", 5000).unwrap();
        assert_eq!(text(next(&mut c)), "hello /");
        c.close(1000, "done");
        assert!(c.is_closed());
        assert!(c.send(false, b"x").is_err());
    }

    #[test]
    fn errors_are_plain() {
        assert!(connect("http//x", "", 1000).unwrap_err().contains("not a WebSocket URL"));
        assert!(connect("ftp://x/", "", 1000).is_err());
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        assert!(connect(&format!("ws://127.0.0.1:{port}/"), "", 2000).unwrap_err().contains("cannot connect"));
        // an HTTP server that does not upgrade
        let base = crate::http::testserver::start(1);
        let e = connect(&base.replace("http://", "ws://"), "", 3000).unwrap_err();
        assert!(e.contains("did not accept"), "{e}");
        let port = testserver::start(1);
        assert!(connect(&format!("ws://127.0.0.1:{port}/"), "bad header", 1000).unwrap_err().contains("not a header"));
    }

    /// wss:// against a real server (needs internet; run by hand:
    /// cargo test -p qb-ext public_wss -- --ignored).
    #[test]
    #[ignore]
    fn public_wss() {
        let mut c = connect("wss://ws.postman-echo.com/raw", "", 15_000).unwrap();
        c.send(false, b"qbnex").unwrap();
        assert_eq!(text(next(&mut c)), "qbnex");
    }
}
