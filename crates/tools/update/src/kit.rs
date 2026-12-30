//! `qb update --native-kit`: puts the native kit of this version next to the runner, where
//! `qb --native` looks for it (`qb_link::toolchain`). The kit is an asset of the release,
//! `qbnex_v<ver>_<suffix>-native-kit.zip`; it links programs with the runtime of that very
//! version, so it always comes from the release this copy is of.

use crate::release::{Asset, Release};
use qb_net::place::MANIFEST;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The most a kit may take on the disk (they are about 350 MB).
const UNPACKED_CAP: u64 = 2 << 30;

/// The kit of the platform `suffix` in a release.
pub fn asset<'a>(release: &'a Release, suffix: &str) -> Option<&'a Asset> {
    let tail = format!("_{suffix}-native-kit.zip");
    release.assets.iter().find(|a| a.name.starts_with("qbnex_") && a.name.ends_with(&tail))
}

/// The runner's folder in the copy of QBNex at `root`, relative to it.
fn runner_dir() -> &'static str {
    match std::env::consts::OS {
        "windows" => "crates/engine/exec/bin/windows",
        "macos" => "crates/engine/exec/bin/macos",
        _ => "crates/engine/exec/bin/linux",
    }
}

/// Where the kit goes; an error when `root` holds no QBNex.
pub fn folder(root: &Path) -> Result<PathBuf, String> {
    let runner = root.join(runner_dir());
    if runner.is_dir() { Ok(runner.join("native")) } else { Err(format!("no QBNex in {}: {} is missing", root.display(), runner.display())) }
}

/// Unpacks `zip` into `dir` in place of a kit that is there. The files are complete next
/// to it before the old kit goes, so a full disk leaves the old one.
pub fn unpack(zip: &Path, dir: &Path) -> Result<Vec<String>, String> {
    let fresh = dir.with_file_name(format!("native.{}.new", qb_net::file::unique()));
    let result = extract(zip, &fresh).and_then(|names| {
        if dir.exists() {
            std::fs::remove_dir_all(dir).map_err(|e| format!("cannot remove the old kit {}: {e}", dir.display()))?;
        }
        std::fs::rename(&fresh, dir).map_err(|e| format!("cannot write {}: {e}", dir.display()))?;
        Ok(names)
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&fresh);
    }
    result
}

fn extract(zip: &Path, dir: &Path) -> Result<Vec<String>, String> {
    let bad = |e: &dyn std::fmt::Display| format!("the native kit cannot be read: {e}");
    let file = std::fs::File::open(zip).map_err(|e| bad(&e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| bad(&e))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mut names = Vec::new();
    let mut left = UNPACKED_CAP;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| bad(&e))?;
        if entry.is_dir() {
            continue;
        }
        let rel = entry.enclosed_name().ok_or_else(|| bad(&"it holds an unsafe path"))?;
        let to = dir.join(&rel);
        let failed = |e: std::io::Error| format!("cannot write {}: {e}", to.display());
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        let mut out = std::fs::File::create(&to).map_err(failed)?;
        let n = std::io::copy(&mut entry.take(left + 1), &mut out).map_err(failed)?;
        left = left.checked_sub(n).ok_or_else(|| bad(&"it is too large"))?;
        #[cfg(unix)]
        if to.file_name().is_some_and(|n| n == "rust-lld") {
            use std::os::unix::fs::PermissionsExt;
            out.set_permissions(std::fs::Permissions::from_mode(0o755)).map_err(failed)?;
        }
        names.push(rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"));
    }
    if !names.iter().any(|n| n == "kit.txt") {
        return Err(bad(&"it has no kit.txt"));
    }
    Ok(names)
}

/// Adds the kit's files to the installer's list, so uninstalling and upgrading take them
/// away. Nothing to do for a copy the installer did not make.
pub fn list_in_manifest(root: &Path, names: &[String]) -> Result<(), String> {
    let path = root.join(MANIFEST);
    let Ok(mut text) = std::fs::read_to_string(&path) else { return Ok(()) };
    let prefix = format!("{}/native/", runner_dir());
    let mut new: Vec<String> = names.iter().map(|n| format!("{prefix}{n}")).collect();
    let old: std::collections::BTreeSet<&str> = text.lines().collect();
    new.retain(|n| !old.contains(n.as_str()));
    if new.is_empty() {
        return Ok(());
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    for n in new {
        text.push_str(&n);
        text.push('\n');
    }
    // whole or not at all: without its list an install cannot be removed
    let part = root.join(format!("{MANIFEST}.{}.part", qb_net::file::unique()));
    let written = std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, &path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("cannot write {}: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qbnex-kit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn zip_with(path: &Path, files: &[(&str, &str)]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, text) in files {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn the_kit_replaces_the_old_one() {
        let d = temp("unpack");
        let native = d.join("native");
        std::fs::create_dir_all(&native).unwrap();
        std::fs::write(native.join("left-over.lib"), "old").unwrap();
        let zip = d.join("kit.zip");
        zip_with(&zip, &[("kit.txt", "new"), ("rust-lld", "x"), ("imp/user32.lib", "y")]);
        assert_eq!(unpack(&zip, &native).unwrap(), ["kit.txt", "rust-lld", "imp/user32.lib"]);
        assert_eq!(std::fs::read_to_string(native.join("kit.txt")).unwrap(), "new");
        assert!(!native.join("left-over.lib").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(native.join("rust-lld")).unwrap().permissions().mode() & 0o777, 0o755);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Whatever is wrong with the file, the kit that is there stays and nothing else is left.
    #[test]
    fn a_bad_file_leaves_the_old_kit() {
        let d = temp("bad");
        let native = d.join("native");
        std::fs::create_dir_all(&native).unwrap();
        std::fs::write(native.join("kit.txt"), "old").unwrap();
        let zip = d.join("kit.zip");
        std::fs::write(&zip, "not a zip").unwrap();
        assert!(unpack(&zip, &native).is_err());
        zip_with(&zip, &[("something", "else")]);
        assert!(unpack(&zip, &native).unwrap_err().contains("no kit.txt"));
        zip_with(&zip, &[("kit.txt", "new"), ("../escaped", "x")]);
        assert!(unpack(&zip, &native).is_err());
        assert_eq!(std::fs::read_to_string(native.join("kit.txt")).unwrap(), "old");
        let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(left, ["kit.zip", "native"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_installer_hears_of_the_files_once() {
        let d = temp("manifest");
        let names = ["kit.txt".to_string(), "imp/user32.lib".to_string()];
        list_in_manifest(&d, &names).unwrap();
        assert!(!d.join(MANIFEST).exists(), "a copy without an installer gets no list");
        std::fs::write(d.join(MANIFEST), "# QBNex 3.2.0\nqb").unwrap();
        list_in_manifest(&d, &names).unwrap();
        list_in_manifest(&d, &names).unwrap();
        let dir = runner_dir();
        assert_eq!(
            std::fs::read_to_string(d.join(MANIFEST)).unwrap(),
            format!("# QBNex 3.2.0\nqb\n{dir}/native/kit.txt\n{dir}/native/imp/user32.lib\n")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_kit_of_a_platform_is_told_from_the_others() {
        let a = |n: &str| format!(r#"{{"name":"{n}","browser_download_url":"https://example.invalid/{n}","size":1}}"#);
        let text = format!(
            r#"{{"tag_name":"v3.2.0","assets":[{},{},{}]}}"#,
            a("qbnex_v3.2.0_lnx-arm64-native-kit.zip"),
            a("qbnex_v3.2.0_lnx-native-kit.zip"),
            a("qbnex_v3.2.0_lnx-setup")
        );
        let rel = crate::release::parse_release(&text).unwrap();
        assert_eq!(asset(&rel, "lnx").unwrap().name, "qbnex_v3.2.0_lnx-native-kit.zip");
        assert_eq!(asset(&rel, "lnx-arm64").unwrap().name, "qbnex_v3.2.0_lnx-arm64-native-kit.zip");
        assert!(asset(&rel, "osx").is_none());
    }
}
