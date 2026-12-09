//! Where the store is, and the `<os>-<arch>` name of this computer.

use std::path::PathBuf;

pub const OSES: [&str; 3] = ["windows", "linux", "macos"];
pub const ARCHES: [&str; 2] = ["x64", "arm64"];

/// `windows`, `linux` or `macos`: Rust's own names (another system keeps its name, and
/// finds no libraries).
pub fn os() -> &'static str {
    std::env::consts::OS
}

/// `x64` or `arm64` (another processor keeps Rust's own name).
pub fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// `windows-x64`, `linux-arm64`, ...: the key of `[libs]` and of an index's `files`.
pub fn current() -> String {
    format!("{}-{}", os(), arch())
}

/// True for a platform name qbit knows (`any` is not one: it is the files of a package
/// without native libraries).
pub fn is_known(p: &str) -> bool {
    p.split_once('-').is_some_and(|(o, a)| OSES.contains(&o) && ARCHES.contains(&a))
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The store of this user: `QBNEX_PACKAGES` when set, else the system's place for a
/// program's data (no administrator rights needed anywhere).
pub fn default_store() -> Result<PathBuf, String> {
    if let Some(p) = env_dir("QBNEX_PACKAGES") {
        return Ok(p);
    }
    store_for(os(), &|n| env_dir(n))
}

/// The rule of `default_store`, with the environment passed in (so each system's rule can
/// be tested on any system).
pub fn store_for(os: &str, env: &dyn Fn(&str) -> Option<PathBuf>) -> Result<PathBuf, String> {
    let home = || env("HOME").ok_or_else(|| "HOME is not set; set QBNEX_PACKAGES to the folder for packages".to_string());
    match os {
        "windows" => {
            // LOCALAPPDATA only: the compiler looks for packages there and nowhere else
            let base = env("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set; set QBNEX_PACKAGES to the folder for packages")?;
            Ok(base.join("QBNex").join("packages"))
        }
        "macos" => Ok(home()?.join("Library").join("Application Support").join("QBNex").join("packages")),
        _ => {
            // the XDG rule: a relative XDG_DATA_HOME is to be ignored
            let base = match env("XDG_DATA_HOME").filter(|p| p.is_absolute()) {
                Some(p) => p,
                None => home()?.join(".local").join("share"),
            };
            Ok(base.join("qbnex").join("packages"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_of_each_system() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |n: &str| pairs.iter().find(|(k, _)| *k == n).map(|(_, v)| PathBuf::from(v));
        let w = store_for("windows", &env(&[("LOCALAPPDATA", "C:/Users/a/AppData/Local")])).unwrap();
        assert_eq!(w, PathBuf::from("C:/Users/a/AppData/Local").join("QBNex").join("packages"));
        let l = store_for("linux", &env(&[("HOME", "/home/a")])).unwrap();
        assert_eq!(l, PathBuf::from("/home/a/.local/share/qbnex/packages"));
        let x = store_for("linux", &env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/data")])).unwrap();
        if cfg!(unix) {
            assert_eq!(x, PathBuf::from("/data/qbnex/packages"));
        }
        let rel = store_for("linux", &env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "rel")])).unwrap();
        assert_eq!(rel, PathBuf::from("/home/a/.local/share/qbnex/packages"));
        let m = store_for("macos", &env(&[("HOME", "/Users/a")])).unwrap();
        assert_eq!(m, PathBuf::from("/Users/a/Library/Application Support/QBNex/packages"));
        assert!(store_for("linux", &env(&[])).is_err());
        // the compiler reads LOCALAPPDATA only: a store found another way would be one it
        // never looks in
        assert!(store_for("windows", &env(&[("USERPROFILE", "C:/Users/a")])).is_err());
    }

    #[test]
    fn platform_names() {
        assert!(is_known("windows-x64") && is_known("macos-arm64") && is_known("linux-x64"));
        assert!(!is_known("any") && !is_known("windows-x86") && !is_known("windows"));
        assert!(current().contains('-'));
    }
}
