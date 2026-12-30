//! Which files make a package, and the zip `qbit pack` makes of them.
//!
//! A package is: `package.toml`, everything under `bas/`, the module files `[modules]`
//! names, the libraries `[libs]` lists for the one platform the zip is for, and top-level
//! README, LICENSE, COPYING, CHANGELOG and NOTICE files. Anything else in the folder (a
//! Cargo.toml, src/, target/, the libraries of other platforms) stays out.
//!
//! The zip is the same bytes for the same files: entries sorted by path, every time
//! 1980-01-01 00:00, every mode 644, deflate.

use std::collections::BTreeSet;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::manifest::{self, Manifest};
use crate::net::sha256_hex;
use crate::store;

/// Every file under `dir` as `/` paths (prefixed with `prefix`). A link is refused: a
/// package holds plain files only.
pub fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    for e in entries {
        let e = e.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        let name = e.file_name().into_string().map_err(|n| format!("{} has a name that is not UTF-8: {}", dir.display(), n.to_string_lossy()))?;
        let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let ft = e.file_type().map_err(|err| format!("cannot read {}: {err}", e.path().display()))?;
        if ft.is_symlink() {
            return Err(format!("{} is a link; a package holds plain files only", e.path().display()));
        }
        if ft.is_dir() {
            walk(&e.path(), &rel, out)?;
        } else {
            out.push(rel);
        }
    }
    Ok(())
}

fn is_doc(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    ["README", "LICENSE", "LICENCE", "COPYING", "CHANGELOG", "NOTICE"].iter().any(|p| up.starts_with(p))
}

/// The files of the package in `dir` for `platform`, sorted.
pub fn package_files(dir: &Path, m: &Manifest, platform: &str) -> Result<Vec<String>, String> {
    let mut set = BTreeSet::new();
    set.insert(manifest::FILE.to_string());
    for e in std::fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if is_doc(&name) && e.file_type().is_ok_and(|t| t.is_file()) {
            set.insert(name);
        }
    }
    let bas = dir.join("bas");
    if bas.is_dir() {
        let mut files = Vec::new();
        walk(&bas, "bas", &mut files)?;
        set.extend(files);
    }
    set.extend(m.modules.values().cloned());
    set.extend(m.libs_for(platform)?.iter().cloned());
    for rel in &set {
        manifest::check_rel_path(rel)?;
    }
    // Windows and macOS keep one of the two, so qbit install refuses such a zip
    let mut seen = std::collections::HashMap::new();
    for rel in &set {
        if let Some(other) = seen.insert(rel.to_lowercase(), rel) {
            return Err(format!("{other} and {rel} differ in letter case only: rename one file, or write its name in {} as it is on the disk", manifest::FILE));
        }
    }
    Ok(set.into_iter().collect())
}

fn join(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// Copies the package files from `src` into `stage` (an empty folder).
pub fn copy_package(src: &Path, stage: &Path, m: &Manifest, platform: &str) -> Result<(), String> {
    m.check_files(src, platform)?;
    for rel in package_files(src, m, platform)? {
        let from = join(src, &rel);
        let to = join(stage, &rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        std::fs::copy(&from, &to).map_err(|e| format!("cannot copy {}: {e}", from.display()))?;
    }
    Ok(())
}

/// The platform a zip of `m` is for: `any` without native libraries, else the one asked
/// for (this computer's when none).
pub fn zip_platform(m: &Manifest, asked: Option<&str>) -> Result<String, String> {
    if m.libs.is_empty() {
        return match asked {
            None | Some("any") => Ok("any".into()),
            Some(p) => Err(format!("{} has no native libraries, so its one zip is for any platform, not {p}", m.name)),
        };
    }
    let p = asked.map_or_else(crate::platform::current, str::to_string);
    if p == "any" {
        return Err(format!("{} has native libraries; pack it once per platform with --platform (it has {})", m.name, m.libs.keys().cloned().collect::<Vec<_>>().join(", ")));
    }
    m.libs_for(&p)?;
    Ok(p)
}

/// A zip of the package in `dir` for `platform`, the same bytes every time.
pub fn zip_bytes(dir: &Path, m: &Manifest, platform: &str) -> Result<Vec<u8>, String> {
    // without [libs], every platform (`any` too) has no libraries
    m.check_files(dir, platform)?;
    let files = package_files(dir, m, platform)?;
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).last_modified_time(DateTime::default()).unix_permissions(0o644);
    for rel in &files {
        let data = std::fs::read(join(dir, rel)).map_err(|e| format!("cannot read {}: {e}", join(dir, rel).display()))?;
        w.start_file(rel.as_str(), opts).map_err(|e| format!("cannot pack {rel}: {e}"))?;
        w.write_all(&data).map_err(|e| format!("cannot pack {rel}: {e}"))?;
    }
    let bytes = w.finish().map_err(|e| format!("cannot finish the zip: {e}"))?.into_inner();
    // what `unzip` refuses must not get into a zip
    let mut made = zip::ZipArchive::new(Cursor::new(&bytes)).map_err(|e| format!("cannot read the zip back: {e}"))?;
    for (i, rel) in files.iter().enumerate() {
        let f = made.by_index_raw(i).map_err(|e| format!("cannot read the zip back: {e}"))?;
        if f.size() > store::unpack_limit(f.compressed_size()) {
            return Err(format!("{}; qbit install would refuse the package", store::filler(rel)));
        }
    }
    Ok(bytes)
}

#[derive(Debug)]
pub struct Packed {
    pub manifest: Manifest,
    pub platform: String,
    pub file_name: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

/// Checks the package in `dir` and makes its zip for `platform` (see `zip_platform`).
pub fn pack(dir: &Path, platform: Option<&str>) -> Result<Packed, String> {
    let m = Manifest::read(dir)?;
    let platform = zip_platform(&m, platform)?;
    let bytes = zip_bytes(dir, &m, &platform)?;
    let sha256 = sha256_hex(&bytes);
    let file_name = format!("{}-{}-{platform}.zip", m.name, m.version);
    Ok(Packed { manifest: m, platform, file_name, bytes, sha256 })
}

/// Where the zip will be downloaded from: `--url-base` + its name, else a release asset of
/// the GitHub repository package.toml names (tag `v<version>`), else just its name (a
/// download relative to a folder registry).
pub fn download_url(p: &Packed, url_base: Option<&str>) -> String {
    if let Some(base) = url_base {
        return format!("{}/{}", base.trim_end_matches('/'), p.file_name);
    }
    let repo = p.manifest.repository.trim_end_matches('/').trim_end_matches(".git");
    if repo.starts_with("https://github.com/") {
        return format!("{repo}/releases/download/v{}/{}", p.manifest.version, p.file_name);
    }
    p.file_name.clone()
}
