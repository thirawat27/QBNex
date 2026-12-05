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
        p.is_file()
    }
    pub fn is_dir(p: &Path) -> bool {
        p.is_dir()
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
