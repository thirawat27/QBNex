//! The store: one folder per user that holds every installed version of every package.
//!
//! ```text
//! <store>/current.txt            name<TAB>version per line: the highest installed version,
//!                                used by a project that has no qbnex.lock
//! <store>/<name>/<version>/      the package: package.toml, bas/, lib/<os>-<arch>/
//!                     index.txt  written by qbit for this computer's platform:
//!                                module<TAB><module, lower case><TAB><path with />
//!                                lib<TAB><path with />
//!                     .qbit      what qbit knows of the copy (its hashes, where it came from)
//! <store>/.qbit.lock             held while a qbit changes the store
//! <store>/.tmp/                  downloads and half-made folders; cleared by the next qbit
//! ```
//!
//! The compiler (written in BASIC) reads current.txt, index.txt and qbnex.lock, so those are
//! plain UTF-8 with LF line ends and no BOM. A package folder appears by one rename, so a
//! failure or Ctrl-C never leaves half a package where the compiler looks.

use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use semver::Version;
use sha2::{Digest, Sha256};

use crate::manifest::{self, Manifest, check_name};
use crate::net::hex;
use crate::pack;
use crate::range::{parse_version, precedence};

pub const CURRENT: &str = "current.txt";
pub const INDEX: &str = "index.txt";
pub const RECORD: &str = ".qbit";
const LOCK: &str = ".qbit.lock";
const TMP: &str = ".tmp";
/// Folders in `.tmp` that hold `<name>/<version>`, an installed version being replaced.
const ASIDE: &str = "old";

/// How long a qbit waits for another one to finish.
const LOCK_WAIT: Duration = Duration::from_secs(10 * 60);

/// Writing a file whole (temporary file and rename), and names no other file uses: the
/// same helpers qb-update uses.
pub use qb_net::file::{unique, write_atomic};

/// What qbit knows of an installed copy (the `.qbit` file in its folder).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// The hash a lock file pins: of the zip for a download or a zip file, of the content
    /// for a folder.
    pub sha256: String,
    /// Hash of the files of the installed folder (see `content_hash`).
    pub content: String,
    /// `registry` or `local`
    pub source: String,
    /// The platform whose libraries were installed.
    pub platform: String,
    /// The names, sizes and change times of the files when `content` was worked out (see
    /// `stamp`): while they are the same, the files are not read again.
    pub stamp: String,
}

impl Record {
    fn to_text(&self) -> String {
        format!("sha256\t{}\ncontent\t{}\nsource\t{}\nplatform\t{}\nstamp\t{}\n", self.sha256, self.content, self.source, self.platform, self.stamp)
    }
    fn parse(text: &str) -> Record {
        let mut r = Record::default();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('\t') {
                let v = v.trim().to_string();
                match k {
                    "sha256" => r.sha256 = v,
                    "content" => r.content = v,
                    "source" => r.source = v,
                    "platform" => r.platform = v,
                    "stamp" => r.stamp = v,
                    _ => {}
                }
            }
        }
        r
    }
}

/// Hash of a package folder: every file (but the two qbit writes) in sorted order, each
/// as its `/` path, a zero byte, its length and its bytes. Same files, same hash, on any
/// system and whatever the file times.
pub fn content_hash(dir: &Path) -> Result<String, String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    for rel in package_files(dir)? {
        let path = dir.join(&rel);
        let fail = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
        let mut f = std::fs::File::open(&path).map_err(fail)?;
        let len = f.metadata().map_err(fail)?.len();
        h.update(rel.as_bytes());
        h.update([0u8]);
        h.update(len.to_le_bytes());
        // read in pieces: a package with large native libraries is not held in memory
        let mut seen = 0u64;
        loop {
            let n = f.read(&mut buf).map_err(fail)?;
            if n == 0 {
                break;
            }
            seen += n as u64;
            h.update(&buf[..n]);
        }
        if seen != len {
            return Err(format!("{} changed while it was read", path.display()));
        }
    }
    Ok(hex(&h.finalize()))
}

/// A file Finder or Explorer writes by itself (`.DS_Store`, `._name`, `Thumbs.db`,
/// `desktop.ini`): not part of a package.
fn os_litter(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name == ".DS_Store" || name.starts_with("._") || name.eq_ignore_ascii_case("Thumbs.db") || name.eq_ignore_ascii_case("desktop.ini")
}

/// The files of a package folder that its hash covers, sorted.
fn package_files(dir: &Path) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    pack::walk(dir, "", &mut files)?;
    // nor the files a file manager leaves in a folder it showed
    files.retain(|f| f != INDEX && f != RECORD && !os_litter(f));
    files.sort();
    Ok(files)
}

/// What the files of a package folder look like from outside: each name, size and change
/// time, hashed. Reading it costs no file's bytes.
///
/// The record holding `content` lives in the same folder, so anyone who can change the
/// files can change the record too: the check guards against changes made by mistake (an
/// edit, a half copy, a tool that rewrote a file), and every such change moves a size or
/// a change time. While the stamp is the same, the files are taken as unchanged; when it
/// differs, they are read and hashed in full.
pub fn stamp(dir: &Path) -> Result<String, String> {
    let mut h = Sha256::new();
    for rel in package_files(dir)? {
        let path = dir.join(&rel);
        let meta = std::fs::metadata(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let changed = meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        h.update(rel.as_bytes());
        h.update([0u8]);
        h.update(meta.len().to_le_bytes());
        h.update(changed.to_le_bytes());
    }
    Ok(hex(&h.finalize()))
}

/// The lines of index.txt for a package on `platform`.
pub fn index_text(m: &Manifest, platform: &str) -> Result<String, String> {
    let mut out = String::new();
    for (module, path) in &m.modules {
        out += &format!("module\t{module}\t{path}\n");
    }
    for lib in m.libs_for(platform)? {
        out += &format!("lib\t{lib}\n");
    }
    Ok(out)
}

/// Held while this qbit changes the store; dropped, it lets the next one in.
///
/// The lock is the system's lock on the open file, not the file being there: the system
/// lets it go when the process ends, however it ends, so a dead qbit never leaves a lock
/// that a live one has to judge and break, and two of them can never both hold it. The
/// file itself stays: deleting it would let a qbit that opened it before the delete
/// lock a file no other qbit can find any more.
pub struct StoreLock {
    _file: std::fs::File,
}

/// The pid written in the lock file by the qbit that holds it, when it can be read (on
/// Windows the locked bytes cannot be).
fn lock_owner(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok().and_then(|t| t.trim().parse::<u32>().ok())
}

pub struct Store {
    pub root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Store {
        Store { root }
    }

    pub fn tmp(&self) -> PathBuf {
        self.root.join(TMP)
    }

    pub fn dir(&self, name: &str, v: &Version) -> PathBuf {
        self.root.join(name).join(v.to_string())
    }

    /// Takes the store's lock, waiting while another qbit holds it. `waiting` is called
    /// once if it has to wait.
    pub fn lock(&self, waiting: &mut dyn FnMut(Option<u32>)) -> Result<StoreLock, String> {
        std::fs::create_dir_all(&self.root).map_err(|e| format!("cannot create the store {}: {e}", self.root.display()))?;
        let path = self.root.join(LOCK);
        // opened without truncating: the pid in it is the holder's until it is locked
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| format!("cannot open the store's lock {}: {e}", path.display()))?;
        let start = std::time::Instant::now();
        let mut told = false;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) => {
                    // a running qbit keeps the lock however long it works: taking it over
                    // would let clean_tmp delete the downloads it is still writing
                    if start.elapsed() > LOCK_WAIT {
                        return Err(format!("another qbit has been changing the store {} for over 10 minutes", self.root.display()));
                    }
                    if !told {
                        waiting(lock_owner(&path));
                        told = true;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(std::fs::TryLockError::Error(e)) => return Err(format!("cannot lock the store {}: {e}", path.display())),
            }
        }
        // who holds it, for the message of a qbit that waits (best effort)
        let _ = file.set_len(0).and_then(|()| file.rewind()).and_then(|()| writeln!(file, "{}", std::process::id())).and_then(|()| file.flush());
        let lock = StoreLock { _file: file };
        self.clean_tmp();
        Ok(lock)
    }

    /// Removes what an interrupted qbit left in `.tmp` (only called with the lock held). A
    /// version that was moved aside and has no copy in place yet goes back first.
    fn clean_tmp(&self) {
        if self.put_back().is_ok() {
            let _ = std::fs::remove_dir_all(self.tmp());
        }
    }

    /// Moves the versions `commit` had moved aside when it was interrupted back.
    fn put_back(&self) -> std::io::Result<()> {
        let folders = |dir: &Path| -> Vec<std::fs::DirEntry> { std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).collect() };
        for aside in folders(&self.tmp()).iter().filter(|e| e.file_name().to_string_lossy().starts_with(ASIDE)) {
            for package in folders(&aside.path()) {
                for version in folders(&package.path()) {
                    let home = self.root.join(package.file_name());
                    let target = home.join(version.file_name());
                    if !target.exists() {
                        std::fs::create_dir_all(&home)?;
                        std::fs::rename(version.path(), &target)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// A new empty folder in `.tmp`.
    pub fn new_tmp(&self, what: &str) -> Result<PathBuf, String> {
        let dir = self.tmp().join(format!("{what}-{}", unique()));
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        Ok(dir)
    }

    /// Every installed package and its versions, lowest first.
    pub fn installed(&self) -> BTreeMap<String, Vec<Version>> {
        let mut out = BTreeMap::new();
        let Ok(names) = std::fs::read_dir(&self.root) else { return out };
        for n in names.flatten() {
            let name = n.file_name().to_string_lossy().to_string();
            if check_name(&name).is_err() || !n.path().is_dir() {
                continue;
            }
            let mut versions = Vec::new();
            if let Ok(vs) = std::fs::read_dir(n.path()) {
                for v in vs.flatten() {
                    let text = v.file_name().to_string_lossy().to_string();
                    if let Ok(ver) = parse_version(&text)
                        && ver.to_string() == text
                        && v.path().join(manifest::FILE).is_file()
                    {
                        versions.push(ver);
                    }
                }
            }
            if !versions.is_empty() {
                versions.sort_by(precedence);
                out.insert(name, versions);
            }
        }
        out
    }

    pub fn is_installed(&self, name: &str, v: &Version) -> bool {
        self.dir(name, v).join(manifest::FILE).is_file()
    }

    pub fn manifest(&self, name: &str, v: &Version) -> Result<Manifest, String> {
        Manifest::read(&self.dir(name, v))
    }

    pub fn record(&self, name: &str, v: &Version) -> Record {
        std::fs::read_to_string(self.dir(name, v).join(RECORD)).map(|t| Record::parse(&t)).unwrap_or_default()
    }

    /// True when the copy in the store can be used on `platform`: a package with native
    /// libraries holds those of the platform it was installed for only, and a store can be
    /// shared (a home folder used from two systems).
    pub fn built_for(&self, m: &Manifest, platform: &str) -> bool {
        let rec = self.record(&m.name, &m.version);
        m.libs.is_empty() || rec.platform.is_empty() || rec.platform == platform
    }

    /// Checks an installed copy against its record: the files are those qbit put there.
    pub fn verify(&self, name: &str, v: &Version) -> Result<Record, String> {
        let dir = self.dir(name, v);
        let rec = self.record(name, v);
        if rec.content.is_empty() {
            return Err(format!("{name} {v} in the store has no record of what was installed"));
        }
        // the same names, sizes and times as when the copy was hashed: not read again
        let unchanged = !rec.stamp.is_empty() && stamp(&dir)? == rec.stamp;
        if !unchanged && content_hash(&dir)? != rec.content {
            return Err(format!("the files of {name} {v} in the store were changed since it was installed"));
        }
        let index = std::fs::read_to_string(dir.join(INDEX)).map_err(|_| format!("{name} {v} in the store has no {INDEX}"))?;
        // no hash covers index.txt, and it is what the compiler reads
        if !rec.platform.is_empty()
            && let Ok(m) = self.manifest(name, v)
            && index != index_text(&m, &rec.platform)?
        {
            return Err(format!("the {INDEX} of {name} {v} in the store was changed since it was installed"));
        }
        Ok(rec)
    }

    /// The text of current.txt for what is installed now.
    pub fn current_text(&self) -> String {
        let mut out = String::new();
        for (name, v) in self.current() {
            out += &format!("{name}\t{v}\n");
        }
        out
    }

    /// The version current.txt names for each package: the highest installed release, a
    /// pre-release only when no release is installed (trying a beta does not make every
    /// program without a lock use it).
    pub fn current(&self) -> BTreeMap<String, Version> {
        self.installed().into_iter().filter_map(|(n, vs)| Self::current_of(&vs).cloned().map(|v| (n, v))).collect()
    }

    /// The one of the installed versions (lowest first) current.txt names.
    pub fn current_of(versions: &[Version]) -> Option<&Version> {
        versions.iter().rev().find(|v| v.pre.is_empty()).or(versions.last())
    }

    /// Rewrites current.txt from the folders that are there.
    pub fn write_current(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.root).map_err(|e| format!("cannot create {}: {e}", self.root.display()))?;
        write_atomic(&self.root.join(CURRENT), self.current_text().as_bytes())
    }

    /// Finishes a package staged in `stage` (its files copied there already): checks it,
    /// writes index.txt and the record, and renames it into place in one step.
    pub fn commit(&self, stage: &Path, m: &Manifest, platform: &str, sha256: Option<&str>, source: &str) -> Result<Record, String> {
        m.check_files(stage, platform)?;
        let content = content_hash(stage)?;
        // the rename into place keeps the files' sizes and times, so the stamp holds there
        let stamp = stamp(stage)?;
        std::fs::write(stage.join(INDEX), index_text(m, platform)?).map_err(|e| format!("cannot write {INDEX}: {e}"))?;
        let rec = Record { sha256: sha256.map_or_else(|| content.clone(), str::to_string), content, source: source.into(), platform: platform.into(), stamp };
        std::fs::write(stage.join(RECORD), rec.to_text()).map_err(|e| format!("cannot write {RECORD}: {e}"))?;
        let target = self.dir(&m.name, &m.version);
        std::fs::create_dir_all(self.root.join(&m.name)).map_err(|e| format!("cannot create {}: {e}", self.root.join(&m.name).display()))?;
        if target.exists() {
            // <name>/<version> in it, for put_back
            let aside = self.new_tmp(ASIDE)?;
            let old = aside.join(&m.name).join(m.version.to_string());
            std::fs::create_dir_all(aside.join(&m.name)).map_err(|e| format!("cannot create {}: {e}", aside.display()))?;
            std::fs::rename(&target, &old).map_err(|e| in_use(&m.name, &m.version, &target, "replace", e))?;
            if let Err(e) = std::fs::rename(stage, &target) {
                let _ = std::fs::rename(&old, &target);
                return Err(format!("cannot put {} {} in place: {e}", m.name, m.version));
            }
            let _ = std::fs::remove_dir_all(&aside);
        } else {
            std::fs::rename(stage, &target).map_err(|e| format!("cannot put {} {} in place: {e}", m.name, m.version))?;
        }
        Ok(rec)
    }

    /// Removes one installed version (moved out of the way first, so it is gone in one step).
    pub fn remove(&self, name: &str, v: &Version) -> Result<(), String> {
        let dir = self.dir(name, v);
        if !dir.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(self.tmp()).map_err(|e| format!("cannot create {}: {e}", self.tmp().display()))?;
        let gone = self.tmp().join(format!("del-{}", unique()));
        std::fs::rename(&dir, &gone).map_err(|e| in_use(name, v, &dir, "remove", e))?;
        let _ = std::fs::remove_dir_all(&gone);
        let parent = self.root.join(name);
        if std::fs::read_dir(&parent).map(|mut d| d.next().is_none()).unwrap_or(false) {
            let _ = std::fs::remove_dir(&parent);
        }
        Ok(())
    }
}

/// The error for a folder that cannot be moved: on Windows that is a library a running
/// program has loaded.
fn in_use(name: &str, v: &Version, dir: &Path, verb: &str, e: std::io::Error) -> String {
    let locked = e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32 | 33));
    if cfg!(windows) && locked {
        format!("cannot {verb} {name} {v}: a running program is using its files ({}); close programs that use {name} and try again", dir.display())
    } else {
        format!("cannot {verb} {name} {v} ({}): {e}", dir.display())
    }
}

/// Deflate packs source text and libraries some 2 to 20 times; a file a hundred times
/// smaller packed is filler. Files up to 1 MiB unpacked are always fine.
const MAX_RATIO: u64 = 100;
const SMALL: u64 = 1 << 20;

/// The most bytes a file of a package zip may unpack to when it takes `packed` there.
pub fn unpack_limit(packed: u64) -> u64 {
    packed.saturating_mul(MAX_RATIO).max(SMALL)
}

/// Why a file over its `unpack_limit` is refused.
pub fn filler(name: &str) -> String {
    format!("{name} unpacks to more than {MAX_RATIO} times its packed size")
}

/// Unpacks a package zip into `dir`, refusing anything that could write outside it:
/// absolute paths, `..`, drive letters, `\`, links, and the same name twice. A zip that
/// unpacks to far more than it holds (a zip bomb) is refused too.
pub fn unzip(zip_path: &Path, dir: &Path) -> Result<(), String> {
    const MAX_FILES: usize = 100_000;
    const MAX_BYTES: u64 = 8 << 30;
    let file = std::fs::File::open(zip_path).map_err(|e| format!("cannot open {}: {e}", zip_path.display()))?;
    let bad = |why: String| format!("{} is not a usable package zip: {why}", zip_path.display());
    let mut archive = zip::ZipArchive::new(file).map_err(|e| bad(e.to_string()))?;
    if archive.len() > MAX_FILES {
        return Err(bad(format!("it has more than {MAX_FILES} entries")));
    }
    let mut seen = std::collections::HashSet::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| bad(e.to_string()))?;
        let raw = f.name().map_err(|e| bad(e.to_string()))?.into_owned();
        if f.is_symlink() {
            return Err(bad(format!("{raw} is a link")));
        }
        let name = raw.trim_end_matches('/');
        if name.is_empty() {
            continue;
        }
        manifest::check_rel_path(name).map_err(|e| bad(e.replace("the path", "the entry")))?;
        if f.enclosed_name().is_none() {
            return Err(bad(format!("the entry {raw} leaves the package folder")));
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(bad(format!("{name} is in it twice")));
        }
        let path = name.split('/').fold(dir.to_path_buf(), |p, part| p.join(part));
        if f.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        // the bytes that come out are counted, not the size the zip claims
        let entry_limit = unpack_limit(f.compressed_size());
        let limit = MAX_BYTES.saturating_sub(total).min(entry_limit);
        let n = std::io::copy(&mut (&mut f).take_bytes(limit + 1), &mut out).map_err(|e| bad(format!("{name}: {e}")))?;
        if n > entry_limit {
            return Err(bad(filler(name)));
        }
        total += n;
        if total > MAX_BYTES {
            return Err(bad("it unpacks to more than 8 GiB".into()));
        }
    }
    Ok(())
}

/// `Read::take` on a borrowed reader, named so the call above reads plainly.
trait TakeBytes: std::io::Read + Sized {
    fn take_bytes(self, n: u64) -> std::io::Take<Self> {
        self.take(n)
    }
}
impl<R: std::io::Read> TakeBytes for R {}

/// The folder in an unpacked zip that holds package.toml: the top, or its one sub-folder
/// (a zip made of the package folder itself).
pub fn package_root(unpacked: &Path) -> Result<PathBuf, String> {
    if unpacked.join(manifest::FILE).is_file() {
        return Ok(unpacked.to_path_buf());
    }
    let entries: Vec<_> = std::fs::read_dir(unpacked).map_err(|e| format!("cannot read {}: {e}", unpacked.display()))?.flatten().collect();
    if let [one] = entries.as_slice()
        && one.path().is_dir()
        && one.path().join(manifest::FILE).is_file()
    {
        return Ok(one.path());
    }
    Err("the zip has no package.toml at its top".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    /// The stamp skips the reading while nothing moved, and a change of size or time
    /// brings the full hash back, which finds the change.
    #[test]
    fn an_unchanged_copy_is_not_read_again_and_a_changed_one_is_caught() {
        let store = temp_store("stamp");
        let m = Manifest::parse("[package]\nname=\"geo\"\nversion=\"1.0.0\"\nabi=1\n[modules]\ngeo=\"bas/geo.bas\"\n").unwrap();
        let stage = store.root.join("stage");
        std::fs::create_dir_all(stage.join("bas")).unwrap();
        std::fs::write(stage.join("bas").join("geo.bas"), "' one\n").unwrap();
        let rec = store.commit(&stage, &m, "linux-x64", None, "local").unwrap();
        assert!(!rec.stamp.is_empty());
        let v = Version::new(1, 0, 0);
        assert_eq!(store.verify("geo", &v).unwrap().content, rec.content);
        let file = store.dir("geo", &v).join("bas").join("geo.bas");
        // the same size, a new time: read again, and the new bytes do not match
        std::fs::write(&file, "' two\n").unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::OpenOptions::new().write(true).open(&file).unwrap().set_modified(later).unwrap();
        assert!(store.verify("geo", &v).unwrap_err().contains("were changed"));
        // a stamp of another copy (a record copied from elsewhere): the full hash decides
        std::fs::write(&file, "' one\n").unwrap();
        assert!(store.verify("geo", &v).is_ok(), "the same bytes again pass on their hash");
        let _ = std::fs::remove_dir_all(&store.root);
    }

    /// qbit was killed between moving the old copy aside and the new one into place.
    #[test]
    fn a_version_moved_aside_comes_back_and_a_replaced_one_does_not() {
        let store = temp_store("aside");
        for (name, text) in [("geo", "old"), ("two", "old")] {
            let dir = store.new_tmp(ASIDE).unwrap().join(name).join("1.0.0");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("a.bas"), text).unwrap();
        }
        let v = Version::new(1, 0, 0);
        std::fs::create_dir_all(store.dir("two", &v)).unwrap();
        std::fs::write(store.dir("two", &v).join("a.bas"), "new").unwrap();
        drop(store.lock(&mut |_| {}).unwrap());
        assert_eq!(std::fs::read_to_string(store.dir("geo", &v).join("a.bas")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(store.dir("two", &v).join("a.bas")).unwrap(), "new");
        assert!(!store.tmp().exists());
        let _ = std::fs::remove_dir_all(&store.root);
    }

    /// index.txt is what the compiler reads, and no hash covers it: it must say what
    /// package.toml says.
    #[test]
    fn a_changed_index_txt_is_caught() {
        let store = temp_store("index");
        let m = Manifest::parse("[package]\nname=\"geo\"\nversion=\"1.0.0\"\nabi=1\n[modules]\ngeo=\"bas/geo.bas\"\n").unwrap();
        let stage = store.root.join("stage");
        std::fs::create_dir_all(stage.join("bas")).unwrap();
        std::fs::write(stage.join("bas").join("geo.bas"), "' one\n").unwrap();
        std::fs::write(stage.join(manifest::FILE), "[package]\nname=\"geo\"\nversion=\"1.0.0\"\nabi=1\n[modules]\ngeo=\"bas/geo.bas\"\n").unwrap();
        store.commit(&stage, &m, "linux-x64", None, "local").unwrap();
        let v = Version::new(1, 0, 0);
        store.verify("geo", &v).unwrap();
        for text in ["", "module\tother\tbas/geo.bas\n"] {
            std::fs::write(store.dir("geo", &v).join(INDEX), text).unwrap();
            assert!(store.verify("geo", &v).unwrap_err().contains(INDEX), "{text:?}");
        }
        let _ = std::fs::remove_dir_all(&store.root);
    }

    #[test]
    fn record_round_trip() {
        let r = Record { sha256: "a".into(), content: "b".into(), source: "local".into(), platform: "linux-x64".into(), stamp: "c".into() };
        assert_eq!(Record::parse(&r.to_text()), r);
    }

    #[test]
    fn index_lines() {
        let m = Manifest::parse(
            "[package]\nname=\"ai\"\nversion=\"1.0.0\"\nabi=1\n[modules]\nTensor=\"bas/tensor.bas\"\nnn=\"bas/nn.bas\"\n[libs]\nlinux-x64=[\"lib/linux-x64/libqb_ai.so\"]\n",
        )
        .unwrap();
        assert_eq!(index_text(&m, "linux-x64").unwrap(), "module\tnn\tbas/nn.bas\nmodule\ttensor\tbas/tensor.bas\nlib\tlib/linux-x64/libqb_ai.so\n");
        assert!(index_text(&m, "windows-x64").is_err());
    }

    fn temp_store(what: &str) -> Store {
        let root = std::env::temp_dir().join(format!("qbit-store-{what}-{}", unique()));
        std::fs::create_dir_all(&root).unwrap();
        Store::new(root)
    }

    /// A lock held by a running qbit is never taken over, however old its file looks, and
    /// the work in `.tmp` of that qbit is left alone.
    #[test]
    fn a_held_lock_is_never_taken_over() {
        let store = temp_store("lock");
        let first = store.lock(&mut |_| {}).unwrap();
        let work = store.new_tmp("dl").unwrap();
        std::fs::write(work.join("part"), b"half a download").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(store.root.join(LOCK)) {
            let _ = f.set_modified(old);
        }
        let root = store.root.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let second = Store::new(root);
            let got = second.lock(&mut |_| {}).map(|_| ());
            let _ = tx.send(got);
        });
        assert!(rx.recv_timeout(Duration::from_millis(1500)).is_err(), "the second qbit must wait while the first holds the lock");
        assert!(work.join("part").is_file(), "the first qbit's work stays");
        drop(first);
        let got = rx.recv_timeout(Duration::from_secs(20)).expect("the lock is free once the first qbit is done");
        assert!(got.is_ok(), "{got:?}");
        waiter.join().unwrap();
        let _ = std::fs::remove_dir_all(&store.root);
    }

    /// The lock file a qbit that died left behind, with a pid no process has, is no lock:
    /// the next qbit gets the store at once. Many qbits that find it at the same moment
    /// never hold the store together.
    #[test]
    fn a_dead_qbits_lock_file_lets_exactly_one_in_at_a_time() {
        let store = temp_store("stale");
        std::fs::write(store.root.join(LOCK), "4294967294\n").unwrap();
        let root = store.root.clone();
        let inside = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let most = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let workers: Vec<_> = (0..6)
            .map(|_| {
                let (root, inside, most) = (root.clone(), inside.clone(), most.clone());
                std::thread::spawn(move || {
                    let lock = Store::new(root).lock(&mut |_| {}).unwrap();
                    let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(30));
                    inside.fetch_sub(1, Ordering::SeqCst);
                    drop(lock);
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1, "two qbits held the store at once");
        // the next one is not kept waiting by a file that is still there
        let t = std::time::Instant::now();
        drop(store.lock(&mut |_| panic!("nobody holds the lock")).unwrap());
        assert!(t.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&store.root);
    }

    fn zip_with(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, data) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    /// A small zip that unpacks to far more than it could hold in real files is refused.
    #[test]
    fn a_zip_bomb_is_refused() {
        let store = temp_store("bomb");
        let zip = store.root.join("bomb.zip");
        zip_with(&zip, &[("package.toml", b"x"), ("big.bin", &vec![0u8; 40 << 20])]);
        let out = store.root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let e = unzip(&zip, &out).unwrap_err();
        assert!(e.contains("unpacks to"), "{e}");
        let _ = std::fs::remove_dir_all(&store.root);
    }

    /// Entries that would write outside the package folder (zip slip), over each other,
    /// or through a link are refused, and nothing lands outside the folder.
    #[test]
    fn unzip_keeps_every_entry_inside_the_folder() {
        let store = temp_store("slip");
        let zip = store.root.join("slip.zip");
        let out = store.root.join("out").join("pkg");
        let fresh = || {
            let _ = std::fs::remove_dir_all(&out);
            std::fs::create_dir_all(&out).unwrap();
        };
        for name in ["../escape.txt", "../../escape.txt", "a/../../escape.txt", "/escape.txt", "C:/escape.txt", "..\\escape.txt", "a\\..\\..\\escape.txt", "./../escape.txt"] {
            fresh();
            zip_with(&zip, &[("package.toml", b"x"), (name, b"evil")]);
            assert!(unzip(&zip, &out).is_err(), "{name} was unpacked");
            assert!(!store.root.join("out").join("escape.txt").exists() && !store.root.join("escape.txt").exists(), "{name} escaped");
        }
        fresh();
        zip_with(&zip, &[("package.toml", b"x"), ("Lib.bas", b"1"), ("lib.bas", b"2")]);
        assert!(unzip(&zip, &out).unwrap_err().contains("twice"));
        fresh();
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        w.add_symlink("lib", "../../..", zip::write::SimpleFileOptions::default()).unwrap();
        w.finish().unwrap();
        assert!(unzip(&zip, &out).unwrap_err().contains("is a link"));
        assert!(!out.join("lib").exists());
        let _ = std::fs::remove_dir_all(&store.root);
    }
}
