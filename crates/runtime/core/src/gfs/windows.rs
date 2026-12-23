use super::{GfsFile, Slot};
use crate::win32::*;
use std::ptr::null_mut;

#[derive(Clone, Copy)]
pub struct Handle(pub HANDLE);
impl Handle {
    pub const NONE: Handle = Handle(null_mut());
    pub fn close(&mut self) {
        // SAFETY: handle came from CreateFileA or CreateFileW.
        unsafe { CloseHandle(self.0) };
    }
}

fn map_open_error(e: DWORD) -> i32 {
    match e {
        3 => -6,
        4 | 29 | 30 => -9,
        5 | 19 | 33 | 32 => -7,
        15 | 21 => -8,
        _ => -5,
    }
}

pub fn open(s: &mut Slot, namez: &[u8], access: i32, restrictions: i32, mut how: i32) -> i32 {
    let f: &mut GfsFile = &mut s.file;
    let mut x: DWORD = 0;
    if access & 1 != 0 {
        x |= GENERIC_READ;
    }
    if access & 2 != 0 {
        x |= GENERIC_WRITE;
    }
    let mut x2 = FILE_SHARE_READ | FILE_SHARE_WRITE;
    if restrictions & 1 != 0 {
        x2 ^= FILE_SHARE_READ;
    }
    if restrictions & 2 != 0 {
        x2 ^= FILE_SHARE_WRITE;
    }
    // SAFETY: Win32 calls with valid NUL-terminated names and owned structs.
    unsafe {
        if f.com_port != 0 {
            // \\.\COMn: the DOS names COM1-COM9 are the only ones Win32 knows
            let portname = format!("\\\\.\\COM{}\0", f.com_port);
            let h = CreateFileA(portname.as_ptr(), x, 0, null_mut(), OPEN_EXISTING, 0, null_mut());
            if h == INVALID_HANDLE_VALUE {
                return -8;
            }
            s.os = Handle(h);
            let mut cs = DCB { DCBlength: std::mem::size_of::<DCB>() as u32, ..DCB::default() };
            if GetCommState(h, &mut cs) == 0 {
                CloseHandle(h);
                return -8;
            }
            cs.BaudRate = f.com_baud_rate as u32;
            let mut stop: u8 = 0; // legacy x2 kept its share-mode value when no case matched
            stop = match f.com_stop_bits {
                10 => 0,
                15 => 1,
                20 => 2,
                _ => stop,
            };
            cs.StopBits = stop;
            cs.ByteSize = f.com_data_bits_per_byte as u8;
            let parity: u8 = match f.com_parity {
                0 => 0,
                1 => 2,
                2 => 1,
                3 => 4,
                4 => 3,
                _ => stop,
            };
            cs.Parity = parity;
            if parity == 0 {
                cs.bits &= !2;
            } else {
                cs.bits |= 2;
            }
            if f.com_rs != 0 {
                cs.bits &= !(3 << 12); // RTS_CONTROL_DISABLE
            }
            if f.com_bin_asc == 0 {
                cs.bits |= 1;
            } else {
                cs.bits &= !1;
            }
            cs.EofChar = 26;
            if SetCommState(h, &mut cs) == 0 {
                CloseHandle(h);
                return -8;
            }
            let mut ct = COMMTIMEOUTS::default();
            if f.com_ds_x == 0 {
                ct.ReadIntervalTimeout = MAXDWORD;
            } else {
                ct.ReadTotalTimeoutConstant = f.com_ds_x as u32;
            }
            ct.WriteTotalTimeoutConstant = f.com_cs_x as u32;
            if SetCommTimeouts(h, &mut ct) == 0 {
                CloseHandle(h);
                return -8;
            }
            return 0;
        }

        // a UTF-8 name (ไทย.bas) through CreateFileW, as _FILEEXISTS and KILL read it
        let wide = utf16z(namez);
        let create = |access: DWORD, share: DWORD, disposition: DWORD| match &wide {
            Some(w) => CreateFileW(w.as_ptr(), access, share, null_mut(), disposition, FILE_ATTRIBUTE_NORMAL, null_mut()),
            None => CreateFileA(namez.as_ptr(), access, share, null_mut(), disposition, FILE_ATTRIBUTE_NORMAL, null_mut()),
        };
        let x3 = if how != 0 { OPEN_ALWAYS } else { OPEN_EXISTING };
        let mut h;
        loop {
            h = create(x, x2, x3);
            if h != INVALID_HANDLE_VALUE {
                break;
            }
            if how == 3 {
                x = GENERIC_READ;
                f.read = 1;
                f.write = 0;
                how += 1;
                continue;
            }
            if how == 4 {
                x = GENERIC_WRITE;
                f.read = 0;
                f.write = 1;
                how += 1;
                continue;
            }
            return map_open_error(GetLastError());
        }
        if how == 2 {
            let mut hi: DWORD = 0;
            let lo = GetFileSize(h, &mut hi);
            if lo != 0 || hi != 0 {
                CloseHandle(h);
                h = create(x, x2, TRUNCATE_EXISTING);
                if h == INVALID_HANDLE_VALUE {
                    return map_open_error(GetLastError());
                }
            }
        }
        s.os = Handle(h);
    }
    0
}

pub fn lof(s: &mut Slot) -> i64 {
    let mut hi: DWORD = 0;
    // SAFETY: open handle.
    unsafe {
        let lo = GetFileSize(s.os.0, &mut hi);
        if lo == 0xFFFF_FFFF && GetLastError() != NO_ERROR {
            return -3;
        }
        (i64::from(hi) << 32) | i64::from(lo)
    }
}

pub fn setpos(s: &mut Slot, position: i64) -> i32 {
    let mut hi = (position >> 32) as i32;
    // SAFETY: open handle.
    unsafe {
        if SetFilePointer(s.os.0, position as i32, &mut hi, FILE_BEGIN) == 0xFFFF_FFFF
            && GetLastError() != NO_ERROR
        {
            return -3;
        }
    }
    0
}

pub fn write(s: &mut Slot, data: &[u8]) -> i32 {
    let (e, n) = put(s, data);
    s.file.pos += n as i64;
    e
}

/// [`write`] of bytes that are already counted in `file.pos`: an error takes those
/// that were not written out of it again.
pub fn write_raw(s: &mut Slot, data: &[u8]) -> i32 {
    let (e, n) = put(s, data);
    s.file.pos -= (data.len() - n) as i64;
    e
}

/// Writes `data` at the OS offset: the result and the bytes written.
fn put(s: &mut Slot, mut data: &[u8]) -> (i32, usize) {
    let mut done = 0usize;
    while !data.is_empty() {
        let n = data.len().min(0xFFFF_FFFF) as DWORD;
        let mut written: DWORD = 0;
        // SAFETY: open handle, buffer valid for n bytes.
        unsafe {
            if WriteFile(s.os.0, data.as_ptr(), n, &mut written, null_mut()) == 0 {
                let e = GetLastError();
                // 112 ERROR_DISK_FULL, 39 ERROR_HANDLE_DISK_FULL: "Disk full" as elsewhere
                return (if e == 5 || e == 33 { -7 } else if e == 112 || e == 39 { -13 } else { -9 }, done);
            }
        }
        data = &data[written as usize..];
        done += written as usize;
        if written != n {
            return (-1, done);
        }
    }
    (0, done)
}

pub fn read(s: &mut Slot, data: &mut [u8]) -> (i32, i64) {
    let mut done = 0usize;
    while done < data.len() {
        let n = (data.len() - done).min(0xFFFF_FFFF) as DWORD;
        let mut got: DWORD = 0;
        // SAFETY: open handle, buffer valid for n bytes.
        let ok = unsafe { ReadFile(s.os.0, data[done..].as_mut_ptr(), n, &mut got, null_mut()) };
        if ok == 0 {
            // SAFETY: plain call.
            let e = unsafe { GetLastError() };
            // 109 ERROR_BROKEN_PIPE: the other end closed the pipe, which is its end
            if e != 109 {
                return (if e == 5 || e == 33 { -7 } else { -9 }, done as i64);
            }
            got = 0;
        }
        done += got as usize;
        s.file.pos += i64::from(got);
        if got != n {
            data[done..].fill(0);
            s.file.eof_passed = 1;
            return (-10, done as i64);
        }
    }
    s.file.eof_passed = 0;
    (0, done as i64)
}

pub fn lock(s: &mut Slot, start: i64, end: i64, lock: bool) -> i32 {
    let mut bytes = end as u64;
    if bytes != u64::MAX {
        bytes = bytes.wrapping_sub(start as u64).wrapping_add(1);
    }
    let (slo, shi) = (start as u64 as DWORD, ((start as u64) >> 32) as DWORD);
    let (blo, bhi) = (bytes as DWORD, (bytes >> 32) as DWORD);
    // SAFETY: open handle.
    unsafe {
        let ok =
            if lock { LockFile(s.os.0, slo, shi, blo, bhi) } else { UnlockFile(s.os.0, slo, shi, blo, bhi) };
        if ok == 0 {
            let e = GetLastError();
            if e == 5 || e == 33 || (!lock && e == 158) {
                return -7;
            }
            return -9;
        }
    }
    0
}

/// Up to `buf.len()` bytes at the file offset; `Ok(0)` at the end of the file.
pub fn read_some(s: &mut Slot, buf: &mut [u8]) -> Result<usize, ()> {
    let n = buf.len().min(0xFFFF_FFFF) as DWORD;
    let mut got: DWORD = 0;
    // SAFETY: open handle, buffer valid for n bytes.
    if unsafe { ReadFile(s.os.0, buf.as_mut_ptr(), n, &mut got, null_mut()) } == 0 {
        return Err(());
    }
    Ok(got as usize)
}

/// Volume serial number and file index of a disk file; `None` for a
/// device, pipe or COM port.
pub fn regular(s: &Slot) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_TYPE_DISK, GetFileInformationByHandle, GetFileType,
    };
    // SAFETY: open handle, owned struct.
    unsafe {
        if GetFileType(s.os.0) != FILE_TYPE_DISK {
            return None;
        }
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(s.os.0, &mut info) == 0 {
            return None;
        }
        Some((
            u64::from(info.dwVolumeSerialNumber),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        ))
    }
}

pub fn com_in_queue(s: &Slot) -> i64 {
    let mut st = COMSTAT::default();
    let mut ignore: DWORD = 0;
    // SAFETY: open COM handle.
    if unsafe { ClearCommError(s.os.0, &mut ignore, &mut st) } == 0 {
        return 0;
    }
    i64::from(st.cbInQue)
}
