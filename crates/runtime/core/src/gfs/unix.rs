//! Legacy GFS_C (fstream) behaviour on top of std::fs.
use super::Slot;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};

pub struct Handle(pub Option<File>);
impl Handle {
    pub const NONE: Handle = Handle(None);
    pub fn close(&mut self) {
        self.0 = None;
    }
}

/// Opens like `CreateFileA` with `OPEN_ALWAYS` (`how` != 0) or
/// `OPEN_EXISTING`: a missing file is created, an existing one is kept as it is
/// ([`open`] empties it for `how` 2). Writes go to the current position (no
/// O_APPEND: APPEND mode seeks to LOF itself, PUT/SEEK need real positions).
/// The file, or whether the open was refused for lack of permission (as opposed
/// to a missing file or path).
fn try_open(name: &std::path::Path, access: i32, how: i32) -> Result<File, bool> {
    let mut o = OpenOptions::new();
    match access {
        1 => o.read(true),
        2 => o.write(true),
        _ => o.read(true).write(true),
    };
    let writes = access & 2 != 0;
    o.create(how != 0 && writes).truncate(false);
    let denied = |e: std::io::Error| e.kind() == std::io::ErrorKind::PermissionDenied;
    match o.open(name) {
        Ok(f) => Ok(f),
        Err(e) if how != 0 && !writes && e.kind() == std::io::ErrorKind::NotFound => {
            // read-only OPEN_ALWAYS: create the missing file, leave an existing one alone
            let _ = OpenOptions::new().write(true).create_new(true).open(name);
            OpenOptions::new().read(true).open(name).map_err(denied)
        }
        Err(e) => Err(denied(e)),
    }
}

pub fn open(s: &mut Slot, namez: &[u8], access: i32, restrictions: i32, how: i32) -> i32 {
    // a serial port, not a file called COM1:9600,N,8,1 in the current folder
    if s.file.com_port != 0 {
        return open_com(s, access);
    }
    let name = super::os_path(&namez[..namez.len() - 1]);
    let mut h = try_open(&name, access, how);
    let mut denied = matches!(h, Err(true));
    if how == 3 && h.is_err() {
        // like GFS_WINDOWS: read+write, then read-only, then write-only
        s.file.read = 1;
        s.file.write = 0;
        h = try_open(&name, 1, how);
        denied |= matches!(h, Err(true));
        if h.is_err() {
            s.file.read = 0;
            s.file.write = 1;
            h = try_open(&name, 2, how);
            denied |= matches!(h, Err(true));
        }
    }
    match h {
        Ok(f) => {
            // one fstat for all: the file's identity, whether it is a regular file, and a
            // folder, which opens for reading but is "Permission denied" as on Windows
            let meta = f.metadata().ok();
            if meta.as_ref().is_some_and(std::fs::Metadata::is_dir) {
                return -7;
            }
            s.ident = meta.filter(std::fs::Metadata::is_file).and_then(|m| identity(&m));
            // OUTPUT empties the file only once it is this program's to write
            let empty = how == 2 && access & 2 != 0;
            if s.ident.is_some() && (!share(&f, restrictions) || (empty && f.set_len(0).is_err())) {
                s.ident = None;
                return -7;
            }
            s.os = Handle(Some(f));
            0
        }
        // the file is there (or its folder is) but may not be opened this way:
        // "Permission denied", not "File not found" / "Bad file name"
        Err(_) if denied => -7,
        Err(_) if how != 0 => -11,
        Err(_) => -5,
    }
}

pub fn lof(s: &mut Slot) -> i64 {
    match s.os.0.as_ref().and_then(|f| f.metadata().ok()) {
        Some(m) if s.file.read != 0 || s.file.write != 0 => m.len() as i64,
        _ => -1,
    }
}

pub fn setpos(s: &mut Slot, position: i64) -> i32 {
    if let Some(f) = s.os.0.as_mut()
        && f.seek(SeekFrom::Start(position as u64)).is_err()
    {
        return -3; // as GFS_WINDOWS
    }
    0
}

pub fn write(s: &mut Slot, data: &[u8]) -> i32 {
    let e = write_raw(s, data);
    if e == 0 {
        s.file.pos += data.len() as i64;
    }
    e
}

/// [`write`] that leaves `file.pos` alone when it succeeds (the bytes are
/// already counted in it).
pub fn write_raw(s: &mut Slot, data: &[u8]) -> i32 {
    let Some(f) = s.os.0.as_mut() else { return -7 };
    // (write_all goes on after an interrupted call)
    if let Err(e) = f.write_all(data) {
        // what did get written moved the file position: read it back, so that
        // the next statement does not work from a position the file is not at
        if let Ok(p) = f.stream_position() {
            s.file.pos = p as i64;
        }
        // a full disk is "Disk full" (61), not "Permission denied"
        return if matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded) { -13 } else { -7 };
    }
    0
}

pub fn read(s: &mut Slot, data: &mut [u8]) -> (i32, i64) {
    let Some(f) = s.os.0.as_mut() else { return (-7, 0) };
    let mut done = 0;
    while done < data.len() {
        match f.read(&mut data[done..]) {
            Ok(0) => break,
            Ok(n) => done += n,
            // a signal arrived during the call: nothing was read, ask again
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            // the OS offset moved by what was read: keep the position with it
            Err(_) => {
                s.file.pos += done as i64;
                return (-7, done as i64);
            }
        }
    }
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
    let Some(f) = s.os.0.as_mut() else { return Err(()) };
    loop {
        match f.read(buf) {
            Ok(n) => return Ok(n),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(()),
        }
    }
}

/// Device and inode of a file.
fn identity(m: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((m.dev(), m.ino()))
}

/// Device and inode of a regular file; `None` for a device, FIFO or socket
/// (found by [`open`]).
pub fn regular(s: &Slot) -> Option<(u64, u64)> {
    s.ident
}

/// `OPEN ... LOCK READ`, `LOCK WRITE` or `LOCK READ WRITE` (Windows share
/// modes) on Linux: a whole-file `flock`, exclusive for a file opened with
/// any LOCK clause and shared otherwise, so that one program's LOCK clause
/// refuses the other programs' OPEN of the file and the other way round.
/// Stricter than Windows: LOCK READ and LOCK WRITE refuse every other OPEN.
/// False when another file number or program holds a lock that refuses
/// this OPEN; a file system without `flock` opens as before. Regular files only.
#[cfg(target_os = "linux")]
fn share(f: &File, restrictions: i32) -> bool {
    use std::os::fd::AsRawFd;
    let op = if restrictions != 0 { libc::LOCK_EX } else { libc::LOCK_SH };
    // SAFETY: plain call on an open descriptor.
    if unsafe { libc::flock(f.as_raw_fd(), op | libc::LOCK_NB) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() != Some(libc::EWOULDBLOCK)
}

/// macOS and other systems: whole-file `flock` locks there may conflict
/// with the program's own LOCK byte ranges (one lock list for both), so the
/// LOCK clause of OPEN is not enforced.
#[cfg(not(target_os = "linux"))]
fn share(_f: &File, _restrictions: i32) -> bool {
    true
}

/// Linux: open file description locks (released only when this file number
/// is closed, and seen by the program's other file numbers, as Windows
/// LockFile); a kernel without them uses process locks.
#[cfg(target_os = "linux")]
fn setlk(fd: i32, fl: &mut libc::flock) -> i32 {
    use std::sync::atomic::{AtomicBool, Ordering};
    static NO_OFD: AtomicBool = AtomicBool::new(false);
    if !NO_OFD.load(Ordering::Relaxed) {
        // SAFETY: plain call, `fl` valid (l_pid 0 as F_OFD_SETLK requires).
        if unsafe { libc::fcntl(fd, libc::F_OFD_SETLK, fl as *mut libc::flock) } == 0 {
            return 0;
        }
        if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINVAL) {
            return -1;
        }
        NO_OFD.store(true, Ordering::Relaxed);
    }
    // SAFETY: as above.
    unsafe { libc::fcntl(fd, libc::F_SETLK, fl as *mut libc::flock) }
}

/// Other systems: process locks (closing another file number of the same
/// file in the program releases them; documented).
#[cfg(all(unix, not(target_os = "linux")))]
fn setlk(fd: i32, fl: &mut libc::flock) -> i32 {
    // SAFETY: plain call, `fl` valid.
    unsafe { libc::fcntl(fd, libc::F_SETLK, fl as *mut libc::flock) }
}

/// LOCK / UNLOCK of the inclusive range `start..=end` (`end` -1 = to the end
/// of any file length) with `fcntl` record locks, which other programs that
/// lock the file see: a range another program holds is "Permission denied",
/// as on Windows. A file opened for writing takes an exclusive lock, a file
/// opened only for reading (INPUT, ACCESS READ) a shared one (`fcntl` only
/// allows that much). A file system without record locks behaves as before
/// (every LOCK succeeds).
pub fn lock(s: &mut Slot, start: i64, end: i64, lock: bool) -> i32 {
    if end != -1 && end < start {
        return -4;
    }
    let Some(f) = s.os.0.as_ref() else { return -9 };
    let start_u = start as u64;
    // fcntl length 0 = to the end of any file length
    let len: u64 = if end == -1 || (end - start) as u64 >= i64::MAX as u64 { 0 } else { (end - start) as u64 + 1 };
    let last = |a: u64, n: u64| if n == 0 { u64::MAX } else { a + (n - 1) };
    if lock {
        // LockFile refuses a range that overlaps one this file number holds
        // (fcntl would merge the two without a word)
        if s.locks.iter().any(|&(a, n)| a <= last(start_u, len) && start_u <= last(a, n)) {
            return -7;
        }
    } else if !s.locks.contains(&(start_u, len)) {
        // UnlockFile takes only a range that was locked, exactly
        return -7;
    }
    let e = record_lock(f, start, len, lock, s.file.write != 0);
    if e != 0 {
        return e;
    }
    if lock {
        s.locks.push((start_u, len));
    } else {
        s.locks.retain(|&r| r != (start_u, len));
    }
    0
}

/// The `fcntl` record lock of [`lock`] (`len` 0 = to the end of any file
/// length): 0, -7 when another program holds the range, -9 for other errors.
fn record_lock(f: &File, start: i64, len: u64, lock: bool, write: bool) -> i32 {
    use std::os::fd::AsRawFd;
    // SAFETY: an all-zero flock is a valid value.
    let mut fl: libc::flock = unsafe { std::mem::zeroed() };
    fl.l_type = (if !lock {
        libc::F_UNLCK
    } else if write {
        libc::F_WRLCK
    } else {
        libc::F_RDLCK
    }) as _;
    fl.l_whence = libc::SEEK_SET as _;
    fl.l_start = start as libc::off_t;
    fl.l_len = len as libc::off_t;
    if setlk(f.as_raw_fd(), &mut fl) != 0 {
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EACCES | libc::EAGAIN) => return -7,
            // no record locks on this file system: as before
            Some(libc::ENOLCK | libc::EOPNOTSUPP | libc::ENOSYS) => {}
            _ => return -9,
        }
    }
    0
}

/// The device of `COMn`. Linux, as Wine names them: COM1-COM32 are the serial
/// ports `/dev/ttyS0`-`31`, COM33-COM64 the USB adapters `/dev/ttyUSB0`-`31`, COM65
/// and up the modem-class USB devices `/dev/ttyACM0`... macOS and the BSDs have no
/// numbered ports: COMn is the n-th callout device `/dev/cu.*` in name order, without
/// the built-in `Bluetooth-Incoming-Port` and `debug-console`.
pub(super) fn com_device(port: u8) -> Option<std::path::PathBuf> {
    let n = u32::from(port).checked_sub(1)?;
    #[cfg(target_os = "linux")]
    {
        let name = match n {
            0..=31 => format!("/dev/ttyS{n}"),
            32..=63 => format!("/dev/ttyUSB{}", n - 32),
            _ => format!("/dev/ttyACM{}", n - 64),
        };
        Some(name.into())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut names: Vec<String> = std::fs::read_dir("/dev")
            .ok()?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|s| s.starts_with("cu.") && !s.ends_with("Bluetooth-Incoming-Port") && !s.ends_with("debug-console"))
            .collect();
        names.sort();
        names.get(n as usize).map(|s| std::path::Path::new("/dev").join(s))
    }
}

/// The `termios` speed of a baud rate, None for a rate the system has no setting for.
fn speed(baud: i32) -> Option<libc::speed_t> {
    Some(match baud {
        50 => libc::B50,
        75 => libc::B75,
        110 => libc::B110,
        134 => libc::B134,
        150 => libc::B150,
        200 => libc::B200,
        300 => libc::B300,
        600 => libc::B600,
        1200 => libc::B1200,
        1800 => libc::B1800,
        2400 => libc::B2400,
        4800 => libc::B4800,
        9600 => libc::B9600,
        19200 => libc::B19200,
        38400 => libc::B38400,
        57600 => libc::B57600,
        115200 => libc::B115200,
        230400 => libc::B230400,
        _ => return None,
    })
}

/// Sets the serial line of `fd` as `OPEN "COMn:..."` asked: raw bytes, speed, data
/// bits, parity, stop bits, and the DS timeout for reads (`VTIME`, tenths of a
/// second; DS0 returns what has arrived at once). False when `fd` is no serial line
/// or the system has no such setting (mark and space parity outside Linux).
pub(super) fn com_configure(fd: i32, f: &super::GfsFile) -> bool {
    // SAFETY: termios calls on an open descriptor with a valid struct.
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut t) != 0 {
            return false;
        }
        com_termios(&mut t, f) && libc::tcsetattr(fd, libc::TCSANOW, &t) == 0
    }
}

/// The settings of [`com_configure`] written into `t`; false when the system has no
/// such setting.
pub(super) fn com_termios(t: &mut libc::termios, f: &super::GfsFile) -> bool {
    // SAFETY: termios helpers on a valid struct.
    unsafe {
        libc::cfmakeraw(t);
        let Some(sp) = speed(f.com_baud_rate) else { return false };
        if libc::cfsetispeed(t, sp) != 0 || libc::cfsetospeed(t, sp) != 0 {
            return false;
        }
    }
    t.c_cflag &= !(libc::CSIZE | libc::PARENB | libc::PARODD | libc::CSTOPB);
    t.c_cflag |= libc::CLOCAL | libc::CREAD;
    t.c_cflag |= match f.com_data_bits_per_byte {
        5 => libc::CS5,
        6 => libc::CS6,
        7 => libc::CS7,
        _ => libc::CS8,
    };
    // 1.5 stop bits: the line has only 1 or 2, and 1.5 is meant for 5 data bits
    if f.com_stop_bits >= 15 {
        t.c_cflag |= libc::CSTOPB;
    }
    match f.com_parity {
        0 => {}
        1 => t.c_cflag |= libc::PARENB,
        2 => t.c_cflag |= libc::PARENB | libc::PARODD,
        #[cfg(target_os = "linux")]
        3 => t.c_cflag |= libc::PARENB | libc::CMSPAR,
        #[cfg(target_os = "linux")]
        4 => t.c_cflag |= libc::PARENB | libc::CMSPAR | libc::PARODD,
        _ => return false,
    }
    t.c_cc[libc::VMIN] = 0;
    t.c_cc[libc::VTIME] = (f.com_ds_x.max(0) / 100).clamp(if f.com_ds_x > 0 { 1 } else { 0 }, 255) as libc::cc_t;
    true
}

/// `OPEN "COMn:..."`: the port's device, set up by [`com_configure`]; "Device
/// unavailable" when there is no such port or it cannot be set up that way.
fn open_com(s: &mut Slot, access: i32) -> i32 {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    let Some(path) = com_device(s.file.com_port) else { return -8 };
    let mut o = OpenOptions::new();
    match access {
        1 => o.read(true),
        2 => o.write(true),
        _ => o.read(true).write(true),
    };
    // not waiting for a modem's carrier, and not becoming the program's terminal
    o.custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK);
    let Ok(file) = o.open(&path) else { return -8 };
    let fd = file.as_raw_fd();
    if !com_configure(fd, &s.file) {
        return -8;
    }
    // reads wait as the DS timeout says, not O_NONBLOCK
    // SAFETY: fcntl on an open descriptor.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags == -1 || libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) == -1 {
            return -8;
        }
    }
    s.ident = None;
    s.os = Handle(Some(file));
    0
}

/// LOC of a serial port: the bytes received and not yet read.
pub fn com_in_queue(s: &Slot) -> i64 {
    use std::os::fd::AsRawFd;
    let Some(f) = s.os.0.as_ref() else { return 0 };
    let mut n: libc::c_int = 0;
    // SAFETY: FIONREAD writes one int.
    if unsafe { libc::ioctl(f.as_raw_fd(), libc::FIONREAD, &mut n) } != 0 {
        return 0;
    }
    i64::from(n)
}
