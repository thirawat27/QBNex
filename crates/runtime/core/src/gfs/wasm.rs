//! Browser build: files live in the run's in-memory tree ([`crate::vfs`]).
//! Opening follows `GFS_WINDOWS` (`OPEN_ALWAYS` creates, `how` 2 truncates)
//! and fails with the codes Windows gives: a missing file -5, a missing
//! folder -6, a folder or a forbidden name -7 / -5.
use super::Slot;
use crate::vfs::{self, Data, Error};

/// The file and the offset the next read or write starts at.
pub struct Handle(pub Option<Data>, pub u64);
impl Handle {
    pub const NONE: Handle = Handle(None, 0);
    pub fn close(&mut self) {
        *self = Handle::NONE;
    }
}

pub fn open(s: &mut Slot, namez: &[u8], _access: i32, _restrictions: i32, how: i32) -> i32 {
    // no serial ports in a browser: "Device unavailable"
    if s.file.com_port != 0 {
        return -8;
    }
    let name = &namez[..namez.len() - 1];
    match vfs::fs().open(name, how != 0, how == 2) {
        Ok(d) => {
            s.os = Handle(Some(d), 0);
            // the OS offset of a file is file.pos (no separate offset to keep)
            0
        }
        Err(Error::NotFound | Error::BadName) => -5,
        Err(Error::PathNotFound | Error::NotDir) => -6,
        Err(_) => -7,
    }
}

pub fn lof(s: &mut Slot) -> i64 {
    match &s.os.0 {
        Some(d) => vfs::data(d).bytes.len() as i64,
        None => -1,
    }
}

pub fn setpos(s: &mut Slot, position: i64) -> i32 {
    if position < 0 {
        return -3;
    }
    s.os.1 = position as u64;
    0
}

pub fn write(s: &mut Slot, data: &[u8]) -> i32 {
    let e = write_raw(s, data);
    if e == 0 {
        s.file.pos += data.len() as i64;
    }
    e
}

/// [`write`] that leaves `file.pos` alone.
pub fn write_raw(s: &mut Slot, data: &[u8]) -> i32 {
    let Handle(Some(d), pos) = &mut s.os else { return -7 };
    let mut f = vfs::data(d);
    // usize is 32 bits here: a SEEK past 4 GiB cut to a small offset wrote over the start
    // of the file, and an end past usize::MAX wrapped and panicked on the slice below.
    let Some((at, end)) = usize::try_from(*pos).ok().and_then(|at| Some((at, at.checked_add(data.len())?))) else {
        return -13; // "Disk full": no in-memory file is that large
    };
    let len = f.bytes.len();
    if len < end {
        if f.bytes.try_reserve(end - len).is_err() {
            return -13; // "Disk full"
        }
        f.bytes.resize(end, 0);
    }
    f.bytes[at..end].copy_from_slice(data);
    f.dirty = true;
    *pos = end as u64;
    0
}

/// Bytes at the offset; the offset moves past them.
fn take(s: &mut Slot, buf: &mut [u8]) -> Option<usize> {
    let Handle(Some(d), pos) = &mut s.os else { return None };
    let f = vfs::data(d);
    // an offset past usize (SEEK beyond 4 GiB) is past the end, not cut to a small one
    let at = usize::try_from(*pos).unwrap_or(usize::MAX).min(f.bytes.len());
    let n = buf.len().min(f.bytes.len() - at);
    buf[..n].copy_from_slice(&f.bytes[at..at + n]);
    *pos += n as u64;
    Some(n)
}

pub fn read(s: &mut Slot, data: &mut [u8]) -> (i32, i64) {
    let Some(done) = take(s, data) else { return (-7, 0) };
    s.file.pos += done as i64;
    if done < data.len() {
        data[done..].fill(0);
        s.file.eof_passed = 1;
        return (-10, done as i64);
    }
    s.file.eof_passed = 0;
    (0, done as i64)
}

/// Up to `buf.len()` bytes at the file offset; `Ok(0)` at the end of the file.
pub fn read_some(s: &mut Slot, buf: &mut [u8]) -> Result<usize, ()> {
    take(s, buf).ok_or(())
}

/// No identity: the file is read and written without a read-ahead block or
/// a write buffer (it is memory already).
pub fn regular(_s: &Slot) -> Option<(u64, u64)> {
    None
}

/// No other program can open the file, so there is nothing to lock against;
/// the ranges are checked and kept as on Linux and macOS.
pub fn lock(s: &mut Slot, start: i64, end: i64, lock: bool) -> i32 {
    if end != -1 && end < start {
        return -4;
    }
    if s.os.0.is_none() {
        return -9;
    }
    let start_u = start as u64;
    let len: u64 = if end == -1 || (end - start) as u64 >= i64::MAX as u64 { 0 } else { (end - start) as u64 + 1 };
    let last = |a: u64, n: u64| if n == 0 { u64::MAX } else { a + (n - 1) };
    if lock {
        if s.locks.iter().any(|&(a, n)| a <= last(start_u, len) && start_u <= last(a, n)) {
            return -7;
        }
        s.locks.push((start_u, len));
    } else {
        if !s.locks.contains(&(start_u, len)) {
            return -7;
        }
        s.locks.retain(|&r| r != (start_u, len));
    }
    0
}

pub fn com_in_queue(_s: &Slot) -> i64 {
    0
}
