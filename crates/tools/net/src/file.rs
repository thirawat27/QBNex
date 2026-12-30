//! Writing a file so a reader never sees half of it, and starting a program that outlives
//! the tool that starts it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

/// A name no other file of this process or another one uses.
pub fn unique() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    format!("{}-{nanos:x}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

/// The path of `rel`, written with `/` as in packages, manifests and zips, below `dir`.
pub fn join(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// The relative path `rel` written with `/`, the other way round of [`join`].
pub fn slashed(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// The program `rel` of the Windows folder. Started by its bare name, a program of that
/// name in this program's own folder or the current one would run instead.
#[cfg(windows)]
pub fn windows_program(rel: &str) -> PathBuf {
    match std::env::var_os("SystemRoot") {
        Some(root) => Path::new(&root).join(rel),
        None => Path::new(rel).file_name().map(PathBuf::from).unwrap_or_default(),
    }
}

/// Writes `path` by writing a file next to it and renaming it over the old one, so a
/// reader sees the old text or the new, never half of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_file_name(format!(".{}.{}", path.file_name().and_then(|n| n.to_str()).unwrap_or("file"), unique()));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(())
}

/// Makes `cmd` start apart from this process: on Windows without a console of its own
/// and outside this console's Ctrl-C group; on Unix in a process group of its own, so the
/// terminal's Ctrl-C and hang-up do not reach it.
pub fn detach(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no window either: a detached process has no console to show
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
}

/// Makes `cmd` start without a window of its own (Windows); nothing to do elsewhere.
pub fn hide(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_and_replaced_without_leftovers() {
        let dir = std::env::temp_dir().join(format!("qbnet-file-{}", unique()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.txt");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file stays");
        assert!(write_atomic(&dir.join("missing").join("x"), b"x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
        assert_ne!(unique(), unique());
    }

    #[test]
    fn paths_with_slashes_go_both_ways() {
        let path = join(Path::new("dir"), "a/b c/d.txt");
        assert_eq!(path, Path::new("dir").join("a").join("b c").join("d.txt"));
        assert_eq!(slashed(path.strip_prefix("dir").unwrap()), "a/b c/d.txt");
    }

    #[cfg(windows)]
    #[test]
    fn windows_programs_are_named_in_full() {
        for rel in ["explorer.exe", r"System32\cmd.exe", r"System32\WindowsPowerShell\v1.0\powershell.exe"] {
            let path = windows_program(rel);
            assert!(path.is_absolute() && path.is_file(), "{}", path.display());
        }
    }

    #[test]
    fn a_detached_program_runs() {
        let mut cmd = if cfg!(windows) {
            let mut c = std::process::Command::new("cmd");
            c.args(["/c", "exit", "0"]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", "exit 0"]);
            c
        };
        detach(&mut cmd);
        assert!(cmd.status().unwrap().success());
        let mut cmd = if cfg!(windows) { std::process::Command::new("cmd") } else { std::process::Command::new("true") };
        if cfg!(windows) {
            cmd.args(["/c", "exit", "0"]);
        }
        hide(&mut cmd);
        assert!(cmd.status().unwrap().success());
    }
}
