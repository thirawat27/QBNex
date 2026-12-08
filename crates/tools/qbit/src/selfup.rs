//! `qbit self update` and `qbit self check`, and the once-a-day notice, after qb-update.
//!
//! qbit's own releases carry, per platform, `qbit-<version>-<os>-<arch>.zip` (the `qbit`
//! or `qbit.exe` program at its top) and one `qbit-<version>-SHA256SUMS.txt` (or the
//! release's `SHA256SUMS.txt`): a zip is installed only when its hash is listed there.
//! The release tag may be `v<version>` or `qbit-v<version>`; the version is read from the
//! asset's name. The repository is `REPO`, or `QBIT_UPDATE_REPO`.
//!
//! The check after a command reads `<store>/.cache/qbit-update.txt` (no network) and
//! starts `qbit self check --refresh` in the background when it is a day old:
//!
//! ```text
//! checked=<seconds since 1970>
//! installed=1.2.0      the version this answer was worked out for
//! newest=1.3.0         the newest release with a qbit for this platform; empty if none
//! update=1             1 when newest is newer than installed
//! url=https://...      its release page
//! ```

use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use semver::Version;

use crate::gh::{self, Asset, Release};
use crate::http::Http;
use crate::range::{parse_version, precedence};

pub const REPO: &str = "thirawat27/QBNex";
/// `qbit self check` exit code when a newer qbit is available (as `qb update --check`).
pub const UPDATE_AVAILABLE: u8 = 10;
const DAY: u64 = 24 * 3600;
const MAX_ZIP: u64 = 256 << 20;

pub fn repo() -> String {
    std::env::var("QBIT_UPDATE_REPO").ok().map(|r| r.trim().to_string()).filter(|r| gh::check_repo(r).is_ok()).unwrap_or_else(|| REPO.to_string())
}

pub fn asset_name(v: &Version, platform: &str) -> String {
    format!("qbit-{v}-{platform}.zip")
}

pub fn sums_name(v: &Version) -> String {
    format!("qbit-{v}-SHA256SUMS.txt")
}

pub fn exe_name() -> &'static str {
    if cfg!(windows) { "qbit.exe" } else { "qbit" }
}

/// A qbit release for this platform.
#[derive(Clone, Debug)]
pub struct Found {
    pub version: Version,
    pub asset: Asset,
    /// `qbit-<v>-SHA256SUMS.txt`, else the release's `SHA256SUMS.txt`
    pub sums: Option<Asset>,
    pub page: String,
}

fn version_of(asset: &str, platform: &str) -> Option<Version> {
    let v = asset.strip_prefix("qbit-")?.strip_suffix(&format!("-{platform}.zip"))?;
    parse_version(v).ok()
}

/// The newest release with a qbit for `platform` (or exactly `wanted`); pre-releases only
/// with `pre` (or when wanted).
pub fn pick(releases: &[Release], platform: &str, pre: bool, wanted: Option<&Version>) -> Option<Found> {
    let mut best: Option<Found> = None;
    for rel in releases {
        for a in &rel.assets {
            let Some(v) = version_of(&a.name, platform) else { continue };
            match wanted {
                Some(w) if !precedence(w, &v).is_eq() => continue,
                None if !pre && (rel.prerelease || !v.pre.is_empty()) => continue,
                _ => {}
            }
            if best.as_ref().is_some_and(|b| precedence(&b.version, &v).is_ge()) {
                continue;
            }
            let sums = rel.asset(&sums_name(&v)).or_else(|| rel.asset("SHA256SUMS.txt")).cloned();
            best = Some(Found { version: v, asset: a.clone(), sums, page: rel.page.clone() });
        }
    }
    best
}

// ----- the cache of the daily check -----

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cache {
    pub checked: String,
    pub installed: String,
    pub newest: String,
    pub update: bool,
    pub url: String,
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
        // one line per field: nothing in a value can start another line
        let one = |s: &str| s.replace(['\r', '\n'], " ");
        format!("checked={}\ninstalled={}\nnewest={}\nupdate={}\nurl={}\n", one(&self.checked), one(&self.installed), one(&self.newest), u8::from(self.update), one(&self.url))
    }
}

pub fn cache_path(store_root: &Path) -> PathBuf {
    store_root.join(".cache").join("qbit-update.txt")
}

pub fn read_cache(store_root: &Path) -> Option<Cache> {
    std::fs::read_to_string(cache_path(store_root)).ok().map(|t| Cache::parse(&t))
}

pub fn write_cache(store_root: &Path, c: &Cache) -> Result<(), String> {
    let p = cache_path(store_root);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }
    crate::store::write_atomic(&p, c.render().as_bytes())
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A check is due when the last one is a day old (or from the future: a clock changed).
pub fn due(cache: Option<&Cache>, now: u64) -> bool {
    match cache.and_then(|c| c.checked.parse::<u64>().ok()) {
        Some(t) => now.saturating_sub(t) >= DAY || t > now + 3600,
        None => true,
    }
}

/// The one line to print, when the cache knows of a newer qbit than `own`.
pub fn notice(cache: &Cache, own: &Version) -> Option<String> {
    let newest = parse_version(&cache.newest).ok()?;
    (cache.installed == own.to_string() && cache.update && precedence(&newest, own).is_gt()).then(|| format!("qbit {newest} is available (you have {own}): run qbit self update"))
}

/// The automatic check runs on a person's terminal only: not in CI, not when turned off
/// with QBIT_NO_UPDATE_CHECK=1, not --offline, not when output goes to a pipe or a file.
pub fn auto_allowed(env: &dyn Fn(&str) -> Option<String>, terminals: bool, offline: bool) -> bool {
    let set = |n: &str| env(n).is_some_and(|v| !v.trim().is_empty() && v.trim() != "0");
    terminals && !offline && !set("QBIT_NO_UPDATE_CHECK") && env("CI").is_none()
}

/// After a command: prints the notice the cache holds, and starts a background refresh
/// when the cache is a day old. Never fails and never waits on the network.
pub fn after_command(store_root: &Path, own: &Version, offline: bool) {
    use std::io::IsTerminal;
    let terminals = std::io::stdout().is_terminal() && std::io::stderr().is_terminal();
    if !auto_allowed(&|n| std::env::var(n).ok(), terminals, offline) {
        return;
    }
    let cache = read_cache(store_root);
    if let Some(line) = cache.as_ref().and_then(|c| notice(c, own)) {
        eprintln!("{}", qb_paint::e(qb_paint::WARN, line));
    }
    let t = now();
    if !due(cache.as_ref(), t) {
        return;
    }
    // the time goes in first, so a refresh that fails is not started again at once
    let mut c = cache.unwrap_or_default();
    c.checked = t.to_string();
    if write_cache(store_root, &c).is_err() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["self", "check", "--refresh", "--store"]).arg(store_root).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    }
    let _ = cmd.spawn();
}

/// What the background refresh does: answers into the cache, silently.
pub fn refresh(http: &dyn Http, store_root: &Path, own: &Version, platform: &str) {
    let old = read_cache(store_root).unwrap_or_default();
    let mut c = Cache { checked: now().to_string(), installed: own.to_string(), ..Cache::default() };
    match gh::releases(http, &repo()).map(|r| pick(&r, platform, false, None)) {
        Ok(found) => fill(&mut c, own, found.as_ref()),
        // no answer: keep what was known for this version
        Err(_) if old.installed == c.installed => {
            c.newest = old.newest;
            c.update = old.update;
            c.url = old.url;
        }
        Err(_) => {}
    }
    let _ = write_cache(store_root, &c);
}

pub fn fill(c: &mut Cache, own: &Version, found: Option<&Found>) {
    c.installed = own.to_string();
    c.newest = found.map(|f| f.version.to_string()).unwrap_or_default();
    c.url = found.map(|f| f.page.clone()).unwrap_or_default();
    c.update = found.is_some_and(|f| precedence(&f.version, own).is_gt());
}

// ----- installing a new qbit -----

/// The expected SHA-256 of `found`'s zip from its checksum file: none, no install.
pub fn expected_sum(http: &dyn Http, found: &Found) -> Result<String, String> {
    let sums = found.sums.as_ref().ok_or(format!(
        "the release of qbit {} has neither {} nor SHA256SUMS.txt; not installing a file that cannot be verified",
        found.version,
        sums_name(&found.version)
    ))?;
    let text = http.text(&sums.url)?.ok_or(format!("{} was not found", sums.name))?;
    gh::parse_sums(&text).remove(&found.asset.name).ok_or(format!("{} has no checksum for {}; not installing a file that cannot be verified", sums.name, found.asset.name))
}

/// Downloads and checks the zip, and returns the program in it.
pub fn fetch_program(http: &dyn Http, found: &Found, expected: &str, progress: &mut dyn FnMut(u64)) -> Result<Vec<u8>, String> {
    let limit = if found.asset.size > 0 { found.asset.size } else { MAX_ZIP };
    let mut zip_bytes = Vec::new();
    let (sha, _) = http.download(&found.asset.url, &mut zip_bytes, limit, progress).map_err(|e| format!("download failed: {e}"))?;
    if sha != expected {
        return Err(format!("the download does not match its checksum: expected {expected}, got {sha}; nothing was changed"));
    }
    program_from_zip(&zip_bytes, exe_name())
}

/// The file called `exe` in a zip: at its top, or the only one of that name.
pub fn program_from_zip(bytes: &[u8], exe: &str) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("the qbit download is not a zip: {e}"))?;
    let mut found = None;
    for i in 0..archive.len() {
        let f = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().map_err(|e| e.to_string())?.into_owned();
        if f.is_file() && name.rsplit('/').next() == Some(exe) {
            if name == exe {
                found = Some(i);
                break;
            }
            if found.is_some() {
                return Err(format!("the qbit download holds {exe} more than once"));
            }
            found = Some(i);
        }
    }
    let i = found.ok_or(format!("the qbit download has no {exe}"))?;
    let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    f.read_to_end(&mut out).map_err(|e| format!("cannot unpack {exe}: {e}"))?;
    Ok(out)
}

fn not_writable(dir: &Path, e: &std::io::Error) -> String {
    format!(
        "cannot write to {} ({e}); run qbit self update as the user who installed qbit (or as administrator), or update all of QBNex with qb update",
        dir.display()
    )
}

/// Puts `bytes` in place of the program at `exe`, which may be running. On Windows the
/// running file is renamed to `<exe>.old` (deleted at the next start); elsewhere the new
/// file is renamed over it, which a running program survives.
pub fn replace_exe(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = exe.parent().ok_or("the program has no folder")?;
    let tmp = dir.join(format!(".qbit.new-{}", crate::store::unique()));
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&tmp);
        return Err(not_writable(dir, &e));
    }
    if cfg!(windows) {
        let file = exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let mut old = dir.join(format!("{file}.old"));
        if old.exists() && std::fs::remove_file(&old).is_err() {
            old = dir.join(format!("{file}.old-{}", crate::store::unique()));
        }
        if let Err(e) = std::fs::rename(exe, &old) {
            let _ = std::fs::remove_file(&tmp);
            return Err(not_writable(dir, &e));
        }
        if let Err(e) = std::fs::rename(&tmp, exe) {
            let _ = std::fs::rename(&old, exe);
            let _ = std::fs::remove_file(&tmp);
            return Err(not_writable(dir, &e));
        }
        Ok(())
    } else {
        std::fs::rename(&tmp, exe).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            not_writable(dir, &e)
        })
    }
}

/// Deletes the `<exe>.old` files an update on Windows leaves (they are free once the old
/// program has exited).
pub fn remove_leftovers(exe: &Path) {
    let (Some(dir), Some(file)) = (exe.parent(), exe.file_name().map(|n| n.to_string_lossy().to_string())) else { return };
    let prefix = format!("{file}.old");
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Fake;

    fn rel(tag: &str, pre: bool, assets: &[&str]) -> Release {
        Release {
            tag: tag.into(),
            prerelease: pre,
            page: format!("https://github.com/o/r/releases/tag/{tag}"),
            assets: assets.iter().map(|n| Asset { name: n.to_string(), url: format!("https://x/{tag}/{n}"), size: 0, sha256: None }).collect(),
        }
    }

    #[test]
    fn picks_the_newest_qbit_for_this_platform() {
        let list = vec![
            rel("v2.3.0-rc.1", true, &["qbit-2.3.0-rc.1-linux-x64.zip"]),
            rel("qbit-v1.4.0", false, &["qbit-1.4.0-linux-x64.zip", "qbit-1.4.0-SHA256SUMS.txt"]),
            rel("v2.2.0", false, &["qbit-1.3.0-linux-x64.zip", "qbit-1.3.0-windows-x64.zip", "SHA256SUMS.txt"]),
            rel("v9.0.0", false, &["qbit-9.0.0-windows-x64.zip"]),
            rel("v1.0.0", false, &["qbnex-setup.exe"]),
        ];
        let f = pick(&list, "linux-x64", false, None).unwrap();
        assert_eq!(f.version.to_string(), "1.4.0");
        assert_eq!(f.sums.unwrap().name, "qbit-1.4.0-SHA256SUMS.txt");
        assert_eq!(pick(&list, "linux-x64", true, None).unwrap().version.to_string(), "2.3.0-rc.1");
        let f = pick(&list, "linux-x64", false, Some(&Version::new(1, 3, 0))).unwrap();
        assert_eq!(f.sums.unwrap().name, "SHA256SUMS.txt", "the release's own list serves too");
        assert_eq!(pick(&list, "windows-x64", false, None).unwrap().version.to_string(), "9.0.0");
        assert!(pick(&list, "macos-arm64", true, None).is_none());
    }

    #[test]
    fn the_cache_and_the_daily_rule() {
        let c = Cache { checked: "100".into(), installed: "1.2.0".into(), newest: "1.3.0".into(), update: true, url: "u".into() };
        assert_eq!(Cache::parse(&c.render()), c);
        assert!(!Cache::parse(&Cache { url: "a\nupdate=1".into(), ..Cache::default() }.render()).update);
        assert!(due(None, 5));
        assert!(!due(Some(&c), 100 + DAY - 1));
        assert!(due(Some(&c), 100 + DAY));
        assert!(due(Some(&Cache { checked: "999999999".into(), ..Cache::default() }), 100), "a time in the future");
        assert!(due(Some(&Cache::default()), 100), "never checked");
        let own = Version::new(1, 2, 0);
        assert_eq!(notice(&c, &own).unwrap(), "qbit 1.3.0 is available (you have 1.2.0): run qbit self update");
        assert!(notice(&c, &Version::new(1, 3, 0)).is_none(), "worked out for another version");
        assert!(notice(&Cache { update: false, ..c.clone() }, &own).is_none());

        let dir = std::env::temp_dir().join(format!("qbit-selfcache-{}", crate::store::unique()));
        write_cache(&dir, &c).unwrap();
        assert_eq!(read_cache(&dir).unwrap(), c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn when_the_automatic_check_runs() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |n: &str| pairs.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string());
        assert!(auto_allowed(&env(&[]), true, false));
        assert!(!auto_allowed(&env(&[]), false, false), "not into a pipe");
        assert!(!auto_allowed(&env(&[]), true, true), "not offline");
        assert!(!auto_allowed(&env(&[("CI", "true")]), true, false));
        assert!(!auto_allowed(&env(&[("QBIT_NO_UPDATE_CHECK", "1")]), true, false));
        assert!(auto_allowed(&env(&[("QBIT_NO_UPDATE_CHECK", "0")]), true, false));
    }

    fn zip_with(name: &str, data: &[u8]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(data).unwrap();
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn a_verified_download_and_a_refused_one() {
        let zip = zip_with(exe_name(), b"new program");
        let sha = crate::net::sha256_hex(&zip);
        let mut fake = Fake::default();
        let asset = Asset { name: "qbit-1.3.0-linux-x64.zip".into(), url: "https://x/q.zip".into(), size: zip.len() as u64, sha256: None };
        fake.put("https://x/q.zip", zip.clone());
        fake.put("https://x/sums", format!("{sha}  qbit-1.3.0-linux-x64.zip\n"));
        let sums = Asset { name: "qbit-1.3.0-SHA256SUMS.txt".into(), url: "https://x/sums".into(), size: 0, sha256: None };
        let found = Found { version: Version::new(1, 3, 0), asset, sums: Some(sums), page: String::new() };
        let want = expected_sum(&fake, &found).unwrap();
        assert_eq!(fetch_program(&fake, &found, &want, &mut |_| {}).unwrap(), b"new program");
        assert!(fetch_program(&fake, &found, &"0".repeat(64), &mut |_| {}).unwrap_err().contains("does not match"));
        assert!(expected_sum(&fake, &Found { sums: None, ..found.clone() }).unwrap_err().contains("cannot be verified"));
        assert!(program_from_zip(&zip_with("other", b"x"), exe_name()).unwrap_err().contains("has no"));
        assert_eq!(program_from_zip(&zip_with(&format!("dir/{}", exe_name()), b"y"), exe_name()).unwrap(), b"y");
    }

    #[test]
    fn replacing_a_program_file() {
        let dir = std::env::temp_dir().join(format!("qbit-selfrepl-{}", crate::store::unique()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(exe_name());
        std::fs::write(&exe, b"old").unwrap();
        replace_exe(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        remove_leftovers(&exe);
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names, vec![exe_name().to_string()], "no temporary or .old file stays");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
