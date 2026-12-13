//! The QBNex releases on GitHub (read with `qb_net::release`): which one is newest, and
//! which of its assets is this system's installer.

pub use qb_net::release::{Asset, Release, SUMS_ASSET, parse_page, parse_release};
use qb_net::version::{Version, precedence};

pub const REPO_API: &str = "https://api.github.com/repos/thirawat27/QBNex";

/// The release page, also when the API gave none.
pub fn page(rel: &Release) -> String {
    if rel.page.is_empty() { format!("https://github.com/thirawat27/QBNex/releases/tag/{}", rel.tag) } else { rel.page.clone() }
}

/// A release whose tag is a version, with that version.
pub fn versioned(rel: Release) -> Option<(Version, Release)> {
    rel.version().map(|v| (v, rel))
}

/// The highest version in the list; pre-releases only when `with_pre`.
pub fn newest(releases: Vec<Release>, with_pre: bool) -> Option<(Version, Release)> {
    releases.into_iter().filter_map(versioned).filter(|(v, _)| with_pre || v.pre.is_empty()).max_by(|a, b| precedence(&a.0, &b.0))
}

/// The asset-name part for a platform, as in `release.yml`: `qbnex_v<ver>_<suffix>-setup`.
/// `None` where no installer is built.
pub fn platform_suffix(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("win-x64"),
        ("linux", "x86_64") => Some("lnx"),
        ("linux", "aarch64") => Some("lnx-arm64"),
        ("macos", "aarch64") => Some("osx"),
        ("macos", "x86_64") => Some("osx-x64"),
        _ => None,
    }
}

/// The AppImage of a release (`release.yml` builds it for x86_64 only).
pub fn appimage_name(version: &Version) -> String {
    format!("QBNex-{version}-x86_64.AppImage")
}

/// The installer of `suffix` in a release (`.exe` on Windows).
pub fn setup_asset<'a>(release: &'a Release, suffix: &str, windows: bool) -> Option<&'a Asset> {
    let tail = format!("_{suffix}-setup{}", if windows { ".exe" } else { "" });
    release.assets.iter().find(|a| a.name.starts_with("qbnex_") && a.name.ends_with(&tail))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"[
      {"tag_name":"v2.1.0-preview.1","draft":false,"prerelease":true,"html_url":"https://github.com/thirawat27/QBNex/releases/tag/v2.1.0-preview.1","assets":[]},
      {"tag_name":"v2.0.1","draft":false,"prerelease":false,"html_url":"https://github.com/thirawat27/QBNex/releases/tag/v2.0.1","assets":[
        {"name":"qbnex_v2.0.1_win-x64-setup.exe","browser_download_url":"https://github.com/thirawat27/QBNex/releases/download/v2.0.1/qbnex_v2.0.1_win-x64-setup.exe","size":1234},
        {"name":"qbnex_v2.0.1_lnx-arm64-setup","browser_download_url":"https://example.invalid/lnx-arm64","size":6},
        {"name":"qbnex_v2.0.1_lnx-setup","browser_download_url":"https://example.invalid/lnx","size":5},
        {"name":"SHA256SUMS.txt","browser_download_url":"https://example.invalid/sums","size":99},
        {"name":"broken"}]},
      {"tag_name":"v3.0.0","draft":true,"assets":[]},
      {"tag_name":"nightly","draft":false,"assets":[]},
      {"tag_name":"v2.1.0","draft":false,"prerelease":false,"assets":[]}
    ]"#;

    fn list(text: &str) -> Vec<Release> {
        parse_page(text).unwrap().0
    }

    #[test]
    fn newest_with_and_without_pre_releases() {
        let (v, rel) = newest(list(LIST), false).unwrap();
        assert_eq!((v.to_string(), rel.tag.as_str()), ("2.1.0".to_string(), "v2.1.0"));
        assert_eq!(page(&rel), "https://github.com/thirawat27/QBNex/releases/tag/v2.1.0");
        let only_pre = r#"[{"tag_name":"v2.2.0-rc.1","assets":[]},{"tag_name":"v2.1.0","assets":[]}]"#;
        assert_eq!(newest(list(only_pre), true).unwrap().1.tag, "v2.2.0-rc.1");
        assert_eq!(newest(list(only_pre), false).unwrap().1.tag, "v2.1.0");
        assert!(newest(Vec::new(), true).is_none());
    }

    #[test]
    fn finds_the_installer_for_a_platform() {
        let rel = &list(LIST)[1];
        let win = setup_asset(rel, "win-x64", true).unwrap();
        assert_eq!(win.name, "qbnex_v2.0.1_win-x64-setup.exe");
        assert_eq!(win.size, 1234);
        assert_eq!(setup_asset(rel, "lnx", false).unwrap().name, "qbnex_v2.0.1_lnx-setup", "not the arm64 one");
        assert_eq!(setup_asset(rel, "lnx-arm64", false).unwrap().name, "qbnex_v2.0.1_lnx-arm64-setup");
        assert!(setup_asset(rel, "lnx", true).is_none(), "a Windows installer ends in .exe");
        assert!(setup_asset(rel, "osx", false).is_none());
        assert_eq!(rel.asset(SUMS_ASSET).unwrap().size, 99);
    }

    #[test]
    fn platforms() {
        assert_eq!(platform_suffix("windows", "x86_64"), Some("win-x64"));
        assert_eq!(platform_suffix("linux", "x86_64"), Some("lnx"));
        assert_eq!(platform_suffix("macos", "aarch64"), Some("osx"));
        assert_eq!(platform_suffix("macos", "x86_64"), Some("osx-x64"));
        assert_eq!(platform_suffix("linux", "aarch64"), Some("lnx-arm64"));
        assert_eq!(platform_suffix("windows", "aarch64"), None);
    }
}
