//! `<install>/target/update-check.txt`: what the last check found. `qb` reads it after a
//! build (no network there) and starts `qb-update --refresh` when it is eight hours old (three checks a day).
//!
//! ```text
//! checked=<stamp>      when, in the clock `qb` gave with --stamp (0 when it gave none)
//! installed=2.0.1      the version this answer was worked out for
//! newest=2.1.0         the newest release; empty when none is known
//! update=1             1 when newest is newer than installed
//! url=https://...      the release page
//! ```
//!
//! The stamp is `qb`'s own: it knows its local date and time, this tool does not, and a
//! day is all the two have to agree on. A file without one counts as old.

use std::path::{Path, PathBuf};

/// The same file qbit keeps for its own update check.
pub use qb_net::cache::Cache;

pub fn path(root: &Path) -> PathBuf {
    root.join("target").join("update-check.txt")
}

pub fn read(root: &Path) -> Option<Cache> {
    std::fs::read_to_string(path(root)).ok().map(|t| Cache::parse(&t))
}

/// Writes through a temporary file, so a `qb` reading at that moment sees the old file
/// or the new one, never half of it.
pub fn write(root: &Path, cache: &Cache) -> std::io::Result<()> {
    let file = path(root);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, cache.render())?;
    std::fs::rename(&tmp, &file).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_harmless() {
        assert!(read(Path::new("this-folder-does-not-exist-qbnex")).is_none());
    }

    #[test]
    fn written_into_target_and_replaced() {
        let dir = std::env::temp_dir().join(format!("qbnex-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut c = Cache { newest: "2.1.0".into(), ..Cache::default() };
        write(&dir, &c).unwrap();
        c.newest = "2.2.0".into();
        write(&dir, &c).unwrap();
        assert_eq!(read(&dir).unwrap().newest, "2.2.0");
        let leftovers = std::fs::read_dir(dir.join("target")).unwrap().count();
        assert_eq!(leftovers, 1, "no temporary file stays");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
