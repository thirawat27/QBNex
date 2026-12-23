//! The registry's bot: `qbit registry check | refresh | verify`, run by the registry
//! repository's GitHub Actions on a local checkout.
//!
//! A contributor adds one file, `sources/<name>.txt`, holding `owner/repo`. The bot reads
//! that repository's GitHub releases and takes the assets named
//! `<name>-<version>-<platform>.zip`, where `<version>` is the release tag without its
//! leading `v` and `<platform>` is `windows-x64`, `linux-arm64`, ... or `any` (one zip for
//! every platform, for a package without native libraries). Each zip is downloaded,
//! hashed and opened: its package.toml must name this package and version, its modules
//! and its platform's libraries must be in it, and the packages it needs must be in the
//! registry. Good zips go into `index/<name>.json`; the index only grows: a listed zip's
//! url and sha256 never change, and an asset that changed afterwards is reported as
//! tampering. A human may set `"yanked": true` on a version; the bot keeps it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use semver::Version;

use crate::gh::{self, Asset};
use crate::http::Http;
use crate::manifest::{Manifest, SUPPORTED_ABI, check_name, package_version};
use crate::platform;
use crate::range::{parse_version, precedence};
use crate::registry::{self, FileJson, INDEX_DIR, IndexFile, PACKAGES_FILE, SOURCES_DIR};
use crate::store;

/// The largest package zip the bot downloads (to a file): the cap every download shares.
const MAX_ZIP: u64 = qb_net::DOWNLOAD_CAP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub items: Vec<(Level, String)>,
}

impl Report {
    pub fn ok(&mut self, s: impl Into<String>) {
        self.items.push((Level::Ok, s.into()));
    }
    pub fn warn(&mut self, s: impl Into<String>) {
        self.items.push((Level::Warn, s.into()));
    }
    pub fn error(&mut self, s: impl Into<String>) {
        self.items.push((Level::Error, s.into()));
    }
    pub fn has_errors(&self) -> bool {
        self.items.iter().any(|(l, _)| *l == Level::Error)
    }
    pub fn errors(&self) -> usize {
        self.items.iter().filter(|(l, _)| *l == Level::Error).count()
    }

    #[cfg(test)]
    fn text(&self) -> String {
        self.items
            .iter()
            .map(|(l, s)| {
                let tag = match l {
                    Level::Ok => "ok     ",
                    Level::Warn => "warning",
                    Level::Error => "error  ",
                };
                format!("{tag} {s}\n")
            })
            .collect()
    }

    /// The report as a pull-request comment. The lines hold what a pull request and the
    /// package's repository chose (names, asset names, a package.toml's text), so every
    /// character Markdown or HTML gives a meaning is escaped: no link, image, mention,
    /// heading or tag can be planted in the bot's comment.
    pub fn markdown(&self, title: &str) -> String {
        let verdict = if self.has_errors() { format!("**{} problem(s) found.**", self.errors()) } else { "**All checks passed.**".to_string() };
        let mut out = format!("### {}\n\n{verdict}\n\n", md_escape(title));
        for (l, s) in &self.items {
            let tag = match l {
                Level::Ok => "ok",
                Level::Warn => "warning",
                Level::Error => "**error**",
            };
            out += &format!("- {tag}: {}\n", md_escape(s));
        }
        out
    }
}

/// `s` as plain text in Markdown: on one line, control characters dropped, and each ASCII
/// punctuation character Markdown or HTML reads (`@` and `:` included, against mentions
/// and autolinks) escaped with a backslash.
pub fn md_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c if c.is_ascii_punctuation() => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

/// `sources/<name>.txt`: the package name (from the file name) and `owner/repo`.
pub fn read_source(path: &Path) -> Result<(String, String), String> {
    let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let name = file.strip_suffix(".txt").ok_or(format!("{} must be named <package>.txt", path.display()))?;
    check_name(name).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let repo = match lines.as_slice() {
        [one] => one.trim_start_matches("https://github.com/").trim_end_matches('/').trim_end_matches(".git").to_string(),
        [] => return Err(format!("{} names no repository (one line: owner/repo)", path.display())),
        _ => return Err(format!("{} must hold one line, owner/repo (comments start with #)", path.display())),
    };
    gh::check_repo(&repo).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((name.to_string(), repo))
}


/// What an asset of a package's release is: `Some(Ok(platform))` for
/// `<name>-<version>-<platform>.zip`, `Some(Err(why))` for a zip of this package that is
/// named wrongly, `None` for an asset that is not one of its zips.
pub fn asset_platform(name: &str, version: &Version, asset: &str) -> Option<Result<String, String>> {
    let rest = asset.strip_prefix(name)?.strip_prefix('-')?;
    if !rest.starts_with(|c: char| c.is_ascii_digit()) || !asset.ends_with(".zip") {
        return None;
    }
    let want = format!("{name}-{version}-");
    let plat = asset.strip_prefix(&want).and_then(|r| r.strip_suffix(".zip"));
    Some(match plat {
        Some(p) if p == "any" || platform::is_known(p) => Ok(p.to_string()),
        _ => Err(format!("the asset {asset} is not named {name}-{version}-<platform>.zip (platform: any, windows-x64, linux-arm64, ...)")),
    })
}

/// A zip that passed every check.
pub struct Checked {
    pub platform: String,
    pub file: FileJson,
    pub manifest: Manifest,
}

fn temp_dir(what: &str) -> Result<PathBuf, String> {
    let d = std::env::temp_dir().join(format!("qbit-{what}-{}", store::unique()));
    std::fs::create_dir_all(&d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    Ok(d)
}

/// Downloads one asset and checks it as a zip of `name` `version` for `plat`.
pub fn validate_asset(http: &dyn Http, name: &str, version: &Version, plat: &str, asset: &Asset) -> Result<Checked, String> {
    if asset.size > MAX_ZIP {
        return Err(format!("it is {} bytes; the most is {MAX_ZIP}", asset.size));
    }
    let work = temp_dir("check")?;
    let result = (|| {
        let zip_path = work.join("package.zip");
        let mut out = std::fs::File::create(&zip_path).map_err(|e| format!("cannot create {}: {e}", zip_path.display()))?;
        let limit = if asset.size > 0 { asset.size } else { MAX_ZIP };
        let (sha, size) = http.download(&asset.url, &mut out, limit, &mut |_| {}).map_err(|e| format!("cannot download it: {e}"))?;
        drop(out);
        if asset.size > 0 && size != asset.size {
            return Err(format!("GitHub gives {} bytes but {size} came", asset.size));
        }
        if let Some(d) = &asset.sha256
            && *d != sha
        {
            return Err(format!("its SHA-256 {sha} is not the digest GitHub gives ({d})"));
        }
        let unz = work.join("unzipped");
        std::fs::create_dir_all(&unz).map_err(|e| e.to_string())?;
        store::unzip(&zip_path, &unz).map_err(|e| e.replace(&zip_path.display().to_string(), &asset.name))?;
        let root = store::package_root(&unz)?;
        let m = Manifest::read(&root).map_err(|e| e.replace(&format!("{}: ", root.display()), ""))?;
        if m.name != name {
            return Err(format!("its package.toml names the package {}, not {name}", m.name));
        }
        if m.version.to_string() != version.to_string() {
            return Err(format!("its package.toml has version {}, but the release is {version}", m.version));
        }
        if m.abi != SUPPORTED_ABI {
            return Err(format!("it is for package abi {}; QBNex packages are abi {SUPPORTED_ABI}", m.abi));
        }
        if plat == "any" && !m.libs.is_empty() {
            return Err("it is an -any zip but package.toml lists native libraries; publish one zip per platform instead".into());
        }
        m.check_files(&root, plat)?;
        Ok(Checked { platform: plat.to_string(), file: FileJson { url: asset.url.clone(), sha256: sha, size }, manifest: m })
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Whether the registry checkout has (or this pull request adds) a package.
fn known_package(registry: &Path, name: &str) -> bool {
    registry.join(INDEX_DIR).join(format!("{name}.json")).is_file() || registry.join(SOURCES_DIR).join(format!("{name}.txt")).is_file()
}

fn read_index(registry: &Path, name: &str) -> Result<Option<IndexFile>, String> {
    let path = registry.join(INDEX_DIR).join(format!("{name}.json"));
    match std::fs::read_to_string(&path) {
        Ok(t) => registry::parse_index_file(&t, name).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// Whether a listed zip still matches its release asset, as far as GitHub's answer tells
/// (its digest, else its size); `deep` downloads it to be sure.
fn tampered(http: &dyn Http, listed: &FileJson, asset: &Asset, deep: bool) -> Option<String> {
    // a listed zip never moves: the same bytes at another address were still re-published
    if asset.url != listed.url {
        return Some(format!("it is now at {}, the index has {}", asset.url, listed.url));
    }
    if let Some(d) = &asset.sha256
        && *d != listed.sha256
    {
        return Some(format!("GitHub's digest is now {d}, the index has {}", listed.sha256));
    }
    if asset.size != 0 && asset.size != listed.size {
        return Some(format!("it is now {} bytes, the index has {}", asset.size, listed.size));
    }
    if deep {
        let mut sink = std::io::sink();
        match http.download(&listed.url, &mut sink, listed.size.max(1).saturating_add(1), &mut |_| {}) {
            Ok((sha, _)) if sha != listed.sha256 => return Some(format!("its SHA-256 is now {sha}, the index has {}", listed.sha256)),
            Ok(_) => {}
            Err(e) => return Some(format!("it cannot be downloaded: {e}")),
        }
    }
    None
}

/// The `owner/repo` an index file's zips come from: its `repository`, else the GitHub
/// repository of its first zip.
fn listed_repo(f: &IndexFile) -> Option<String> {
    let from_url = |u: &str| {
        let rest = u.strip_prefix("https://github.com/")?;
        let mut parts = rest.splitn(3, '/');
        let (owner, repo) = (parts.next()?, parts.next()?);
        (!owner.is_empty() && !repo.is_empty()).then(|| format!("{owner}/{repo}"))
    };
    from_url(&format!("{}/", f.repository.trim_end_matches('/')))
        .or_else(|| f.versions.iter().flat_map(|v| v.files.values()).find_map(|file| from_url(&file.url)))
}

/// The error for a source that names another repository than the one a listed package's
/// zips come from; GitHub repository names ignore case.
fn moved_repo(name: &str, f: Option<&IndexFile>, repo: &str) -> Option<String> {
    let old = listed_repo(f?)?;
    (!old.eq_ignore_ascii_case(repo)).then(|| format!("{name} is listed from the repository {old}; its source cannot move to {repo} (a package keeps its repository)"))
}

/// `qbit registry check <sources/name.txt>`: checks a source a pull request adds or
/// changes, every release zip of it, without changing anything.
pub fn check(source_file: &Path, http: &dyn Http) -> Report {
    let mut r = Report::default();
    let (name, repo) = match read_source(source_file) {
        Ok(x) => x,
        Err(e) => {
            r.error(e);
            return r;
        }
    };
    let registry = source_file.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
    if source_file.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) != Some(SOURCES_DIR) {
        r.error(format!("{} must be in the registry's {SOURCES_DIR}/ folder", source_file.display()));
        return r;
    }
    r.ok(format!("{name}: repository {repo}"));
    let existing = match read_index(&registry, &name) {
        Ok(x) => x,
        Err(e) => {
            r.error(e);
            None
        }
    };
    if let Some(e) = moved_repo(&name, existing.as_ref(), &repo) {
        r.error(e);
        return r;
    }
    let releases = match gh::releases(http, &repo) {
        Ok(x) => x,
        Err(e) => {
            r.error(e);
            return r;
        }
    };
    let mut good = 0;
    for rel in &releases {
        let Some(version) = package_version(&rel.tag).ok() else {
            if rel.assets.iter().any(|a| a.name.starts_with(&format!("{name}-"))) {
                r.warn(format!("the release tag {} is not a package version (use v1.2.3); its assets are skipped", rel.tag));
            }
            continue;
        };
        for asset in &rel.assets {
            let plat = match asset_platform(&name, &version, &asset.name) {
                None => continue,
                Some(Err(e)) => {
                    r.error(e);
                    continue;
                }
                Some(Ok(p)) => p,
            };
            let listed = existing.as_ref().and_then(|f| f.versions.iter().find(|v| v.version == version.to_string())).and_then(|v| v.files.get(&plat));
            if let Some(l) = listed {
                match tampered(http, l, asset, false) {
                    Some(why) => r.error(format!("{} changed after it was listed: {why}", asset.name)),
                    None => r.ok(format!("{} is listed already", asset.name)),
                }
                continue;
            }
            if let Err(e) = check_address(&name, &repo, &version, &plat, asset) {
                r.error(e);
                continue;
            }
            match validate_asset(http, &name, &version, &plat, asset) {
                Ok(c) => {
                    let missing: Vec<&String> = c.manifest.dependencies.keys().filter(|d| !known_package(&registry, d)).collect();
                    if missing.is_empty() {
                        good += 1;
                        r.ok(format!("{} ({} bytes, sha256 {})", asset.name, c.file.size, c.file.sha256));
                    } else {
                        r.error(format!("{} needs {} that the registry does not have; add those first", asset.name, missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
                    }
                }
                Err(e) => r.error(format!("{}: {e}", asset.name)),
            }
        }
    }
    let listed_before = existing.as_ref().is_some_and(|f| !f.versions.is_empty());
    if good == 0 && !listed_before && !r.has_errors() {
        r.error(format!("no release of {repo} has an asset named {name}-<version>-<platform>.zip (tag v<version>; platform any, windows-x64, linux-x64, macos-arm64, ...)"));
    }
    r
}

pub struct Refreshed {
    /// "ai 2.2.0 (linux-x64, windows-x64)" per version added
    pub added: Vec<String>,
    pub report: Report,
}

impl Refreshed {
    /// The bot's commit message: a title line, a blank line, the details.
    pub fn summary(&self) -> String {
        if self.added.is_empty() {
            return "No new package releases\n".to_string();
        }
        let names: Vec<String> = self.added.iter().map(|a| a.split(" (").next().unwrap_or(a).to_string()).collect();
        let mut title = format!("Add {}", names.join(", "));
        if title.len() > 72 {
            title = format!("Add {} package releases", self.added.len());
        }
        let mut out = format!("{title}\n\n");
        for a in &self.added {
            out += &format!("- {a}\n");
        }
        out
    }
}

/// Puts a checked zip into an index file. Returns false (with the reason in `r`) when its
/// version is listed with other details for other platforms.
fn add_checked(f: &mut IndexFile, c: &Checked, r: &mut Report) -> bool {
    let fresh = registry::version_entry(&c.manifest, &c.platform, &c.file.url, &c.file.sha256, c.file.size);
    match f.versions.iter_mut().find(|v| v.version == fresh.version) {
        Some(v) => {
            if v.qbnex != fresh.qbnex || v.abi != fresh.abi || v.dependencies != fresh.dependencies {
                r.error(format!(
                    "{} {} for {}: its package.toml differs (qbnex, abi or dependencies) from the zips of the other platforms; not added",
                    f.name, fresh.version, c.platform
                ));
                return false;
            }
            v.files.insert(c.platform.clone(), c.file.clone());
        }
        None => f.versions.push(fresh),
    }
    let newest = f.versions.iter().filter_map(|v| parse_version(&v.version).ok()).max_by(precedence);
    if newest.is_some_and(|n| precedence(&n, &c.manifest.version).is_eq()) {
        f.description = c.manifest.description.clone();
        f.license = c.manifest.license.clone();
        f.homepage = c.manifest.homepage.clone();
    }
    true
}

/// `qbit registry refresh`: adds the new release zips of every source (or of `only`) to
/// the index, and rewrites packages.txt.
pub fn refresh(registry: &Path, only: Option<&str>, http: &dyn Http, deep: bool) -> Result<Refreshed, String> {
    let mut report = Report::default();
    let mut added = Vec::new();
    let sources = source_files(registry)?;
    if let Some(n) = only
        && !sources.iter().any(|(s, _)| s == n)
    {
        return Err(format!("the registry has no {SOURCES_DIR}/{n}.txt"));
    }
    for (stem, path) in &sources {
        if only.is_some_and(|n| n != stem) {
            continue;
        }
        let (name, repo) = match read_source(path) {
            Ok(x) => x,
            Err(e) => {
                report.error(e);
                continue;
            }
        };
        let mut file = match read_index(registry, &name) {
            Ok(Some(f)) => f,
            Ok(None) => IndexFile { name: name.clone(), ..IndexFile::default() },
            Err(e) => {
                report.error(format!("{e}; {name} is left as it is"));
                continue;
            }
        };
        if let Some(e) = moved_repo(&name, Some(&file), &repo) {
            report.error(format!("{e}; {name} is left as it is"));
            continue;
        }
        let before = file.clone();
        let releases = match gh::releases(http, &repo) {
            Ok(x) => x,
            Err(e) => {
                report.error(e);
                continue;
            }
        };
        let mut new_here: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for rel in &releases {
            let Some(version) = package_version(&rel.tag).ok() else { continue };
            for asset in &rel.assets {
                let plat = match asset_platform(&name, &version, &asset.name) {
                    None => continue,
                    Some(Err(e)) => {
                        report.warn(e);
                        continue;
                    }
                    Some(Ok(p)) => p,
                };
                let listed = file.versions.iter().find(|v| v.version == version.to_string()).and_then(|v| v.files.get(&plat)).cloned();
                if let Some(l) = listed {
                    if let Some(why) = tampered(http, &l, asset, deep) {
                        report.error(format!("TAMPERING: {name} {version} {plat} ({}) changed after it was listed: {why}; the index entry is kept as it was", asset.name));
                    }
                    continue;
                }
                if let Err(e) = check_address(&name, &repo, &version, &plat, asset) {
                    report.error(format!("{e}; not added"));
                    continue;
                }
                match validate_asset(http, &name, &version, &plat, asset) {
                    Ok(c) => {
                        let missing: Vec<&String> = c.manifest.dependencies.keys().filter(|d| !known_package(registry, d)).collect();
                        if !missing.is_empty() {
                            report.error(format!("{}: needs {} that the registry does not have; not added", asset.name, missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
                            continue;
                        }
                        if add_checked(&mut file, &c, &mut report) {
                            report.ok(format!("added {}", asset.name));
                            new_here.entry(version.to_string()).or_default().push(plat);
                        }
                    }
                    Err(e) => report.error(format!("{}: {e}; not added", asset.name)),
                }
            }
        }
        file.repository = format!("https://github.com/{repo}");
        file.sort();
        if file != before && !file.versions.is_empty() {
            let path = registry.join(INDEX_DIR).join(format!("{name}.json"));
            std::fs::create_dir_all(registry.join(INDEX_DIR)).map_err(|e| format!("cannot create {}: {e}", registry.join(INDEX_DIR).display()))?;
            store::write_atomic(&path, file.to_text().as_bytes())?;
        }
        for (v, mut plats) in new_here {
            plats.sort();
            added.push(format!("{name} {v} ({})", plats.join(", ")));
        }
    }
    let list = registry::regenerate_list(registry)?;
    let list_path = registry.join(PACKAGES_FILE);
    if std::fs::read_to_string(&list_path).ok().as_deref() != Some(list.as_str()) {
        store::write_atomic(&list_path, list.as_bytes())?;
    }
    Ok(Refreshed { added, report })
}

/// (name, path) of every `sources/*.txt`, sorted.
fn source_files(registry: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let dir = registry.join(SOURCES_DIR);
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e} (is this a registry checkout?)", dir.display()))?;
    let mut out: Vec<(String, PathBuf)> =
        entries.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".txt")).map(|n| (n.to_string(), e.path()))).collect();
    out.sort();
    Ok(out)
}

/// Whether `url` is the zip `<name>-<version>-<plat>.zip` of a release of `repo` whose tag
/// is that version, the only place refresh takes a zip from. GitHub repository names
/// ignore case.
fn is_release_asset(url: &str, repo: &str, name: &str, version: &str, plat: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else { return false };
    let Some((owner_repo, rest)) = rest.split_at_checked(repo.len()) else { return false };
    let Some((tag, file)) = rest.strip_prefix("/releases/download/").and_then(|r| r.split_once('/')) else { return false };
    owner_repo.eq_ignore_ascii_case(repo) && file == format!("{name}-{version}-{plat}.zip") && parse_version(tag).is_ok_and(|v| v.to_string() == version)
}

/// Refuses a new zip `verify` would not take at the address GitHub gives for it (the
/// repository was renamed or moved): one such entry would hold back every other package.
fn check_address(name: &str, repo: &str, version: &Version, plat: &str, asset: &Asset) -> Result<(), String> {
    if is_release_asset(&asset.url, repo, name, &version.to_string(), plat) {
        return Ok(());
    }
    Err(format!("{}: its address {} is not in the releases of {repo} (was the repository renamed?)", asset.name, asset.url))
}

/// `qbit registry verify`: the whole registry is well formed; with `deep` (an Http
/// given) every zip is downloaded and its size and SHA-256 compared.
pub fn verify(registry: &Path, deep: Option<&dyn Http>) -> Report {
    let mut r = Report::default();
    let sources = match source_files(registry) {
        Ok(s) => s,
        Err(e) => {
            r.error(e);
            return r;
        }
    };
    let mut repos = BTreeMap::new();
    for (_, path) in &sources {
        match read_source(path) {
            Ok((name, repo)) => {
                repos.insert(name, repo);
            }
            Err(e) => r.error(e),
        }
    }
    let indexes = match registry::index_files(registry) {
        Ok(x) => x,
        Err(e) => {
            r.error(e);
            return r;
        }
    };
    for (name, path) in &indexes {
        if check_name(name).is_err() {
            r.error(format!("{INDEX_DIR}/{name}.json: {name} is not a package name"));
            continue;
        }
        if !sources.iter().any(|(s, _)| s == name) {
            r.error(format!("{INDEX_DIR}/{name}.json has no {SOURCES_DIR}/{name}.txt"));
        }
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                r.error(format!("cannot read {}: {e}", path.display()));
                continue;
            }
        };
        let f = match registry::parse_index_file(&text, name) {
            Ok(f) => f,
            Err(e) => {
                r.error(e);
                continue;
            }
        };
        let mut sorted = f.clone();
        sorted.sort();
        if sorted.versions != f.versions {
            r.error(format!("{INDEX_DIR}/{name}.json: versions must be listed newest first"));
        }
        let mut seen = std::collections::HashSet::new();
        for v in &f.versions {
            let pv = parse_version(&v.version).map(|x| x.to_string()).unwrap_or_default();
            if pv != v.version {
                r.error(format!("{INDEX_DIR}/{name}.json: write the version {} as {pv}", v.version));
            }
            if !seen.insert(pv.clone()) {
                r.error(format!("{INDEX_DIR}/{name}.json: {pv} is listed twice"));
            }
            for (plat, file) in &v.files {
                if !file.url.starts_with("https://") {
                    r.error(format!("{name} {pv} {plat}: the url is not https: {}", file.url));
                }
                if let Some(repo) = repos.get(name)
                    && !is_release_asset(&file.url, repo, name, &pv, plat)
                {
                    r.error(format!(
                        "{name} {pv} {plat}: the url is not https://github.com/{repo}/releases/download/<tag v{pv}>/{name}-{pv}-{plat}.zip: {}",
                        file.url
                    ));
                }
                if let Some(http) = deep {
                    let mut sink = std::io::sink();
                    match http.download(&file.url, &mut sink, file.size, &mut |_| {}) {
                        Ok((sha, size)) if sha == file.sha256 && size == file.size => r.ok(format!("{name} {pv} {plat} matches")),
                        Ok((sha, size)) => r.error(format!("{name} {pv} {plat}: the download is {size} bytes with SHA-256 {sha}, the index has {} bytes, {}", file.size, file.sha256)),
                        Err(e) => r.error(format!("{name} {pv} {plat}: {e}")),
                    }
                }
            }
        }
    }
    for (name, _) in &sources {
        if !indexes.iter().any(|(n, _)| n == name) {
            r.warn(format!("{SOURCES_DIR}/{name}.txt has no index entry yet (qbit registry refresh adds it)"));
        }
    }
    match registry::regenerate_list(registry) {
        Ok(want) => {
            if std::fs::read_to_string(registry.join(PACKAGES_FILE)).unwrap_or_default() != want {
                r.error(format!("{PACKAGES_FILE} is not what the index gives; run qbit registry refresh"));
            }
        }
        Err(e) => r.error(e),
    }
    if !r.has_errors() {
        r.ok(format!("{} package(s), {} source(s)", indexes.len(), sources.len()));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Fake;
    use std::io::Write;

    /// A package zip in memory.
    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (n, t) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(t.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn manifest(name: &str, version: &str, deps: &str) -> String {
        format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\ndescription = \"{name} things\"\nabi = 1\n[modules]\n{name} = \"bas/{name}.bas\"\n{deps}")
    }

    fn release(tag: &str, assets: &[(&str, &[u8])]) -> String {
        let a: Vec<String> = assets
            .iter()
            .map(|(n, b)| format!(r#"{{"name":"{n}","browser_download_url":"https://github.com/o/r/releases/download/{tag}/{n}","size":{}}}"#, b.len()))
            .collect();
        format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[{}]}}"#, a.join(","))
    }

    /// (asset name, bytes) of one release
    type Assets<'a> = &'a [(&'a str, &'a [u8])];

    fn put_releases(fake: &mut Fake, repo: &str, rels: &[(&str, Assets)]) {
        let list: Vec<String> = rels.iter().map(|(t, a)| release(t, a)).collect();
        fake.put(&format!("https://api.github.com/repos/{repo}/releases?per_page=100"), format!("[{}]", list.join(",")));
        for (tag, assets) in rels {
            for (n, b) in *assets {
                fake.put(&format!("https://github.com/o/r/releases/download/{tag}/{n}"), b.to_vec());
            }
        }
    }

    fn registry_dir() -> PathBuf {
        let d = temp_dir("regtest").unwrap();
        std::fs::create_dir_all(d.join(SOURCES_DIR)).unwrap();
        d
    }

    #[test]
    fn asset_names() {
        let v = Version::new(1, 2, 0);
        assert_eq!(asset_platform("ai", &v, "ai-1.2.0-windows-x64.zip"), Some(Ok("windows-x64".into())));
        assert_eq!(asset_platform("ai", &v, "ai-1.2.0-any.zip"), Some(Ok("any".into())));
        assert!(matches!(asset_platform("ai", &v, "ai-1.1.0-any.zip"), Some(Err(_))));
        assert!(matches!(asset_platform("ai", &v, "ai-1.2.0-windows-x86.zip"), Some(Err(_))));
        assert_eq!(asset_platform("ai", &v, "ai-tools-1.2.0-any.zip"), None, "another package's zip");
        assert_eq!(asset_platform("ai", &v, "SHA256SUMS.txt"), None);
        assert_eq!(parse_version("v1.2.0").ok(), Some(v));
        assert!(parse_version("nightly").is_err());
    }

    #[test]
    fn report_lines_cannot_plant_markdown() {
        let mut r = Report::default();
        r.error("x](https://evil.example) ![i](u) <img src=x> @owner `code` # head\nline2\u{1b}[31m");
        let md = r.markdown("check [t](u)");
        assert!(md.starts_with("### check \\[t\\]\\(u\\)\n"), "{md}");
        let line = md.lines().find(|l| l.starts_with("- **error**: ")).unwrap();
        for raw in ["](", " <img", " @owner", " `code`", "![", " # head"] {
            assert!(!line.contains(raw), "{raw} stays plain text: {line}");
        }
        assert!(line.contains("line2"), "a line end becomes a space: {line}");
        assert!(!md.contains('\u{1b}'), "control characters are dropped");
        assert_eq!(md_escape("a-b_c"), "a\\-b\\_c");
    }

    #[test]
    fn sources() {
        let d = registry_dir();
        let p = d.join(SOURCES_DIR).join("ai.txt");
        std::fs::write(&p, "# the ai package\nhttps://github.com/thirawat27/qbnex-ai.git\n").unwrap();
        assert_eq!(read_source(&p).unwrap(), ("ai".into(), "thirawat27/qbnex-ai".into()));
        std::fs::write(&p, "a/b\nc/d\n").unwrap();
        assert!(read_source(&p).unwrap_err().contains("one line"));
        let bad = d.join(SOURCES_DIR).join("Bad.txt");
        std::fs::write(&bad, "a/b\n").unwrap();
        assert!(read_source(&bad).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn check_accepts_good_zips_and_explains_bad_ones() {
        let d = registry_dir();
        let src = d.join(SOURCES_DIR).join("geo.txt");
        std::fs::write(&src, "o/r\n").unwrap();
        let good = zip_of(&[("package.toml", &manifest("geo", "1.0.0", "")), ("bas/geo.bas", "' geo\n")]);
        let wrong_version = zip_of(&[("package.toml", &manifest("geo", "9.9.9", "")), ("bas/geo.bas", "")]);
        let no_module = zip_of(&[("package.toml", &manifest("geo", "1.1.0", ""))]);
        let slip = zip_of(&[("package.toml", &manifest("geo", "1.2.0", "")), ("bas/geo.bas", ""), ("../evil.txt", "x")]);
        let needs = zip_of(&[("package.toml", &manifest("geo", "1.3.0", "[dependencies]\nmissing = \"^1\"\n")), ("bas/geo.bas", "")]);
        let mut fake = Fake::default();
        put_releases(
            &mut fake,
            "o/r",
            &[
                ("v1.0.0", &[("geo-1.0.0-any.zip", &good), ("geo-1.0.0-lnx.zip", &good)]),
                ("v1.0.1", &[("geo-1.0.1-any.zip", &wrong_version)]),
                ("v1.1.0", &[("geo-1.1.0-any.zip", &no_module)]),
                ("v1.2.0", &[("geo-1.2.0-any.zip", &slip)]),
                ("v1.3.0", &[("geo-1.3.0-any.zip", &needs)]),
            ],
        );
        let r = check(&src, &fake);
        let text = r.text();
        assert!(text.contains("ok      geo-1.0.0-any.zip ("), "{text}");
        assert!(text.contains("geo-1.0.0-lnx.zip is not named"), "{text}");
        assert!(text.contains("version 9.9.9, but the release is 1.0.1"), "{text}");
        assert!(text.contains("module geo: bas/geo.bas is missing"), "{text}");
        assert!(text.contains("leaves the package folder"), "{text}");
        assert!(text.contains("needs missing that the registry does not have"), "{text}");
        assert_eq!(r.errors(), 5, "{text}");
        assert!(r.markdown("geo").contains("**5 problem(s) found.**"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refresh_only_appends_and_reports_tampering() {
        let d = registry_dir();
        std::fs::write(d.join(SOURCES_DIR).join("geo.txt"), "o/r\n").unwrap();
        let v1 = zip_of(&[("package.toml", &manifest("geo", "1.0.0", "")), ("bas/geo.bas", "' one\n")]);
        let mut fake = Fake::default();
        put_releases(&mut fake, "o/r", &[("v1.0.0", &[("geo-1.0.0-any.zip", &v1)])]);
        let out = refresh(&d, None, &fake, false).unwrap();
        assert_eq!(out.added, vec!["geo 1.0.0 (any)".to_string()]);
        assert!(out.summary().starts_with("Add geo 1.0.0\n\n- geo 1.0.0 (any)\n"));
        assert!(!out.report.has_errors(), "{}", out.report.text());
        let idx = std::fs::read_to_string(d.join(INDEX_DIR).join("geo.json")).unwrap();
        assert!(idx.contains("\"repository\": \"https://github.com/o/r\""));
        assert_eq!(std::fs::read_to_string(d.join(PACKAGES_FILE)).unwrap(), "geo\t1.0.0\tgeo things\n");
        assert!(!verify(&d, None).has_errors(), "{}", verify(&d, None).text());

        // a human yanks 1.0.0; a new release comes; the 1.0.0 asset is swapped for other bytes
        let mut f = registry::parse_index_file(&idx, "geo").unwrap();
        f.versions[0].yanked = true;
        std::fs::write(d.join(INDEX_DIR).join("geo.json"), f.to_text()).unwrap();
        let swapped = zip_of(&[("package.toml", &manifest("geo", "1.0.0", "")), ("bas/geo.bas", "' evil, and longer\n")]);
        let v2 = zip_of(&[("package.toml", &manifest("geo", "2.0.0", "")), ("bas/geo.bas", "' two\n")]);
        let mut fake = Fake::default();
        put_releases(&mut fake, "o/r", &[("v2.0.0", &[("geo-2.0.0-any.zip", &v2)]), ("v1.0.0", &[("geo-1.0.0-any.zip", &swapped)])]);
        let out = refresh(&d, Some("geo"), &fake, false).unwrap();
        assert_eq!(out.added, vec!["geo 2.0.0 (any)".to_string()]);
        assert!(out.report.text().contains("TAMPERING: geo 1.0.0 any"), "{}", out.report.text());
        let f = registry::parse_index_file(&std::fs::read_to_string(d.join(INDEX_DIR).join("geo.json")).unwrap(), "geo").unwrap();
        assert_eq!(f.versions.len(), 2);
        assert_eq!(f.versions[0].version, "2.0.0", "newest first");
        assert!(f.versions[1].yanked, "the yanked flag stays");
        assert_eq!(f.versions[1].files["any"].sha256, crate::net::sha256_hex(&v1), "the listed hash never changes");
        assert_eq!(std::fs::read_to_string(d.join(PACKAGES_FILE)).unwrap(), "geo\t2.0.0\tgeo things\n");

        // nothing new: no change, and the summary says so
        let out = refresh(&d, None, &fake, false).unwrap();
        assert!(out.added.is_empty());
        assert_eq!(out.summary(), "No new package releases\n");
        assert!(refresh(&d, Some("nope"), &fake, false).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Lists geo 1.0.0 (any) from o/r, as refresh writes it.
    fn listed_geo(d: &Path) -> Vec<u8> {
        std::fs::write(d.join(SOURCES_DIR).join("geo.txt"), "o/r\n").unwrap();
        let v1 = zip_of(&[("package.toml", &manifest("geo", "1.0.0", "")), ("bas/geo.bas", "' one\n")]);
        let mut fake = Fake::default();
        put_releases(&mut fake, "o/r", &[("v1.0.0", &[("geo-1.0.0-any.zip", &v1)])]);
        let out = refresh(d, None, &fake, false).unwrap();
        assert!(!out.report.has_errors(), "{}", out.report.text());
        v1
    }

    /// The same zip served from another address is a change to a listed file.
    #[test]
    fn a_listed_zip_at_another_address_is_tampering() {
        let d = registry_dir();
        let v1 = listed_geo(&d);
        let mut fake = Fake::default();
        let url = "https://github.com/o/r/releases/download/v1.0.0-moved/geo-1.0.0-any.zip";
        fake.put(
            "https://api.github.com/repos/o/r/releases?per_page=100",
            format!(r#"[{{"tag_name":"v1.0.0","assets":[{{"name":"geo-1.0.0-any.zip","browser_download_url":"{url}","size":{}}}]}}]"#, v1.len()),
        );
        fake.put(url, v1.clone());
        let out = refresh(&d, None, &fake, false).unwrap();
        assert!(out.report.text().contains("TAMPERING: geo 1.0.0 any"), "{}", out.report.text());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A new zip whose address is not the one `verify` takes (GitHub answers for a renamed
    /// repository with its new name) is refused for its package alone: the other packages
    /// are still listed, and the registry stays sound.
    #[test]
    fn a_zip_at_another_address_stops_its_own_package_only() {
        let d = registry_dir();
        std::fs::write(d.join(SOURCES_DIR).join("far.txt"), "o/far\n").unwrap();
        std::fs::write(d.join(SOURCES_DIR).join("geo.txt"), "o/r\n").unwrap();
        let far = zip_of(&[("package.toml", &manifest("far", "1.0.0", "")), ("bas/far.bas", "' far\n")]);
        let geo = zip_of(&[("package.toml", &manifest("geo", "1.0.0", "")), ("bas/geo.bas", "' geo\n")]);
        let mut fake = Fake::default();
        // put_releases gives every zip an address in o/r
        put_releases(&mut fake, "o/far", &[("v1.0.0", &[("far-1.0.0-any.zip", &far)])]);
        put_releases(&mut fake, "o/r", &[("v1.0.0", &[("geo-1.0.0-any.zip", &geo)])]);
        let out = refresh(&d, None, &fake, false).unwrap();
        assert_eq!(out.added, vec!["geo 1.0.0 (any)".to_string()], "{}", out.report.text());
        assert_eq!(out.report.errors(), 1, "{}", out.report.text());
        assert!(out.report.text().contains("far-1.0.0-any.zip: its address https://github.com/o/r/releases/"), "{}", out.report.text());
        assert!(!verify(&d, None).has_errors(), "{}", verify(&d, None).text());

        let r = check(&d.join(SOURCES_DIR).join("far.txt"), &fake);
        assert!(r.has_errors() && r.text().contains("far-1.0.0-any.zip: its address"), "{}", r.text());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `v1.0.0+2` is no package version: it would be a second 1.0.0.
    #[test]
    fn a_tag_with_build_metadata_is_not_listed() {
        let d = registry_dir();
        listed_geo(&d);
        let v2 = zip_of(&[("package.toml", &manifest("geo", "1.0.0+2", "")), ("bas/geo.bas", "' two\n")]);
        let mut fake = Fake::default();
        put_releases(&mut fake, "o/r", &[("v1.0.0+2", &[("geo-1.0.0+2-any.zip", &v2)])]);
        let out = refresh(&d, None, &fake, false).unwrap();
        assert!(out.added.is_empty(), "{}", out.report.text());
        let r = check(&d.join(SOURCES_DIR).join("geo.txt"), &fake);
        assert!(r.text().contains("the release tag v1.0.0+2 is not a package version"), "{}", r.text());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Every listed zip must be a release asset of the repository the source file names.
    #[test]
    fn verify_wants_the_sources_repository() {
        let d = registry_dir();
        listed_geo(&d);
        assert!(!verify(&d, None).has_errors(), "{}", verify(&d, None).text());
        let path = d.join(INDEX_DIR).join("geo.json");
        let text = std::fs::read_to_string(&path).unwrap();
        for evil in ["https://evil.example/geo-1.0.0-any.zip", "https://github.com/x/y/releases/download/v1.0.0/geo-1.0.0-any.zip", "https://github.com/o/r/raw/main/geo-1.0.0-any.zip"] {
            std::fs::write(&path, text.replace("https://github.com/o/r/releases/download/v1.0.0/geo-1.0.0-any.zip", evil)).unwrap();
            let r = verify(&d, None);
            assert!(r.has_errors(), "{evil}: {}", r.text());
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A listed package keeps its repository: a pull request cannot point it elsewhere.
    #[test]
    fn check_refuses_a_new_repository_for_a_listed_package() {
        let d = registry_dir();
        listed_geo(&d);
        std::fs::write(d.join(SOURCES_DIR).join("geo.txt"), "x/y\n").unwrap();
        let mut fake = Fake::default();
        put_releases(&mut fake, "x/y", &[]);
        let r = check(&d.join(SOURCES_DIR).join("geo.txt"), &fake);
        assert!(r.has_errors() && r.text().contains("o/r"), "{}", r.text());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verify_finds_problems() {
        let d = registry_dir();
        std::fs::create_dir_all(d.join(INDEX_DIR)).unwrap();
        let sha = "a".repeat(64);
        let entry = format!(
            r#"{{"name":"geo","versions":[{{"version":"1.0.0","files":{{"any":{{"url":"https://x/geo-1.0.0-any.zip","sha256":"{sha}","size":1}}}}}},
               {{"version":"2.0.0","files":{{"any":{{"url":"http://x/geo-2.0.0-any.zip","sha256":"{sha}","size":1}}}}}}]}}"#
        );
        std::fs::write(d.join(INDEX_DIR).join("geo.json"), entry).unwrap();
        std::fs::write(d.join(SOURCES_DIR).join("other.txt"), "o/r\n").unwrap();
        let text = verify(&d, None).text();
        assert!(text.contains("has no sources/geo.txt"), "{text}");
        assert!(text.contains("newest first"), "{text}");
        assert!(text.contains("not https"), "{text}");
        assert!(text.contains("packages.txt is not what the index gives"), "{text}");
        assert!(text.contains("sources/other.txt has no index entry yet"), "{text}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
