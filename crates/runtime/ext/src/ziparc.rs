//! Zip archives: list, read one entry, extract all, create.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// One archive member.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub compressed_size: u64,
    pub is_dir: bool,
}

fn open(path: &Path) -> Result<ZipArchive<File>, String> {
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    ZipArchive::new(f).map_err(|e| e.to_string())
}

/// Lists the members in archive order.
pub fn list(path: &Path) -> Result<Vec<Entry>, String> {
    let mut z = open(path)?;
    let mut out = Vec::with_capacity(z.len());
    for i in 0..z.len() {
        // raw: the names and sizes of encrypted members are readable without the password
        let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = f.name().map(|n| n.into_owned()).map_err(|e| e.to_string())?;
        out.push(Entry { name, size: f.size(), compressed_size: f.compressed_size(), is_dir: f.is_dir() });
    }
    Ok(out)
}

/// Largest member [`read`] loads into memory (same limit as HTTP bodies).
pub const MAX_ENTRY: u64 = crate::http::MAX_BODY;
/// Largest total [`extract`] writes (guards against decompression bombs).
pub const MAX_EXTRACT: u64 = 8 * MAX_ENTRY;

/// Reads one member into memory.
pub fn read(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let mut z = open(path)?;
    let f = z.by_name(name).map_err(|e| format!("{name}: {e}"))?;
    let size = f.size();
    read_limited(f, size, MAX_ENTRY).map_err(|e| format!("{name}: {e}"))
}

/// Reads `r` to the end, failing once it yields more than `limit` bytes. The
/// declared `size` is untrusted: it only seeds the capacity (at most 1 MiB).
fn read_limited(r: impl Read, size: u64, limit: u64) -> Result<Vec<u8>, String> {
    let mut buf = Vec::with_capacity(size.min(1 << 20) as usize);
    r.take(limit.saturating_add(1)).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() as u64 > limit {
        return Err(format!("member larger than {limit} bytes"));
    }
    Ok(buf)
}

/// Extracts every member below `dest` (created if needed). A member whose name would
/// leave `dest` (`../x`) is rejected, an absolute name is taken as one below `dest`.
/// Returns the number of files written.
pub fn extract(path: &Path, dest: &Path) -> Result<usize, String> {
    extract_limited(path, dest, MAX_EXTRACT)
}

/// [`extract`] writing at most `budget` bytes in total; the member that goes
/// over is removed and an error returned.
fn extract_limited(path: &Path, dest: &Path, budget: u64) -> Result<usize, String> {
    let mut z = open(path)?;
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut left = budget;
    let mut files = 0;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.enclosed_name() else {
            return Err(format!("unsafe member name: {}", f.name().map(|n| n.into_owned()).unwrap_or_default()));
        };
        let target: PathBuf = dest.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // (the file is closed at the end of this block, before it may be removed)
        let n = {
            let mut out = File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
            std::io::copy(&mut f.by_ref().take(left.saturating_add(1)), &mut out).map_err(|e| e.to_string())
        };
        let n = match n {
            Ok(n) => n,
            Err(e) => {
                // what was written of it is not the member
                let _ = fs::remove_file(&target);
                return Err(format!("{}: {e}", f.name().map(|n| n.into_owned()).unwrap_or_default()));
            }
        };
        if n > left {
            let _ = fs::remove_file(&target);
            return Err(format!("archive expands to more than {budget} bytes"));
        }
        left -= n;
        files += 1;
    }
    Ok(files)
}

/// An archive being written.
pub struct Builder {
    w: ZipWriter<File>,
}

fn options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(false)
}

/// The message for a member that cannot be started.
fn start_error(name: &str, e: &ZipError) -> String {
    match e {
        ZipError::InvalidArchive(m) if m.starts_with("Duplicate filename") => format!("{name} is already in the archive"),
        e => e.to_string(),
    }
}

/// The names [`extract`] refuses, or that name nothing, are refused when writing too.
fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.split(['/', '\\']).any(|p| p == "..") {
        return Err(format!("bad member name: \"{name}\""));
    }
    Ok(())
}

impl Builder {
    /// Creates (or truncates) `path`.
    pub fn create(path: &Path) -> Result<Self, String> {
        let f = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Builder { w: ZipWriter::new(f) })
    }

    /// Adds a member with the given bytes. `/` separates folders.
    pub fn add_data(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        check_name(name)?;
        let opts = if data.len() > u32::MAX as usize { options().large_file(true) } else { options() };
        self.w.start_file(name, opts).map_err(|e| start_error(name, &e))?;
        self.w.write_all(data).map_err(|e| e.to_string())
    }

    /// Adds a file from disk under `name`.
    pub fn add_file(&mut self, name: &str, source: &Path) -> Result<(), String> {
        check_name(name)?;
        let data = fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
        self.add_data(name, &data)
    }

    /// Adds an (empty) folder member.
    pub fn add_dir(&mut self, name: &str) -> Result<(), String> {
        check_name(name)?;
        self.w.add_directory(name, options()).map_err(|e| start_error(name, &e))
    }

    /// Writes the central directory and closes the file.
    pub fn finish(self) -> Result<(), String> {
        self.w.finish().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qb_ext_zip_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn create_list_read_extract() {
        let d = tmp("round");
        let src = d.join("src.txt");
        fs::write(&src, b"from disk").unwrap();
        let zp = d.join("a.zip");
        let mut b = Builder::create(&zp).unwrap();
        b.add_data("hello.txt", b"hello hello hello hello").unwrap();
        b.add_dir("sub/").unwrap();
        b.add_file("sub/disk.txt", &src).unwrap();
        b.add_data("empty.bin", b"").unwrap();
        b.finish().unwrap();

        let l = list(&zp).unwrap();
        let names: Vec<&str> = l.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["hello.txt", "sub/", "sub/disk.txt", "empty.bin"]);
        assert_eq!(l[0].size, 23);
        assert!(l[1].is_dir);
        assert_eq!(read(&zp, "sub/disk.txt").unwrap(), b"from disk");
        assert!(read(&zp, "nope").is_err());

        let out = d.join("out");
        assert_eq!(extract(&zp, &out).unwrap(), 3);
        assert_eq!(fs::read(out.join("hello.txt")).unwrap(), b"hello hello hello hello");
        assert_eq!(fs::read(out.join("sub").join("disk.txt")).unwrap(), b"from disk");
        let _ = fs::remove_dir_all(&d);
    }

    /// One encrypted member must not hide the names of the others.
    #[test]
    fn encrypted_members_are_listed() {
        let d = tmp("enc");
        let zp = d.join("a.zip");
        let mut b = Builder::create(&zp).unwrap();
        b.add_data("plain.txt", b"plain").unwrap();
        b.add_data("secret.txt", b"secret").unwrap();
        b.finish().unwrap();
        // sets "encrypted" (bit 0) in both headers of the second member
        let mut z = fs::read(&zp).unwrap();
        for (sig, flags, name) in [(b"PK\x03\x04", 6, 30), (b"PK\x01\x02", 8, 46)] {
            let at = (0..z.len()).find(|&i| z[i..].starts_with(sig) && z[i + name..].starts_with(b"secret.txt")).unwrap();
            z[at + flags] |= 1;
        }
        fs::write(&zp, z).unwrap();
        let l = list(&zp).unwrap();
        assert_eq!(l.iter().map(|e| (e.name.as_str(), e.size)).collect::<Vec<_>>(), [("plain.txt", 5), ("secret.txt", 6)]);
        assert_eq!(read(&zp, "plain.txt").unwrap(), b"plain");
        assert!(read(&zp, "secret.txt").is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn sizes_are_bounded() {
        // the declared size only seeds the capacity (ZIP64 can claim 2^63)
        assert_eq!(read_limited(&b"abc"[..], u64::MAX, 10).unwrap(), b"abc");
        assert_eq!(read_limited(&[7u8; 10][..], 0, 10).unwrap(), [7u8; 10]);
        assert!(read_limited(&[7u8; 11][..], 11, 10).unwrap_err().contains("larger"));

        let d = tmp("bomb");
        let zp = d.join("bomb.zip");
        let mut b = Builder::create(&zp).unwrap();
        b.add_data("a.bin", &[0u8; 600]).unwrap();
        b.add_data("b.bin", &[0u8; 600]).unwrap();
        b.finish().unwrap();
        assert_eq!(MAX_ENTRY, crate::http::MAX_BODY);
        assert_eq!(read(&zp, "a.bin").unwrap().len(), 600);
        assert_eq!(extract_limited(&zp, &d.join("ok"), 1200).unwrap(), 2);
        let err = extract_limited(&zp, &d.join("over"), 1000).unwrap_err();
        assert!(err.contains("more than 1000"), "{err}");
        assert_eq!(fs::read(d.join("over").join("a.bin")).unwrap().len(), 600);
        assert!(!d.join("over").join("b.bin").exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// A member that cannot be read whole leaves no file, and the message names it.
    #[test]
    fn a_damaged_member_is_not_left_behind() {
        let d = tmp("crc");
        let zp = d.join("a.zip");
        let mut w = ZipWriter::new(File::create(&zp).unwrap());
        w.start_file("first.txt", options()).unwrap();
        w.write_all(b"one").unwrap();
        w.start_file("bad.txt", options().compression_method(CompressionMethod::Stored)).unwrap();
        w.write_all(b"AAAAAAAAAAAAAAAA").unwrap();
        w.finish().unwrap();
        let mut z = fs::read(&zp).unwrap();
        let at = z.windows(16).position(|w| w == b"AAAAAAAAAAAAAAAA").unwrap();
        z[at + 3] = b'B';
        fs::write(&zp, z).unwrap();
        let out = d.join("out");
        let e = extract(&zp, &out).unwrap_err();
        assert!(e.contains("bad.txt"), "{e}");
        assert_eq!(fs::read(out.join("first.txt")).unwrap(), b"one");
        assert!(!out.join("bad.txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// Names [`extract`] would refuse, or no tool could use, are refused when writing.
    #[test]
    fn bad_member_names_are_refused() {
        let d = tmp("names");
        let zp = d.join("a.zip");
        let mut b = Builder::create(&zp).unwrap();
        b.add_data("a.txt", b"1").unwrap();
        assert_eq!(b.add_data("a.txt", b"2").unwrap_err(), "a.txt is already in the archive");
        for bad in ["", "../x", "a/../../x", "..\\x", ".."] {
            assert!(b.add_data(bad, b"x").unwrap_err().contains("member name"), "{bad}");
            assert!(b.add_dir(bad).unwrap_err().contains("member name"), "{bad}");
            assert!(b.add_file(bad, &d.join("none")).unwrap_err().contains("member name"), "{bad}");
        }
        b.add_data("..a/b..txt", b"3").unwrap();
        b.finish().unwrap();
        let names: Vec<String> = list(&zp).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["a.txt", "..a/b..txt"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn rejects_path_traversal_and_bad_files() {
        let d = tmp("evil");
        let zp = d.join("evil.zip");
        // written without the check of [`Builder`]
        let hostile = |name: &str| {
            let mut w = ZipWriter::new(File::create(&zp).unwrap());
            w.start_file(name, options()).unwrap();
            w.write_all(b"x").unwrap();
            w.finish().unwrap();
        };
        hostile("../escape.txt");
        assert!(extract(&zp, &d.join("out")).unwrap_err().contains("unsafe"));
        assert!(!d.join("escape.txt").exists());
        // more ways out of the folder: each is refused or stays inside it
        for name in ["a/../../escape.txt", "/escape.txt", "..\\escape.txt", "a\\..\\..\\escape.txt"] {
            hostile(name);
            let _ = extract(&zp, &d.join("out"));
            assert!(!d.join("escape.txt").exists(), "{name} escaped");
        }
        // a link member is written as a plain file holding its target, never as a link
        let mut w = ZipWriter::new(File::create(&zp).unwrap());
        w.add_symlink("link", "../../..", options()).unwrap();
        w.finish().unwrap();
        let out = d.join("links");
        assert_eq!(extract(&zp, &out).unwrap(), 1);
        assert!(!fs::symlink_metadata(out.join("link")).unwrap().file_type().is_symlink());
        assert_eq!(fs::read(out.join("link")).unwrap(), b"../../..");
        fs::write(d.join("not.zip"), b"not a zip").unwrap();
        assert!(list(&d.join("not.zip")).is_err());
        assert!(list(&d.join("missing.zip")).is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
