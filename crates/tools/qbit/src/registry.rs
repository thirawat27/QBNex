//! The registry is a plain git repository (by default `thirawat27/qbit-registry` on GitHub,
//! read file by file over raw.githubusercontent.com), or a folder with the same layout:
//!
//! ```text
//! sources/<name>.txt    written by contributors: the package's GitHub repository as
//!                       owner/repo on one line (lines starting with # are comments)
//! index/<name>.json     written by the registry bot (qbit registry refresh) only
//! packages.txt          written by the bot: name<TAB>newest version<TAB>description,
//!                       one line per package, sorted (for qbit search)
//! ```
//!
//! `index/<name>.json` (unknown keys are refused):
//!
//! ```json
//! { "name": "ai",
//!   "description": "Tensors, neural networks, ...",
//!   "license": "MIT",
//!   "homepage": "https://...",
//!   "repository": "https://github.com/thirawat27/qbnex-ai",
//!   "versions": [
//!     { "version": "2.1.0",
//!       "qbnex": ">=2.0.0",
//!       "abi": 1,
//!       "dependencies": { "dataframe": "^2.0" },
//!       "yanked": false,
//!       "files": {
//!         "windows-x64": { "url": "https://github.com/.../ai-2.1.0-windows-x64.zip", "sha256": "...", "size": 123 },
//!         "any": { "url": "...", "sha256": "...", "size": 45 } } } ] }
//! ```
//!
//! `versions` is newest first. `files` has a zip per `<os>-<arch>`, or one `any` zip for a
//! package without native libraries. The zips are not in the registry: a `url` is an https
//! link (a release asset of the package's own repository). A relative `url` is taken from
//! the registry's root (test and mirror folders). Every download is checked against
//! `sha256` and `size`.
//!
//! Files read over the network are kept in `<store>/.cache/registry/` for a few minutes;
//! `--offline` uses that copy whatever its age.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::http::Http;
use crate::manifest::{Manifest, check_name};
use crate::net;
use crate::range::{Range, parse_version, precedence};

pub const DEFAULT_REGISTRY: &str = "https://raw.githubusercontent.com/thirawat27/qbit-registry/main/";
pub const PACKAGES_FILE: &str = "packages.txt";
pub const INDEX_DIR: &str = "index";
pub const SOURCES_DIR: &str = "sources";
/// How long a fetched registry file is used without asking the server again.
const CACHE_TTL: Duration = Duration::from_secs(10 * 60);

// ----- the file format -----

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexFile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub repository: String,
    pub versions: Vec<VersionEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionEntry {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qbnex: Option<String>,
    #[serde(default = "one")]
    pub abi: i64,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
    #[serde(default)]
    pub yanked: bool,
    pub files: BTreeMap<String, FileJson>,
}

fn one() -> i64 {
    1
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileJson {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

impl IndexFile {
    /// Newest version first; entries whose version does not parse go last.
    pub fn sort(&mut self) {
        self.versions.sort_by(|a, b| match (parse_version(&a.version), parse_version(&b.version)) {
            (Ok(x), Ok(y)) => precedence(&y, &x),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            _ => a.version.cmp(&b.version),
        });
    }

    pub fn to_text(&self) -> String {
        let mut t = serde_json::to_string_pretty(self).expect("an index entry always serializes");
        t.push('\n');
        t
    }

    /// The newest version that is not yanked and not a pre-release (else not yanked).
    pub fn latest(&self) -> Option<&VersionEntry> {
        let ok = |v: &&VersionEntry| parse_version(&v.version).is_ok() && !v.yanked;
        self.versions.iter().filter(ok).find(|v| parse_version(&v.version).is_ok_and(|x| x.pre.is_empty())).or_else(|| self.versions.iter().find(ok))
    }
}

/// The `versions` entry for a manifest with one zip.
pub fn version_entry(m: &Manifest, platform: &str, url: &str, sha256: &str, size: u64) -> VersionEntry {
    VersionEntry {
        version: m.version.to_string(),
        qbnex: m.qbnex.as_ref().map(ToString::to_string),
        abi: m.abi,
        dependencies: m.dependencies.iter().map(|(k, v)| (k.clone(), v.to_string())).collect(),
        yanked: false,
        files: [(platform.to_string(), FileJson { url: url.into(), sha256: sha256.into(), size })].into(),
    }
}

// ----- where the registry is -----

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// base URL, ending with `/`
    Url(String),
    Dir(PathBuf),
}

impl Source {
    /// `https://...` (the root of the registry repository's files) or a local folder.
    pub fn parse(text: &str) -> Result<Source, String> {
        let t = text.trim();
        if t.starts_with("https://") {
            let mut u = t.to_string();
            if !u.ends_with('/') {
                u.push('/');
            }
            return Ok(Source::Url(u));
        }
        if t.contains("://") {
            return Err(format!("the registry must be an https:// address or a local folder, not {t}"));
        }
        if t.is_empty() {
            return Err("the registry is empty; give an https:// address or a folder".into());
        }
        Ok(Source::Dir(PathBuf::from(t)))
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Source::Url(u) => f.write_str(u),
            Source::Dir(p) => write!(f, "{}", p.display()),
        }
    }
}

/// Where one package zip is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Https(String),
    Local(PathBuf),
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Location::Https(u) => f.write_str(u),
            Location::Local(p) => write!(f, "{}", p.display()),
        }
    }
}

// ----- what qbit uses -----

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub location: Location,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    pub qbnex: Option<Range>,
    pub abi: i64,
    pub dependencies: BTreeMap<String, Range>,
    pub yanked: bool,
    /// platform (or `any`) -> zip
    pub files: BTreeMap<String, FileEntry>,
}

impl Release {
    /// The zip for `platform`: its own, else the one for every platform.
    pub fn file_for(&self, platform: &str) -> Option<&FileEntry> {
        self.files.get(platform).or_else(|| self.files.get("any"))
    }
}

#[derive(Clone, Debug, Default)]
pub struct PackageInfo {
    pub name: String,
    pub description: String,
    pub license: String,
    pub homepage: String,
    pub repository: String,
    /// newest first
    pub releases: Vec<Release>,
}

impl PackageInfo {
    pub fn release(&self, v: &Version) -> Option<&Release> {
        self.releases.iter().find(|r| precedence(&r.version, v).is_eq())
    }
    /// Newest release that is not yanked and not a pre-release (else the newest not yanked).
    pub fn latest(&self) -> Option<&Release> {
        self.releases.iter().find(|r| !r.yanked && r.version.pre.is_empty()).or_else(|| self.releases.iter().find(|r| !r.yanked))
    }
}

pub use qb_net::is_sha256;

/// The origin of an https URL (`https://host`).
fn origin(url: &str) -> &str {
    let after = &url["https://".len()..];
    after.find('/').map_or(url, |i| &url[.."https://".len() + i])
}

fn locate(url: &str, source: &Source) -> Result<Location, String> {
    if url.starts_with("https://") {
        return Ok(Location::Https(url.to_string()));
    }
    if url.contains("://") || url.is_empty() {
        return Err(format!("the registry lists a download that is not https: {url}"));
    }
    // a relative url stays inside the registry: no `..`, no drive, no `\` (a folder
    // registry joins it onto its folder)
    let checked = |rel: &str| crate::manifest::check_rel_path(rel).map_err(|e| format!("the registry lists a download outside the registry: {e}"));
    match source {
        Source::Url(base) => Ok(Location::Https(match url.strip_prefix('/') {
            Some(rest) => {
                checked(rest)?;
                format!("{}/{rest}", origin(base))
            }
            None => {
                checked(url)?;
                format!("{base}{url}")
            }
        })),
        Source::Dir(dir) => {
            // `/x` is from the registry's root here too
            let rel = url.strip_prefix('/').unwrap_or(url);
            checked(rel)?;
            Ok(Location::Local(rel.split('/').fold(dir.clone(), |p, part| p.join(part))))
        }
    }
}

/// Reads and checks one `index/<name>.json`.
pub fn parse_index_file(text: &str, name: &str) -> Result<IndexFile, String> {
    let where_ = format!("{INDEX_DIR}/{name}.json");
    let f: IndexFile = serde_json::from_str(text).map_err(|e| format!("{where_} is not a valid package entry: {e}"))?;
    if f.name != name {
        return Err(format!("{where_} is for the package {}", f.name));
    }
    // qbit prints these; an escape sequence in them could rewrite the user's terminal
    for (key, value) in [("description", &f.description), ("license", &f.license), ("homepage", &f.homepage), ("repository", &f.repository)] {
        if value.chars().any(char::is_control) {
            return Err(format!("{where_}: {key} has a control character"));
        }
    }
    for v in &f.versions {
        let bad = |what: String| format!("{where_}: {}: {what}", v.version);
        parse_version(&v.version).map_err(bad)?;
        if let Some(q) = &v.qbnex {
            Range::parse(q).map_err(bad)?;
        }
        for (dep, r) in &v.dependencies {
            check_name(dep).map_err(bad)?;
            Range::parse(r).map_err(bad)?;
        }
        if v.files.is_empty() {
            return Err(bad("it lists no files".into()));
        }
        for (plat, file) in &v.files {
            if plat != "any" && !crate::platform::is_known(plat) {
                return Err(bad(format!("\"{plat}\" is not a platform")));
            }
            if !is_sha256(&file.sha256) {
                return Err(bad(format!("{plat} has no valid sha256")));
            }
        }
    }
    Ok(f)
}

/// An index file as a qbit that may be older than the registry bot reads it: fields it does
/// not know are left out, and so are the zips of platforms it does not know (a version
/// with no zip left goes too, and so does one with build metadata). Writers (the
/// bot, pack --index) keep the strict check.
fn for_this_qbit(text: &str, name: &str) -> Result<String, String> {
    use serde_json::Value;
    const TOP: [&str; 6] = ["name", "description", "license", "homepage", "repository", "versions"];
    const VERSION: [&str; 6] = ["version", "qbnex", "abi", "dependencies", "yanked", "files"];
    const FILE: [&str; 3] = ["url", "sha256", "size"];
    let mut v: Value = serde_json::from_str(text).map_err(|e| format!("{INDEX_DIR}/{name}.json is not a valid package entry: {e}"))?;
    if let Some(top) = v.as_object_mut() {
        top.retain(|k, _| TOP.contains(&k.as_str()));
        if let Some(versions) = top.get_mut("versions").and_then(Value::as_array_mut) {
            for ver in versions.iter_mut() {
                let Some(o) = ver.as_object_mut() else { continue };
                o.retain(|k, _| VERSION.contains(&k.as_str()));
                if let Some(files) = o.get_mut("files").and_then(Value::as_object_mut) {
                    files.retain(|plat, _| plat == "any" || crate::platform::is_known(plat));
                    for file in files.values_mut() {
                        if let Some(fo) = file.as_object_mut() {
                            fo.retain(|k, _| FILE.contains(&k.as_str()));
                        }
                    }
                }
            }
            versions.retain(|ver| ver.get("files").and_then(Value::as_object).is_none_or(|f| !f.is_empty()));
            versions.retain(|ver| ver.get("version").and_then(Value::as_str).and_then(|t| parse_version(t).ok()).is_none_or(|x| x.build.is_empty()));
        }
    }
    Ok(v.to_string())
}

pub fn parse_package(text: &str, name: &str, source: &Source) -> Result<PackageInfo, String> {
    let f = parse_index_file(&for_this_qbit(text, name)?, name)?;
    let mut info = PackageInfo { name: f.name, description: f.description, license: f.license, homepage: f.homepage, repository: f.repository, releases: Vec::new() };
    for v in f.versions {
        // checked by parse_index_file
        let version = parse_version(&v.version)?;
        let qbnex = v.qbnex.as_deref().map(Range::parse).transpose()?;
        let dependencies = v.dependencies.iter().map(|(k, r)| Range::parse(r).map(|r| (k.clone(), r))).collect::<Result<_, _>>()?;
        let mut files = BTreeMap::new();
        for (plat, file) in v.files {
            files.insert(plat, FileEntry { location: locate(&file.url, source)?, sha256: file.sha256.to_ascii_lowercase(), size: file.size });
        }
        info.releases.push(Release { version, qbnex, abi: v.abi, dependencies, yanked: v.yanked, files });
    }
    info.releases.sort_by(|a, b| precedence(&b.version, &a.version));
    Ok(info)
}

/// One line of packages.txt: (name, newest version, description).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub version: String,
    pub description: String,
}

pub fn parse_list(text: &str) -> Vec<Listed> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.splitn(3, '\t').map(str::trim);
            let name = parts.next().unwrap_or("").to_string();
            let a = parts.next().unwrap_or("").to_string();
            match parts.next() {
                Some(d) => Listed { name, version: a, description: d.to_string() },
                // two columns: name and description
                None => Listed { name, version: String::new(), description: a },
            }
        })
        .filter(|l| check_name(&l.name).is_ok())
        .collect()
}

pub fn list_text(items: &[Listed]) -> String {
    let mut sorted = items.to_vec();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    // one line per package: tabs and line ends become spaces, other control characters go
    let one = |s: &str| crate::manifest::printable(&s.replace(['\t', '\n', '\r'], " "));
    sorted.iter().map(|l| format!("{}\t{}\t{}\n", l.name, one(&l.version), one(&l.description))).collect()
}

/// The registry as qbit reads it: a file at a time, each read once per run.
pub struct Registry {
    pub source: Source,
    http: Box<dyn Http>,
    cache: Option<PathBuf>,
    offline: bool,
    packages: RefCell<BTreeMap<String, Option<PackageInfo>>>,
    /// Set when a file came from the cache because the network failed.
    pub stale: RefCell<Option<String>>,
    /// Set by `refresh`: saved copies are not used however new they are.
    fresh: std::cell::Cell<bool>,
    /// Whether a file this run read came from a saved copy that was new enough.
    pub from_cache: std::cell::Cell<bool>,
}

impl Registry {
    /// `cache_root` is `<store>/.cache/registry`; a folder registry is never cached.
    pub fn new(source: Source, http: Box<dyn Http>, cache_root: &Path, offline: bool) -> Registry {
        let cache = match &source {
            Source::Url(u) => Some(cache_root.join(&net::sha256_hex(u.as_bytes())[..16])),
            Source::Dir(_) => None,
        };
        Registry {
            source,
            http,
            cache,
            offline,
            packages: RefCell::new(BTreeMap::new()),
            stale: RefCell::new(None),
            fresh: std::cell::Cell::new(false),
            from_cache: std::cell::Cell::new(false),
        }
    }

    /// The text of `rel` (a `/` path in the registry), `None` when it does not exist.
    fn fetch(&self, rel: &str) -> Result<Option<String>, String> {
        let base = match &self.source {
            Source::Dir(dir) => {
                let p = rel.split('/').fold(dir.clone(), |p, part| p.join(part));
                return match std::fs::read_to_string(&p) {
                    Ok(t) => Ok(Some(t)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        if dir.is_dir() {
                            Ok(None)
                        } else {
                            Err(format!("the registry folder {} does not exist", dir.display()))
                        }
                    }
                    Err(e) => Err(format!("cannot read {}: {e}", p.display())),
                };
            }
            Source::Url(base) => base,
        };
        let cached = self.cache.as_ref().map(|c| rel.split('/').fold(c.clone(), |p, part| p.join(part)));
        let age = cached.as_ref().and_then(|c| std::fs::metadata(c).ok()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
        if let Some(c) = &cached
            && (self.offline || (!self.fresh.get() && age.is_some_and(|a| a < CACHE_TTL)))
            && let Ok(t) = std::fs::read_to_string(c)
        {
            self.from_cache.set(true);
            return Ok(Some(t));
        }
        if self.offline {
            return Err(format!("{rel} of the registry is not saved on this computer; run once without --offline"));
        }
        match self.http.text(&format!("{base}{rel}")) {
            Ok(Some(text)) => {
                if let Some(c) = &cached
                    && let Some(parent) = c.parent()
                    && std::fs::create_dir_all(parent).is_ok()
                {
                    let _ = crate::store::write_atomic(c, text.as_bytes());
                }
                Ok(Some(text))
            }
            Ok(None) => {
                if let Some(c) = &cached {
                    let _ = std::fs::remove_file(c);
                }
                Ok(None)
            }
            Err(e) => match cached.as_ref().and_then(|c| std::fs::read_to_string(c).ok()) {
                // no network: an older copy is better than nothing
                Some(t) => {
                    *self.stale.borrow_mut() = Some(e);
                    Ok(Some(t))
                }
                None => Err(format!("cannot read the package registry: {e}")),
            },
        }
    }

    /// Reads the registry again from the network, not from copies saved in the last
    /// minutes: for a release published since. False when there is nothing to read again.
    pub fn refresh(&self) -> bool {
        if self.offline || self.cache.is_none() || !self.from_cache.get() {
            return false;
        }
        self.fresh.set(true);
        self.from_cache.set(false);
        self.packages.borrow_mut().clear();
        true
    }

    /// One package, or `None` when the registry has no such package.
    pub fn package(&self, name: &str) -> Result<Option<PackageInfo>, String> {
        if let Some(p) = self.packages.borrow().get(name) {
            return Ok(p.clone());
        }
        check_name(name)?;
        let info = match self.fetch(&format!("{INDEX_DIR}/{name}.json"))? {
            Some(text) => Some(parse_package(&text, name, &self.source)?),
            None => None,
        };
        self.packages.borrow_mut().insert(name.to_string(), info.clone());
        Ok(info)
    }

    /// packages.txt: every package.
    pub fn list(&self) -> Result<Vec<Listed>, String> {
        let text = self.fetch(PACKAGES_FILE)?.ok_or(format!("the registry {} has no {PACKAGES_FILE}", self.source))?;
        Ok(parse_list(&text))
    }
}

/// The packages.txt line of an index file.
pub fn listed(f: &IndexFile) -> Listed {
    Listed { name: f.name.clone(), version: f.latest().map(|v| v.version.clone()).unwrap_or_default(), description: f.description.clone() }
}

/// packages.txt for every `index/*.json` of a registry folder.
pub fn regenerate_list(registry: &Path) -> Result<String, String> {
    let mut items = Vec::new();
    for (name, path) in index_files(registry)? {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        items.push(listed(&parse_index_file(&text, &name)?));
    }
    Ok(list_text(&items))
}

/// (name, path) of every `index/<name>.json`, sorted.
pub fn index_files(registry: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let dir = registry.join(INDEX_DIR);
    let mut out = Vec::new();
    match std::fs::read_dir(&dir) {
        Ok(entries) => {
            for e in entries.flatten() {
                let file = e.file_name().to_string_lossy().to_string();
                if let Some(name) = file.strip_suffix(".json") {
                    out.push((name.to_string(), e.path()));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot read {}: {e}", dir.display())),
    }
    out.sort();
    Ok(out)
}

/// Merges one packed zip into `<registry>/index/<name>.json` (made when missing) and
/// rewrites packages.txt. For a registry folder kept by hand (a mirror or a test); the
/// public registry's index is written by its bot. Nothing is pushed anywhere.
pub fn add_to_registry(registry: &Path, m: &Manifest, platform: &str, url: &str, sha256: &str, size: u64) -> Result<PathBuf, String> {
    let index_dir = registry.join(INDEX_DIR);
    std::fs::create_dir_all(&index_dir).map_err(|e| format!("cannot create {}: {e}", index_dir.display()))?;
    let path = index_dir.join(format!("{}.json", m.name));
    let mut f = match std::fs::read_to_string(&path) {
        Ok(t) => parse_index_file(&t, &m.name)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => IndexFile { name: m.name.clone(), ..IndexFile::default() },
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    f.description = m.description.clone();
    f.license = m.license.clone();
    f.homepage = m.homepage.clone();
    f.repository = m.repository.clone();
    let fresh = version_entry(m, platform, url, sha256, size);
    match f.versions.iter_mut().find(|v| v.version == fresh.version) {
        Some(existing) => {
            // the same version: keep its other platforms' zips and its yanked flag
            let mut files = std::mem::take(&mut existing.files);
            files.extend(fresh.files.clone());
            let yanked = existing.yanked;
            *existing = VersionEntry { files, yanked, ..fresh };
        }
        None => f.versions.push(fresh),
    }
    f.sort();
    crate::store::write_atomic(&path, f.to_text().as_bytes())?;
    let list = regenerate_list(registry)?;
    crate::store::write_atomic(&registry.join(PACKAGES_FILE), list.as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn sample() -> String {
        format!(
            r#"{{"name":"ai","description":"d","versions":[
            {{"version":"2.0.0","abi":1,"files":{{"any":{{"url":"zips/ai-2.0.0.zip","sha256":"{SHA}","size":3}}}}}},
            {{"version":"2.1.0","qbnex":">=2.0.0","abi":1,"dependencies":{{"dataframe":"^2.0"}},
              "files":{{"windows-x64":{{"url":"https://example.com/a.zip","sha256":"{SHA}","size":3}},
                        "linux-x64":{{"url":"/dl/a.zip","sha256":"{SHA}","size":3}}}}}},
            {{"version":"2.2.0-beta.1","abi":1,"files":{{"any":{{"url":"b.zip","sha256":"{SHA}","size":3}}}}}}]}}"#
        )
    }

    #[test]
    fn reads_a_package_file() {
        let src = Source::parse("https://raw.example.com/o/reg/main").unwrap();
        let ai = parse_package(&sample(), "ai", &src).unwrap();
        assert_eq!(ai.releases[0].version.to_string(), "2.2.0-beta.1", "newest first");
        assert_eq!(ai.latest().unwrap().version.to_string(), "2.1.0", "a beta is not the latest");
        let r = ai.release(&Version::new(2, 0, 0)).unwrap();
        assert_eq!(r.file_for("linux-arm64").unwrap().location, Location::Https("https://raw.example.com/o/reg/main/zips/ai-2.0.0.zip".into()));
        let r = ai.release(&Version::new(2, 1, 0)).unwrap();
        assert_eq!(r.file_for("linux-x64").unwrap().location, Location::Https("https://raw.example.com/dl/a.zip".into()));
        assert!(r.file_for("macos-arm64").is_none());
        assert_eq!(r.dependencies["dataframe"].to_string(), "^2.0");
    }

    /// What a newer registry bot may write: a field this qbit does not know, and a platform
    /// it does not know. The package still installs; only the unknown platform's zips go.
    #[test]
    fn an_index_from_a_newer_bot_still_reads() {
        let text = format!(
            r#"{{"name":"ai","signed":"x","versions":[
            {{"version":"1.0.0","files":{{"linux-riscv64":{{"url":"r.zip","sha256":"{SHA}","size":3}}}}}},
            {{"version":"1.1.0","provenance":"y","files":{{"windows-x64":{{"url":"w.zip","sha256":"{SHA}","size":3,"mirror":"z"}},
                "linux-riscv64":{{"url":"r.zip","sha256":"{SHA}","size":3}}}}}}]}}"#
        );
        let src = Source::parse("https://raw.example.com/o/reg/main").unwrap();
        let ai = parse_package(&text, "ai", &src).unwrap();
        assert_eq!(ai.releases.len(), 1, "a version with only unknown platforms is left out");
        assert_eq!(ai.releases[0].files.keys().collect::<Vec<_>>(), ["windows-x64"]);
        assert!(parse_index_file(&text, "ai").is_err(), "the bot's own check stays strict");
    }

    /// Build metadata does not count when versions are compared: such an entry would stand
    /// in for the listed version it equals, so it is left out and the rest still reads.
    #[test]
    fn a_version_with_build_metadata_is_left_out() {
        let src = Source::Dir(PathBuf::from("reg"));
        let text = sample().replace("2.1.0", "2.0.0+2");
        let ai = parse_package(&text, "ai", &src).unwrap();
        let versions: Vec<String> = ai.releases.iter().map(|r| r.version.to_string()).collect();
        assert_eq!(versions, ["2.2.0-beta.1", "2.0.0"]);
    }

    #[test]
    fn a_folder_registry_resolves_relative_urls_to_files() {
        let src = Source::Dir(PathBuf::from("reg"));
        let ai = parse_package(&sample(), "ai", &src).unwrap();
        let r = ai.release(&Version::new(2, 0, 0)).unwrap();
        assert_eq!(r.files["any"].location, Location::Local(PathBuf::from("reg").join("zips").join("ai-2.0.0.zip")));
    }

    #[test]
    fn bad_entries_are_refused() {
        let src = Source::Url("https://x/".into());
        assert!(parse_package("{", "ai", &src).unwrap_err().contains("not a valid package entry"));
        assert!(parse_index_file(&sample().replace("\"description\"", "\"descr\""), "ai").unwrap_err().contains("unknown field"));
        assert!(parse_package(&sample(), "nn", &src).unwrap_err().contains("for the package ai"));
        assert!(parse_package(&sample().replace(SHA, "abc"), "ai", &src).unwrap_err().contains("sha256"));
        assert!(parse_package(&sample().replace("zips/ai-2.0.0.zip", "http://x/a.zip"), "ai", &src).unwrap_err().contains("not https"));
        assert!(parse_index_file(&sample().replace("linux-x64", "linux-x86"), "ai").unwrap_err().contains("not a platform"));
        for escape in ["../x.zip", "a/../../x.zip", "/../x.zip", "C:/x.zip", "a\\\\x.zip"] {
            let text = sample().replace("zips/ai-2.0.0.zip", escape);
            assert!(parse_package(&text, "ai", &src).unwrap_err().contains("outside the registry"), "{escape}");
            assert!(parse_package(&text, "ai", &Source::Dir(PathBuf::from("reg"))).unwrap_err().contains("outside the registry"), "{escape}");
        }
        assert!(parse_package(&sample().replace("\"d\"", "\"d\\u001b[2J\""), "ai", &src).unwrap_err().contains("control character"));
        assert!(Source::parse("http://x/").is_err());
        assert_eq!(Source::parse("https://x/r").unwrap(), Source::Url("https://x/r/".into()));
    }

    #[test]
    fn the_package_list() {
        let l = parse_list("ai\t2.1.0\tTensors\n# note\n\ndataframe\tTables\nBad Name\t1\tx\n");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], Listed { name: "ai".into(), version: "2.1.0".into(), description: "Tensors".into() });
        assert_eq!(l[1].description, "Tables");
        assert_eq!(list_text(&l), "ai\t2.1.0\tTensors\ndataframe\t\tTables\n");
        let odd = [Listed { name: "x".into(), version: "1".into(), description: "a\u{1b}[31mb\tc".into() }];
        assert_eq!(list_text(&odd), "x\t1\ta[31mb c\n");
    }

    #[test]
    fn a_cached_copy_is_used_offline_and_when_the_network_fails() {
        let dir = std::env::temp_dir().join(format!("qbit-regcache-{}", crate::store::unique()));
        let mut fake = crate::http::Fake::default();
        fake.put("https://reg.example/index/ai.json", sample());
        let src = Source::parse("https://reg.example/").unwrap();
        let online = Registry::new(src.clone(), Box::new(fake), &dir, false);
        assert!(online.package("ai").unwrap().is_some());
        assert!(online.package("nn").unwrap().is_none(), "a 404 is no package");
        let offline = Registry::new(src.clone(), Box::new(crate::http::Fake::default()), &dir, true);
        assert!(offline.package("ai").unwrap().is_some(), "from the cache");
        assert!(offline.package("dataframe").unwrap_err().contains("--offline"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
