//! GFS — the generic file system layer under OPEN/CLOSE/GET/PUT/PRINT #/INPUT #.
//!
//! QB64's `gfs_new` ... `gfs_unlock` and `gfs_open_com_syntax`, with the
//! table of open files owned here.
//!
//! Return codes are the legacy GFS codes:
//! -1 non-specific, -2 invalid handle, -3 bad file mode, -4 illegal function
//! call, -5 file not found, -6 path not found, -7 permission denied,
//! -8 device unavailable, -9 path/file access error, -10 read past EOF,
//! -11 bad file name, -13 disk full (-12 is `fileio`'s bad file mode on OPEN).
//!
//! Windows uses the same Win32 calls as legacy (`GFS_WINDOWS`). Other systems
//! follow the legacy `GFS_C` fstream behaviour with `std::fs` (not verified on
//! those systems yet). The browser build keeps its files in memory
//! ([`crate::vfs`]).

use std::sync::Mutex;

/// One entry of the file table (`gfs_file_struct` without the fstream pointers).
#[repr(C)]
#[derive(Debug)]
pub struct GfsFile {
    pub id: i64,
    pub open: u8,
    pub read: u8,
    pub write: u8,
    pub lock_read: u8,
    pub lock_write: u8,
    /// Current byte position (base 0).
    pub pos: i64,
    pub eof_reached: u8,
    pub eof_passed: u8,
    pub fileno: i32,
    /// 1 RANDOM, 2 BINARY, 3 INPUT, 4 OUTPUT/APPEND.
    pub type_: u8,
    pub record_length: i64,
    /// Column for PRINT # tabbing (base 1 once opened).
    pub column: i64,
    pub com_port: u8,
    pub com_baud_rate: i32,
    pub com_parity: i8,
    pub com_data_bits_per_byte: i8,
    pub com_stop_bits: i8,
    pub com_bin_asc: i8,
    pub com_asc_lf: i8,
    pub com_rs: i8,
    pub com_cd_x: i32,
    pub com_cs_x: i32,
    pub com_ds_x: i32,
    pub com_op_x: i32,
    /// Opened as "SCRN:".
    pub scrn: u8,
    /// Opened FOR APPEND (`type_` is 4, as for OUTPUT).
    pub append: u8,
}

impl GfsFile {
    const fn zeroed() -> Self {
        GfsFile {
            id: 0,
            open: 0,
            read: 0,
            write: 0,
            lock_read: 0,
            lock_write: 0,
            pos: 0,
            eof_reached: 0,
            eof_passed: 0,
            fileno: 0,
            type_: 0,
            record_length: 0,
            column: 0,
            com_port: 0,
            com_baud_rate: 0,
            com_parity: 0,
            com_data_bits_per_byte: 0,
            com_stop_bits: 0,
            com_bin_asc: 0,
            com_asc_lf: 0,
            com_rs: 0,
            com_cd_x: 0,
            com_cs_x: 0,
            com_ds_x: 0,
            com_op_x: 0,
            scrn: 0,
            append: 0,
        }
    }
}

struct Slot {
    /// Boxed so its address stays the same while the table grows.
    file: Box<GfsFile>,
    os: os::Handle,
    /// A regular file opened for reading: INPUT # and LINE INPUT # read it
    /// through [`ReadAhead`] (a device, pipe or COM port is read byte by byte,
    /// a block read could wait for bytes that are not there yet).
    buffered: bool,
    ra: ReadAhead,
    /// The file itself (device and inode, or volume and file index) for a
    /// regular file: a write through one file number drops what other file
    /// numbers of the same file read ahead.
    ident: Option<(u64, u64)>,
    /// Linux and macOS: byte ranges (start, length; 0 = to the end of any file)
    /// this file number holds with LOCK, so that UNLOCK must name one of them
    /// exactly and LOCK may not overlap one, as on Windows.
    #[cfg_attr(windows, allow(dead_code))]
    locks: Vec<(u64, u64)>,
    /// Bytes given back by [`Table::step_back`] of a file that cannot seek (a pipe, a
    /// device), the next one last: they are read again before new ones. `file.pos` is
    /// already in front of them.
    unread: Vec<u8>,
    /// Bytes written to a regular file and not yet given to the system: `PRINT #`
    /// made one system call per item. The OS file offset is at `file.pos - wb.len()`.
    /// Only a file whose writes may wait ([`Slot::writes_wait`]) has any.
    /// Every operation other than a write gives them to the system first
    /// ([`Table::flush_same`]), and so do CLOSE, OPEN, the end of the program, the
    /// statements that use a file by its name ([`user_path`]), SHELL, and a thread
    /// that does it every [`FLUSH_EVERY`] so that other programs see the file grow.
    wb: Vec<u8>,
    /// Error of a write [`Table::flush_all`] did on its own: the next operation on
    /// this file number reports it.
    wb_err: i32,
    /// LOF of a file no other program may write to (opened with LOCK WRITE or LOCK
    /// READ WRITE, which Windows enforces): only this file number changes its size, so
    /// the size is asked once and again only after its own bytes reach the file
    /// (EOF and LOF made a system call each time). -1 = not known.
    lof_cache: i64,
}

impl Slot {
    /// Written bytes may stay in [`Slot::wb`]: a regular file that is written as text
    /// (OUTPUT, APPEND), or one no other file number or program can have open (LOCK READ
    /// WRITE). A PUT to any other RANDOM or BINARY file goes to the system at once: the
    /// range may be one that somebody else holds with LOCK, and PUT is where the program
    /// asks. Waiting, it got no error, the next PUT got the 70, and the record was lost.
    /// (LOCK WRITE alone lets others open the file for reading, and they can LOCK it too.)
    fn writes_wait(&self) -> bool {
        self.ident.is_some() && self.file.scrn == 0 && (self.file.type_ == 4 || (self.file.lock_read != 0 && self.file.lock_write != 0))
    }

    /// The file has a position to go to: not a pipe, a console or a serial port.
    fn seekable(&self) -> bool {
        self.ident.is_some() || cfg!(target_arch = "wasm32")
    }
}

/// Size at which [`Slot::wb`] is written out.
const WRITE_BEHIND_MAX: usize = 64 * 1024;

/// How long written bytes may wait in [`Slot::wb`] at most (a browser build has
/// no flush thread: the bytes wait for the next flush the program causes).
#[cfg(not(target_arch = "wasm32"))]
const FLUSH_EVERY: std::time::Duration = std::time::Duration::from_millis(200);

/// Some [`Slot::wb`] holds bytes ([`flush_pending`] has work to do).
static DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Gives every file's written bytes to the system. Must not be called while the
/// file table is locked (the lock is not re-entrant).
pub fn flush_pending() {
    if DIRTY.load(std::sync::atomic::Ordering::Acquire) {
        // the flag is cleared only while the table is held: readers test it under the
        // lock, and a flag cleared before the bytes were written let a reader on another
        // file number skip bytes that were still waiting
        let mut t = table();
        if DIRTY.swap(false, std::sync::atomic::Ordering::AcqRel) {
            t.flush_all();
        }
    }
}

/// At the end of the program: gives every file's written bytes to the system and
/// returns the first write error (GFS code, 0 for none) a file still open holds,
/// so the runner can say that a file is incomplete instead of ending quietly.
pub fn flush_at_end() -> i32 {
    let mut t = table();
    DIRTY.store(false, std::sync::atomic::Ordering::Release);
    t.flush_all();
    t.slots.iter_mut().map(|s| std::mem::take(&mut s.wb_err)).find(|&e| e != 0).unwrap_or(0)
}

/// Writes the files' pending bytes from a panic hook (the builds abort on panic,
/// so nothing is dropped): without waiting, since the panic may have happened
/// while the table was locked.
pub fn flush_for_panic() {
    let t = match TABLE.try_lock() {
        Ok(t) => Some(t),
        Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    };
    if let Some(mut t) = t {
        t.flush_all();
    }
}

/// Starts the thread that writes pending bytes out every [`FLUSH_EVERY`].
fn start_flusher() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let _ = std::thread::Builder::new().name("qb-file-flush".into()).spawn(|| {
                loop {
                    std::thread::sleep(FLUSH_EVERY);
                    flush_pending();
                }
            });
        });
    }
}

/// Bytes read ahead of the position for the byte-at-a-time readers (INPUT #,
/// LINE INPUT #, INPUT$ of an INPUT file): one system call per block instead
/// of one per byte (and one more per step back).
///
/// While `data` is not empty the OS file offset is at `start + data.len()` and
/// `GfsFile::pos` (the program's position) lies inside the block. Every other
/// operation puts the OS offset back first ([`Table::sync`]). The block is only
/// used while `epoch` equals [`Table::epoch`], which every OPEN, LOCK/UNLOCK and
/// [`invalidate_read_ahead`] change, and a write through any file number of
/// the same file drops it: bytes written through any file number (or by a
/// SHELL command) are never read from an older block.
#[derive(Default)]
struct ReadAhead {
    data: Vec<u8>,
    start: i64,
    epoch: u64,
    /// Size of the next block: it starts small (a program that opens a file to
    /// read one line reads little more than that line) and doubles while the
    /// program goes on reading.
    size: usize,
}

/// Smallest and largest [`ReadAhead`] block.
const READ_AHEAD_MIN: usize = 4 * 1024;
const READ_AHEAD_MAX: usize = 64 * 1024;

/// Largest [`Table::read`] served from a [`ReadAhead`] block; larger reads are one
/// system call anyway.
const READ_SMALL_MAX: usize = 1024;

/// Highest usable file number; larger numbers are "Bad file name or number".
pub(crate) const MAX_FILENO: i32 = 32767;

pub(crate) struct Table {
    slots: Vec<Slot>,
    freed: Vec<i32>,
    nextid: i64,
    /// `gfs_fileno[f]` = table index or -1; index 0 unused.
    fileno: Vec<i32>,
    read_bytes: i64,
    /// Changes whenever file contents may have changed (see [`ReadAhead`]).
    epoch: u64,
}

// SAFETY: raw pointers inside point into data owned by the same table.
unsafe impl Send for Table {}

static TABLE: Mutex<Table> =
    Mutex::new(Table { slots: Vec::new(), freed: Vec::new(), nextid: 1, fileno: Vec::new(), read_bytes: 0, epoch: 0 });

/// Locks the file table. Not re-entrant: helpers below take `&mut Table`.
pub(crate) fn table() -> std::sync::MutexGuard<'static, Table> {
    TABLE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Files may have been changed outside the file table (SHELL, and BSAVE, KILL and
/// NAME through [`crate::hostfs`]): bytes read ahead are read again from the file.
/// Must not be called while the file table is locked.
pub fn invalidate_read_ahead() {
    table().epoch += 1;
}

impl Table {
    fn fileno_n(&self) -> i32 {
        (self.fileno.len() as i32 - 1).max(0)
    }

    pub(crate) fn f(&mut self, i: i32) -> &mut GfsFile {
        &mut self.slots[i as usize].file
    }

    /// `gfs_new`.
    pub(crate) fn new_entry(&mut self) -> i32 {
        let i = if let Some(i) = self.freed.pop() {
            i
        } else {
            self.slots.push(Slot {
                file: Box::new(GfsFile::zeroed()),
                os: os::Handle::NONE,
                buffered: false,
                ra: ReadAhead::default(),
                ident: None,
                locks: Vec::new(),
                unread: Vec::new(),
                wb: Vec::new(),
                wb_err: 0,
                lof_cache: -1,
            });
            self.slots.len() as i32 - 1
        };
        let id = self.nextid;
        self.nextid += 1;
        let s = &mut self.slots[i as usize];
        *s.file = GfsFile::zeroed();
        s.os = os::Handle::NONE;
        s.buffered = false;
        s.ra = ReadAhead::default();
        s.ident = None;
        s.locks.clear();
        s.unread.clear();
        s.wb.clear();
        s.wb_err = 0;
        s.lof_cache = -1;
        s.file.id = id;
        i
    }

    /// Gives the bytes of [`Slot::wb`] to the system; returns a write error, this
    /// one's or one [`Table::flush_all`] kept.
    fn flush(&mut self, i: i32) -> i32 {
        let s = &mut self.slots[i as usize];
        if s.wb.is_empty() {
            return std::mem::take(&mut s.wb_err);
        }
        let wb = std::mem::take(&mut s.wb);
        s.lof_cache = -1;
        let e = os::write_raw(s, &wb);
        // the buffer keeps its capacity for the next writes
        s.wb = wb;
        s.wb.clear();
        if e != 0 { e } else { std::mem::take(&mut s.wb_err) }
    }

    /// [`Table::flush`] of `i` and of the other file numbers of the same file (their
    /// errors are kept for them): what any of them wrote is in the file before `i`
    /// reads it or asks for its size.
    fn flush_same(&mut self, i: i32) -> i32 {
        self.flush_others(i);
        self.flush(i)
    }

    /// [`Table::flush`] of the other file numbers of the file `i` has open.
    fn flush_others(&mut self, i: i32) {
        if let Some(id) = self.slots[i as usize].ident {
            for j in 0..self.slots.len() as i32 {
                if j != i && !self.slots[j as usize].wb.is_empty() && self.slots[j as usize].ident == Some(id) {
                    let e = self.flush(j);
                    if e != 0 {
                        self.slots[j as usize].wb_err = e;
                    }
                }
            }
        }
    }

    /// Every file's pending bytes to the system; errors are kept per file number.
    fn flush_all(&mut self) {
        for j in 0..self.slots.len() as i32 {
            if !self.slots[j as usize].wb.is_empty() {
                let e = self.flush(j);
                if e != 0 {
                    self.slots[j as usize].wb_err = e;
                }
            }
        }
    }

    /// Writes pending bytes ([`Table::flush_same`]), then [`Table::sync_ra`].
    fn sync(&mut self, i: i32) -> i32 {
        let e = self.flush_same(i);
        if e != 0 {
            return e;
        }
        self.sync_ra(i)
    }

    /// Puts the OS file offset back at the program's position when a
    /// [`ReadAhead`] block moved it, and drops the block.
    fn sync_ra(&mut self, i: i32) -> i32 {
        let s = &mut self.slots[i as usize];
        if s.ra.data.is_empty() {
            return 0;
        }
        s.ra.data.clear();
        let pos = s.file.pos;
        os::setpos(s, pos)
    }

    /// `gfs_validhandle`.
    pub(crate) fn valid(&self, i: i32) -> bool {
        if i < 0 || i as usize >= self.slots.len() {
            return false;
        }
        let f = &self.slots[i as usize].file;
        f.scrn != 0 || f.open != 0
    }

    /// `gfs_fileno_valid`: -2 invalid number, 1 in use, 0 unused.
    /// A query never grows the table (legacy grew it to `f`, so `EOF(2000000000)`
    /// allocated gigabytes); numbers above [`MAX_FILENO`] are invalid (error 52).
    pub(crate) fn fileno_valid(&mut self, f: i32) -> i32 {
        if f <= 0 || f > MAX_FILENO {
            return -2;
        }
        if f <= self.fileno_n() {
            return if self.fileno[f as usize] == -1 { 0 } else { 1 };
        }
        0
    }

    /// Table index of file number `f`, -1 when it is not in use.
    pub(crate) fn fileno_index(&self, f: i32) -> i32 {
        usize::try_from(f).ok().and_then(|f| self.fileno.get(f)).copied().unwrap_or(-1)
    }

    /// `gfs_fileno_freefile`: lowest unused file number.
    pub(crate) fn freefile(&self) -> i32 {
        let n = self.fileno_n();
        (1..=n).find(|&x| self.fileno[x as usize] == -1).unwrap_or(n + 1)
    }

    /// `gfs_fileno_use` (handles assumed valid). The table grows here, only
    /// for a number [`Table::fileno_valid`] accepts.
    pub(crate) fn fileno_use(&mut self, f: i32, i: i32) {
        if f <= 0 || f > MAX_FILENO {
            return;
        }
        if f as usize >= self.fileno.len() {
            self.fileno.resize(f as usize + 1, -1);
        }
        self.fileno[f as usize] = i;
        self.f(i).fileno = f;
    }

    /// Returns an entry from [`Table::new_entry`] that never became open to
    /// the free list (`free` only takes open entries, so a failed OPEN leaked
    /// its slot).
    fn release(&mut self, i: i32) {
        let s = &mut self.slots[i as usize];
        s.file.open = 0;
        s.os = os::Handle::NONE;
        self.freed.push(i);
    }

    /// `gfs_free`.
    fn free(&mut self, i: i32) -> i32 {
        if !self.valid(i) {
            return -2;
        }
        let f = self.f(i);
        f.open = 0;
        let fileno = f.fileno;
        if fileno != 0 {
            self.fileno[fileno as usize] = -1;
        }
        self.freed.push(i);
        0
    }

    /// `gfs_close`.
    pub(crate) fn close(&mut self, i: i32) -> i32 {
        // the file is closed even when its last bytes could not be written (a full disk)
        let werr = if self.valid(i) { self.flush(i) } else { 0 };
        let x = self.free(i);
        if x != 0 {
            return x;
        }
        let s = &mut self.slots[i as usize];
        s.ra = ReadAhead::default();
        s.buffered = false;
        s.ident = None;
        // (closing the file also releases its LOCKs, as on Windows)
        s.locks.clear();
        if s.file.scrn == 0 {
            s.os.close();
        }
        werr
    }

    /// `gfs_lof`.
    pub(crate) fn lof(&mut self, i: i32) -> i64 {
        if !self.valid(i) {
            return -2;
        }
        if self.slots[i as usize].file.scrn != 0 {
            return -4;
        }
        // this file number's own pending bytes end at its position: the size they give
        // the file is known without writing them out (EOF asks for it once per line)
        self.flush_others(i);
        let s = &mut self.slots[i as usize];
        let n = if s.lof_cache >= 0 {
            s.lof_cache
        } else {
            let n = os::lof(s);
            if cfg!(windows) && s.file.lock_write != 0 && n >= 0 {
                s.lof_cache = n;
            }
            n
        };
        if n >= 0 && !s.wb.is_empty() { n.max(s.file.pos) } else { n }
    }

    /// `gfs_setpos`.
    pub(crate) fn setpos(&mut self, i: i32, position: i64) -> i32 {
        if !self.valid(i) {
            return -2;
        }
        if position < 0 {
            return -4;
        }
        if position == self.slots[i as usize].file.pos && !self.slots[i as usize].wb.is_empty() {
            // already there (where the pending bytes end): they stay
            // pending and may go on growing
            let f = self.f(i);
            f.eof_passed = 0;
            f.eof_reached = 0;
            return 0;
        }
        let e = self.flush(i);
        if e != 0 {
            return e;
        }
        let read_ahead = !self.slots[i as usize].ra.data.is_empty();
        {
            // inside the bytes read ahead (INPUT # steps back one byte): no system
            // call, and no LOF either: the position is within what the file held
            let epoch = self.epoch;
            let s = &mut self.slots[i as usize];
            let end = s.ra.start + s.ra.data.len() as i64;
            if !s.ra.data.is_empty() && s.ra.epoch == epoch && (s.ra.start..=end).contains(&position) {
                s.file.pos = position;
                s.file.eof_passed = 0;
                s.file.eof_reached = 0;
                return 0;
            }
            s.ra.data.clear();
        }
        let s = &mut self.slots[i as usize];
        // (with nothing read ahead and nothing pending the OS offset is the position)
        if read_ahead || position != s.file.pos || !s.seekable() {
            let e = os::setpos(s, position);
            if e != 0 {
                return e;
            }
        }
        s.unread.clear();
        s.file.pos = position;
        // (LOF is a system call: only a flag that is set needs it)
        if (s.file.eof_passed != 0 || s.file.eof_reached != 0) && position <= self.lof(i) {
            let f = self.f(i);
            f.eof_passed = 0;
            f.eof_reached = 0;
        }
        0
    }

    /// Gives back the last `bytes` read, which the next read returns again. A file that
    /// cannot seek keeps them in [`Slot::unread`].
    pub(crate) fn step_back(&mut self, i: i32, bytes: &[u8]) {
        let pos = self.getpos(i) - bytes.len() as i64;
        let s = &mut self.slots[i as usize];
        if s.seekable() {
            self.setpos(i, pos);
            return;
        }
        s.unread.extend(bytes.iter().rev());
        s.file.pos = pos;
        s.file.eof_passed = 0;
        s.file.eof_reached = 0;
    }

    /// The SEEK statement: [`Table::setpos`] that never serves the next bytes from a
    /// block read before. A program that goes back to read a file again (a status
    /// file another program rewrites) gets what the file holds now; a small file
    /// fits in one block, so the old bytes came back for as long as the file
    /// stayed open. (INPUT # stepping back one byte keeps the block: it uses
    /// `setpos`.)
    pub(crate) fn seek(&mut self, i: i32, position: i64) -> i32 {
        if !self.valid(i) {
            return -2;
        }
        let e = self.sync_ra(i);
        if e != 0 {
            return e;
        }
        self.setpos(i, position)
    }

    /// `gfs_getpos`.
    pub(crate) fn getpos(&mut self, i: i32) -> i64 {
        if !self.valid(i) {
            return -2;
        }
        self.f(i).pos
    }

    /// `gfs_write`; `position` -1 = current position.
    pub(crate) fn write(&mut self, i: i32, position: i64, data: &[u8]) -> i32 {
        if !self.valid(i) {
            return -2;
        }
        if self.f(i).write == 0 {
            return -3;
        }
        let x = self.sync_ra(i);
        if x != 0 {
            return x;
        }
        // another file number of this file must not go on with bytes read before, and
        // what it wrote goes first
        if let Some(id) = self.slots[i as usize].ident {
            for j in 0..self.slots.len() as i32 {
                let s = &self.slots[j as usize];
                if j != i && (!s.ra.data.is_empty() || !s.wb.is_empty()) && s.ident == Some(id) {
                    let e = self.sync(j);
                    if e != 0 {
                        self.slots[j as usize].wb_err = e;
                    }
                }
            }
        }
        if position != -1 {
            let x = self.setpos(i, position);
            if x != 0 {
                return x;
            }
        }
        let s = &mut self.slots[i as usize];
        // (a device, pipe or COM port gets its bytes at once, too)
        if !s.writes_wait() {
            s.lof_cache = -1;
            return os::write(s, data);
        }
        if s.wb_err != 0 {
            return std::mem::take(&mut s.wb_err);
        }
        if s.wb.len() + data.len() > WRITE_BEHIND_MAX {
            let e = self.flush(i);
            if e != 0 {
                return e;
            }
            let s = &mut self.slots[i as usize];
            if data.len() >= WRITE_BEHIND_MAX {
                s.lof_cache = -1;
                return os::write(s, data);
            }
        }
        let s = &mut self.slots[i as usize];
        s.wb.extend_from_slice(data);
        s.file.pos += data.len() as i64;
        DIRTY.store(true, std::sync::atomic::Ordering::Release);
        start_flusher();
        0
    }

    /// `gfs_read`; on a short read the rest of `data` is zeroed and -10 returned.
    pub(crate) fn read(&mut self, i: i32, position: i64, data: &mut [u8]) -> i32 {
        self.read_bytes = 0;
        if !self.valid(i) {
            return -2;
        }
        if self.f(i).read == 0 {
            return -3;
        }
        {
            let s = &self.slots[i as usize];
            if data.len() <= READ_SMALL_MAX && s.ident.is_some() && s.file.scrn == 0 {
                return self.read_small(i, position, data);
            }
        }
        let x = self.sync(i);
        if x != 0 {
            return x;
        }
        if position != -1 {
            // as setpos, without its LOF: the read sets or clears eof_passed itself
            // (GET with a position: one system call less per record)
            if position < 0 {
                return -4;
            }
            let s = &mut self.slots[i as usize];
            let x = os::setpos(s, position);
            if x != 0 {
                return x;
            }
            s.unread.clear();
            s.file.pos = position;
            s.file.eof_reached = 0;
        }
        let s = &mut self.slots[i as usize];
        let mut back = 0;
        while back < data.len()
            && let Some(b) = s.unread.pop()
        {
            data[back] = b;
            back += 1;
        }
        s.file.pos += back as i64;
        let (e, n) = os::read(s, &mut data[back..]);
        self.read_bytes = back as i64 + n;
        e
    }

    /// The next byte at the current position: [`Table::read`] of one byte, with
    /// the same results (`Err(-10)` at the end of the file, which sets
    /// `eof_passed`), served from a [`ReadAhead`] block for a regular file.
    pub(crate) fn read_byte(&mut self, i: i32) -> Result<u8, i32> {
        let mut c = [0u8; 1];
        let plain = |t: &mut Table, c: &mut [u8; 1]| match t.read(i, -1, c) {
            0 => Ok(c[0]),
            e => Err(e),
        };
        if !self.valid(i) || !self.slots[i as usize].buffered || self.f(i).read == 0 {
            return plain(self, &mut c);
        }
        // bytes written and still pending (by this or another file number) are read
        // from the file
        if DIRTY.load(std::sync::atomic::Ordering::Acquire) {
            let e = self.flush_same(i);
            if e != 0 {
                return Err(e);
            }
        }
        self.read_bytes = 0;
        match self.ra_fill(i) {
            Ok(true) => {}
            Ok(false) => {
                self.slots[i as usize].file.eof_passed = 1;
                return Err(-10);
            }
            // (a byte range LOCKed by another program on Windows): the single byte
            // as before, with its own result
            Err(()) => return plain(self, &mut c),
        }
        let s = &mut self.slots[i as usize];
        let b = s.ra.data[(s.file.pos - s.ra.start) as usize];
        s.file.pos += 1;
        s.file.eof_passed = 0;
        self.read_bytes = 1;
        Ok(b)
    }

    /// Makes the [`ReadAhead`] block of `i` hold the byte at its position: `Ok(true)`,
    /// `Ok(false)` when the file ends there, `Err(())` when the block cannot be read
    /// (the caller reads directly). With no block, the OS offset must be the position.
    fn ra_fill(&mut self, i: i32) -> Result<bool, ()> {
        let epoch = self.epoch;
        let s = &mut self.slots[i as usize];
        let pos = s.file.pos;
        let end = s.ra.start + s.ra.data.len() as i64;
        if s.ra.epoch == epoch && pos >= s.ra.start && pos < end {
            return Ok(true);
        }
        // a new block from the position on; the OS offset is at the end of the old one
        let moved = !s.ra.data.is_empty() && pos != end;
        s.ra.data.clear();
        if moved && os::setpos(s, pos) != 0 {
            return Err(());
        }
        // sequential reading: a larger block each time
        let size = if pos == end { (s.ra.size * 2).clamp(READ_AHEAD_MIN, READ_AHEAD_MAX) } else { READ_AHEAD_MIN };
        s.ra.size = size;
        let mut block = std::mem::take(&mut s.ra.data);
        block.resize(size, 0);
        let got = os::read_some(s, &mut block);
        s.ra.data = block;
        match got {
            Ok(0) => {
                s.ra.data.clear();
                Ok(false)
            }
            Ok(n) => {
                s.ra.data.truncate(n);
                s.ra.start = pos;
                s.ra.epoch = epoch;
                Ok(true)
            }
            Err(_) => {
                s.ra.data.clear();
                Err(())
            }
        }
    }

    /// [`Table::read`] of a few bytes of a regular file (GET of a number or a record)
    /// from a [`ReadAhead`] block: one system call per block instead of one or two
    /// per GET. Same results, `eof_passed` and `read_bytes` as the direct read.
    fn read_small(&mut self, i: i32, position: i64, data: &mut [u8]) -> i32 {
        if DIRTY.load(std::sync::atomic::Ordering::Acquire) {
            let e = self.flush_same(i);
            if e != 0 {
                return e;
            }
        }
        if position != -1 {
            if position < 0 {
                return -4;
            }
            let epoch = self.epoch;
            let s = &mut self.slots[i as usize];
            let end = s.ra.start + s.ra.data.len() as i64;
            // a GET forward (the next records) is served from the block; a GET back to
            // bytes read before reads the file again, which another program may have
            // changed since
            if !(s.ra.epoch == epoch && position >= s.file.pos && position >= s.ra.start && position < end) {
                // outside the block: drop it and go there (the OS offset is then the position)
                s.ra.data.clear();
                let x = os::setpos(s, position);
                if x != 0 {
                    return x;
                }
            }
            s.file.pos = position;
            s.file.eof_reached = 0;
        }
        let mut done = 0;
        while done < data.len() {
            match self.ra_fill(i) {
                Ok(true) => {
                    let s = &mut self.slots[i as usize];
                    let at = (s.file.pos - s.ra.start) as usize;
                    let n = (data.len() - done).min(s.ra.data.len() - at);
                    data[done..done + n].copy_from_slice(&s.ra.data[at..at + n]);
                    s.file.pos += n as i64;
                    done += n;
                }
                Ok(false) => {
                    data[done..].fill(0);
                    self.slots[i as usize].file.eof_passed = 1;
                    self.read_bytes = done as i64;
                    return -10;
                }
                Err(()) => {
                    // the rest directly, from the position
                    let s = &mut self.slots[i as usize];
                    let x = os::setpos(s, s.file.pos);
                    if x != 0 {
                        return x;
                    }
                    let (e, n) = os::read(s, &mut data[done..]);
                    self.read_bytes = done as i64 + n;
                    return e;
                }
            }
        }
        self.slots[i as usize].file.eof_passed = 0;
        self.read_bytes = done as i64;
        0
    }

    /// `LINE INPUT #` of a BINARY file when the line ends inside the bytes read ahead,
    /// with at least one byte of the file after its LF: the line (without the LF and a
    /// CR before it), the position after the LF. The file goes on, so the end-of-file
    /// tests of the general path (a LOF, a system call, per line) change nothing here.
    /// `None`: the caller reads the line the general way.
    pub(crate) fn line_from_read_ahead(&mut self, i: i32) -> Option<Vec<u8>> {
        if !self.valid(i) || !self.slots[i as usize].buffered || self.f(i).read == 0 {
            return None;
        }
        // bytes written and still pending are read from the file
        if DIRTY.load(std::sync::atomic::Ordering::Acquire) && self.flush_same(i) != 0 {
            return None;
        }
        let epoch = self.epoch;
        let s = &mut self.slots[i as usize];
        let pos = s.file.pos;
        let end = s.ra.start + s.ra.data.len() as i64;
        if s.ra.epoch != epoch || pos < s.ra.start || pos >= end {
            return None;
        }
        let at = (pos - s.ra.start) as usize;
        let nl = at + s.ra.data[at..].iter().position(|&b| b == b'\n')?;
        if nl + 1 >= s.ra.data.len() {
            return None; // the LF may be the file's last byte
        }
        let mut line = s.ra.data[at..nl].to_vec();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        s.file.pos = s.ra.start + nl as i64 + 1;
        s.file.eof_passed = 0;
        s.file.eof_reached = 0;
        Some(line)
    }

    /// `LINE INPUT #` of an INPUT file when the line, its line end and one more byte are
    /// inside the bytes read ahead: the line into `line`. Byte by byte, every one of them
    /// went through the checks of [`Table::read_byte`]. `false`: the general way (the last
    /// line, a CHR$(26), a byte order mark), with nothing read yet.
    pub(crate) fn text_line_from_read_ahead(&mut self, i: i32, line: &mut Vec<u8>) -> bool {
        if !self.valid(i) || !self.slots[i as usize].buffered || self.f(i).read == 0 {
            return false;
        }
        // bytes written and still pending are read from the file
        if DIRTY.load(std::sync::atomic::Ordering::Acquire) && self.flush_same(i) != 0 {
            return false;
        }
        let epoch = self.epoch;
        let s = &mut self.slots[i as usize];
        let pos = s.file.pos;
        let end = s.ra.start + s.ra.data.len() as i64;
        if s.ra.epoch != epoch || pos < s.ra.start || pos >= end {
            return false;
        }
        let d = &s.ra.data[(pos - s.ra.start) as usize..];
        let Some(n) = d.iter().position(|&b| matches!(b, b'\n' | b'\r' | 26)) else { return false };
        let (eol, next) = (d[n], d.get(n + 1).copied());
        // the partner of the line end (CR LF or LF CR) goes with it
        let pair = matches!((eol, next), (b'\n', Some(b'\r')) | (b'\r', Some(b'\n')));
        let after = if pair { d.get(n + 2).copied() } else { next };
        if eol == 26 || matches!(after, None | Some(26)) || (pos == 0 && d[0] == 0xEF) {
            return false;
        }
        line.clear();
        line.extend_from_slice(&d[..n]);
        s.file.pos = pos + n as i64 + 1 + i64::from(pair);
        s.file.eof_passed = 0;
        s.file.eof_reached = 0;
        true
    }

    /// Bytes transferred by the last [`Table::read`].
    pub(crate) fn read_bytes(&self) -> i64 {
        self.read_bytes
    }

    /// `gfs_eof_reached`.
    pub(crate) fn eof_reached(&mut self, i: i32) -> i32 {
        if !self.valid(i) {
            return -2;
        }
        let epoch = self.epoch;
        let s = &self.slots[i as usize];
        if s.file.read != 0 && s.file.scrn == 0 && s.file.com_port == 0 && !s.seekable() {
            // a pipe or device has no size: it is at its end when it gives no more
            return match self.read_byte(i) {
                Ok(b) => {
                    self.step_back(i, &[b]);
                    0
                }
                Err(_) => 1,
            };
        }
        // a byte read ahead is a byte the file has: no LOF (EOF of an INPUT file
        // is asked once per line)
        if s.ra.epoch == epoch && s.file.pos >= s.ra.start && s.file.pos < s.ra.start + s.ra.data.len() as i64 {
            return 0;
        }
        i32::from(self.getpos(i) >= self.lof(i))
    }

    /// `gfs_eof_passed`.
    pub(crate) fn eof_passed(&mut self, i: i32) -> i32 {
        if !self.valid(i) {
            return -2;
        }
        i32::from(self.f(i).eof_passed != 0)
    }

    /// `gfs_lock` / `gfs_unlock`: inclusive byte range, -1 = from start / to infinity.
    pub(crate) fn lock(&mut self, i: i32, start: i64, end: i64, lock: bool) -> i32 {
        if !self.valid(i) {
            return -2;
        }
        let start = if start == -1 { 0 } else { start };
        if start < 0 || end < -1 || (end != -1 && end < start) {
            return -4;
        }
        // another program may change the bytes once they are unlocked
        self.epoch += 1;
        let x = self.sync(i);
        if x != 0 {
            return x;
        }
        os::lock(&mut self.slots[i as usize], start, end, lock)
    }

    /// `gfs_open`: returns the table index or a negative GFS code.
    /// `access` 1 read / 2 write / 3 both; `restrictions` 1 deny read,
    /// 2 deny write; `how` 0 open existing, 1 create, 2 create + truncate,
    /// 3 create with whatever access is available.
    pub(crate) fn open(&mut self, filename: &[u8], access: i32, restrictions: i32, how: i32) -> i32 {
        let mut filenamez = filename.to_vec();
        filenamez.push(0);
        // OUTPUT truncates a file another file number may be reading; the file may be
        // one another file number has pending bytes for
        self.epoch += 1;
        self.flush_all();
        let i = self.new_entry();
        // "SCRN:" (legacy reads the first five bytes even past the end)
        let at = |k: usize| filename.get(k).copied().unwrap_or(0);
        if at(0) & 0xDF == b'S' && at(1) & 0xDF == b'C' && at(2) & 0xDF == b'R' && at(3) & 0xDF == b'N' && at(4) == b':'
        {
            self.f(i).scrn = 1;
            return i;
        }
        {
            let f = self.f(i);
            if access & 1 != 0 {
                f.read = 1;
            }
            if access & 2 != 0 {
                f.write = 1;
            }
            if restrictions & 1 != 0 {
                f.lock_read = 1;
            }
            if restrictions & 2 != 0 {
                f.lock_write = 1;
            }
            f.pos = 0;
            if open_com_syntax(&filenamez, f) == -1 {
                self.release(i);
                return -11;
            }
        }
        fixdir(&mut filenamez);
        let r = os::open(&mut self.slots[i as usize], &filenamez, access, restrictions, how);
        if r != 0 {
            self.release(i);
            return r;
        }
        let s = &mut self.slots[i as usize];
        s.ident = os::regular(s);
        s.buffered = s.ident.is_some() && s.file.read != 0;
        s.file.open = 1;
        i
    }


    /// Bytes waiting in a COM port's input buffer (LOC of a COM file).
    pub(crate) fn com_in_queue(&mut self, i: i32) -> i64 {
        os::com_in_queue(&self.slots[i as usize])
    }

    /// An INPUT file that reads from a pipe.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn input_from_pipe(&mut self, pipe: std::io::PipeReader) -> i32 {
        let i = self.new_entry();
        let s = &mut self.slots[i as usize];
        #[cfg(windows)]
        {
            s.os = os::Handle(std::os::windows::io::IntoRawHandle::into_raw_handle(pipe) as _);
        }
        #[cfg(unix)]
        {
            s.os = os::Handle(Some(std::fs::File::from(std::os::fd::OwnedFd::from(pipe))));
        }
        (s.file.read, s.file.type_, s.file.open) = (1, 3, 1);
        i
    }

    /// Highest file number seen so far (`gfs_fileno_n`).
    pub(crate) fn max_fileno(&self) -> i32 {
        self.fileno_n()
    }
}

/// The bytes of a program's file name as a path of this system. Linux and macOS take
/// the bytes as they are: read as UTF-8 text, every byte that is not UTF-8 became
/// U+FFFD, and two different names (CHR$(200), CHR$(201)) named one file.
pub fn os_path(name: &[u8]) -> std::path::PathBuf {
    // as OPEN reads it: on Windows a name that is not UTF-8 is in the ANSI code page
    // (KILL and _FILEEXISTS made it U+FFFD, so they did not find the file OPEN made)
    std::path::PathBuf::from(crate::osstr::os_string(name))
}

/// A path a program gave (`\` or `/`, any OS) as the system's path: what OPEN does
/// with a name, for the statements that load a file another way (_LOADIMAGE, BLOAD,
/// _SNDOPEN, ...), which skipped the separator change and failed with
/// "assets\hero.png" on Linux and macOS.
pub fn user_path(name: &[u8]) -> std::path::PathBuf {
    // the file may be one the program wrote through a file number
    flush_pending();
    let mut v = name.to_vec();
    fixdir(&mut v);
    os_path(&v)
}

/// `fixdir`: converts path separators to the OS form.
pub fn fixdir(name: &mut [u8]) {
    for c in name.iter_mut() {
        if cfg!(windows) {
            if *c == b'/' {
                *c = b'\\';
            }
        } else if *c == b'\\' {
            *c = b'/';
        }
    }
}

/// `gfs_open_com_syntax`: parses "COMn:options" (`fstr` includes the NUL
/// terminator). Returns 0 not a COM name, -1 syntax error, else fills the
/// `com_*` fields (legacy returned an undefined value here, treated as "COM").
/// Legacy kept `x` in a function-static that is read before it is written, so
/// after one COM name every later one failed; each call starts at 0.
pub fn open_com_syntax(fstr: &[u8], f: &mut GfsFile) -> i32 {
    let mut x = 0;
    com_syntax(fstr, f, &mut x)
}

fn com_syntax(fstr: &[u8], f: &mut GfsFile, x: &mut i32) -> i32 {
    f.com_port = 0;
    let len = fstr.len() as i32;
    if len <= 3 {
        return 0;
    }
    if fstr[0] & 223 != 67 || fstr[1] & 223 != 79 || fstr[2] & 223 != 77 {
        return 0;
    }
    // legacy `v` is an int32: large numbers wrap instead of failing
    let mut v: i32 = -1;
    let mut i: i32 = 3;
    let mut found = false;
    while i < len - 1 {
        let c = fstr[i as usize];
        if c == 58 {
            found = true;
            break;
        }
        if !c.is_ascii_digit() {
            return 0;
        }
        if v == -1 {
            if c == 48 {
                return 0;
            }
            v = 0;
        }
        v = v.wrapping_mul(10).wrapping_add(i32::from(c - 48));
        i += 1;
    }
    if !found {
        return 0;
    }
    if *x >= 7 || v <= 0 || v > 255 {
        return -1;
    }
    f.com_port = v as u8;

    // upper-cased copy without the NUL terminator
    let s: Vec<u8> = fstr[..fstr.len() - 1].iter().map(|c| c.to_ascii_uppercase()).collect();
    let slen = s.len() as i32;
    f.com_baud_rate = -1;
    f.com_parity = -1;
    f.com_data_bits_per_byte = -1;
    f.com_stop_bits = -1;
    f.com_rs = -1;
    f.com_bin_asc = -1;
    f.com_asc_lf = -1;
    f.com_cd_x = -1;
    f.com_cs_x = -1;
    f.com_ds_x = -1;
    f.com_op_x = -1;

    let (mut com_rb_used, mut com_tb_used) = (false, false);
    let mut stage = 1;
    let mut str_or_num = 1;
    let mut strv: i64 = 0;
    v = -1;
    i += 1;
    while i < slen {
        let c = i64::from(s[i as usize]);
        if c != 44 {
            if c < 48 || (c > 57 && c < 65) || c > 90 {
                return -1;
            }
            if str_or_num == 2 && c >= 65 {
                return -1;
            }
            if c < 65 {
                str_or_num = 2;
            }
            if str_or_num == 1 || stage == 4 {
                if strv & 0xFF0000 != 0 {
                    strv |= c << 24;
                } else if strv & 0x00FF00 != 0 {
                    strv |= c << 16;
                } else if strv & 0x0000FF != 0 {
                    strv |= c << 8;
                } else {
                    strv = c;
                }
                if strv > 16_777_216 {
                    return -1;
                }
            } else {
                if c > 48 && c <= 57 {
                    if v == -2 {
                        return -1;
                    }
                    if v == -1 {
                        v = 0;
                    }
                    v = v.wrapping_mul(10).wrapping_add((c - 48) as i32);
                } else {
                    if v == -2 {
                        return -1;
                    }
                    if v == -1 {
                        v = -2;
                    }
                    if v > 0 {
                        v = v.wrapping_mul(10);
                    }
                }
            }
        }
        if c == 44 || i == slen - 1 {
            if v == -2 {
                v = 0;
            }
            let done = 'stage: {
                if stage == 1 {
                    if f.com_baud_rate != -1 || strv != 0 || v == 0 {
                        return -1;
                    }
                    if v == -1 {
                        v = 300;
                    }
                    f.com_baud_rate = v;
                    stage += 1;
                    break 'stage true;
                }
                if stage == 2 {
                    if f.com_parity != -1 || v != -1 {
                        return -1;
                    }
                    *x = match strv {
                        78 => 0,
                        0 | 69 => 1,
                        79 => 2,
                        83 => 3,
                        77 => 4,
                        17744 => 5,
                        _ => -1,
                    };
                    if *x == -1 {
                        return -1;
                    }
                    f.com_parity = *x as i8;
                    stage += 1;
                    break 'stage true;
                }
                if stage == 3 {
                    if f.com_data_bits_per_byte != -1 || strv != 0 {
                        return -1;
                    }
                    *x = match v {
                        -1 => 7,
                        5..=8 => v,
                        _ => -1,
                    };
                    if *x == -1 {
                        return -1;
                    }
                    f.com_data_bits_per_byte = *x as i8;
                    stage += 1;
                    break 'stage true;
                }
                if stage == 4 {
                    if f.com_stop_bits != -1 || v != -1 {
                        return -1;
                    }
                    *x = -1;
                    if strv == 0 {
                        *x = 10;
                        if f.com_baud_rate <= 110 {
                            *x = 20;
                            if f.com_data_bits_per_byte == 5 {
                                *x = 15;
                            }
                        }
                    }
                    match strv {
                        49 => *x = 10,
                        3_485_233 => *x = 15,
                        50 => *x = 20,
                        _ => {}
                    }
                    if *x == -1 {
                        return -1;
                    }
                    f.com_stop_bits = *x as i8;
                    stage += 1;
                    break 'stage true;
                }
                if strv == 0 {
                    return -1;
                }
                match strv {
                    21330 => {
                        if f.com_rs != -1 {
                            return -1;
                        }
                        f.com_rs = 1;
                    }
                    5_130_562 => {
                        if f.com_bin_asc != -1 {
                            return -1;
                        }
                        f.com_bin_asc = 0;
                    }
                    4_412_225 => {
                        if f.com_bin_asc != -1 {
                            return -1;
                        }
                        f.com_bin_asc = 1;
                    }
                    16980 => {
                        if com_tb_used {
                            return -1;
                        }
                        com_tb_used = true;
                    }
                    16978 => {
                        if com_rb_used {
                            return -1;
                        }
                        com_rb_used = true;
                    }
                    17996 => {
                        if f.com_asc_lf != -1 {
                            return -1;
                        }
                        f.com_asc_lf = 1;
                    }
                    17475 | 21315 | 21316 | 20559 => {
                        let (slot, default) = match strv {
                            17475 => (&mut f.com_cd_x, 0),
                            21315 => (&mut f.com_cs_x, 1000),
                            21316 => (&mut f.com_ds_x, 1000),
                            _ => (&mut f.com_op_x, 10000),
                        };
                        if *slot != -1 {
                            return -1;
                        }
                        if v == -1 {
                            v = default;
                        }
                        if v > 65535 {
                            return -1;
                        }
                        *slot = v;
                    }
                    _ => return -1,
                }
                true
            };
            if done {
                str_or_num = 1;
                strv = 0;
                v = -1;
            }
        }
        i += 1;
    }

    if f.com_baud_rate == -1 {
        f.com_baud_rate = 300;
    }
    if f.com_parity == -1 {
        f.com_parity = 1;
    }
    if f.com_data_bits_per_byte == -1 {
        f.com_data_bits_per_byte = 7;
    }
    if f.com_stop_bits == -1 {
        *x = 10;
        if f.com_baud_rate <= 110 {
            *x = 20;
            if f.com_data_bits_per_byte == 5 {
                *x = 15;
            }
        }
        f.com_stop_bits = *x as i8;
    }
    if f.com_bin_asc == -1 {
        f.com_bin_asc = 0;
    }
    if f.com_asc_lf == -1 {
        f.com_asc_lf = 0;
    }
    if f.com_asc_lf == 1 && f.com_bin_asc == 0 {
        f.com_asc_lf = 0;
    }
    if f.com_rs == -1 {
        f.com_rs = 0;
    }
    if f.com_cd_x == -1 {
        f.com_cd_x = 0;
    }
    if f.com_cs_x == -1 {
        f.com_cs_x = 1000;
    }
    if f.com_ds_x == -1 {
        f.com_ds_x = 1000;
    }
    if f.com_op_x == -1 {
        *x = f.com_cd_x * 10;
        let z = f.com_ds_x * 10;
        if z > *x {
            *x = z;
        }
        if *x > 65535 {
            *x = 65535;
        }
        f.com_op_x = *x;
    }
    1
}

#[cfg(windows)]
#[path = "gfs/windows.rs"]
mod os;

#[cfg(all(not(windows), not(target_arch = "wasm32")))]
#[path = "gfs/unix.rs"]
mod os;

#[cfg(target_arch = "wasm32")]
#[path = "gfs/wasm.rs"]
mod os;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Fresh temp dir per test (the table itself is shared between tests).
    pub(crate) fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qb_test_{}_{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn p(d: &std::path::Path, f: &str) -> Vec<u8> {
        d.join(f).to_string_lossy().into_owned().into_bytes()
    }

    #[test]
    fn open_missing_file_for_input_is_not_found() {
        let d = tmp("missing");
        let mut t = table();
        assert_eq!(t.open(&p(&d, "nope.txt"), 1, 0, 0), -5);
        // GFS_WINDOWS maps ERROR_PATH_NOT_FOUND to -6; legacy GFS_C (fstream)
        // only knows "file not found" (-5) and, when creating, "bad file name" (-11).
        let (missing_dir, missing_dir_create) = if cfg!(windows) { (-6, -6) } else { (-5, -11) };
        assert_eq!(t.open(&p(&d, "nodir/x.txt"), 1, 0, 0), missing_dir);
        assert_eq!(t.open(&p(&d, "nodir/x.txt"), 3, 0, 3), missing_dir_create);
    }

    #[test]
    fn opens_names_that_are_not_ascii() {
        // UTF-8 names, as _FILEEXISTS and KILL read them: on Windows OPEN used the
        // ANSI code page and did not find ไทย.bas, nor a file in a Thai folder
        let d = tmp("utf8").join("โฟลเดอร์");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("ไทย.bas"), b"PRINT 1").unwrap();
        let mut t = table();
        let i = t.open(&p(&d, "ไทย.bas"), 1, 0, 0);
        assert!(i >= 0, "{i}");
        let mut buf = [0u8; 7];
        assert_eq!(t.read(i, -1, &mut buf), 0);
        assert_eq!(&buf, b"PRINT 1");
        assert_eq!(t.close(i), 0);
        let i = t.open(&p(&d, "ใหม่.txt"), 3, 0, 3);
        assert!(i >= 0, "{i}");
        assert_eq!(t.close(i), 0);
        assert!(d.join("ใหม่.txt").exists());
    }

    #[test]
    fn write_read_lof_setpos_and_eof() {
        let d = tmp("rw");
        let mut t = table();
        let i = t.open(&p(&d, "a.bin"), 3, 0, 3);
        assert!(i >= 0);
        assert_eq!(t.write(i, -1, b"hello world"), 0);
        assert_eq!(t.getpos(i), 11);
        assert_eq!(t.lof(i), 11);
        let mut buf = [0xAAu8; 5];
        assert_eq!(t.read(i, 6, &mut buf), 0);
        assert_eq!(&buf, b"world");
        assert_eq!(t.eof_reached(i), 1);
        assert_eq!(t.eof_passed(i), 0);
        let mut buf = [0xAAu8; 4];
        assert_eq!(t.read(i, 9, &mut buf), -10);
        assert_eq!(&buf, b"ld\0\0");
        assert_eq!(t.read_bytes(), 2);
        assert_eq!(t.eof_passed(i), 1);
        assert_eq!(t.setpos(i, 3), 0);
        assert_eq!(t.eof_passed(i), 0);
        assert_eq!(t.setpos(i, -1), -4);
        assert_eq!(t.setpos(i, 100), 0);
        assert_eq!(t.getpos(i), 100);
        assert_eq!(t.close(i), 0);
        assert_eq!(t.close(i), -2);
        assert_eq!(t.lof(i), -2);
    }

    #[test]
    fn pending_writes_reach_every_reader() {
        let d = tmp("wb");
        let name = p(&d, "w.txt");
        let mut t = table();
        let w = t.open(&name, 2, 0, 2);
        assert!(w >= 0);
        t.f(w).type_ = 4; // OUTPUT / APPEND: its bytes wait
        assert_eq!(t.write(w, -1, b"abc"), 0);
        assert_eq!(t.write(w, -1, b"def"), 0);
        // pending, yet counted: position and size
        assert_eq!(t.getpos(w), 6);
        assert_eq!(t.lof(w), 6);
        // another file number of the same file reads what was written
        let r = t.open(&name, 1, 0, 0);
        assert!(r >= 0);
        let mut buf = [0u8; 6];
        assert_eq!(t.read(r, -1, &mut buf), 0);
        assert_eq!(&buf, b"abcdef");
        // more bytes, then a seek back and an overwrite in the middle
        assert_eq!(t.write(w, -1, b"ghi"), 0);
        assert_eq!(t.setpos(w, 1), 0);
        assert_eq!(t.write(w, -1, b"XY"), 0);
        assert_eq!(t.getpos(w), 3);
        assert_eq!(t.lof(w), 9);
        let mut buf = [0u8; 9];
        assert_eq!(t.read(r, 0, &mut buf), 0);
        assert_eq!(&buf, b"aXYdefghi");
        assert_eq!(t.close(r), 0);
        // CLOSE writes the rest
        assert_eq!(t.write(w, 9, b"jk"), 0);
        assert_eq!(t.close(w), 0);
        drop(t);
        assert_eq!(std::fs::read(super::os_path(&name)).unwrap(), b"aXYdefghijk");
    }

    /// A write the system refuses (a range another file number holds with LOCK) writes
    /// nothing: the position goes back to where the file really is, and the next bytes
    /// land there. The pending bytes were counted in the position, so on Windows SEEK
    /// said 13 while the bytes went to 11.
    #[cfg(windows)]
    #[test]
    fn a_refused_pending_write_gives_the_position_back() {
        let d = tmp("wbpos");
        let name = p(&d, "w.txt");
        std::fs::write(super::os_path(&name), b"..........").unwrap();
        let mut t = table();
        let w = t.open(&name, 2, 0, 1);
        let other = t.open(&name, 3, 0, 1);
        assert!(w >= 0 && other >= 0);
        t.f(w).type_ = 4; // OUTPUT / APPEND: its bytes wait
        assert_eq!(t.lock(other, 4, 5, true), 0);
        assert_eq!(t.setpos(w, 4), 0);
        assert_eq!(t.write(w, -1, b"XX"), 0);
        assert_eq!(t.flush(w), -7);
        assert_eq!(t.getpos(w), 4);
        assert_eq!(t.lock(other, 4, 5, false), 0);
        assert_eq!(t.write(w, -1, b"YY"), 0);
        assert_eq!(t.getpos(w), 6);
        assert_eq!((t.close(w), t.close(other)), (0, 0));
        drop(t);
        assert_eq!(std::fs::read(super::os_path(&name)).unwrap(), b"....YY....");
    }

    #[test]
    fn lof_of_a_write_locked_file_follows_its_own_writes() {
        let d = tmp("lofc");
        let mut t = table();
        // LOCK WRITE: the size is kept between LOFs (Windows)
        let i = t.open(&p(&d, "l.bin"), 3, 2, 2);
        assert!(i >= 0);
        assert_eq!(t.lof(i), 0);
        assert_eq!(t.lof(i), 0);
        assert_eq!(t.write(i, -1, b"12345"), 0);
        assert_eq!(t.lof(i), 5);
        assert_eq!(t.setpos(i, 0), 0);
        assert_eq!(t.lof(i), 5);
        assert_eq!(t.write(i, 8, b"xy"), 0);
        assert_eq!(t.lof(i), 10);
        assert_eq!(t.eof_reached(i), 1);
        assert_eq!(t.setpos(i, 2), 0);
        assert_eq!(t.eof_reached(i), 0);
        assert_eq!(t.close(i), 0);
    }

    #[test]
    fn small_reads_match_direct_reads() {
        let d = tmp("rs");
        let name = p(&d, "r.bin");
        let data: Vec<u8> = (0..20000u32).map(|x| (x * 7 % 251) as u8).collect();
        std::fs::write(super::os_path(&name), &data).unwrap();
        let mut t = table();
        let i = t.open(&name, 3, 0, 0);
        assert!(i >= 0);
        // sequential GETs of 4 bytes across block borders
        for k in 0..5000usize {
            let mut b = [0u8; 4];
            assert_eq!(t.read(i, -1, &mut b), 0);
            assert_eq!(&b, &data[k * 4..k * 4 + 4]);
        }
        // past the end: the rest zeroed, -10, eof_passed
        let mut b = [0xAAu8; 4];
        assert_eq!(t.read(i, 19998, &mut b), -10);
        assert_eq!(&b, &[data[19998], data[19999], 0, 0]);
        assert_eq!(t.read_bytes(), 2);
        assert_eq!(t.eof_passed(i), 1);
        // positioned reads back and forth, and a write between two reads
        let mut b = [0u8; 3];
        assert_eq!(t.read(i, 100, &mut b), 0);
        assert_eq!(&b, &data[100..103]);
        assert_eq!(t.eof_passed(i), 0);
        assert_eq!(t.write(i, 101, b"Z"), 0);
        assert_eq!(t.read(i, 100, &mut b), 0);
        assert_eq!(&b, &[data[100], b'Z', data[102]]);
        assert_eq!(t.close(i), 0);
    }

    #[test]
    fn modes_and_truncate() {
        let d = tmp("modes");
        let mut t = table();
        let i = t.open(&p(&d, "m.txt"), 2, 0, 2);
        assert_eq!(t.write(i, -1, b"0123456789"), 0);
        let mut b = [0u8; 1];
        assert_eq!(t.read(i, -1, &mut b), -3);
        t.close(i);
        let i = t.open(&p(&d, "m.txt"), 1, 0, 0);
        assert_eq!(t.write(i, -1, b"x"), -3);
        assert_eq!(t.lof(i), 10);
        t.close(i);
        let i = t.open(&p(&d, "m.txt"), 2, 0, 2); // OUTPUT truncates
        assert_eq!(t.lof(i), 0);
        t.close(i);
    }

    #[test]
    fn scrn_device_and_fileno_bookkeeping() {
        let mut t = table();
        let i = t.open(b"scrn:", 2, 0, 2);
        assert!(i >= 0);
        assert_eq!(t.f(i).scrn, 1);
        assert_eq!(t.lof(i), -4);
        assert_eq!(t.fileno_valid(0), -2);
        assert_eq!(t.fileno_valid(-3), -2);
        let f = t.max_fileno() + 7;
        assert_eq!(t.fileno_valid(f), 0);
        t.fileno_use(f, i);
        assert_eq!(t.fileno_valid(f), 1);
        assert_eq!(t.fileno_index(f), i);
        assert_eq!(t.f(i).fileno, f);
        assert_eq!(t.close(i), 0);
        assert_eq!(t.fileno_valid(f), 0);
        // closed SCRN: entries stay "valid" (legacy keeps scrn set)
        assert!(t.valid(i) || t.f(i).scrn == 0);
    }

    /// Serial ports on Linux and macOS: the port names, and the line settings applied to
    /// a pseudo-terminal (which takes them as a serial line does).
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    #[test]
    fn com_ports_open_on_unix() {
        use super::os::{com_configure, com_device, com_termios};
        assert_eq!(com_device(0), None);
        // the settings asked for: a pseudo-terminal keeps only some of them (Linux
        // forces 8 data bits and no parity on one), so they are checked here
        let mut f = GfsFile::zeroed();
        assert_eq!(open_com_syntax(b"COM1:9600,E,7,2,DS500\0", &mut f), 1);
        // SAFETY: an all-zero termios is a valid value to fill in.
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        assert!(com_termios(&mut t, &f));
        // SAFETY: reads a field of a valid struct.
        assert_eq!(unsafe { libc::cfgetospeed(&t) }, libc::B9600);
        assert_eq!(t.c_cflag & libc::CSIZE, libc::CS7);
        assert_eq!(t.c_cflag & (libc::PARENB | libc::PARODD | libc::CSTOPB), libc::PARENB | libc::CSTOPB);
        assert_eq!((t.c_cc[libc::VMIN], t.c_cc[libc::VTIME]), (0, 5));
        assert_eq!(t.c_lflag & libc::ICANON, 0, "raw bytes");
        // a speed the line has no setting for is refused
        let mut odd = GfsFile::zeroed();
        assert_eq!(open_com_syntax(b"COM1:9600,N,8,1\0", &mut odd), 1);
        odd.com_baud_rate = 12345;
        assert!(!com_termios(&mut t, &odd));
        #[cfg(target_os = "linux")]
        {
            assert_eq!(com_device(1).unwrap(), std::path::Path::new("/dev/ttyS0"));
            assert_eq!(com_device(33).unwrap(), std::path::Path::new("/dev/ttyUSB0"));
            assert_eq!(com_device(65).unwrap(), std::path::Path::new("/dev/ttyACM0"));
        }
        // SAFETY: pseudo-terminal calls with valid arguments; the descriptors are closed below.
        unsafe {
            let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(master >= 0);
            assert_eq!((libc::grantpt(master), libc::unlockpt(master)), (0, 0));
            let name = std::ffi::CStr::from_ptr(libc::ptsname(master)).to_owned();
            let slave = libc::open(name.as_ptr(), libc::O_RDWR | libc::O_NOCTTY);
            assert!(slave >= 0);
            // a real line takes them: what every terminal keeps reads back
            assert!(com_configure(slave, &f));
            let mut t: libc::termios = std::mem::zeroed();
            assert_eq!(libc::tcgetattr(slave, &mut t), 0);
            assert_eq!(libc::cfgetospeed(&t), libc::B9600);
            assert_eq!((t.c_cc[libc::VMIN], t.c_cc[libc::VTIME]), (0, 5));
            assert_eq!(t.c_lflag & libc::ICANON, 0, "raw bytes");
            assert!(!com_configure(slave, &odd));
            libc::close(slave);
            libc::close(master);
        }
        // not a serial line
        let mut f = GfsFile::zeroed();
        assert_eq!(open_com_syntax(b"COM1:9600,N,8,1\0", &mut f), 1);
        assert!(!com_configure(0x7fff_0000, &f));
    }

    #[test]
    fn com_syntax_parses_options_and_defaults() {
        let mut f = GfsFile::zeroed();
        let mut x = 0;
        assert_eq!(com_syntax(b"COM1:\0", &mut f, &mut x), 1);
        assert_eq!(
            (f.com_port, f.com_baud_rate, f.com_parity, f.com_data_bits_per_byte, f.com_stop_bits),
            (1, 300, 1, 7, 10)
        );
        assert_eq!((f.com_cs_x, f.com_ds_x, f.com_op_x), (1000, 1000, 10000));
        // a stale `x` (the OP timeout) makes the next name fail; open_com_syntax
        // starts every call at 0, so a second COM name works
        assert_eq!(x, 10000);
        assert_eq!(com_syntax(b"COM1:\0", &mut GfsFile::zeroed(), &mut x), -1);
        assert_eq!(open_com_syntax(b"COM1:\0", &mut GfsFile::zeroed()), 1);
        assert_eq!(open_com_syntax(b"COM2:\0", &mut GfsFile::zeroed()), 1);
        x = 0;
        let mut f = GfsFile::zeroed();
        assert_eq!(com_syntax(b"com2:9600,N,8,1,ASC,LF,CD0,DS500\0", &mut f, &mut x), 1);
        assert_eq!(
            (f.com_port, f.com_baud_rate, f.com_parity, f.com_data_bits_per_byte, f.com_stop_bits),
            (2, 9600, 0, 8, 10)
        );
        assert_eq!((f.com_bin_asc, f.com_asc_lf, f.com_cd_x, f.com_ds_x), (1, 1, 0, 500));
        assert_eq!(com_syntax(b"file.txt\0", &mut f, &mut x), 0);
        assert_eq!(f.com_port, 0);
        assert_eq!(com_syntax(b"COM0:\0", &mut f, &mut x), 0);
        x = 0;
        assert_eq!(com_syntax(b"COM300:\0", &mut f, &mut x), -1);
        assert_eq!(com_syntax(b"COM1:9600,Q\0", &mut f, &mut x), -1);
        assert_eq!(com_syntax(b"COM1\0", &mut f, &mut x), 0);
    }

    #[test]
    fn fixdir_uses_os_separator() {
        let mut v = b"a/b\\c".to_vec();
        fixdir(&mut v);
        if cfg!(windows) {
            assert_eq!(v, b"a\\b\\c");
        } else {
            assert_eq!(v, b"a/b/c");
        }
    }

    #[test]
    fn fileno_queries_do_not_grow_the_table() {
        let mut t = table();
        assert_eq!(t.fileno_valid(2_000_000_000), -2);
        assert_eq!(t.fileno_valid(MAX_FILENO + 1), -2);
        let n = t.max_fileno();
        assert!(n + 100 <= MAX_FILENO);
        assert_eq!(t.fileno_valid(n + 100), 0);
        assert_eq!(t.fileno_valid(MAX_FILENO), 0);
        assert_eq!(t.max_fileno(), n);
        assert_eq!(t.fileno_index(n + 100), -1);
    }

    #[test]
    fn failed_open_returns_its_slot() {
        let d = tmp("slotleak");
        let name = p(&d, "nope.txt");
        let mut t = table();
        let before = t.slots.len();
        for _ in 0..10 {
            assert_eq!(t.open(&name, 1, 0, 0), -5);
        }
        assert!(t.slots.len() <= before + 1);
    }

    #[cfg(unix)]
    #[test]
    fn unix_write_only_open_writes_at_position_and_keeps_data() {
        let d = tmp("wronly");
        let name = p(&d, "w.bin");
        let mut t = table();
        let i = t.open(&name, 3, 0, 3);
        assert!(i >= 0);
        assert_eq!(t.write(i, -1, b"0123456789"), 0);
        t.close(i);
        // BINARY/RANDOM ACCESS WRITE: write-only, create, no truncate
        let i = t.open(&name, 2, 0, 1);
        assert!(i >= 0);
        assert_eq!(t.lof(i), 10);
        assert_eq!(t.write(i, 2, b"XY"), 0);
        t.close(i);
        assert_eq!(std::fs::read(d.join("w.bin")).unwrap(), b"01XY456789");
        // read-only with create (OPEN_ALWAYS) makes the missing file
        let i = t.open(&p(&d, "r.bin"), 1, 0, 1);
        assert!(i >= 0);
        assert_eq!(t.lof(i), 0);
        t.close(i);
    }

    /// The bytes INPUT # reads one at a time come from a read-ahead block: the
    /// same bytes, positions and end of file as single reads, steps back
    /// included, and a write through another file number of the file is seen.
    #[test]
    fn read_ahead_matches_single_reads_and_sees_writes() {
        let d = tmp("readahead");
        let name = p(&d, "r.txt");
        let data: Vec<u8> = (0..20_000u32).map(|k| b'a' + (k % 26) as u8).collect();
        std::fs::write(d.join("r.txt"), &data).unwrap();
        let mut t = table();
        let i = t.open(&name, 1, 0, 0);
        assert!(i >= 0 && t.slots[i as usize].buffered);
        for (k, &b) in data.iter().enumerate().take(9000) {
            assert_eq!(t.read_byte(i), Ok(b));
            assert_eq!(t.getpos(i), k as i64 + 1);
            if k % 1000 == 999 {
                // INPUT # steps back one byte
                assert_eq!(t.setpos(i, k as i64), 0);
                assert_eq!(t.read_byte(i), Ok(b));
            }
        }
        assert_eq!(t.eof_reached(i), 0);
        // GET of an INPUT file mixed in: the real position
        let mut two = [0u8; 2];
        assert_eq!(t.read(i, -1, &mut two), 0);
        assert_eq!(&two, &data[9000..9002]);
        assert_eq!(t.read_byte(i), Ok(data[9002]));
        // a write through another file number, inside the block read ahead
        let w = t.open(&name, 3, 0, 1);
        assert!(w >= 0);
        assert_eq!(t.write(w, 9003, b"XYZ"), 0);
        assert_eq!(t.read_byte(i), Ok(b'X'));
        assert_eq!(t.read_byte(i), Ok(b'Y'));
        t.close(w);
        assert_eq!(t.setpos(i, 19_999), 0);
        assert_eq!(t.read_byte(i), Ok(*data.last().unwrap()));
        assert_eq!(t.eof_reached(i), 1);
        assert_eq!(t.read_byte(i), Err(-10));
        assert_eq!(t.eof_passed(i), 1);
        assert_eq!(t.getpos(i), 20_000);
        t.close(i);
    }

    /// LOCK and UNLOCK as on Windows: another file number (or program) that
    /// locks an overlapping range is refused, a range cannot be locked twice,
    /// and UNLOCK takes only a range that was locked.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_lock_ranges_conflict_between_file_numbers() {
        let d = tmp("locks");
        let name = p(&d, "l.dat");
        let mut t = table();
        let a = t.open(&name, 3, 0, 3);
        let b = t.open(&name, 3, 0, 3);
        assert!(a >= 0 && b >= 0);
        assert_eq!(t.write(a, -1, &[0u8; 100]), 0);
        assert_eq!(t.lock(a, 10, 19, true), 0);
        assert_eq!(t.lock(a, 15, 30, true), -7);
        assert_eq!(t.lock(b, 19, 19, true), -7);
        assert_eq!(t.lock(b, 20, 29, true), 0);
        assert_eq!(t.lock(a, 10, 18, false), -7);
        assert_eq!(t.lock(a, 10, 19, false), 0);
        assert_eq!(t.lock(b, 10, 19, true), 0);
        assert_eq!(t.lock(a, -1, -1, true), -7);
        t.close(b);
        assert_eq!(t.lock(a, -1, -1, true), 0);
        assert_eq!(t.lock(a, -1, -1, false), 0);
        t.close(a);
    }

    /// `OPEN ... LOCK READ WRITE` refuses every other OPEN of the file (and is
    /// refused while the file is open), until it is closed.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_open_lock_clause_refuses_other_opens() {
        let d = tmp("share");
        let name = p(&d, "s.dat");
        let mut t = table();
        let a = t.open(&name, 3, 3, 3);
        assert!(a >= 0);
        assert_eq!(t.open(&name, 1, 0, 0), -7);
        assert_eq!(t.open(&name, 3, 3, 3), -7);
        t.close(a);
        let a = t.open(&name, 1, 0, 0);
        let b = t.open(&name, 1, 0, 0);
        assert!(a >= 0 && b >= 0);
        assert_eq!(t.open(&name, 3, 2, 3), -7);
        t.close(a);
        t.close(b);
        let c = t.open(&name, 3, 2, 3);
        assert!(c >= 0);
        t.close(c);
    }

    /// OPEN FOR OUTPUT of a file that is locked against other programs is refused with
    /// the file as it was: it was emptied first and refused after.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_refused_output_open_keeps_the_file() {
        let d = tmp("sharetrunc");
        let name = p(&d, "s.dat");
        std::fs::write(d.join("s.dat"), b"keep me").unwrap();
        let mut t = table();
        let a = t.open(&name, 3, 3, 3);
        assert!(a >= 0);
        assert_eq!(t.open(&name, 2, 0, 2), -7);
        t.close(a);
        assert_eq!(std::fs::read(d.join("s.dat")).unwrap(), b"keep me");
        let a = t.open(&name, 2, 0, 2);
        assert!(a >= 0);
        t.close(a);
        assert_eq!(std::fs::read(d.join("s.dat")).unwrap(), b"");
    }

    /// A folder is no file to OPEN, on every system (Linux and macOS opened one for
    /// reading when it could not be opened for writing, with a LOF of 4096).
    #[test]
    fn a_folder_does_not_open() {
        let d = tmp("opendir");
        let mut t = table();
        assert_eq!(t.open(&p(&d, "."), 3, 0, 3), -7);
        assert_eq!(t.open(&p(&d, "."), 1, 0, 0), -7);
    }

    #[cfg(unix)]
    #[test]
    fn unix_setpos_reports_seek_errors() {
        use std::os::fd::OwnedFd;
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        let mut s = Slot {
            file: Box::new(GfsFile::zeroed()),
            os: os::Handle(Some(std::fs::File::from(OwnedFd::from(a)))),
            buffered: false,
            ra: ReadAhead::default(),
            ident: None,
            locks: Vec::new(),
            unread: Vec::new(),
            wb: Vec::new(),
            wb_err: 0,
            lof_cache: -1,
        };
        assert_eq!(os::setpos(&mut s, 5), -3);
    }

    /// Overwrites the start of a file as another program would (no truncation, so
    /// the file stays open in the table on every system).
    fn overwrite(path: &std::path::Path, bytes: &[u8]) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.write_all(bytes).unwrap();
    }

    /// SEEK back, and a GET back to bytes read before, read the file again: a small
    /// file sits in one read-ahead block, and a program polling it saw the bytes of
    /// the first read for as long as the file stayed open.
    #[test]
    fn seek_back_and_get_back_read_what_the_file_holds_now() {
        let d = tmp("reread");
        let path = d.join("s.txt");
        std::fs::write(&path, b"AAAA\nBBBB\n").unwrap();
        let name = p(&d, "s.txt");
        let mut t = table();
        let i = t.open(&name, 1, 0, 0);
        assert!(i >= 0 && t.slots[i as usize].buffered);
        assert_eq!(t.read_byte(i), Ok(b'A'));
        assert_eq!(t.read_byte(i), Ok(b'A'));
        overwrite(&path, b"CCCC\n");
        assert_eq!(t.seek(i, 0), 0);
        assert_eq!(t.read_byte(i), Ok(b'C'));
        // INPUT # stepping back one byte still uses the block
        assert_eq!(t.setpos(i, 0), 0);
        assert_eq!(t.read_byte(i), Ok(b'C'));
        t.close(i);

        let b = t.open(&name, 3, 0, 0);
        assert!(b >= 0);
        let mut four = [0u8; 4];
        assert_eq!(t.read(b, 0, &mut four), 0);
        assert_eq!(&four, b"CCCC");
        overwrite(&path, b"DDDD\nEEEE\n");
        // forward GETs are served from the block...
        assert_eq!(t.read(b, 5, &mut four), 0);
        assert_eq!(&four, b"BBBB");
        // ...a GET back reads the file again
        assert_eq!(t.read(b, 0, &mut four), 0);
        assert_eq!(&four, b"DDDD");
        assert_eq!(t.read(b, 5, &mut four), 0);
        assert_eq!(&four, b"EEEE");
        t.close(b);
    }

    /// SHELL, KILL, NAME and BSAVE change files outside the table: what was read
    /// ahead before is read again.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_file_saved_by_name_is_read_again() {
        let d = tmp("bsave");
        let path = d.join("b.txt");
        std::fs::write(&path, b"1111\n2222\n").unwrap();
        let name = p(&d, "b.txt");
        let i = table().open(&name, 1, 0, 0);
        assert!(i >= 0);
        assert_eq!(table().read_byte(i), Ok(b'1'));
        // (as BSAVE) same length, so the open file keeps its size everywhere
        crate::hostfs::write(&path, b"3333\n4444\n").unwrap();
        let mut t = table();
        for &want in b"333\n4" {
            assert_eq!(t.read_byte(i), Ok(want));
        }
        t.close(i);
    }

    /// The flag that says bytes wait is cleared only by the holder of the table:
    /// a flusher that cleared it before taking the lock let a reader on another
    /// file number (holding the lock meanwhile) skip bytes still waiting.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_pending_flag_is_cleared_under_the_table_lock() {
        use std::sync::atomic::Ordering;
        let t = table();
        DIRTY.store(true, Ordering::Release);
        let flusher = std::thread::spawn(flush_pending);
        std::thread::sleep(std::time::Duration::from_millis(150));
        // the flusher waits for the lock with the flag still set
        assert!(DIRTY.load(Ordering::Acquire));
        drop(t);
        flusher.join().unwrap();
    }
}
