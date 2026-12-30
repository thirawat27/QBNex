//! `qb-stub`: the first bytes of a compiled QBNex program.
//!
//! The file is this launcher, the runner `qb-exec` packed with brotli, then the
//! program (layout: crate `qb-payload`). The launcher unpacks the runner once
//! into a cache folder, named after the runner build, and starts it there with
//! the program file in `QBNEX_PACKED_EXE`; the runner reads the program from that
//! file. Later starts find the runner in the cache and unpack nothing. It starts
//! through a hard link named after the program, so the process has its name.
//!
//! Linux and macOS: the runner replaces the launcher (`exec`), so the program
//! keeps the process, its signals and its exit status. Windows: a runner packed as a
//! library (`qb-exec-dll`, what setup packs) is loaded into this process and runs the
//! program here, one process instead of two. A runner packed as an executable is a
//! child process in a job that ends it with the launcher; the launcher passes on its
//! exit code, leaves Ctrl+C to it and gives it the right to come to the front.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use qb_payload::PackedRunner;

/// Must match `qb_exec::payload::PACKED_EXE_VAR`.
const PACKED_EXE_VAR: &str = "QBNEX_PACKED_EXE";
/// Must match `qb_exec::payload::PRIVATE_DIR_VAR`.
#[cfg(unix)]
const PRIVATE_DIR_VAR: &str = "QBNEX_PRIVATE_RUNNER_DIR";

/// Reports a launcher failure (a message box for a Windows GUI program, which has
/// no console to print to) and ends with status 2.
fn fail(gui: bool, msg: &str) -> ! {
    let text = format!("This QBNex program cannot start: {msg}");
    eprintln!("{text}");
    if gui {
        message_box(&text);
    }
    exit(2)
}

#[cfg(windows)]
fn message_box(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "QBNex".encode_utf16().chain([0]).collect();
    // SAFETY: two NUL-terminated UTF-16 strings; no owner window.
    unsafe { MessageBoxW(std::ptr::null_mut(), w.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

#[cfg(not(windows))]
fn message_box(_: &str) {}

fn read_at(f: &mut File, at: u64, len: usize) -> std::io::Result<Vec<u8>> {
    let mut b = vec![0u8; len];
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(&mut b)?;
    Ok(b)
}

/// The folder where unpacked runners are kept, per user.
fn cache_root() -> Option<PathBuf> {
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("QBNex").join("runners"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library").join("Caches").join("QBNex").join("runners"))
    } else {
        var("XDG_CACHE_HOME").or_else(|| var("HOME").map(|h| h.join(".cache"))).map(|d| d.join("qbnex").join("runners"))
    }
}

/// A new folder of this process only, for when the cache cannot be written.
fn private_dir() -> Option<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("qbnex-runner-{}-{stamp:x}", std::process::id()));
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&dir).ok().map(|()| dir)
}

/// Largest runner accepted (the real one is a few MB).
const MAX_RUNNER: usize = 256 << 20;

/// A Vec that refuses to grow past `max` bytes.
struct Limited {
    out: Vec<u8>,
    max: usize,
}

impl Write for Limited {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.out.len() + b.len() > self.max {
            return Err(std::io::Error::other("runner longer than its trailer says"));
        }
        self.out.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The runner, unpacked from `f` (filtered back, checked against its id and
/// given the launcher's Windows subsystem).
fn unpack(f: &mut File, r: &PackedRunner, subsystem: Option<u16>) -> Result<Vec<u8>, String> {
    let packed_len = usize::try_from(r.packed_len).map_err(|_| "damaged program file")?;
    let packed = read_at(f, r.at, packed_len).map_err(|e| format!("cannot read the program file: {e}"))?;
    // the length comes from the file: not trusted with an allocation, and the
    // decompressor may not write more than it says (a damaged or crafted stream)
    let want = usize::try_from(r.runner_len).ok().filter(|&n| n <= MAX_RUNNER).ok_or("damaged program file")?;
    let mut runner = Limited { out: Vec::with_capacity(want), max: want };
    brotli_decompressor::BrotliDecompress(&mut &packed[..], &mut runner).map_err(|_| "damaged program file")?;
    let mut runner = runner.out;
    r.filter.apply(&mut runner, false);
    if runner.len() as u64 != r.runner_len || qb_payload::runner_id(&runner) != r.id {
        return Err("damaged program file".into());
    }
    // (a library runs in the program's process, whose subsystem is the program's)
    if let Some(s) = subsystem
        && !is_library(&runner)
    {
        qb_payload::set_pe_subsystem(&mut runner, s);
    }
    Ok(runner)
}

/// The runner is a Windows library (a DLL, `qb-exec-dll`), not an executable.
fn is_library(b: &[u8]) -> bool {
    let Some(pe) = b.get(0x3C..0x40).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize) else { return false };
    // IMAGE_FILE_DLL in the COFF header's characteristics
    b.get(pe..pe.saturating_add(4)) == Some(&b"PE\0\0"[..]) && b.get(pe + 22..pe + 24).is_some_and(|c| u16::from_le_bytes([c[0], c[1]]) & 0x2000 != 0)
}

/// Writes `runner` as `dir/name`: through a file of this process, renamed into
/// place, so another program starting at the same moment never runs half a file.
fn store(dir: &Path, name: &str, runner: &[u8]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o755);
    // on the disk before it gets its name: later starts check the cached runner by
    // its size and first bytes only, and a power cut after the rename could leave a
    // file of the right size whose bytes were never written
    // A file of this name is left over from a killed start whose process id the system
    // has since given to this one (no live process shares it): it goes.
    let file = match o.open(&tmp) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(&tmp);
            o.open(&tmp)
        }
        r => r,
    };
    let written = file.and_then(|mut w| {
        w.write_all(runner)?;
        w.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    match std::fs::rename(&tmp, &path) {
        Ok(()) => Ok(path),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            // another program put the same runner there first (Windows refuses to
            // replace a runner that is running)
            if cached_runner_ok(&path, runner.len() as u64) { Ok(path) } else { Err(e) }
        }
    }
}

/// A runner build that has not been written for this long is taken out of the cache
/// when another build is unpacked there. A program that still needs it unpacks it again.
const STALE_RUNNER: Duration = Duration::from_secs(30 * 24 * 3600);
/// A half-written runner (`<name>.<pid>.tmp`) left by a start that was killed. A start
/// writing one now is seconds old.
const STALE_TMP: Duration = Duration::from_secs(3600);

/// A folder of one run ([`private_dir`]) older than this is not being written any more.
#[cfg(windows)]
const STALE_PRIVATE: Duration = Duration::from_secs(60);

/// Removes the folders in `temp` that earlier runs made because the cache could not be
/// written ([`private_dir`]): the runner in one is loaded until its program ends, so no
/// run can remove its own. One still in use cannot be removed and stays.
#[cfg(windows)]
fn sweep_private(temp: &Path, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(temp) else { return };
    for e in entries.flatten() {
        let Ok(name) = e.file_name().into_string() else { continue };
        let ours = name.strip_prefix("qbnex-runner-").and_then(|r| r.split_once('-')).is_some_and(|(pid, stamp)| {
            !pid.is_empty() && !stamp.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()) && stamp.bytes().all(|b| b.is_ascii_hexdigit())
        });
        // (a link is no folder here: what it leads to is not touched)
        let Ok(meta) = e.metadata() else { continue };
        let age = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).unwrap_or(Duration::ZERO);
        if ours && meta.is_dir() && age >= STALE_PRIVATE {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The runner build id in a cache entry name: `qb-exec-<16 hex>[-gui]` followed by
/// `suffix` (the executable suffix, or `.d` for a folder of named links).
fn runner_id_of<'a>(name: &'a str, suffix: &str) -> Option<&'a str> {
    let rest = name.strip_prefix("qb-exec-")?.strip_suffix(suffix)?;
    let (id, kind) = rest.split_at_checked(16)?;
    (id.bytes().all(|b| b.is_ascii_hexdigit()) && matches!(kind, "" | "-gui")).then_some(id)
}

/// Clears the cache of what nobody will use: half-written runners left by a killed
/// start, and runners of other builds (with their folders of named links) unused for
/// [`STALE_RUNNER`]. Without this every QBNex update leaves megabytes behind for good.
/// Runs only after a new runner was unpacked, which is rare. A file that cannot be
/// removed (Windows refuses one that is running) is left for a later sweep; on Linux and
/// macOS a running runner keeps its bytes after its name is gone.
fn sweep(dir: &Path, keep: &str, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut folders = Vec::new();
    for e in entries.flatten() {
        let Ok(name) = e.file_name().into_string() else { continue };
        let Ok(meta) = e.metadata() else { continue };
        let age = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).unwrap_or(Duration::ZERO);
        if meta.is_dir() {
            if runner_id_of(&name, ".d").is_some_and(|id| id != keep) {
                folders.push(name);
            }
        } else if !meta.is_file() {
            continue;
        } else if name.starts_with("qb-exec-") && name.ends_with(".tmp") {
            if age >= STALE_TMP {
                let _ = std::fs::remove_file(e.path());
            }
        } else if (runner_id_of(&name, std::env::consts::EXE_SUFFIX).is_some_and(|id| id != keep) || runner_id_of(&name, ".dll").is_some_and(|id| id != keep))
            && age >= STALE_RUNNER
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
    // a folder of links goes once its runner is gone
    for name in folders {
        let base = &name[..name.len() - 2];
        if dir.join(format!("{base}{}", std::env::consts::EXE_SUFFIX)).exists() {
            continue;
        }
        let d = dir.join(&name);
        if let Ok(links) = std::fs::read_dir(&d) {
            for l in links.flatten() {
                let _ = std::fs::remove_file(l.path());
            }
        }
        // fails while a link is still running (Windows): kept until a later sweep
        let _ = std::fs::remove_dir(&d);
    }
}

/// A cached runner is used when it has the size the program's trailer gives and
/// starts as an executable does (PE, ELF or Mach-O). Hashing the whole runner
/// (megabytes) at every start would cost more than the start of a small program;
/// the size and the first bytes catch a file cut short or never written (zeros),
/// and [`store`] puts a runner on the disk before it gets its name. A runner
/// changed on purpose by the same user is not guarded against: that user can
/// change the program file as well.
fn cached_runner_ok(p: &Path, len: u64) -> bool {
    if !std::fs::metadata(p).is_ok_and(|m| m.len() == len) {
        return false;
    }
    let mut first = [0u8; 4];
    File::open(p).and_then(|mut f| f.read_exact(&mut first)).is_ok() && executable_header(&first)
}

/// The first bytes of a Windows (`MZ`), Linux (ELF) or macOS (Mach-O, thin or
/// universal) executable.
fn executable_header(b: &[u8; 4]) -> bool {
    b[..2] == *b"MZ"
        || *b == *b"\x7fELF"
        || matches!(b, [0xCF | 0xCE, 0xFA, 0xED, 0xFE] | [0xFE, 0xED, 0xFA, 0xCF | 0xCE] | [0xCA, 0xFE, 0xBA, 0xBE] | [0xBE, 0xBA, 0xFE, 0xCA])
}

/// Counts the links this process made, for names no other thread uses.
static LINKS: AtomicU32 = AtomicU32::new(0);

/// The runner `runner` (`len` bytes) under the program's own name, so the task
/// manager, `ps` and `top` show the program and not `qb-exec-<id>`: a hard link
/// in the folder `<base>.d` next to it, one per program name, the bytes still on
/// disk once. `runner` itself when no link can be made (a file system without
/// hard links, a name the system refuses).
fn named(runner: &Path, base: &str, me: &Path, len: u64) -> PathBuf {
    let (Some(stem), Some(cache)) = (me.file_stem(), runner.parent()) else { return runner.to_path_buf() };
    let mut file = stem.to_os_string();
    file.push(std::env::consts::EXE_SUFFIX);
    let path = cache.join(format!("{base}.d")).join(file);
    let ready = |p: &Path| cached_runner_ok(p, len);
    if ready(&path) {
        return path;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // The link is made under a name of this process and then renamed over what is there
    // (a link to a damaged runner that was since unpacked again). Removing that first
    // could take away the good link another start of the program had just made.
    let mut own = path.clone().into_os_string();
    own.push(format!(".{}-{}", std::process::id(), LINKS.fetch_add(1, Ordering::Relaxed)));
    let own = PathBuf::from(own);
    if std::fs::hard_link(runner, &own).is_ok() {
        let _ = std::fs::rename(&own, &path);
        // rename leaves both names when they are the same file already
        let _ = std::fs::remove_file(&own);
    }
    if ready(&path) { path } else { runner.to_path_buf() }
}

fn main() {
    let me = std::env::current_exe().unwrap_or_else(|e| fail(false, &format!("cannot find its own file: {e}")));
    let mut f = File::open(&me).unwrap_or_else(|e| fail(false, &format!("cannot open {}: {e}", me.display())));
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let head = read_at(&mut f, 0, len.min(4096) as usize).unwrap_or_default();
    let subsystem = qb_payload::pe_subsystem(&head);
    let gui = subsystem == Some(qb_payload::SUBSYSTEM_GUI);
    let tail_len = len.min(qb_payload::PROGRAM_TRAILER_MAX as u64);
    let tail = read_at(&mut f, len - tail_len, tail_len as usize).unwrap_or_default();
    let Some(span) = qb_payload::program_span(&tail, len) else { fail(gui, "it carries no program") };
    let front = span.start();
    let runner_tail = front.checked_sub(qb_payload::RUNNER_TRAILER as u64).and_then(|at| read_at(&mut f, at, qb_payload::RUNNER_TRAILER).ok());
    let Some(packed) = runner_tail.and_then(|t| qb_payload::packed_runner(&t, front)) else { fail(gui, "it carries no runner") };

    // one file per runner build and Windows subsystem (a window program's runner
    // is a GUI executable, so no console window opens next to it)
    let base = format!("qb-exec-{:016x}{}", packed.id, if gui { "-gui" } else { "" });
    let name = format!("{base}{}", std::env::consts::EXE_SUFFIX);
    // a runner packed as a library: one file for window and console programs alike
    let library = format!("qb-exec-{:016x}.dll", packed.id);
    let cached = cache_root().and_then(|d| [d.join(&library), d.join(&name)].into_iter().find(|p| cached_runner_ok(p, packed.runner_len)));
    let mut private = None;
    let runner = match cached {
        Some(p) => p,
        None => {
            let bytes = unpack(&mut f, &packed, subsystem).unwrap_or_else(|e| fail(gui, &e));
            let name = if is_library(&bytes) { &library } else { &name };
            match cache_root().map(|d| store(&d, name, &bytes)) {
                Some(Ok(p)) => {
                    if let Some(d) = p.parent() {
                        sweep(d, &format!("{:016x}", packed.id), std::time::SystemTime::now());
                    }
                    p
                }
                // no writable cache: a folder of this run only
                _ => {
                    #[cfg(windows)]
                    sweep_private(&std::env::temp_dir(), std::time::SystemTime::now());
                    let dir = private_dir().unwrap_or_else(|| fail(gui, "cannot write the runner to a cache or temporary folder"));
                    let p = store(&dir, name, &bytes).unwrap_or_else(|e| fail(gui, &format!("cannot write the runner: {e}")));
                    private = Some(dir);
                    p
                }
            }
        }
    };
    drop(f);
    if runner.extension().is_some_and(|e| e == "dll") {
        // (a folder of this run only stays until a later run removes it: the library is in
        // use until the end)
        in_process(&runner, gui)
    }
    let runner = named(&runner, &base, &me, packed.runner_len);
    launch(&runner, &me, gui, private.as_deref())
}

/// Loads the library `lib`. The libraries it is linked with come from System32 only:
/// the usual search starts in the folder of the program, where a DLL that came with a
/// download would be loaded in place of the system's.
#[cfg(windows)]
fn load(lib: &Path) -> std::io::Result<windows_sys::Win32::Foundation::HMODULE> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    // (these flags take a full path, with `\` only)
    let w: Vec<u16> = std::path::absolute(lib)?.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a NUL-terminated path.
    let h = unsafe { LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if h.is_null() { Err(std::io::Error::last_os_error()) } else { Ok(h) }
}

/// Runs the program in this process: loads the runner library and calls its entry,
/// which reads the program from this file (`current_exe`) and ends the process.
#[cfg(windows)]
fn in_process(lib: &Path, gui: bool) -> ! {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    let h = load(lib).unwrap_or_else(|e| fail(gui, &format!("cannot load {}: {e}", lib.display())));
    // SAFETY: the runner this program carries (its size and build id checked when it was
    // unpacked); its entry takes nothing and ends the process.
    unsafe {
        let Some(entry) = GetProcAddress(h, c"qbnex_main".as_ptr().cast()) else { fail(gui, &format!("{} is not a QBNex runner", lib.display())) };
        let entry: extern "C" fn() = std::mem::transmute(entry);
        entry();
    }
    exit(0)
}

#[cfg(not(windows))]
fn in_process(lib: &Path, gui: bool) -> ! {
    fail(gui, &format!("{} is a Windows runner", lib.display()))
}

#[cfg(unix)]
fn launch(runner: &Path, me: &Path, gui: bool, private: Option<&Path>) -> ! {
    use std::os::unix::process::CommandExt;
    let mut args = std::env::args_os();
    let arg0 = args.next().unwrap_or_else(|| me.as_os_str().to_owned());
    let mut cmd = Command::new(runner);
    cmd.arg0(arg0).args(args).env(PACKED_EXE_VAR, me);
    // exec leaves nobody to remove a folder of this run: the runner does it
    if let Some(dir) = private {
        cmd.env(PRIVATE_DIR_VAR, dir);
    }
    let e = cmd.exec();
    fail(gui, &format!("cannot start {}: {e}", runner.display()))
}

#[cfg(windows)]
fn launch(runner: &Path, me: &Path, gui: bool, private: Option<&Path>) -> ! {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{FALSE, TRUE};
    use windows_sys::core::BOOL;
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, MSG, PM_NOREMOVE, PeekMessageW};

    // Ctrl+C and Ctrl+Break are the program's: the launcher waits for its end. A
    // handler, not SetConsoleCtrlHandler(NULL): ignoring would be inherited.
    unsafe extern "system" fn keep_running(event: u32) -> BOOL {
        if event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT { TRUE } else { FALSE }
    }
    // SAFETY: a handler with the documented signature.
    unsafe { SetConsoleCtrlHandler(Some(keep_running), TRUE) };

    let mut child = Command::new(runner)
        .args(std::env::args_os().skip(1))
        .env(PACKED_EXE_VAR, me)
        .spawn()
        .unwrap_or_else(|e| fail(gui, &format!("cannot start {}: {e}", runner.display())));
    // SAFETY: Win32 calls on a job created here and the child's own handle.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !job.is_null() {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            // the runner ends with the launcher (killed from the task manager); what the
            // program starts itself stays out of the job and lives on
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
            let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
            if SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size) != 0 {
                AssignProcessToJobObject(job, child.as_raw_handle());
            }
        }
        // started from Explorer, the launcher may bring a window to the front: the
        // runner opens the window
        AllowSetForegroundWindow(child.id());
        if gui {
            // a GUI process that reads no messages keeps the "starting" cursor for
            // seconds: one look at the empty queue ends it
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        }
    }
    let status = child.wait();
    if let Some(dir) = private {
        let _ = std::fs::remove_dir_all(dir);
    }
    match status {
        Ok(s) => exit(s.code().unwrap_or(1)),
        Err(e) => fail(gui, &format!("lost the program: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{cached_runner_ok, executable_header, named, runner_id_of, store, sweep, unpack, STALE_RUNNER};
    use qb_payload::{Filter, PackedRunner};
    use std::fs::File;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    #[test]
    fn runner_names() {
        let exe = std::env::consts::EXE_SUFFIX;
        assert_eq!(runner_id_of(&format!("qb-exec-0123456789abcdef{exe}"), exe), Some("0123456789abcdef"));
        assert_eq!(runner_id_of(&format!("qb-exec-0123456789abcdef-gui{exe}"), exe), Some("0123456789abcdef"));
        assert_eq!(runner_id_of("qb-exec-0123456789abcdef-gui.d", ".d"), Some("0123456789abcdef"));
        assert_eq!(runner_id_of(&format!("qb-exec-0123456789abcdeX{exe}"), exe), None);
        assert_eq!(runner_id_of(&format!("qb-exec-0123{exe}"), exe), None);
        assert_eq!(runner_id_of(&format!("qb-exec-0123456789abcdef-x{exe}"), exe), None);
        assert_eq!(runner_id_of("notes.txt", exe), None);
    }

    /// Old builds and leftovers go; the current build, recent builds, a start writing
    /// now and files that are not the cache's stay.
    #[test]
    fn sweep_clears_only_what_nobody_uses() {
        let d = std::env::temp_dir().join(format!("qb_stub_sweep_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let exe = std::env::consts::EXE_SUFFIX;
        let cur = "1111111111111111";
        let (old, recent) = ("2222222222222222", "3333333333333333");
        let write = |name: &str, age: Duration| {
            let p = d.join(name);
            std::fs::write(&p, b"x").unwrap();
            let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
            f.set_modified(SystemTime::now() - age).unwrap();
        };
        let ancient = STALE_RUNNER + Duration::from_secs(3600);
        write(&format!("qb-exec-{cur}{exe}"), ancient);
        write(&format!("qb-exec-{cur}-gui{exe}"), ancient);
        write(&format!("qb-exec-{old}{exe}"), ancient);
        write(&format!("qb-exec-{old}-gui{exe}"), ancient);
        write(&format!("qb-exec-{recent}{exe}"), Duration::from_secs(60));
        write(&format!("qb-exec-{cur}{exe}.77.tmp"), Duration::from_secs(5 * 3600));
        write(&format!("qb-exec-{cur}{exe}.78.tmp"), Duration::from_secs(1));
        write("unrelated.dat", ancient);
        std::fs::create_dir_all(d.join(format!("qb-exec-{old}.d"))).unwrap();
        std::fs::write(d.join(format!("qb-exec-{old}.d")).join(format!("game{exe}")), b"x").unwrap();
        std::fs::create_dir_all(d.join(format!("qb-exec-{recent}.d"))).unwrap();
        std::fs::create_dir_all(d.join(format!("qb-exec-{cur}.d"))).unwrap();

        sweep(&d, cur, SystemTime::now());
        let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut want = vec![
            format!("qb-exec-{cur}{exe}"),
            format!("qb-exec-{cur}-gui{exe}"),
            format!("qb-exec-{recent}{exe}"),
            format!("qb-exec-{cur}{exe}.78.tmp"),
            "unrelated.dat".to_string(),
            format!("qb-exec-{recent}.d"),
            format!("qb-exec-{cur}.d"),
        ];
        want.sort();
        assert_eq!(left, want);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The folders of runs that have ended go; one made just now, one whose runner is
    /// loaded and what is not the launcher's stay.
    #[cfg(windows)]
    #[test]
    fn sweep_private_clears_the_folders_of_earlier_runs() {
        use super::{load, sweep_private, STALE_PRIVATE};
        let d = std::env::temp_dir().join(format!("qb_stub_private_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut all = ["other", "qbnex-runner-12-18a3f", "qbnex-runner-13-18a40", "qbnex-runner-13-18a40.old", "qbnex-runner-notes"].to_vec();
        for name in &all {
            std::fs::create_dir_all(d.join(name)).unwrap();
            std::fs::copy(system32("glu32.dll"), d.join(name).join("runner.dll")).unwrap();
        }
        let left = || {
            let mut v: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        };
        let used = load(&d.join("qbnex-runner-13-18a40").join("runner.dll")).unwrap();
        sweep_private(&d, SystemTime::now());
        assert_eq!(left(), all, "another program may be starting from it");
        sweep_private(&d, SystemTime::now() + 2 * STALE_PRIVATE);
        all.remove(1);
        assert_eq!(left(), all);
        assert!(d.join("qbnex-runner-13-18a40").join("runner.dll").exists());
        // SAFETY: loaded above, and nothing of it is used.
        unsafe { windows_sys::Win32::Foundation::FreeLibrary(used) };
        sweep_private(&d, SystemTime::now() + 2 * STALE_PRIVATE);
        all.remove(1);
        assert_eq!(left(), all, "its program has ended");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    fn system32(name: &str) -> std::path::PathBuf {
        Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join(name)
    }

    /// The libraries the runner is linked with come from System32, not from the folder of
    /// the program, where a download may have put one of the same name.
    #[cfg(windows)]
    #[test]
    fn libraries_of_the_runner_come_from_the_system() {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleA};
        const RUNNER: &str = "QB_STUB_TEST_RUNNER";
        if let Some(runner) = std::env::var_os(RUNNER) {
            // the copy of this program started below
            super::load(Path::new(&runner)).unwrap();
            let mut path = [0u16; 1024];
            // SAFETY: a NUL-terminated name, and a buffer of the length given.
            let n = unsafe { GetModuleFileNameW(GetModuleHandleA(c"opengl32.dll".as_ptr().cast()), path.as_mut_ptr(), 1024) };
            println!("<{}>", std::ffi::OsString::from_wide(&path[..n as usize]).display());
            return;
        }
        let d = std::env::temp_dir().join(format!("qb_stub_planted_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("cache")).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), d.join("program.exe")).unwrap();
        // (glu32.dll is linked with opengl32.dll, which Windows looks for as it does for most)
        std::fs::copy(system32("glu32.dll"), d.join("cache").join("runner.dll")).unwrap();
        std::fs::copy(system32("opengl32.dll"), d.join("opengl32.dll")).unwrap();
        let o = std::process::Command::new(d.join("program.exe"))
            .args(["--exact", "tests::libraries_of_the_runner_come_from_the_system", "--nocapture"])
            .env(RUNNER, d.join("cache").join("runner.dll"))
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&d);
        let out = String::from_utf8_lossy(&o.stdout).to_lowercase();
        let want = format!("<{}>", system32("opengl32.dll").display()).to_lowercase();
        assert!(out.contains(&want), "not {want}: {out}");
    }

    /// A leftover temporary file under this process id does not stop the runner
    /// from going into the cache.
    #[test]
    fn store_replaces_a_leftover_of_the_same_process_id() {
        let d = std::env::temp_dir().join(format!("qb_stub_tmp_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("r.{}.tmp", std::process::id())), b"half").unwrap();
        let mut runner = b"MZ".to_vec();
        runner.resize(100, 1);
        let p = store(&d, "r", &runner).unwrap();
        assert!(cached_runner_ok(&p, 100));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn executable_headers_of_every_system() {
        for h in [*b"MZ\x90\0", *b"\x7fELF", [0xCF, 0xFA, 0xED, 0xFE], [0xCA, 0xFE, 0xBA, 0xBE]] {
            assert!(executable_header(&h), "{h:?}");
        }
        for h in [[0u8; 4], *b"QBNE", [0xFF; 4]] {
            assert!(!executable_header(&h), "{h:?}");
        }
    }

    /// A cached runner of the right size that was never written (zeros) or is
    /// shorter is not run; a stored one is.
    #[test]
    fn a_cached_runner_is_checked_by_size_and_header() {
        let d = std::env::temp_dir().join(format!("qb_stub_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut runner = b"\x7fELF".to_vec();
        runner.resize(4096, 7);
        let p = store(&d, "r", &runner).unwrap();
        assert!(cached_runner_ok(&p, 4096));
        assert!(!cached_runner_ok(&p, 4095));
        std::fs::write(&p, vec![0u8; 4096]).unwrap();
        assert!(!cached_runner_ok(&p, 4096));
        assert!(!cached_runner_ok(&d.join("missing"), 4096));
        // stored again over the damaged one
        let p = store(&d, "r", &runner).unwrap();
        assert!(cached_runner_ok(&p, 4096));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A runner of `len` bytes that starts as an ELF executable, with calls for the filter.
    fn sample_runner(len: usize) -> Vec<u8> {
        let mut r = b"\x7fELF".to_vec();
        r.extend((4..len).map(|i| if i % 11 == 0 { 0xE8 } else { (i % 251) as u8 }));
        r
    }

    /// `runner` packed as `qb-pack` does it.
    fn pack(runner: &[u8], filter: Filter) -> Vec<u8> {
        let mut filtered = runner.to_vec();
        filter.apply(&mut filtered, true);
        let mut packed = Vec::new();
        brotli::BrotliCompress(&mut &filtered[..], &mut packed, &Default::default()).unwrap();
        packed
    }

    /// Unpacks `packed`, which lies behind some other bytes in a file of its own, as the
    /// trailer `change` made of the right one describes it.
    fn unpack_as(name: &str, packed: &[u8], right: PackedRunner, change: impl Fn(&mut PackedRunner), subsystem: Option<u16>) -> Result<Vec<u8>, String> {
        let p = std::env::temp_dir().join(format!("qb_stub_unpack_{name}_{}", std::process::id()));
        std::fs::write(&p, [&[0xAAu8; 37][..], packed].concat()).unwrap();
        let mut r = right;
        change(&mut r);
        let got = unpack(&mut File::open(&p).unwrap(), &r, subsystem);
        let _ = std::fs::remove_file(&p);
        got
    }

    fn describe(packed: &[u8], runner: &[u8], filter: Filter) -> PackedRunner {
        PackedRunner { at: 37, packed_len: packed.len() as u64, runner_len: runner.len() as u64, id: qb_payload::runner_id(runner), filter }
    }

    #[test]
    fn a_packed_runner_unpacks_to_its_own_bytes() {
        let runner = sample_runner(50_000);
        for filter in [Filter::None, Filter::X86, Filter::Arm64] {
            let packed = pack(&runner, filter);
            let got = unpack_as("whole", &packed, describe(&packed, &runner, filter), |_| {}, None);
            assert!(got.as_ref() == Ok(&runner), "{filter:?}: {:?}", got.err());
        }
    }

    /// A damaged program file says so. None of these may start a runner that is not the one
    /// that was packed, or take more memory than its trailer says.
    #[test]
    fn a_damaged_packed_runner_is_refused() {
        let runner = sample_runner(50_000);
        let packed = pack(&runner, Filter::X86);
        let right = describe(&packed, &runner, Filter::X86);
        let refused = |what: &str, packed: &[u8], change: &dyn Fn(&mut PackedRunner)| {
            let got = unpack_as("damaged", packed, right, change, None);
            assert!(got.is_err(), "{what}");
        };
        refused("another runner's id", &packed, &|r| r.id ^= 1);
        refused("unpacks to more than the trailer says", &packed, &|r| r.runner_len -= 1);
        refused("unpacks to less", &packed, &|r| r.runner_len += 1);
        refused("a length no runner has", &packed, &|r| r.runner_len = u64::MAX);
        refused("the filter of another machine", &packed, &|r| r.filter = Filter::Arm64);
        refused("a stream that ends too soon", &packed, &|r| r.packed_len /= 2);
        refused("a file that ends too soon", &packed[..packed.len() - 1], &|_| {});
        let mut changed = packed.clone();
        changed[packed.len() / 2] ^= 0x55;
        refused("a byte of the stream changed", &changed, &|_| {});
    }

    /// The runner of a window program opens no console: it gets the launcher's subsystem,
    /// after its bytes were checked.
    #[test]
    fn an_unpacked_windows_runner_takes_the_subsystem_of_the_launcher() {
        let mut runner = sample_runner(4096);
        runner[..2].copy_from_slice(b"MZ");
        runner[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        runner[0x80..0x84].copy_from_slice(b"PE\0\0");
        qb_payload::set_pe_subsystem(&mut runner, qb_payload::SUBSYSTEM_CONSOLE);
        let packed = pack(&runner, Filter::X86);
        let right = describe(&packed, &runner, Filter::X86);
        let mut got = unpack_as("gui", &packed, right, |_| {}, Some(qb_payload::SUBSYSTEM_GUI)).unwrap();
        assert_eq!(qb_payload::pe_subsystem(&got), Some(qb_payload::SUBSYSTEM_GUI));
        qb_payload::set_pe_subsystem(&mut got, qb_payload::SUBSYSTEM_CONSOLE);
        assert!(got == runner, "nothing else changed");
    }

    /// The process has the program's name, through a link next to the cached runner; a file
    /// there that is not the runner is replaced, and without a link the runner itself starts.
    #[test]
    fn a_runner_starts_under_the_name_of_the_program() {
        let d = std::env::temp_dir().join(format!("qb_stub_named_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let bytes = sample_runner(100);
        let runner = store(&d, "runner", &bytes).unwrap();
        let file = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let me = Path::new("somewhere").join(file("game"));
        let link = named(&runner, "runner", &me, 100);
        assert_eq!(link, d.join("runner.d").join(file("game")));
        assert!(std::fs::read(&link).unwrap() == bytes);
        assert_eq!(named(&runner, "runner", &me, 100), link, "a second start uses it again");
        let other = named(&runner, "runner", &Path::new("somewhere").join(file("editor")), 100);
        assert_eq!(other, d.join("runner.d").join(file("editor")));

        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, b"cut short").unwrap();
        assert_eq!(named(&runner, "runner", &me, 100), link);
        assert!(std::fs::read(&link).unwrap() == bytes);

        // several first starts at once: a path that was returned stays there
        for _ in 0..20 {
            std::fs::remove_file(&link).unwrap();
            std::thread::scope(|s| {
                for _ in 0..8 {
                    s.spawn(|| {
                        assert_eq!(named(&runner, "runner", &me, 100), link);
                        assert!(link.exists());
                    });
                }
            });
        }
        let names: Vec<_> = std::fs::read_dir(d.join("runner.d")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 2, "only the two programs' names: {names:?}");

        let gone = d.join("gone");
        assert_eq!(named(&gone, "gone", &me, 100), gone);
        let _ = std::fs::remove_dir_all(&d);
    }
}
