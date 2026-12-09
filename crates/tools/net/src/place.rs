//! Where this copy of QBNex lives and who put it there.

use std::path::{Path, PathBuf};

/// The installer's list of files (`qbnex-setup` writes it; its first line names the version).
pub const MANIFEST: &str = ".qbnex-install";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Put there by `qbnex-setup`: `qb update` may replace it. Holds the installed version.
    Installed(String),
    /// Installed by a package manager, which updates it with the command shown.
    Package(&'static str),
    /// A git checkout of QBNex.
    Checkout,
    /// The copy an AppImage runs: the `.AppImage` file to replace (empty when unknown).
    AppImage(PathBuf),
    /// Anything else: an unpacked archive, a copy somebody made.
    Portable,
}

#[derive(Clone, Debug)]
pub struct Place {
    pub root: PathBuf,
    pub kind: Kind,
}

/// The version in the first line of the manifest (`# QBNex 2.0.1`).
pub fn manifest_version(text: &str) -> String {
    text.lines().next().and_then(|l| l.strip_prefix("# QBNex ")).unwrap_or("").trim().to_string()
}

/// The package manager that owns `path`, from the folder names those managers use.
pub fn package_manager(path: &Path) -> Option<&'static str> {
    let s = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    if s.contains("/scoop/apps/") || s.contains("/scoop/persist/") {
        Some("scoop update qbnex")
    } else if s.contains("/cellar/") {
        Some("brew upgrade qbnex")
    } else {
        None
    }
}

/// The AppImage's start script copies QBNex out of the read-only image into a cache
/// folder (qb writes its build files next to itself) and leaves this file there.
pub const APPIMAGE_MARK: &str = ".qbnex-appimage";

/// `\\?\C:\x` as `C:\x` and `\\?\UNC\server\share` as `\\server\share`. Canonical
/// paths on Windows take the `\\?\` form, which the installer passes on to shortcuts
/// and PATH; Windows refuses it there (a shortcut fails with "The parameter is incorrect").
pub fn plain_path(p: PathBuf) -> PathBuf {
    let Some(s) = p.to_str() else { return p };
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => p,
    }
}

fn is_checkout(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file() && dir.join("compiler").is_dir() && dir.join("crates").is_dir()
}

/// Works out the place of the running tool. `exe` is the real path of the executable;
/// `root` names the folder when `qb` told it (`--root`).
pub fn locate(exe: &Path, root: Option<&Path>) -> Place {
    // A package manager's links lead into its own folders: judge the real path.
    let real = std::fs::canonicalize(exe).map(plain_path).unwrap_or_else(|_| exe.to_path_buf());
    let manager = package_manager(&real).or_else(|| package_manager(exe));
    let start = match root {
        Some(r) => vec![plain_path(r.to_path_buf())],
        // qb-update sits in the install folder; in a checkout it is in target/<profile>
        None => real.parent().into_iter().flat_map(|d| d.ancestors().take(4)).map(Path::to_path_buf).collect(),
    };
    if let Some(cmd) = manager {
        return Place { root: start.into_iter().next().unwrap_or_else(|| PathBuf::from(".")), kind: Kind::Package(cmd) };
    }
    for dir in &start {
        if dir.join(APPIMAGE_MARK).is_file() {
            // the AppImage runtime names the image file in $APPIMAGE
            let image = std::env::var_os("APPIMAGE").map(PathBuf::from).unwrap_or_default();
            return Place { root: dir.clone(), kind: Kind::AppImage(image) };
        }
        if let Ok(text) = std::fs::read_to_string(dir.join(MANIFEST)) {
            return Place { root: dir.clone(), kind: Kind::Installed(manifest_version(&text)) };
        }
        if is_checkout(dir) {
            return Place { root: dir.clone(), kind: Kind::Checkout };
        }
    }
    Place { root: start.into_iter().next().unwrap_or_else(|| PathBuf::from(".")), kind: Kind::Portable }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qbnex-place-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn package_managers_are_told_by_their_folders() {
        let scoop = Path::new(r"C:\Users\me\scoop\apps\qbnex\current\qb-update.exe");
        assert_eq!(package_manager(scoop), Some("scoop update qbnex"));
        assert_eq!(package_manager(Path::new("/opt/homebrew/Cellar/qbnex/2.0.1/bin/qb-update")), Some("brew upgrade qbnex"));
        assert_eq!(package_manager(Path::new("/home/me/.local/share/qbnex/qb-update")), None);
        assert_eq!(package_manager(Path::new(r"C:\Users\me\AppData\Local\Programs\QBNex\qb-update.exe")), None);
    }

    #[test]
    fn verbatim_paths_become_plain() {
        assert_eq!(plain_path(PathBuf::from(r"\\?\C:\Users\me\QBNex")), PathBuf::from(r"C:\Users\me\QBNex"));
        assert_eq!(plain_path(PathBuf::from(r"\\?\UNC\server\share\QBNex")), PathBuf::from(r"\\server\share\QBNex"));
        // a device path stays as it is
        assert_eq!(plain_path(PathBuf::from(r"\\?\Volume{1}\x")), PathBuf::from(r"\\?\Volume{1}\x"));
        assert_eq!(plain_path(PathBuf::from("/home/me/qbnex")), PathBuf::from("/home/me/qbnex"));
    }

    #[test]
    fn manifest_names_the_version() {
        assert_eq!(manifest_version("# QBNex 2.0.1\nqb.exe\n"), "2.0.1");
        assert_eq!(manifest_version("qb.exe\n"), "");
        assert_eq!(manifest_version(""), "");
    }

    #[test]
    fn an_installed_folder_is_found_from_the_tool_next_to_the_manifest() {
        let d = temp("installed");
        std::fs::write(d.join(MANIFEST), "# QBNex 2.0.1\nqb.exe\n").unwrap();
        let p = locate(&d.join("qb-update.exe"), None);
        assert_eq!(p.kind, Kind::Installed("2.0.1".into()));
        let p = locate(&d.join("qb-update.exe"), Some(&d));
        assert_eq!(p.kind, Kind::Installed("2.0.1".into()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_checkout_is_found_from_target_release() {
        let d = temp("checkout");
        std::fs::create_dir_all(d.join("compiler")).unwrap();
        std::fs::create_dir_all(d.join("crates")).unwrap();
        std::fs::create_dir_all(d.join("target").join("release")).unwrap();
        std::fs::write(d.join("Cargo.toml"), "[workspace]\n").unwrap();
        let exe = d.join("target").join("release").join("qb-update.exe");
        std::fs::write(&exe, "x").unwrap();
        let p = locate(&exe, None);
        assert_eq!(p.kind, Kind::Checkout);
        assert_eq!(std::fs::canonicalize(&p.root).unwrap(), std::fs::canonicalize(&d).unwrap());
        // the folder goes to the installer, which makes shortcuts with it
        assert!(!p.root.to_string_lossy().starts_with(r"\\?\"), "{}", p.root.display());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_copy_an_appimage_runs_is_told_apart() {
        let d = temp("appimage");
        std::fs::write(d.join(APPIMAGE_MARK), "").unwrap();
        let p = locate(&d.join("qb-update"), None);
        assert!(matches!(p.kind, Kind::AppImage(_)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unpacked_archive_is_portable() {
        let d = temp("portable");
        std::fs::create_dir_all(d.join("crates")).unwrap();
        let p = locate(&d.join("qb-update.exe"), Some(&d));
        assert_eq!(p.kind, Kind::Portable);
        let _ = std::fs::remove_dir_all(&d);
    }
}
