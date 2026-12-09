//! In-memory file system of the browser build.
//!
//! `wasm32-unknown-unknown` has no file system: every `std::fs` call fails. The
//! browser build keeps the program's files here instead, one tree per run. The
//! page seeds it with the files of the program's bundle ([`put`]) before the
//! program starts, and reads back what the program wrote ([`changed`], [`get`])
//! to keep it between visits.
//!
//! Names behave as on Windows: `\` and `/` both separate folders, a drive
//! (`C:`) is ignored, and letter case is kept but not compared (`DATA.TXT` and
//! `data.txt` are one file). The program starts in the root folder, `/`.
//!
//! The module builds on every target (its tests run natively); only the
//! browser build uses it (`gfs` for file numbers, [`crate::hostfs`] for the
//! statements that take a name).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

/// The bytes of one file, shared by every file number that has it open (a file
/// that is killed while open stays readable through its file numbers, as on
/// Linux and macOS).
#[derive(Debug, Default)]
pub struct FileData {
    pub bytes: Vec<u8>,
    /// Written since [`Fs::changed`] last reported it.
    pub dirty: bool,
}

pub type Data = Arc<Mutex<FileData>>;

/// Locks a file's bytes.
pub fn data(d: &Data) -> MutexGuard<'_, FileData> {
    d.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why an operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No file or folder of that name.
    NotFound,
    /// A folder on the way is missing (or is a file).
    PathNotFound,
    /// The name is a folder where a file is needed.
    IsDir,
    /// The name is a file where a folder is needed.
    NotDir,
    /// The new name is taken.
    Exists,
    /// RMDIR of a folder that still has entries.
    NotEmpty,
    /// The name has a character Windows does not allow, or no name at all.
    BadName,
    /// RMDIR of the current folder or one above it, NAME of a folder into itself.
    Busy,
}

#[derive(Debug)]
enum Kind {
    File(Data),
    Dir,
}

#[derive(Debug)]
struct Entry {
    /// The path as it was created (letter case kept), without a leading `/`.
    path: String,
    kind: Kind,
    /// A folder created since [`Fs::changed`] last reported it.
    dirty: bool,
}

/// One file tree. Keys are the paths in lower case, without a leading `/`; the
/// root folder (key "") is always there and has no entry.
#[derive(Debug)]
pub struct Fs {
    entries: BTreeMap<String, Entry>,
    /// Current folder (letter case kept); "" = the root.
    cwd: String,
    /// Paths that were removed or renamed away since [`Fs::changed`] last
    /// reported (a folder ends with `/`).
    removed: BTreeSet<String>,
}

impl Default for Fs {
    fn default() -> Self {
        Fs::new()
    }
}

fn key_of(path: &str) -> String {
    path.to_lowercase()
}

fn parent_of(key: &str) -> &str {
    key.rfind('/').map_or("", |i| &key[..i])
}

/// `true` when `key` is `dir` or lies under it.
fn within(key: &str, dir: &str) -> bool {
    dir.is_empty() || key == dir || (key.len() > dir.len() && key.starts_with(dir) && key.as_bytes()[dir.len()] == b'/')
}

/// What `path` holds below its first `depth` folders, with the leading `/`; "" when
/// it has no more than `depth` parts.
fn below(path: &str, depth: usize) -> &str {
    match depth.checked_sub(1) {
        None => path,
        Some(n) => path.match_indices('/').nth(n).map_or("", |(i, _)| &path[i..]),
    }
}

impl Fs {
    pub const fn new() -> Fs {
        Fs { entries: BTreeMap::new(), cwd: String::new(), removed: BTreeSet::new() }
    }

    /// A program's name as (path, key) from the root.
    fn resolve(&self, name: &[u8]) -> Result<(String, String), Error> {
        let text = String::from_utf8_lossy(name);
        let mut s: &str = &text;
        // a drive is the one drive there is
        if s.len() >= 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic() {
            s = &s[2..];
        }
        if s.is_empty() {
            return Err(Error::BadName);
        }
        let absolute = s.starts_with(['/', '\\']);
        let mut parts: Vec<String> =
            if absolute || self.cwd.is_empty() { Vec::new() } else { self.cwd.split('/').map(str::to_string).collect() };
        for c in s.split(['/', '\\']) {
            match c {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                _ => {
                    if c.chars().any(|ch| (ch as u32) < 32 || matches!(ch, '*' | '?' | '<' | '>' | '|' | '"' | ':')) {
                        return Err(Error::BadName);
                    }
                    // Windows drops trailing dots and spaces of a name
                    let c = c.trim_end_matches(['.', ' ']);
                    if c.is_empty() {
                        return Err(Error::BadName);
                    }
                    parts.push(c.to_string());
                }
            }
        }
        let path = parts.join("/");
        let key = key_of(&path);
        Ok((path, key))
    }

    fn is_dir_key(&self, key: &str) -> bool {
        key.is_empty() || matches!(self.entries.get(key), Some(Entry { kind: Kind::Dir, .. }))
    }

    /// The folder that is to hold `key` must be there.
    fn parent_ok(&self, key: &str) -> Result<(), Error> {
        if self.is_dir_key(parent_of(key)) { Ok(()) } else { Err(Error::PathNotFound) }
    }

    fn unremove(&mut self, key: &str, dir: bool) {
        self.removed.retain(|r| {
            let is_dir = r.ends_with('/');
            !(is_dir == dir && key_of(r.trim_end_matches('/')) == key)
        });
    }

    fn new_file(&mut self, path: String, key: String, bytes: Vec<u8>, dirty: bool) -> Data {
        self.unremove(&key, false);
        let d = Arc::new(Mutex::new(FileData { bytes, dirty }));
        self.entries.insert(key, Entry { path, kind: Kind::File(d.clone()), dirty: false });
        d
    }

    /// OPEN: the file's bytes. `create`: a missing file is made; `truncate`: an
    /// existing one is emptied.
    pub fn open(&mut self, name: &[u8], create: bool, truncate: bool) -> Result<Data, Error> {
        let (path, key) = self.resolve(name)?;
        match self.entries.get(&key) {
            Some(Entry { kind: Kind::File(d), .. }) => {
                if truncate {
                    let mut f = data(d);
                    if !f.bytes.is_empty() {
                        f.bytes.clear();
                        f.dirty = true;
                    }
                }
                Ok(d.clone())
            }
            Some(Entry { kind: Kind::Dir, .. }) => Err(Error::IsDir),
            None if key.is_empty() => Err(Error::IsDir),
            None => {
                self.parent_ok(&key)?;
                if !create {
                    return Err(Error::NotFound);
                }
                Ok(self.new_file(path, key, Vec::new(), true))
            }
        }
    }

    /// The whole file (BLOAD, _LOADIMAGE, ...).
    pub fn read(&self, name: &[u8]) -> Result<Vec<u8>, Error> {
        let (_, key) = self.resolve(name)?;
        match self.entries.get(&key) {
            Some(Entry { kind: Kind::File(d), .. }) => Ok(data(d).bytes.clone()),
            Some(_) => Err(Error::IsDir),
            None if key.is_empty() => Err(Error::IsDir),
            None => self.parent_ok(&key).and(Err(Error::NotFound)),
        }
    }

    /// Replaces or makes a file (BSAVE).
    pub fn write(&mut self, name: &[u8], bytes: &[u8]) -> Result<(), Error> {
        let d = self.open(name, true, true)?;
        let mut f = data(&d);
        f.bytes = bytes.to_vec();
        f.dirty = true;
        Ok(())
    }

    /// KILL of one file.
    pub fn remove_file(&mut self, name: &[u8]) -> Result<(), Error> {
        let (_, key) = self.resolve(name)?;
        match self.entries.get(&key) {
            Some(Entry { kind: Kind::File(_), .. }) => {
                let e = self.entries.remove(&key).expect("looked up");
                self.removed.insert(e.path);
                Ok(())
            }
            Some(_) => Err(Error::IsDir),
            None => Err(Error::NotFound),
        }
    }

    /// NAME: a file or a folder (with what is in it) gets a new name.
    pub fn rename(&mut self, from: &[u8], to: &[u8]) -> Result<(), Error> {
        let (_, fkey) = self.resolve(from)?;
        let (tpath, tkey) = self.resolve(to)?;
        if fkey.is_empty() || !self.entries.contains_key(&fkey) {
            return Err(Error::NotFound);
        }
        // the same key is a change of letter case only
        if fkey != tkey {
            if tkey.is_empty() || self.entries.contains_key(&tkey) {
                return Err(Error::Exists);
            }
            self.parent_ok(&tkey)?;
            if within(&tkey, &fkey) {
                return Err(Error::Busy);
            }
        }
        let moved: Vec<String> = self.entries.keys().filter(|k| within(k, &fkey)).cloned().collect();
        // What follows the renamed folder is cut by folder count, not by byte length: an
        // entry may spell the folder differently (KELVIN SIGN for "k" is 3 bytes, its key
        // 1), and cutting at the byte length split a character and panicked.
        let depth = fkey.split('/').count();
        for k in moved {
            let mut e = self.entries.remove(&k).expect("listed");
            let new_path = format!("{tpath}{}", below(&e.path, depth));
            let old = std::mem::replace(&mut e.path, new_path);
            match &e.kind {
                Kind::File(d) => {
                    self.removed.insert(old);
                    data(d).dirty = true;
                }
                Kind::Dir => {
                    self.removed.insert(old + "/");
                    e.dirty = true;
                }
            }
            let nk = key_of(&e.path);
            self.unremove(&nk, matches!(e.kind, Kind::Dir));
            self.entries.insert(nk, e);
        }
        if within(&key_of(&self.cwd), &fkey) {
            let rest = below(&self.cwd, depth).to_string();
            self.cwd = tpath + &rest;
        }
        Ok(())
    }

    /// MKDIR.
    pub fn mkdir(&mut self, name: &[u8]) -> Result<(), Error> {
        let (path, key) = self.resolve(name)?;
        if key.is_empty() || self.entries.contains_key(&key) {
            return Err(Error::Exists);
        }
        self.parent_ok(&key)?;
        self.unremove(&key, true);
        self.entries.insert(key, Entry { path, kind: Kind::Dir, dirty: true });
        Ok(())
    }

    /// RMDIR: only an empty folder that is not the current one (or above it).
    pub fn rmdir(&mut self, name: &[u8]) -> Result<(), Error> {
        let (_, key) = self.resolve(name)?;
        match self.entries.get(&key) {
            Some(Entry { kind: Kind::Dir, .. }) => {}
            Some(_) => return Err(Error::NotDir),
            None if key.is_empty() => return Err(Error::Busy),
            None => return Err(Error::NotFound),
        }
        if self.entries.keys().any(|k| k != &key && within(k, &key)) {
            return Err(Error::NotEmpty);
        }
        if within(&key_of(&self.cwd), &key) {
            return Err(Error::Busy);
        }
        let e = self.entries.remove(&key).expect("looked up");
        self.removed.insert(e.path + "/");
        Ok(())
    }

    /// CHDIR.
    pub fn chdir(&mut self, name: &[u8]) -> Result<(), Error> {
        let (path, key) = self.resolve(name)?;
        if !self.is_dir_key(&key) {
            return Err(if self.entries.contains_key(&key) { Error::NotDir } else { Error::PathNotFound });
        }
        // the folder's own letter case, not the one the program typed
        self.cwd = self.entries.get(&key).map_or(path, |e| e.path.clone());
        Ok(())
    }

    /// `_CWD$`: the current folder, `/` for the root.
    pub fn cwd(&self) -> String {
        format!("/{}", self.cwd)
    }

    /// Both names are one existing entry (they differ in letter case at most).
    pub fn same(&self, a: &[u8], b: &[u8]) -> bool {
        match (self.resolve(a), self.resolve(b)) {
            (Ok((_, a)), Ok((_, b))) => a == b && self.entries.contains_key(&a),
            _ => false,
        }
    }

    pub fn is_file(&self, name: &[u8]) -> bool {
        self.resolve(name).is_ok_and(|(_, k)| matches!(self.entries.get(&k), Some(Entry { kind: Kind::File(_), .. })))
    }

    pub fn is_dir(&self, name: &[u8]) -> bool {
        self.resolve(name).is_ok_and(|(_, k)| self.is_dir_key(&k))
    }

    /// The entries of a folder: (name, is a folder), in name order.
    pub fn list(&self, dir: &[u8]) -> Result<Vec<(String, bool)>, Error> {
        let (_, key) = self.resolve(dir)?;
        if !self.is_dir_key(&key) {
            return Err(if self.entries.contains_key(&key) { Error::NotDir } else { Error::PathNotFound });
        }
        Ok(self
            .entries
            .iter()
            .filter(|(k, _)| !k.is_empty() && parent_of(k) == key && k.as_str() != key)
            .map(|(_, e)| (e.path.rsplit('/').next().unwrap_or("").to_string(), matches!(e.kind, Kind::Dir)))
            .collect())
    }

    /// Bytes in all files (FILES reports what is left of a nominal size).
    pub fn used(&self) -> u64 {
        self.entries
            .values()
            .map(|e| match &e.kind {
                Kind::File(d) => data(d).bytes.len() as u64,
                Kind::Dir => 0,
            })
            .sum()
    }

    // --- the page's side --------------------------------------------------------

    /// Seeds a file (or, for a path that ends with `/`, a folder) at `path`
    /// from the root, with the folders on the way. Seeded files are not
    /// [`changed`](Fs::changed).
    pub fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), Error> {
        let dir = path.ends_with(['/', '\\']);
        let (path, key) = self.resolve(format!("/{path}").as_bytes())?;
        if key.is_empty() {
            return if dir { Ok(()) } else { Err(Error::BadName) };
        }
        // the folders on the way (and the folder itself for a folder path)
        let parts: Vec<&str> = path.split('/').collect();
        let upto = if dir { parts.len() } else { parts.len() - 1 };
        for n in 1..=upto {
            let p = parts[..n].join("/");
            let k = key_of(&p);
            match self.entries.get(&k) {
                Some(Entry { kind: Kind::Dir, .. }) => {}
                Some(_) => return Err(Error::PathNotFound),
                None => {
                    self.unremove(&k, true);
                    self.entries.insert(k, Entry { path: p, kind: Kind::Dir, dirty: false });
                }
            }
        }
        if dir {
            return Ok(());
        }
        match self.entries.get(&key) {
            Some(Entry { kind: Kind::File(d), .. }) => data(d).bytes = bytes.to_vec(),
            Some(_) => return Err(Error::IsDir),
            None => {
                self.new_file(path, key, bytes.to_vec(), false);
            }
        }
        Ok(())
    }

    /// Paths (from the root, no leading `/`; a folder ends with `/`) that were
    /// written, made, renamed or removed since the last call. [`get`](Fs::get)
    /// tells which of them still exist.
    pub fn changed(&mut self) -> Vec<String> {
        let mut out: BTreeSet<String> = std::mem::take(&mut self.removed);
        for e in self.entries.values_mut() {
            match &e.kind {
                Kind::File(d) => {
                    let mut f = data(d);
                    if f.dirty {
                        f.dirty = false;
                        out.insert(e.path.clone());
                    }
                }
                Kind::Dir if e.dirty => {
                    e.dirty = false;
                    out.insert(format!("{}/", e.path));
                }
                Kind::Dir => {}
            }
        }
        out.into_iter().collect()
    }

    /// A file's bytes; a folder (path ending with `/`) as no bytes; `None` when
    /// it is not there.
    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        let want_dir = path.ends_with('/');
        let (_, key) = self.resolve(format!("/{path}").as_bytes()).ok()?;
        match self.entries.get(&key) {
            Some(Entry { kind: Kind::File(d), .. }) if !want_dir => Some(data(d).bytes.clone()),
            Some(Entry { kind: Kind::Dir, .. }) if want_dir => Some(Vec::new()),
            None if key.is_empty() && want_dir => Some(Vec::new()),
            _ => None,
        }
    }
}

static FS: Mutex<Fs> = Mutex::new(Fs::new());

/// The file tree of this run.
pub fn fs() -> MutexGuard<'static, Fs> {
    FS.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> Fs {
        let mut fs = Fs::new();
        fs.put("DATA/Level1.dat", b"L1").unwrap();
        fs.put("readme.txt", b"hi").unwrap();
        fs
    }

    #[test]
    fn rename_keeps_children_spelled_with_other_byte_lengths() {
        let mut fs = Fs::new();
        fs.mkdir(b"k").unwrap();
        // KELVIN SIGN lowers to "k": the same folder, three bytes instead of one
        fs.open("\u{212A}\\x.txt".as_bytes(), true, false).unwrap();
        fs.chdir("\u{212A}".as_bytes()).unwrap();
        fs.rename(b"\\k", b"\\z").unwrap();
        assert!(fs.read(b"\\z\\x.txt").is_ok());
        assert_eq!(fs.cwd(), "/z");
    }

    #[test]
    fn seeded_files_are_found_without_case_and_are_not_changed() {
        let mut fs = seeded();
        assert_eq!(fs.read(b"data\\LEVEL1.DAT").unwrap(), b"L1");
        assert_eq!(fs.read(b"C:/Data/level1.dat").unwrap(), b"L1");
        assert!(fs.is_dir(b"data") && fs.is_file(b"README.TXT") && !fs.is_file(b"data"));
        assert_eq!(fs.changed(), Vec::<String>::new());
        assert_eq!(fs.list(b".").unwrap(), [("DATA".to_string(), true), ("readme.txt".to_string(), false)]);
    }

    #[test]
    fn open_errors_follow_windows() {
        let mut fs = seeded();
        assert_eq!(fs.open(b"nope.txt", false, false).unwrap_err(), Error::NotFound);
        assert_eq!(fs.open(b"nodir\\x.txt", true, false).unwrap_err(), Error::PathNotFound);
        assert_eq!(fs.open(b"readme.txt\\x", true, false).unwrap_err(), Error::PathNotFound);
        assert_eq!(fs.open(b"DATA", true, false).unwrap_err(), Error::IsDir);
        assert_eq!(fs.open(b"a*b", true, false).unwrap_err(), Error::BadName);
        assert_eq!(fs.open(b"", true, false).unwrap_err(), Error::BadName);
        // trailing dots and spaces are dropped, as Windows does
        assert_eq!(data(&fs.open(b"readme.txt. ", false, false).unwrap()).bytes, b"hi");
    }

    #[test]
    fn writes_are_reported_once() {
        let mut fs = seeded();
        let d = fs.open(b"out.txt", true, true).unwrap();
        data(&d).bytes.extend_from_slice(b"x");
        assert_eq!(fs.changed(), ["out.txt"]);
        assert_eq!(fs.changed(), Vec::<String>::new());
        assert_eq!(fs.get("OUT.TXT").unwrap(), b"x");
        // truncating an empty file is no change; a full one is
        fs.open(b"out.txt", true, true).unwrap();
        assert_eq!(fs.changed(), ["out.txt"]);
        fs.open(b"out.txt", true, true).unwrap();
        assert_eq!(fs.changed(), Vec::<String>::new());
    }

    #[test]
    fn kill_name_mkdir_rmdir_chdir() {
        let mut fs = seeded();
        assert_eq!(fs.remove_file(b"gone"), Err(Error::NotFound));
        assert_eq!(fs.remove_file(b"data"), Err(Error::IsDir));
        fs.remove_file(b"readme.txt").unwrap();
        assert_eq!(fs.get("readme.txt"), None);
        assert_eq!(fs.changed(), ["readme.txt"]);

        assert_eq!(fs.mkdir(b"data"), Err(Error::Exists));
        assert_eq!(fs.mkdir(b"a\\b"), Err(Error::PathNotFound));
        fs.mkdir(b"saves").unwrap();
        assert_eq!(fs.changed(), ["saves/"]);
        assert_eq!(fs.get("saves/"), Some(Vec::new()));

        assert_eq!(fs.rename(b"nope", b"x"), Err(Error::NotFound));
        assert_eq!(fs.rename(b"data", b"saves"), Err(Error::Exists));
        assert_eq!(fs.rename(b"data", b"data\\sub"), Err(Error::Busy));
        fs.rename(b"data", b"saves\\old").unwrap();
        assert_eq!(fs.read(b"saves/old/LEVEL1.DAT").unwrap(), b"L1");
        assert_eq!(fs.changed(), ["DATA/", "DATA/Level1.dat", "saves/old/", "saves/old/Level1.dat"]);

        assert_eq!(fs.rmdir(b"saves"), Err(Error::NotEmpty));
        assert_eq!(fs.chdir(b"nowhere"), Err(Error::PathNotFound));
        fs.chdir(b"SAVES\\OLD").unwrap();
        assert_eq!(fs.cwd(), "/saves/old");
        assert_eq!(fs.read(b"level1.dat").unwrap(), b"L1");
        assert_eq!(fs.read(b"..\\old\\level1.dat").unwrap(), b"L1");
        fs.remove_file(b"level1.dat").unwrap();
        assert_eq!(fs.rmdir(b"."), Err(Error::Busy));
        fs.chdir(b"\\").unwrap();
        fs.rmdir(b"saves/old").unwrap();
        fs.rmdir(b"saves").unwrap();
        assert!(!fs.is_dir(b"saves"));
    }

    #[test]
    fn a_new_file_where_one_was_removed_is_a_change_not_a_removal() {
        let mut fs = seeded();
        fs.remove_file(b"readme.txt").unwrap();
        fs.write(b"README.TXT", b"new").unwrap();
        assert_eq!(fs.changed(), ["README.TXT"]);
    }

    #[test]
    fn a_change_of_case_is_reported() {
        let mut fs = seeded();
        fs.rename(b"readme.txt", b"README.TXT").unwrap();
        // the page keeps files by their name without case: the new spelling replaces the old
        assert_eq!(fs.changed(), ["README.TXT"]);
        assert_eq!(fs.list(b"/").unwrap()[1].0, "README.TXT");
    }

    #[test]
    fn a_folder_path_seeds_an_empty_folder() {
        let mut fs = Fs::new();
        fs.put("a/b/", b"").unwrap();
        assert!(fs.is_dir(b"a\\b"));
        assert_eq!(fs.list(b"a/b").unwrap(), []);
        assert_eq!(fs.changed(), Vec::<String>::new());
    }
}
