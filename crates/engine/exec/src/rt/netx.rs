//! TCP/IP handles of the runtime: `_OPENHOST`, `_OPENCLIENT`,
//! `_OPENCONNECTION`, `_CONNECTED`, `_CONNECTIONADDRESS$` and GET/PUT/CLOSE
//! on negative handles. Sockets, the info parser and addresses are
//! `qb_runtime::net`; this is the handle table.

use qb_runtime::error::code;
use super::builtins::Host;
use super::{e, Stop, R, V};
use qb_runtime::net::{self as qnet, Conn};

pub(crate) struct Handle {
    conn: Box<Conn>,
    /// `qnet::CONN_CLIENT`, `CONN_HOST` or `CONN_ACCEPTED`
    ctype: i32,
    inbuf: Vec<u8>,
    /// the last GET of a fixed size could not be filled (EOF(handle) is -1)
    eof: bool,
    /// receive buffer of [`update`], allocated at its first use (not per GET)
    rbuf: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Net {
    /// handle i (1-based) is slot i-1; the BASIC value is -1-i
    handles: Vec<Option<Handle>>,
}

impl Drop for Net {
    fn drop(&mut self) {
        for h in self.handles.drain(..).flatten() {
            Conn::close(*h.conn);
        }
    }
}

impl Net {
    /// `CLOSE` without a file number (also RUN, CHAIN and CLEAR): every TCP/IP handle.
    pub(crate) fn close_all(&mut self) {
        for h in self.handles.drain(..).flatten() {
            Conn::close(*h.conn);
        }
    }
    fn register(&mut self, conn: Box<Conn>, ctype: i32) -> i32 {
        let h = Handle { conn, ctype, inbuf: Vec::new(), eof: false, rbuf: Vec::new() };
        if let Some(k) = self.handles.iter().position(|x| x.is_none()) {
            self.handles[k] = Some(h);
            return k as i32 + 1;
        }
        self.handles.push(Some(h));
        self.handles.len() as i32
    }
    fn get(&mut self, v: i64) -> Option<&mut Handle> {
        if v >= 0 {
            return None;
        }
        let i = (-(v + 1)) as usize;
        self.handles.get_mut(i.checked_sub(1)?)?.as_mut()
    }
}

/// Bytes received and not yet taken by a GET that [`update`] holds at most (more when
/// one GET asks for more): past this the rest stays with the system, whose full
/// receive buffer makes the peer wait (TCP flow control). A peer that sent faster
/// than the program reads made this buffer grow until memory ran out.
const MAX_BUFFERED: usize = 4 << 20;

/// `stream_update`: what the socket has received so far, up to [`MAX_BUFFERED`] or
/// `need` (the size the GET asks for), whichever is larger.
fn update(h: &mut Handle, need: usize) {
    let conn = &mut h.conn;
    fill(&mut h.inbuf, &mut h.rbuf, need, |buf| conn.recv(buf));
}

/// [`update`] with the socket's read as `recv` (0 = nothing more now).
fn fill(inbuf: &mut Vec<u8>, rbuf: &mut Vec<u8>, need: usize, mut recv: impl FnMut(&mut [u8]) -> usize) {
    let cap = need.max(MAX_BUFFERED);
    if rbuf.is_empty() {
        *rbuf = vec![0u8; 65536];
    }
    while inbuf.len() < cap {
        let n = recv(rbuf);
        if n == 0 {
            break;
        }
        inbuf.extend_from_slice(&rbuf[..n]);
        if n < rbuf.len() {
            break;
        }
    }
}

fn open<'a>(vm: &mut dyn Host<'a>, method: i32, info: &[u8]) -> R<i64> {
    let Ok(parsed) = qnet::parse_info(info, method, false) else { return e(code::ILLEGAL_FUNCTION_CALL) };
    let conn = if method == qnet::METHOD_CLIENT {
        qnet::client_open(&info[parsed.host.unwrap_or_default()], i64::from(parsed.port))
    } else {
        qnet::host_open(i64::from(parsed.port))
    };
    if parsed.val_error != 0 {
        // as in QB64: VAL raised the error and the open went on
        vm.rt().net_pending_error = parsed.val_error;
    }
    let Some(conn) = conn else { return Ok(0) };
    let i = vm.rt().net.register(conn, if method == qnet::METHOD_CLIENT { qnet::CONN_CLIENT } else { qnet::CONN_HOST });
    Ok(i64::from(-1 - i))
}

/// Handles `name` for TCP/IP; `None` if it is not a network call (or not a negative handle).
pub(crate) fn call<'a>(vm: &mut dyn Host<'a>, name: &str, a: &[V]) -> Option<R<Option<V>>> {
    let h0 = a.first().map_or(0, |v| v.i());
    let r = match name {
        "_OPENHOST" | "_OPENCLIENT" => {
            let m = if name == "_OPENCLIENT" { 0 } else { 1 };
            open(vm, m, a[0].s()).map(|v| Some(V::I(v)))
        }
        "_OPENCONNECTION" => (|| {
            let Some(h) = vm.rt().net.get(h0) else { return e(code::INVALID_HANDLE) };
            if h.ctype != qnet::CONN_HOST {
                return e(code::INVALID_HANDLE);
            }
            let Some(c) = qnet::accept(&h.conn) else { return Ok(Some(V::I(0))) };
            let i = vm.rt().net.register(c, qnet::CONN_ACCEPTED);
            Ok(Some(V::I(i64::from(-1 - i))))
        })(),
        "_CONNECTED" => match vm.rt().net.get(h0) {
            Some(h) if h.ctype == qnet::CONN_HOST => Ok(Some(V::I(-1))),
            Some(h) => {
                h.conn.flush();
                Ok(Some(V::I(h.conn.connected.into())))
            }
            None => e(code::BAD_FILE_NAME_OR_NUMBER),
        },
        "_CONNECTIONADDRESS$" => match vm.rt().net.get(h0) {
            Some(h) => {
                // a listener reports the public address (asked from api.ipify.org)
                let ip = if h.ctype == qnet::CONN_HOST { qnet::whatismyip() } else { Vec::new() };
                Ok(Some(V::S(qnet::address(&h.conn, h.ctype, &ip))))
            }
            None => e(code::BAD_FILE_NAME_OR_NUMBER),
        },
        "CLOSE" if h0 < 0 => {
            if let Some(slot) = (-(h0 + 1) as usize).checked_sub(1).and_then(|i| vm.rt().net.handles.get_mut(i))
                && let Some(h) = slot.take() {
                    Conn::close(*h.conn);
                }
            Ok(None)
        }
        "PUTSTR" | "PUTREC" if h0 < 0 => (|| {
            let data: Vec<u8> = if name == "PUTSTR" { a[2].s().to_vec() } else { vm.bytes(a[2].p(), a[3].i() as usize)?.to_vec() };
            let Some(h) = vm.rt().net.get(h0) else { return e(code::BAD_FILE_NAME_OR_NUMBER) };
            if h.ctype == qnet::CONN_HOST {
                return e(code::BAD_FILE_NAME_OR_NUMBER);
            }
            h.conn.send(&data);
            Ok(None)
        })(),
        "GETSTR" if h0 < 0 => (|| {
            let Some(h) = vm.rt().net.get(h0) else { return e(code::BAD_FILE_NAME_OR_NUMBER) };
            if h.ctype == qnet::CONN_HOST {
                return e(code::BAD_FILE_NAME_OR_NUMBER);
            }
            update(h, 0);
            h.eof = h.inbuf.is_empty();
            Ok(Some(V::S(std::mem::take(&mut h.inbuf))))
        })(),
        "GETREC" if h0 < 0 => (|| {
            let n = a[3].i() as usize;
            let Some(h) = vm.rt().net.get(h0) else { return e(code::BAD_FILE_NAME_OR_NUMBER) };
            if h.ctype == qnet::CONN_HOST {
                return e(code::BAD_FILE_NAME_OR_NUMBER);
            }
            update(h, n);
            h.eof = h.inbuf.len() < n;
            if h.eof {
                return Ok(None);
            }
            let got: Vec<u8> = h.inbuf.drain(..n).collect();
            vm.bytes(a[2].p(), n)?.copy_from_slice(&got);
            Ok(None)
        })(),
        // a whole array as one block of bytes, like a record
        "PUTARR" | "GETARR" if h0 < 0 => (|| {
            let (base, total) = vm.array_extent(a[2].p())?;
            if total == 0 {
                return e(code::SUBSCRIPT_OUT_OF_RANGE);
            }
            let n = total as usize;
            let data = if name == "PUTARR" { vm.bytes(base, n)?.to_vec() } else { Vec::new() };
            let Some(h) = vm.rt().net.get(h0) else { return e(code::BAD_FILE_NAME_OR_NUMBER) };
            if h.ctype == qnet::CONN_HOST {
                return e(code::BAD_FILE_NAME_OR_NUMBER);
            }
            if name == "PUTARR" {
                h.conn.send(&data);
                return Ok(None);
            }
            update(h, n);
            h.eof = h.inbuf.len() < n;
            if h.eof {
                return Ok(None);
            }
            let got: Vec<u8> = h.inbuf.drain(..n).collect();
            vm.bytes(base, n)?.copy_from_slice(&got);
            Ok(None)
        })(),
        // a whole array of variable-length strings: PUT sends every element's characters;
        // GET fills each element with as many characters as it holds, once that many
        // have arrived for all of them
        "PUTSTRARR" | "GETSTRARR" if h0 < 0 => (|| {
            let (base, total) = vm.array_extent(a[2].p())?;
            if total == 0 {
                return e(code::SUBSCRIPT_OUT_OF_RANGE);
            }
            let mut cur = Vec::new();
            for k in 0..total / 8 {
                cur.push(vm.load_str(base + k * 8)?);
            }
            let Some(h) = vm.rt().net.get(h0) else { return e(code::BAD_FILE_NAME_OR_NUMBER) };
            if h.ctype == qnet::CONN_HOST {
                return e(code::BAD_FILE_NAME_OR_NUMBER);
            }
            if name == "PUTSTRARR" {
                h.conn.send(&cur.concat());
                return Ok(None);
            }
            let n: usize = cur.iter().map(Vec::len).sum();
            update(h, n);
            h.eof = h.inbuf.len() < n;
            if h.eof {
                return Ok(None);
            }
            let got: Vec<u8> = h.inbuf.drain(..n).collect();
            let mut at = 0;
            for (k, c) in cur.iter().enumerate() {
                vm.store_str(base + k as u64 * 8, &got[at..at + c.len()])?;
                at += c.len();
            }
            Ok(None)
        })(),
        // EOF(handle): whether the last GET of a value went without data (as in QB64)
        "EOF" if h0 < 0 => match vm.rt().net.get(h0) {
            Some(h) if h.ctype != qnet::CONN_HOST => Ok(Some(V::I(if h.eof { -1 } else { 0 }))),
            _ => e(code::BAD_FILE_NAME_OR_NUMBER),
        },
        _ => return None,
    };
    let r = match (r, std::mem::take(&mut vm.rt().net_pending_error)) {
        (Ok(v), 0) => Ok(v),
        (Ok(_), err) => Err(Stop::Err(err)),
        (x, _) => x,
    };
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::{fill, MAX_BUFFERED};

    /// A peer that sends without end: the bytes held stop near the cap, so the rest
    /// waits in the system and TCP slows the peer down.
    #[test]
    fn receiving_stops_at_the_cap() {
        let (mut inbuf, mut rbuf) = (Vec::new(), Vec::new());
        let mut calls = 0usize;
        fill(&mut inbuf, &mut rbuf, 0, |b| {
            calls += 1;
            assert!(calls < 10_000, "reading never stopped");
            b.len()
        });
        assert!(inbuf.len() >= MAX_BUFFERED && inbuf.len() < MAX_BUFFERED + 65536, "{}", inbuf.len());
        // nothing more is read while the program has not taken what is held
        fill(&mut inbuf, &mut rbuf, 0, |_| panic!("read past the cap"));
        // a GET of more than the cap still gets its bytes
        let want = MAX_BUFFERED * 2;
        fill(&mut inbuf, &mut rbuf, want, |b| b.len());
        assert!(inbuf.len() >= want);
    }

    #[test]
    fn a_short_read_ends_the_update() {
        let (mut inbuf, mut rbuf) = (Vec::new(), Vec::new());
        let mut left = 3;
        fill(&mut inbuf, &mut rbuf, 0, |b| {
            let n = left.min(b.len());
            b[..n].fill(7);
            left -= n;
            n
        });
        assert_eq!(inbuf, [7, 7, 7]);
    }
}
