//! TCP/IP for `_OPENHOST`, `_OPENCLIENT`, `_OPENCONNECTION`, `_CONNECTED`,
//! `_CONNECTIONADDRESS`, `PUT`/`GET` on network handles and `CLOSE`.
//!
//! Sockets, the info-string parsing, the `_CONNECTIONADDRESS` text and the
//! public-address lookup. The runner keeps the handle table.
//!
//! Semantics kept from QB64:
//! - IPv4 only; hosts listen on `0.0.0.0`; client connects block, everything
//!   after that is non-blocking.
//! - `connected` starts at -1 and drops to 0 on a send or receive error and on
//!   EOF. "Would block" is not an error (a legacy defect treated a full send
//!   buffer as a lost connection): what does not fit is queued, in order, and
//!   goes out on the next send, receive, `_CONNECTED` or `CLOSE`. Only a
//!   queue past [`MAX_QUEUED`] (the peer stopped reading) counts as lost.
//! - The remote port of an accepted connection is reported with its bytes
//!   swapped on little-endian machines (legacy read the network-order field as
//!   a native `uint16`).

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

enum Sock {
    Listener(TcpListener),
    Stream(TcpStream),
}

/// Most unsent bytes a connection queues behind a full send buffer. A peer
/// that stops reading would otherwise make the queue grow until allocation
/// aborts; past this the connection is lost (`connected` 0, queue dropped),
/// as legacy treated a full buffer.
pub const MAX_QUEUED: usize = 64 << 20;

/// One open TCP endpoint (the legacy TCP connection record).
pub struct Conn {
    sock: Sock,
    /// Listener: the requested port. Client: the port it connected to.
    /// Accepted connection: the remote port as legacy reported it.
    pub port: i32,
    /// Accepted connection: remote IPv4 address.
    pub ip4: [u8; 4],
    /// Client: host name as given (up to the first NUL).
    pub hostname: Vec<u8>,
    /// -1 while usable, 0 after a failure or remote close.
    pub connected: i32,
    /// Bytes not yet accepted by the socket (send buffer full); `out_pos` is
    /// the first unsent one.
    out: Vec<u8>,
    out_pos: usize,
}

impl Conn {
    fn new(sock: Sock, port: i32) -> Box<Conn> {
        Box::new(Conn { sock, port, ip4: [0; 4], hostname: Vec::new(), connected: -1, out: Vec::new(), out_pos: 0 })
    }

    /// Sends `data` after anything still queued. What the socket does not
    /// take now ("would block") is queued; any other error marks the
    /// connection as lost and drops the queue.
    pub fn send(&mut self, data: &[u8]) {
        if !matches!(self.sock, Sock::Stream(_)) || self.connected == 0 {
            return;
        }
        if self.flush() {
            let sent = self.write_some(data);
            if self.connected != 0 && sent < data.len() {
                self.enqueue(&data[sent..]);
            }
        } else if self.connected != 0 {
            self.enqueue(data);
        }
    }

    /// Queues unsent bytes; past [`MAX_QUEUED`] the connection is lost.
    fn enqueue(&mut self, data: &[u8]) {
        if self.queued().saturating_add(data.len()) > MAX_QUEUED {
            self.connected = 0;
            self.out = Vec::new();
            self.out_pos = 0;
            return;
        }
        self.out.extend_from_slice(data);
    }

    /// Bytes queued behind a full send buffer.
    pub fn queued(&self) -> usize {
        self.out.len() - self.out_pos
    }

    /// Writes as much of the queue as the socket takes; true when it is empty.
    pub fn flush(&mut self) -> bool {
        if self.out_pos >= self.out.len() {
            return true;
        }
        let out = std::mem::take(&mut self.out);
        let n = self.write_some(&out[self.out_pos..]);
        self.out = out;
        self.out_pos += n;
        if self.connected == 0 || self.out_pos >= self.out.len() {
            self.out.clear();
            self.out_pos = 0;
            return self.connected != 0;
        }
        // keep the queue from holding sent bytes forever
        if self.out_pos >= 1 << 20 && self.out_pos * 2 >= self.out.len() {
            self.out.drain(..self.out_pos);
            self.out_pos = 0;
        }
        false
    }

    /// Writes until the socket would block; returns the bytes taken.
    fn write_some(&mut self, data: &[u8]) -> usize {
        let Sock::Stream(stream) = &mut self.sock else { return 0 };
        let mut sent = 0;
        while sent < data.len() {
            match stream.write(&data[sent..]) {
                Ok(0) => break,
                Ok(n) => sent += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => {
                    self.connected = 0;
                    break;
                }
            }
        }
        sent
    }

    /// Reads what is available (non-blocking). Returns the byte count; 0 means
    /// nothing arrived (or the connection was lost, see `connected`).
    pub fn recv(&mut self, buf: &mut [u8]) -> usize {
        self.flush();
        let Sock::Stream(stream) = &mut self.sock else { return 0 };
        match stream.read(buf) {
            Ok(0) => {
                self.connected = 0; // graceful shutdown by the peer
                0
            }
            Ok(n) => n,
            // nothing yet, or a signal arrived during the call: the connection is fine
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => 0,
            Err(_) => {
                self.connected = 0;
                0
            }
        }
    }

    /// Sends what is still queued (giving up after a second without
    /// progress, and after [`CLOSE_LIMIT`] in all: a peer that takes a byte now
    /// and then cannot hold CLOSE for ever), then shuts both directions down
    /// and closes the socket.
    pub fn close(mut self) {
        let start = Instant::now();
        let mut last = (self.queued(), start);
        while self.connected != 0 && !self.flush() {
            if start.elapsed() >= CLOSE_LIMIT {
                break;
            }
            if self.queued() < last.0 {
                last = (self.queued(), Instant::now());
            } else if last.1.elapsed() >= Duration::from_secs(1) {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if let Sock::Stream(s) = &self.sock {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

fn valid_port(port: i64) -> Option<u16> {
    u16::try_from(port).ok()
}

/// Listens on `port` of every local IPv4 address.
#[cfg(not(windows))]
fn listen(port: u16) -> Option<TcpListener> {
    TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, port)).ok()
}

/// Listens on `port` of every local IPv4 address. The standard library lets 128
/// connections wait on Windows and the system refuses the next one: a program that serves
/// many clients calls `_OPENCONNECTION` too seldom for that. Elsewhere the limit is the
/// system's own.
#[cfg(windows)]
fn listen(port: u16) -> Option<TcpListener> {
    use std::os::windows::io::FromRawSocket;
    use windows_sys::Win32::Networking::WinSock as ws;
    const WAITING: i32 = 4096;
    static STARTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // SAFETY: plain Winsock calls with buffers that live through them; the socket is owned
    // by the TcpListener as soon as it exists, which closes it on every way out.
    unsafe {
        if !*STARTED.get_or_init(|| ws::WSAStartup(0x0202, &mut std::mem::zeroed()) == 0) {
            return None;
        }
        let flags = ws::WSA_FLAG_OVERLAPPED | ws::WSA_FLAG_NO_HANDLE_INHERIT;
        let s = ws::WSASocketW(i32::from(ws::AF_INET), ws::SOCK_STREAM, ws::IPPROTO_TCP, std::ptr::null(), 0, flags);
        if s == ws::INVALID_SOCKET {
            return None;
        }
        let listener = TcpListener::from_raw_socket(s as _);
        let mut at: ws::SOCKADDR_IN = std::mem::zeroed(); // 0.0.0.0
        at.sin_family = ws::AF_INET;
        at.sin_port = port.to_be();
        let bound = ws::bind(s, (&raw const at).cast(), size_of::<ws::SOCKADDR_IN>() as i32) == 0;
        // a negative number asks for that many (SOMAXCONN_HINT)
        (bound && ws::listen(s, -WAITING) == 0).then_some(listener)
    }
}

/// Opens a listening socket on every local IPv4 address (`0.0.0.0`, as QB64 does):
/// other computers on the network can connect unless a firewall stops them.
pub fn host_open(port: i64) -> Option<Box<Conn>> {
    let port16 = valid_port(port)?;
    let listener = listen(port16)?;
    listener.set_nonblocking(true).ok()?;
    Some(Conn::new(Sock::Listener(listener), port as i32))
}

/// Connects to `host` (name or dotted address; text up to the first NUL).
/// The name lookup takes at most [`DNS_TIMEOUT`] and the connection at most
/// [`CONNECT_TIMEOUT`] more (QB64 waits as long as the system does, about two
/// minutes for a host that does not answer).
pub fn client_open(host: &[u8], port: i64) -> Option<Box<Conn>> {
    client_connect(host, port, None)
}

/// Longest wait for a name lookup when the caller gives no deadline.
pub const DNS_TIMEOUT: Duration = Duration::from_secs(10);

/// Longest wait for the connection of `_OPENCLIENT` once the name is known.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Longest time CLOSE of a connection spends sending what is still queued.
pub const CLOSE_LIMIT: Duration = Duration::from_secs(10);

/// Lookups still running on a helper thread (one per lookup that timed out
/// is left behind: the system call cannot be stopped).
static LOOKUPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Most lookup threads at a time: a program that keeps asking a dead DNS
/// server gets "not found" at once instead of a new thread every time.
const MAX_LOOKUPS: usize = 8;

/// Resolves `name` on a helper thread, so a slow or dead DNS server costs at
/// most `timeout`; a dotted address needs no lookup.
pub fn resolve(name: &str, port: u16, timeout: Duration) -> Option<Vec<SocketAddr>> {
    use std::sync::atomic::Ordering;
    if let Ok(ip) = name.parse::<std::net::IpAddr>() {
        return Some(vec![SocketAddr::new(ip, port)]);
    }
    if LOOKUPS.fetch_add(1, Ordering::SeqCst) >= MAX_LOOKUPS {
        LOOKUPS.fetch_sub(1, Ordering::SeqCst);
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let owned = name.to_owned();
    let spawned = std::thread::Builder::new().name("qb-dns".into()).spawn(move || {
        let r = (owned.as_str(), port).to_socket_addrs().map(|a| a.collect::<Vec<_>>());
        LOOKUPS.fetch_sub(1, Ordering::SeqCst);
        let _ = tx.send(r);
    });
    if spawned.is_err() {
        LOOKUPS.fetch_sub(1, Ordering::SeqCst);
        return None;
    }
    rx.recv_timeout(timeout).ok()?.ok()
}

/// [`client_open`]; with a `deadline`, the lookup and each connect attempt
/// only get the time left (without one the lookup gets [`DNS_TIMEOUT`] and the
/// connect attempts [`CONNECT_TIMEOUT`]).
fn client_connect(host: &[u8], port: i64, deadline: Option<Instant>) -> Option<Box<Conn>> {
    let port16 = valid_port(port)?;
    let host = &host[..host.iter().position(|&b| b == 0).unwrap_or(host.len())];
    let name = std::str::from_utf8(host).ok()?;
    let budget = deadline.map_or(DNS_TIMEOUT, |d| d.saturating_duration_since(Instant::now()));
    let addrs = resolve(name, port16, budget)?;
    let deadline = deadline.unwrap_or_else(|| Instant::now() + CONNECT_TIMEOUT);
    let stream = addrs.into_iter().filter(SocketAddr::is_ipv4).find_map(|a| {
        let left = deadline.checked_duration_since(Instant::now()).filter(|t| !t.is_zero())?;
        TcpStream::connect_timeout(&a, left).ok()
    })?;
    stream.set_nonblocking(true).ok()?;
    send_at_once(&stream);
    let mut c = Conn::new(Sock::Stream(stream), port as i32);
    c.hostname = host.to_vec();
    Some(c)
}

/// Each PUT goes out when it is made: a small one after another waited for the other
/// side to acknowledge the first, which it does up to 200 ms later.
fn send_at_once(stream: &TcpStream) {
    // (without it the data still arrives, only later)
    let _ = stream.set_nodelay(true);
}

/// Accepts one pending connection, or `None` when nobody is waiting.
pub fn accept(host: &Conn) -> Option<Box<Conn>> {
    let Sock::Listener(listener) = &host.sock else { return None };
    let (stream, peer) = listener.accept().ok()?;
    stream.set_nonblocking(true).ok()?;
    send_at_once(&stream);
    let mut c = Conn::new(Sock::Stream(stream), 0);
    if let SocketAddr::V4(v4) = peer {
        // IPv4 sockaddr bytes: port (network order), then the address.
        c.port = i32::from(u16::from_ne_bytes(v4.port().to_be_bytes()));
        c.ip4 = v4.ip().octets();
    }
    Some(c)
}

/// Result of parsing an `_OPENHOST`/`_OPENCLIENT` info string.
#[derive(Debug, PartialEq, Eq)]
pub struct Info {
    pub port: i32,
    /// Byte range of the host name inside the info string (`_OPENCLIENT`).
    pub host: Option<std::ops::Range<usize>>,
    /// Error raised by `VAL` on the port text (legacy raised it and went on
    /// with port 0).
    pub val_error: i32,
}

pub const METHOD_CLIENT: i32 = 0;
pub const METHOD_HOST: i32 = 1;

/// Kinds of TCP/IP handle: `_OPENCLIENT`, `_OPENHOST` (listening) and a
/// connection that `_OPENCONNECTION` accepted on a host.
pub const CONN_CLIENT: i32 = 1;
pub const CONN_HOST: i32 = 2;
pub const CONN_ACCEPTED: i32 = 3;

/// Parses `"TCP/IP:port"` (host) or `"TCP/IP:port:address"` (client).
/// `Err(val_error)` is legacy's -1 ("invalid arguments", error 5); `val_error`
/// is the error `VAL` raised on the port before the rejection (0 if none).
pub fn parse_info(info: &[u8], method: i32) -> Result<Info, i32> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (i, &b) in info.iter().enumerate() {
        if b == b':' {
            parts.push(start..i);
            start = i + 1;
        }
    }
    parts.push(start..info.len());
    if parts.len() < 2 {
        return Err(0);
    }
    if !info[parts[0].clone()].eq_ignore_ascii_case(b"TCP/IP") {
        return Err(0);
    }
    let (value, val_error) = match crate::val::val_f64(&info[parts[1].clone()]) {
        Ok(v) => (v, 0),
        Err(e) => (0.0, e),
    };
    let port = crate::round::fistp_i32(value);
    let host = match (method, parts.len()) {
        (METHOD_CLIENT, 3) => Some(parts[2].clone()),
        (METHOD_HOST, 2) => None,
        _ => return Err(val_error),
    };
    Ok(Info { port, host, val_error })
}

/// `_CONNECTIONADDRESS` text. `listener_ip` is the public address for a host
/// listener (empty: unknown).
pub fn address(conn: &Conn, conn_type: i32, listener_ip: &[u8]) -> Vec<u8> {
    format_address(conn_type, conn.port, conn.ip4, &conn.hostname, listener_ip)
}

/// `"TCP/IP:" + LTRIM$(STR$(port)) + ":" + address` as `func__connectionaddress`
/// built it: the public IP (or 127.0.0.1) for a listener, the dotted remote
/// address for an accepted connection, the host name for a client.
pub fn format_address(conn_type: i32, port: i32, ip4: [u8; 4], hostname: &[u8], listener_ip: &[u8]) -> Vec<u8> {
    let mut s = b"TCP/IP:".to_vec();
    s.extend_from_slice(crate::numfmt::str_i64(i64::from(port)).trim_ascii_start());
    s.push(b':');
    match conn_type {
        CONN_HOST if listener_ip.is_empty() => s.extend_from_slice(b"127.0.0.1"),
        CONN_HOST => s.extend_from_slice(listener_ip),
        CONN_ACCEPTED => {
            let ip = ip4.map(|o| o.to_string()).join(".");
            s.extend_from_slice(ip.as_bytes());
        }
        _ => s.extend_from_slice(hostname),
    }
    s
}

// --- WHATISMYIP (QB64 built it in BASIC) --------------------------

pub const MYIP_HOST: &str = "api.ipify.org";

/// The request legacy sent (its URL handling dropped the leading `/`).
pub fn myip_request(host: &str) -> Vec<u8> {
    format!("GET {host} HTTP/1.1\r\nHost: {host}\r\n\r\n").into_bytes()
}

/// BASIC `INSTR(start, hay, needle)`, 1-based; 0 = not found.
fn instr(start: usize, hay: &[u8], needle: &[u8]) -> usize {
    let from = start.max(1) - 1;
    if from >= hay.len() {
        return 0;
    }
    hay[from..].windows(needle.len()).position(|w| w == needle).map_or(0, |p| from + p + 1)
}

/// BASIC `MID$(s, start, len)`; `len = None` means "to the end".
fn mid(s: &[u8], start: usize, len: Option<i64>) -> &[u8] {
    let from = (start.max(1) - 1).min(s.len());
    let rest = &s[from..];
    match len {
        None => rest,
        Some(l) => &rest[..usize::try_from(l).unwrap_or(0).min(rest.len())],
    }
}

fn val_f32(s: &[u8]) -> f32 {
    crate::val::val_f64(s).map_or(0.0, |v| v as f32)
}

/// Reply parser: one call per poll, with all bytes received since the last
/// one. Mirrors the BASIC loop body of `whatismyip$` (Content-Length or a
/// chunk size line).
#[derive(Default)]
pub struct IpReply {
    acc: Vec<u8>,
    len: f32,
}

impl IpReply {
    pub fn feed(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        const E: &[u8] = b"\r\n";
        self.acc.extend_from_slice(data);
        let a = &self.acc;
        if self.len == 0.0 {
            let i = instr(1, a, b"\r\n\r\n");
            if i != 0 {
                let x = instr(1, a, b"Content-Length: ");
                if x != 0 && x < i {
                    let i2 = instr(x, a, E);
                    if i2 != 0 {
                        self.len = val_f32(mid(a, x + 16, Some(i2 as i64 - x as i64 - 16)));
                        self.acc = mid(a, i + 4, None).to_vec();
                    }
                } else {
                    let i2 = instr(i + 4, a, E);
                    if i2 != 0 {
                        let mut hex = b"&H".to_vec();
                        hex.extend_from_slice(mid(a, i + 4, Some(i2 as i64 - i as i64 - 2)));
                        self.len = val_f32(&hex);
                        self.acc = mid(a, i2 + 2, None).to_vec();
                    }
                }
            }
            None
        } else if self.acc.len() as f32 >= self.len {
            let n = crate::round::qbr(crate::round::f80_from_f64(f64::from(self.len)));
            Some(self.acc[..usize::try_from(n).unwrap_or(0).min(self.acc.len())].to_vec())
        } else {
            None
        }
    }
}

/// Asks `host:port` for this machine's public address. Returns empty text
/// when the server cannot be reached or does not answer within `timeout`.
pub fn fetch_ip(host: &str, port: u16, timeout: Duration) -> Vec<u8> {
    let start = Instant::now();
    let Some(mut c) = client_connect(host.as_bytes(), i64::from(port), Some(start + timeout)) else {
        return Vec::new();
    };
    c.send(&myip_request(host));
    let mut reply = IpReply::default();
    let mut buf = vec![0u8; 4096];
    let mut total = 0usize;
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let mut got = Vec::new();
        loop {
            let n = c.recv(&mut buf);
            if n == 0 {
                break;
            }
            total += n;
            if total > MAX_IP_REPLY {
                c.close();
                return Vec::new();
            }
            got.extend_from_slice(&buf[..n]);
        }
        if let Some(ip) = reply.feed(&got) {
            c.close();
            return ip;
        }
        if start.elapsed() > timeout {
            c.close();
            return Vec::new();
        }
    }
}

/// Largest reply [`fetch_ip`] accepts (headers + body); a longer one is not
/// an address and is dropped instead of accumulated.
pub const MAX_IP_REPLY: usize = 4096;

/// `WHATISMYIP()`: public IPv4 or IPv6 address from api.ipify.org (waiting at most
/// 5 s), or empty. Asked
/// once per process; later calls reuse the answer (also an empty one, so an
/// unreachable server does not cost the timeout on every call).
pub fn whatismyip() -> Vec<u8> {
    static IP: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    IP.get_or_init(|| ip_address_text(&fetch_public_ip())).clone()
}

/// The reply of the address service when it is an IPv4 or IPv6 address (spaces and
/// line ends around it removed), else empty: an error page, a captive-portal login
/// page or anything else a proxy answers with is no address for the program.
fn ip_address_text(reply: &[u8]) -> Vec<u8> {
    let text = reply.trim_ascii();
    match std::str::from_utf8(text).ok().map(str::parse::<std::net::IpAddr>) {
        Some(Ok(_)) => text.to_vec(),
        _ => Vec::new(),
    }
}

/// The public address over HTTPS (the reply cannot be changed on the way).
#[cfg(feature = "ext")]
fn fetch_public_ip() -> Vec<u8> {
    match qb_ext::http::request("GET", &format!("https://{MYIP_HOST}/"), "", &[], 5000) {
        Ok(r) if r.status == 200 && r.body.len() <= MAX_IP_REPLY => r.body,
        _ => Vec::new(),
    }
}

/// Without the HTTP(S) client (feature `ext` off): plain HTTP, as legacy did.
#[cfg(not(feature = "ext"))]
fn fetch_public_ip() -> Vec<u8> {
    fetch_ip(MYIP_HOST, 80, Duration::from_secs(5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    /// Polls `f` for up to two seconds.
    fn poll<T>(mut f: impl FnMut() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(v) = f() {
                return v;
            }
            assert!(start.elapsed() < Duration::from_secs(2), "timed out");
            sleep(Duration::from_millis(5));
        }
    }

    fn recv_exact(c: &mut Conn, n: usize) -> Vec<u8> {
        let mut got = Vec::new();
        poll(|| {
            let mut buf = [0u8; 4096];
            let k = c.recv(&mut buf);
            got.extend_from_slice(&buf[..k]);
            (got.len() >= n).then_some(())
        });
        got
    }

    #[test]
    fn loopback_echo_between_host_and_client() {
        let port = free_port();
        let host = host_open(i64::from(port)).expect("listen");
        assert_eq!(host.connected, -1);
        assert!(accept(&host).is_none(), "accept must not block");

        let mut client = client_open(b"localhost", i64::from(port)).expect("connect");
        assert_eq!(client.connected, -1);
        assert_eq!(client.hostname, b"localhost");
        let mut server = poll(|| accept(&host));
        assert_eq!(server.ip4, [127, 0, 0, 1]);

        let mut buf = [0u8; 16];
        assert_eq!(server.recv(&mut buf), 0, "recv must not block");
        assert_eq!(server.connected, -1);

        client.send(b"hello, world");
        assert_eq!(recv_exact(&mut server, 12), b"hello, world");
        server.send(&[0, 1, 2, 255]);
        assert_eq!(recv_exact(&mut client, 4), [0, 1, 2, 255]);

        let big: Vec<u8> = (0..50_000u32).map(|i| i as u8).collect();
        client.send(&big);
        assert_eq!(client.connected, -1);
        assert_eq!(recv_exact(&mut server, big.len()), big);

        client.close();
        poll(|| {
            server.recv(&mut buf);
            (server.connected == 0).then_some(())
        });
        server.close();
        host.close();
    }

    #[test]
    fn full_send_buffer_keeps_the_connection_and_the_data() {
        // A send that would block is not a lost connection; the rest is
        // queued and goes out on later calls, in order.
        let port = free_port();
        let host = host_open(i64::from(port)).expect("listen");
        let mut client = client_open(b"127.0.0.1", i64::from(port)).expect("connect");
        let mut server = poll(|| accept(&host));

        let block: Vec<u8> = (0..1_048_576u32).map(|i| (i % 251) as u8).collect();
        let mut blocks = 0usize;
        // nobody reads: keep sending until the socket buffers are full
        while client.queued() == 0 {
            assert!(blocks < 256, "send buffer never filled");
            client.send(&block);
            blocks += 1;
            assert_eq!(client.connected, -1, "full send buffer is not a lost connection");
        }
        client.send(&block);
        client.send(b"tail");
        blocks += 1;
        assert_eq!(client.connected, -1);

        // the reader drains; the client's own calls push the queue out
        let total = blocks * block.len() + 4;
        let mut got = Vec::with_capacity(total);
        let mut buf = vec![0u8; 65536];
        let start = Instant::now();
        while got.len() < total {
            assert!(start.elapsed() < Duration::from_secs(60), "timed out at {} of {total}", got.len());
            let k = server.recv(&mut buf);
            got.extend_from_slice(&buf[..k]);
            let mut one = [0u8; 1];
            client.recv(&mut one);
            if k == 0 {
                sleep(Duration::from_millis(1));
            }
        }
        assert_eq!(client.connected, -1);
        assert_eq!(client.queued(), 0);
        assert_eq!(got.len(), total);
        for (i, chunk) in got[..total - 4].chunks(block.len()).enumerate() {
            assert!(chunk == &block[..], "block {i} differs");
        }
        assert_eq!(&got[total - 4..], b"tail");
        client.close();
        server.close();
        host.close();
    }

    #[test]
    fn close_sends_what_is_still_queued() {
        let port = free_port();
        let host = host_open(i64::from(port)).expect("listen");
        let mut client = client_open(b"127.0.0.1", i64::from(port)).expect("connect");
        let mut server = poll(|| accept(&host));
        let block = vec![7u8; 1_048_576];
        let mut sent = 0usize;
        while client.queued() == 0 {
            assert!(sent < 256 * block.len(), "send buffer never filled");
            client.send(&block);
            sent += block.len();
        }
        // read on another thread while the client closes
        let reader = std::thread::spawn(move || {
            let mut n = 0usize;
            let mut buf = vec![0u8; 65536];
            let start = Instant::now();
            while server.connected != 0 && start.elapsed() < Duration::from_secs(60) {
                n += server.recv(&mut buf);
            }
            n
        });
        client.close();
        assert_eq!(reader.join().unwrap(), sent);
        host.close();
    }

    #[test]
    fn accepted_connection_reports_byte_swapped_remote_port() {
        let port = free_port();
        let host = host_open(i64::from(port)).unwrap();
        let client = client_open(b"127.0.0.1", i64::from(port)).unwrap();
        let server = poll(|| accept(&host));
        let local = match &client.sock {
            Sock::Stream(s) => s.local_addr().unwrap().port(),
            Sock::Listener(_) => unreachable!(),
        };
        assert_eq!(server.port, i32::from(u16::from_ne_bytes(local.to_be_bytes())));
        assert_eq!(address(&server, 3, b""), format!("TCP/IP:{}:127.0.0.1", server.port).into_bytes());
    }

    /// Many clients at once wait until the program takes them (elsewhere a system
    /// setting says how many).
    #[cfg(windows)]
    #[test]
    fn many_connections_wait() {
        let port = free_port();
        let host = host_open(i64::from(port)).expect("listen");
        let clients: Vec<_> = (0..600)
            .map(|k| TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|e| panic!("client {k}: {e}")))
            .collect();
        let taken: Vec<_> = clients.iter().map(|_| poll(|| accept(&host))).collect();
        assert_eq!(taken.len(), 600);
    }

    #[test]
    fn failures_return_none() {
        assert!(host_open(-1).is_none());
        assert!(host_open(65_536).is_none());
        assert!(client_open(b"localhost", -1).is_none());
        assert!(client_open(b"localhost", 70_000).is_none());
        assert!(client_open(b"no-such-host.invalid", 80).is_none());
        let port = free_port(); // nothing listens there
        assert!(client_open(b"127.0.0.1", i64::from(port)).is_none());
        let busy = TcpListener::bind("0.0.0.0:0").unwrap();
        assert!(host_open(i64::from(busy.local_addr().unwrap().port())).is_none() || cfg!(unix));
    }

    #[test]
    fn hostname_stops_at_nul() {
        let port = free_port();
        let host = host_open(i64::from(port)).unwrap();
        let c = client_open(b"127.0.0.1\0garbage", i64::from(port)).unwrap();
        assert_eq!(c.hostname, b"127.0.0.1");
        assert_eq!(address(&c, 1, b""), format!("TCP/IP:{port}:127.0.0.1").into_bytes());
        drop(host);
    }

    #[test]
    fn listener_address_uses_public_ip_or_localhost() {
        let host = host_open(0).unwrap();
        let mut h = host;
        h.port = 4567;
        assert_eq!(address(&h, 2, b""), b"TCP/IP:4567:127.0.0.1");
        assert_eq!(address(&h, 2, b"203.0.113.9"), b"TCP/IP:4567:203.0.113.9");
    }

    #[test]
    fn parse_host_and_client_info() {
        let ok = |p, h: Option<std::ops::Range<usize>>| Ok(Info { port: p, host: h, val_error: 0 });
        assert_eq!(parse_info(b"TCP/IP:7319", METHOD_HOST), ok(7319, None));
        assert_eq!(parse_info(b"tcp/ip:7319", METHOD_HOST), ok(7319, None));
        assert_eq!(parse_info(b"TCP/IP:7319:localhost", METHOD_CLIENT), ok(7319, Some(12..21)));
        assert_eq!(parse_info(b"TCP/IP:80:", METHOD_CLIENT), ok(80, Some(10..10)));
        assert_eq!(parse_info(b"TCP/IP:", METHOD_HOST), ok(0, None));
        assert_eq!(parse_info(b"TCP/IP: 12.5", METHOD_HOST), ok(12, None)); // VAL + round half even
        assert_eq!(parse_info(b"TCP/IP:13.5", METHOD_HOST), ok(14, None));
        assert_eq!(parse_info(b"TCP/IP:&H10", METHOD_HOST), ok(16, None));
        assert_eq!(parse_info(b"TCP/IP:-5", METHOD_HOST), ok(-5, None));
        assert_eq!(parse_info(b"TCP/IP:1E20", METHOD_HOST), ok(i32::MIN, None));
    }

    #[test]
    fn parse_rejects_bad_info() {
        for (info, method) in [
            (&b""[..], METHOD_HOST),
            (b"TCP/IP", METHOD_HOST),
            (b"UDP:80", METHOD_HOST),
            (b"TCP/IP:80:host", METHOD_HOST),
            (b"TCP/IP:80", METHOD_CLIENT),
            (b"TCP/IP:80:a:b", METHOD_CLIENT),
            (b"TCP/IP:1:2:3:4:5:6:7:8:9:10:11:12", METHOD_CLIENT),
            (b"QBNEXIDE:80", METHOD_HOST),
        ] {
            assert_eq!(parse_info(info, method), Err(0), "{}", String::from_utf8_lossy(info));
        }
    }

    #[test]
    fn parse_reports_val_errors() {
        // VAL("&H" + 17 hex digits) overflows: legacy raised the error and used port 0.
        let r = parse_info(b"TCP/IP:&H11111111111111111", METHOD_HOST).unwrap();
        assert_eq!(r.port, 0);
        assert_ne!(r.val_error, 0);
        // Rejected after VAL ran: the VAL error is still reported.
        assert_eq!(parse_info(b"TCP/IP:&H11111111111111111", METHOD_CLIENT), Err(r.val_error));
    }

    #[test]
    fn myip_request_matches_legacy_bytes() {
        assert_eq!(myip_request("api.ipify.org"), b"GET api.ipify.org HTTP/1.1\r\nHost: api.ipify.org\r\n\r\n");
    }

    #[test]
    fn myip_reply_with_content_length() {
        let mut r = IpReply::default();
        assert_eq!(r.feed(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n"), None);
        assert_eq!(r.feed(b"\r\n203.0."), None); // length found, body too short
        assert_eq!(r.feed(b"113.9"), Some(b"203.0.113.9".to_vec()));
        let mut r = IpReply::default();
        assert_eq!(r.feed(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n1.2.3.4"), None); // checked next poll
        assert_eq!(r.feed(b""), Some(b"1.2.3.4".to_vec()));
    }

    #[test]
    fn myip_reply_chunked() {
        let mut r = IpReply::default();
        assert_eq!(r.feed(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nb\r\n203.0.113.9\r\n0\r\n\r\n"), None);
        assert_eq!(r.feed(b""), Some(b"203.0.113.9".to_vec()));
        let mut r = IpReply::default();
        assert_eq!(r.feed(b"HTTP/1.1 200 OK\r\n\r\n"), None);
        assert_eq!(r.feed(b"7"), None);
        assert_eq!(r.feed(b"\r\n1.2.3.4\r\n"), None);
        assert_eq!(r.feed(b""), Some(b"1.2.3.4".to_vec()));
    }

    #[test]
    fn fetch_ip_from_a_local_server() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut req = vec![0u8; 256];
            let n = s.read(&mut req).unwrap();
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n10.9.8.7\n").unwrap();
            req.truncate(n);
            req
        });
        assert_eq!(fetch_ip("127.0.0.1", port, Duration::from_secs(5)), b"10.9.8.7\n");
        assert_eq!(t.join().unwrap(), myip_request("127.0.0.1"));
        let closed = free_port();
        assert_eq!(fetch_ip("127.0.0.1", closed, Duration::from_secs(5)), b"");
    }

    #[test]
    fn resolve_answers_within_the_timeout() {
        let a = resolve("127.0.0.1", 80, Duration::from_millis(1)).expect("dotted address");
        assert_eq!(a, vec![SocketAddr::from(([127, 0, 0, 1], 80))]);
        let start = Instant::now();
        let _ = resolve("localhost", 80, Duration::from_secs(2));
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn only_an_address_is_taken_as_the_public_address() {
        assert_eq!(ip_address_text(b"10.9.8.7\n"), b"10.9.8.7");
        assert_eq!(ip_address_text(b" 2001:db8::1\r\n"), b"2001:db8::1");
        for bad in [&b""[..], b"<html>login</html>", b"10.9.8", b"1.2.3.4 evil", b"999.1.1.1", b"\xff"] {
            assert_eq!(ip_address_text(bad), b"", "{:?}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn fetch_ip_gives_up_after_timeout() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let start = Instant::now();
        assert_eq!(fetch_ip("127.0.0.1", port, Duration::from_millis(300)), b"");
        assert!(start.elapsed() >= Duration::from_millis(300));
        drop(server);
    }

    #[test]
    fn fetch_ip_connect_respects_the_timeout() {
        // non-routable: the connect fails at once or hangs, but never past the budget
        let start = Instant::now();
        assert_eq!(fetch_ip("10.255.255.1", 80, Duration::from_millis(300)), b"");
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn fetch_ip_drops_an_oversized_reply() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut req = [0u8; 256];
            let _ = s.read(&mut req);
            // a header block that never ends
            let _ = s.write_all(&[b'x'; MAX_IP_REPLY * 4]);
        });
        let start = Instant::now();
        assert_eq!(fetch_ip("127.0.0.1", port, Duration::from_secs(10)), b"");
        assert!(start.elapsed() < Duration::from_secs(5), "reply was not capped");
        t.join().unwrap();
    }

    #[test]
    fn queue_past_the_cap_loses_the_connection() {
        let port = free_port();
        let host = host_open(i64::from(port)).expect("listen");
        let mut client = client_open(b"127.0.0.1", i64::from(port)).expect("connect");
        let server = poll(|| accept(&host));
        let block = vec![3u8; 1_048_576];
        let mut blocks = 0usize;
        // nobody reads: fill the socket buffers first
        while client.queued() == 0 {
            assert!(blocks < 256, "send buffer never filled");
            client.send(&block);
            blocks += 1;
        }
        assert_eq!(client.connected, -1);
        let big = vec![0u8; MAX_QUEUED];
        for _ in 0..2 {
            if client.connected != 0 {
                client.send(&big);
            }
        }
        assert_eq!(client.connected, 0, "an unread peer past the cap is a lost connection");
        assert_eq!(client.queued(), 0);
        client.close();
        server.close();
        host.close();
    }
}
