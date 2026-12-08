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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cache {
    pub checked: String,
    pub installed: String,
    pub newest: String,
    pub update: bool,
    pub url: String,
}

pub fn path(root: &Path) -> PathBuf {
    root.join("target").join("update-check.txt")
}

impl Cache {
    pub fn parse(text: &str) -> Cache {
        let mut c = Cache::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim().to_string();
            match k.trim() {
                "checked" => c.checked = v,
                "installed" => c.installed = v,
                "newest" => c.newest = v,
                "update" => c.update = v == "1",
                "url" => c.url = v,
                _ => {}
            }
        }
        c
    }

    pub fn render(&self) -> String {
        // one line per field, nothing in a value that could start another line
        let one = |s: &str| s.replace(['\r', '\n'], " ");
        format!(
            "checked={}\ninstalled={}\nnewest={}\nupdate={}\nurl={}\n",
            one(&self.checked),
            one(&self.installed),
            one(&self.newest),
            u8::from(self.update),
            one(&self.url)
        )
    }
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
    fn round_trip() {
        let c = Cache { checked: "12345".into(), installed: "2.0.1".into(), newest: "2.1.0".into(), update: true, url: "https://x/y".into() };
        assert_eq!(Cache::parse(&c.render()), c);
        assert!(c.render().starts_with("checked=12345\n"));
    }

    #[test]
    fn unknown_lines_and_a_missing_file_are_harmless() {
        let c = Cache::parse("garbage\nfuture=1\nnewest=2.2.0\n");
        assert_eq!(c.newest, "2.2.0");
        assert!(!c.update);
        assert_eq!(c.checked, "");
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

    #[test]
    fn a_value_cannot_start_another_line() {
        let c = Cache { url: "a\nupdate=1".into(), ..Cache::default() };
        assert!(!Cache::parse(&c.render()).update);
    }
}
