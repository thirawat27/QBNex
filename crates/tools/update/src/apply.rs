//! Running the downloaded installer after `qb` has exited.
//!
//! Windows cannot replace a program that is running, and `qb` is running while it starts
//! this tool. So the tool does not run the installer itself: it copies itself into the
//! download folder and starts that copy detached (`--finish`), then exits. The copy waits
//! until the install folder's programs are free, runs the installer with `--yes --dir`,
//! writes what it said to a log, and removes the download.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use qb_net::place::MANIFEST;

#[derive(Clone, Debug)]
pub struct Job {
    pub setup: PathBuf,
    pub dir: PathBuf,
    pub log: PathBuf,
    pub workdir: PathBuf,
}

#[cfg(windows)]
mod flags {
    use std::os::windows::process::CommandExt;
    pub const DETACHED_PROCESS: u32 = 0x0000_0008;
    pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    pub fn detach(c: &mut std::process::Command) {
        c.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    pub fn hide(c: &mut std::process::Command) {
        c.creation_flags(CREATE_NO_WINDOW);
    }
}

#[cfg(unix)]
mod flags {
    use std::os::unix::process::CommandExt;
    /// A group of its own: the terminal's Ctrl-C and hang-up do not reach it.
    pub fn detach(c: &mut std::process::Command) {
        c.process_group(0);
    }
    pub fn hide(_: &mut std::process::Command) {}
}

/// Starts the detached helper. Returns once it is running; it outlives this process.
pub fn launch(job: &Job) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let helper = job.workdir.join(if cfg!(windows) { "qb-update-helper.exe" } else { "qb-update-helper" });
    std::fs::copy(&me, &helper).map_err(|e| format!("cannot copy the updater to {}: {e}", job.workdir.display()))?;
    let mut cmd = Command::new(&helper);
    cmd.arg("--finish").arg(&job.setup).arg(&job.dir).arg(&job.log).arg(&job.workdir);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    flags::detach(&mut cmd);
    cmd.spawn().map(|_| ()).map_err(|e| format!("cannot start the installer helper: {e}"))
}

/// True when `path` can be opened for writing: no running program holds it. A file that
/// is not there counts as free. Nothing is written.
fn is_free(path: &Path) -> bool {
    match OpenOptions::new().write(true).open(path) {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// The programs of an install that a running `qb` would keep locked (Windows only; a
/// running program on Unix can be replaced).
fn locked_candidates(dir: &Path) -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let manifest = std::fs::read_to_string(dir.join(MANIFEST)).unwrap_or_default();
    let mut files: Vec<PathBuf> = manifest
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter(|l| {
            let l = l.to_ascii_lowercase();
            l.ends_with(".exe") || l.ends_with(".dll")
        })
        .map(|l| dir.join(l))
        .collect();
    files.push(dir.join("qb.exe"));
    files
}

/// Waits until the install's programs are free, at most `limit`. False when something
/// still holds them (the installer then reports it and puts the old version back).
pub fn wait_until_free(dir: &Path, limit: Duration) -> bool {
    let files = locked_candidates(dir);
    let start = Instant::now();
    loop {
        if files.iter().all(|f| is_free(f)) {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn note(log: &mut File, text: &str) {
    let _ = writeln!(log, "{text}");
}

/// The helper's work. Returns the exit code of the installer (1 when it could not run).
pub fn finish(job: &Job, wait: Duration) -> i32 {
    // made by `qb update` (create_log); opening, not creating, keeps a link planted in
    // the shared temp folder from being followed
    let Ok(mut log) = OpenOptions::new().append(true).open(&job.log) else { return 1 };
    // `qb` exits right after it starts the updater; a moment more lets its process end
    std::thread::sleep(Duration::from_millis(300));
    if !wait_until_free(&job.dir, wait) {
        note(&mut log, "A QBNex program in the install folder is still running; trying the installer anyway.");
    }
    note(&mut log, &format!("Running {} --yes --dir {}", job.setup.display(), job.dir.display()));
    let out = log.try_clone();
    let err = log.try_clone();
    let (Ok(out), Ok(err)) = (out, err) else { return 1 };
    let mut cmd = Command::new(&job.setup);
    cmd.arg("--yes").arg("--dir").arg(&job.dir).stdin(Stdio::null()).stdout(out).stderr(err);
    flags::hide(&mut cmd);
    let code = match cmd.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            note(&mut log, &format!("Cannot run the installer: {e}"));
            1
        }
    };
    note(&mut log, &if code == 0 { "QBNex was updated.".to_string() } else { format!("The installer stopped with exit code {code}; the previous version is still installed.") });
    drop(log);
    clean(job);
    code
}

/// Removes the download and, where the system lets it, the folder. The helper's own
/// copy cannot delete itself on Windows; the next update clears it with the old folders.
fn clean(job: &Job) {
    let _ = std::fs::remove_file(&job.setup);
    let _ = std::fs::remove_dir_all(&job.workdir);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qbnex-apply-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// An "installer" that writes its arguments into the folder named by its third
    /// argument (`--yes --dir <folder>`) and exits with `code`.
    #[cfg(windows)]
    fn fake_installer(dir: &Path, code: i32) -> PathBuf {
        let p = dir.join("fake-setup.cmd");
        std::fs::write(&p, format!("@echo off\r\necho %* > \"%~3\\args.txt\"\r\necho installing\r\nexit /b {code}\r\n")).unwrap();
        p
    }

    #[cfg(unix)]
    fn fake_installer(dir: &Path, code: i32) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("fake-setup");
        std::fs::write(&p, format!("#!/bin/sh\necho \"$@\" > \"$3/args.txt\"\necho installing\nexit {code}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn the_installer_gets_yes_and_the_install_folder() {
        let work = temp("ok-work");
        let dir = temp("ok-dir");
        let log = work.parent().unwrap().join(format!("qbnex-apply-ok-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&log);
        std::fs::write(&log, "").unwrap(); // qb update makes the log before the helper runs
        let job = Job { setup: fake_installer(&work, 0), dir: dir.clone(), log: log.clone(), workdir: work };
        assert_eq!(finish(&job, Duration::from_secs(2)), 0);
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        // a .cmd file gets its arguments quoted by the standard library
        assert_eq!(args.trim().replace('"', ""), format!("--yes --dir {}", dir.display()));
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("installing"), "installer output goes to the log: {text}");
        assert!(text.contains("QBNex was updated."), "{text}");
        assert!(!job.setup.exists(), "the download is removed");
        let _ = std::fs::remove_file(&log);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failing_installer_is_reported_in_the_log() {
        let work = temp("fail-work");
        let dir = temp("fail-dir");
        let log = work.parent().unwrap().join(format!("qbnex-apply-fail-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&log);
        std::fs::write(&log, "").unwrap(); // qb update makes the log before the helper runs
        let job = Job { setup: fake_installer(&work, 3), dir: dir.clone(), log: log.clone(), workdir: work };
        assert_eq!(finish(&job, Duration::from_secs(2)), 3);
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("exit code 3"), "{text}");
        assert!(text.contains("previous version is still installed"), "{text}");
        let _ = std::fs::remove_file(&log);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_installer_that_cannot_start_is_a_failure_not_a_panic() {
        let work = temp("missing-work");
        let dir = temp("missing-dir");
        let log = work.parent().unwrap().join(format!("qbnex-apply-missing-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&log);
        std::fs::write(&log, "").unwrap(); // qb update makes the log before the helper runs
        let job = Job { setup: work.join("no-such-setup"), dir: dir.clone(), log: log.clone(), workdir: work };
        assert_eq!(finish(&job, Duration::from_secs(1)), 1);
        assert!(std::fs::read_to_string(&log).unwrap().contains("Cannot run the installer"));
        let _ = std::fs::remove_file(&log);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_or_unheld_file_counts_as_free() {
        let d = temp("free");
        assert!(is_free(&d.join("nothing.exe")));
        let f = d.join("a.txt");
        std::fs::write(&f, "x").unwrap();
        assert!(is_free(&f));
        assert!(wait_until_free(&d, Duration::from_millis(100)));
        let _ = std::fs::remove_dir_all(&d);
    }
}
