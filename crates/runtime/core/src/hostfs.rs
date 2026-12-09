//! Files and folders by name, for the statements that do not go through a file
//! number: KILL, NAME, MKDIR, RMDIR, CHDIR, `_FILEEXISTS`, `_DIREXISTS`,
//! `_CWD$`, FILES, BLOAD, BSAVE, `_LOADIMAGE`, ...
//!
//! The desktop builds call `std::fs` as before. The browser build has no file
//! system and uses the run's in-memory tree ([`crate::vfs`]) instead. Each
//! function keeps the shape of the `std::fs` call it stands for, so the callers
//! map failures to QBasic errors the same way on every target.

use std::path::{Path, PathBuf};

/// An entry of [`read_dir`] (a file or a folder: ask [`is_file`]).
pub struct DirEntry {
    pub path: PathBuf,
    pub name: String,
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::{DirEntry, Path};

    pub fn remove_file(p: &Path) -> bool {
        std::fs::remove_file(p).is_ok()
    }
    /// Something (a file, folder or link) has this name.
    pub fn exists(p: &Path) -> bool {
        std::fs::symlink_metadata(p).is_ok()
    }
    /// Both names are the one file (a change of letter case on Windows).
    pub fn same_file(a: &Path, b: &Path) -> bool {
        matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
    }
    pub fn rename(a: &Path, b: &Path) -> bool {
        std::fs::rename(a, b).is_ok()
    }
    pub fn create_dir(p: &Path) -> bool {
        std::fs::create_dir(p).is_ok()
    }
    pub fn remove_dir(p: &Path) -> bool {
        std::fs::remove_dir(p).is_ok()
    }
    pub fn set_current_dir(p: &Path) -> bool {
        std::env::set_current_dir(p).is_ok()
    }
    /// The current folder as the system's bytes.
    pub fn current_dir() -> Vec<u8> {
        std::env::current_dir().map(|p| crate::osstr::bytes_of(p.as_os_str())).unwrap_or_default()
    }
    pub fn is_file(p: &Path) -> bool {
        match kind(p) {
            Some(k) => k == Kind::File,
            None => p.is_file(),
        }
    }
    pub fn is_dir(p: &Path) -> bool {
        match kind(p) {
            Some(k) => k == Kind::Dir,
            None => p.is_dir(),
        }
    }

    #[derive(PartialEq)]
    #[cfg_attr(not(windows), allow(dead_code))]
    enum Kind {
        File,
        Dir,
        Missing,
    }

    /// On Windows, what `GetFileAttributesW` says of `p`: `std::fs::metadata`
    /// opens and closes the file for it, many times slower (the compiler asks
    /// `_FILEEXISTS` for every `$INCLUDE` it looks for). `None`: ask `std::fs` (a
    /// link or other reparse point, whose target counts; a long path; an error
    /// other than "not found").
    #[cfg(windows)]
    fn kind(p: &Path) -> Option<Kind> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, GetLastError};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
        };
        let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
        if w.len() >= 248 || w[..w.len() - 1].contains(&0) || is_device_name(p) {
            return None;
        }
        // SAFETY: `w` is a NUL-terminated wide string that lives through the call
        let a = unsafe { GetFileAttributesW(w.as_ptr()) };
        if a == INVALID_FILE_ATTRIBUTES {
            // SAFETY: no other call in between
            let e = unsafe { GetLastError() };
            return (e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND).then_some(Kind::Missing);
        }
        if a & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
        Some(if a & FILE_ATTRIBUTE_DIRECTORY != 0 { Kind::Dir } else { Kind::File })
    }
    /// CON, NUL, COM1, ... (with any extension): devices in every folder, which
    /// `GetFileAttributesW` reports as files and `std::fs` does not.
    #[cfg(windows)]
    fn is_device_name(p: &Path) -> bool {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else { return false };
        let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.len() == 4
                && stem.as_bytes()[3].is_ascii_digit())
    }
    #[cfg(not(windows))]
    fn kind(_: &Path) -> Option<Kind> {
        None
    }
    pub fn read(p: &Path) -> std::io::Result<Vec<u8>> {
        std::fs::read(p)
    }
    pub fn write(p: &Path, data: &[u8]) -> std::io::Result<()> {
        std::fs::write(p, data)
    }
    pub fn read_dir(dir: &Path) -> Vec<DirEntry> {
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        rd.flatten()
            .map(|e| DirEntry { path: e.path(), name: e.file_name().to_string_lossy().into_owned() })
            .collect()
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::{DirEntry, Path};
    use crate::vfs::fs;

    fn b(p: &Path) -> &[u8] {
        p.as_os_str().as_encoded_bytes()
    }
    fn io(e: crate::vfs::Error) -> std::io::Error {
        std::io::Error::other(format!("{e:?}"))
    }

    pub fn remove_file(p: &Path) -> bool {
        fs().remove_file(b(p)).is_ok()
    }
    pub fn exists(p: &Path) -> bool {
        let f = fs();
        f.is_file(b(p)) || f.is_dir(b(p))
    }
    /// Names are compared without letter case, as on Windows.
    pub fn same_file(a: &Path, b_: &Path) -> bool {
        fs().same(b(a), b(b_))
    }
    pub fn rename(a: &Path, b_: &Path) -> bool {
        fs().rename(b(a), b(b_)).is_ok()
    }
    pub fn create_dir(p: &Path) -> bool {
        fs().mkdir(b(p)).is_ok()
    }
    pub fn remove_dir(p: &Path) -> bool {
        fs().rmdir(b(p)).is_ok()
    }
    pub fn set_current_dir(p: &Path) -> bool {
        fs().chdir(b(p)).is_ok()
    }
    pub fn current_dir() -> Vec<u8> {
        fs().cwd().into_bytes()
    }
    pub fn is_file(p: &Path) -> bool {
        fs().is_file(b(p))
    }
    pub fn is_dir(p: &Path) -> bool {
        fs().is_dir(b(p))
    }
    pub fn read(p: &Path) -> std::io::Result<Vec<u8>> {
        fs().read(b(p)).map_err(io)
    }
    pub fn write(p: &Path, data: &[u8]) -> std::io::Result<()> {
        fs().write(b(p), data).map_err(io)
    }
    pub fn read_dir(dir: &Path) -> Vec<DirEntry> {
        let Ok(list) = fs().list(b(dir)) else { return Vec::new() };
        list.into_iter().map(|(name, _)| DirEntry { path: dir.join(&name), name }).collect()
    }
}

pub use imp::*;

// The statements that change a file by its name (KILL, NAME, BSAVE) change it
// outside the file table: bytes a file number of the same file read ahead are
// read again, not served from before the change. (These names shadow the ones
// `imp::*` brings in.)

/// Deletes a file (KILL).
pub fn remove_file(p: &Path) -> bool {
    let ok = imp::remove_file(p);
    crate::gfs::invalidate_read_ahead();
    ok
}

/// Renames a file or folder (NAME).
pub fn rename(a: &Path, b: &Path) -> bool {
    let ok = imp::rename(a, b);
    crate::gfs::invalidate_read_ahead();
    ok
}

/// Replaces or makes a file (BSAVE).
pub fn write(p: &Path, data: &[u8]) -> std::io::Result<()> {
    let r = imp::write(p, data);
    crate::gfs::invalidate_read_ahead();
    r
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{is_dir, is_file};

    #[test]
    fn file_and_folder_tests_agree_with_std() {
        let d = crate::gfs::tests::tmp("hostfs");
        std::fs::write(d.join("f.txt"), b"x").unwrap();
        std::fs::create_dir(d.join("sub")).unwrap();
        for (name, file, dir) in [("f.txt", true, false), ("sub", false, true), ("none", false, false), ("none/x", false, false)] {
            let p = d.join(name);
            assert_eq!((is_file(&p), is_dir(&p)), (file, dir), "{name}");
            assert_eq!((is_file(&p), is_dir(&p)), (p.is_file(), p.is_dir()), "{name}");
        }
        for dev in ["NUL", "con.txt", "COM1"] {
            let p = d.join(dev);
            assert_eq!((is_file(&p), is_dir(&p)), (p.is_file(), p.is_dir()), "{dev}");
        }
    }
}