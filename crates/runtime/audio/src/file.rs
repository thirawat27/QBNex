//! The files sounds are read from: those of the system, or in a browser, which has none
//! that `std::fs` could open, the files the runner keeps.

use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) type SoundFile = std::fs::File;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open(path: &Path) -> Option<(SoundFile, u64)> {
    let f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    Some((f, len))
}

#[cfg(target_arch = "wasm32")]
pub(crate) type SoundFile = std::io::Cursor<Vec<u8>>;

/// Gives the bytes of one of the runner's files.
#[cfg(target_arch = "wasm32")]
pub type Reader = fn(&Path) -> std::io::Result<Vec<u8>>;

#[cfg(target_arch = "wasm32")]
static READER: std::sync::OnceLock<Reader> = std::sync::OnceLock::new();

/// Sets how files are read; the runner does before the first sound statement.
#[cfg(target_arch = "wasm32")]
pub fn set_reader(read: Reader) {
    let _ = READER.set(read);
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn open(path: &Path) -> Option<(SoundFile, u64)> {
    let bytes = READER.get()?(path).ok()?;
    let len = bytes.len() as u64;
    Some((SoundFile::new(bytes), len))
}
