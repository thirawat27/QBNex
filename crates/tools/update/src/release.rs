//! What the GitHub releases API says: releases, their assets, and `SHA256SUMS.txt`.

use std::collections::HashMap;

use serde_json::Value;

use crate::version::Version;

pub const REPO_API: &str = "https://api.github.com/repos/thirawat27/QBNex";
pub const SUMS_ASSET: &str = "SHA256SUMS.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub version: Version,
    pub page: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// One release object of the API. `None` for a draft or a tag that is no version.
fn release_from(v: &Value) -> Option<Release> {
    if v.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let tag = v.get("tag_name")?.as_str()?.to_string();
    let version = Version::parse(&tag)?;
    let page = v
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://github.com/thirawat27/QBNex/releases/tag/{tag}"));
    let mut assets = Vec::new();
    for a in v.get("assets").and_then(Value::as_array).into_iter().flatten() {
        let (Some(name), Some(url)) = (
            a.get("name").and_then(Value::as_str),
            a.get("browser_download_url").and_then(Value::as_str),
        ) else {
            continue;
        };
        assets.push(Asset { name: name.to_string(), url: url.to_string(), size: a.get("size").and_then(Value::as_u64).unwrap_or(0) });
    }
    Some(Release { tag, version, page, assets })
}

/// The body of `/releases/latest` or `/releases/tags/<tag>`.
pub fn parse_release(text: &str) -> Result<Release, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the release data is not JSON: {e}"))?;
    release_from(&v).ok_or_else(|| "the release data has no usable version tag".to_string())
}

/// The body of `/releases`: every published release that has a version tag.
pub fn parse_releases(text: &str) -> Result<Vec<Release>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the release list is not JSON: {e}"))?;
    let list = v.as_array().ok_or("the release list is not a list")?;
    Ok(list.iter().filter_map(release_from).collect())
}

/// The highest version in the list; pre-releases only when `with_pre`.
pub fn newest(releases: Vec<Release>, with_pre: bool) -> Option<Release> {
    releases.into_iter().filter(|r| with_pre || !r.version.is_pre()).max_by(|a, b| a.version.cmp(&b.version))
}

/// The asset-name part for a platform, as in `release.yml`: `qbnex_v<ver>_<suffix>-setup`.
/// `None` where no installer is built.
pub fn platform_suffix(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("win-x64"),
        ("linux", "x86_64") => Some("lnx"),
        ("linux", "aarch64") => Some("lnx-arm64"),
        ("macos", "aarch64") => Some("osx"),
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

/// `sha256sum` output: `<64 hex digits>  <name>` (`*` before the name marks binary mode).
pub fn parse_sums(text: &str) -> HashMap<String, String> {
    let mut sums = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((hash, name)) = line.split_once(char::is_whitespace) else { continue };
        let name = name.trim_start().trim_start_matches('*');
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && !name.is_empty() {
            sums.insert(name.to_string(), hash.to_ascii_lowercase());
        }
    }
    sums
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

    #[test]
    fn the_list_skips_drafts_and_tags_that_are_no_version() {
        let all = parse_releases(LIST).unwrap();
        let tags: Vec<_> = all.iter().map(|r| r.tag.as_str()).collect();
        assert_eq!(tags, ["v2.1.0-preview.1", "v2.0.1", "v2.1.0"]);
        assert_eq!(all[1].assets.len(), 4,"an asset without a url is dropped");
        assert_eq!(all[2].page, "https://github.com/thirawat27/QBNex/releases/tag/v2.1.0");
    }

    #[test]
    fn newest_with_and_without_pre_releases() {
        assert_eq!(newest(parse_releases(LIST).unwrap(), false).unwrap().tag, "v2.1.0");
        let only_pre = r#"[{"tag_name":"v2.2.0-rc.1","assets":[]},{"tag_name":"v2.1.0","assets":[]}]"#;
        assert_eq!(newest(parse_releases(only_pre).unwrap(), true).unwrap().tag, "v2.2.0-rc.1");
        assert_eq!(newest(parse_releases(only_pre).unwrap(), false).unwrap().tag, "v2.1.0");
        assert!(newest(Vec::new(), true).is_none());
    }

    #[test]
    fn one_release_and_bad_data() {
        let one = r#"{"tag_name":"v2.0.1","html_url":"u","assets":[]}"#;
        assert_eq!(parse_release(one).unwrap().version.to_string(), "2.0.1");
        assert!(parse_release("{\"message\":\"Not Found\"}").is_err());
        assert!(parse_release("not json").is_err());
        assert!(parse_releases("{}").is_err());
    }

    #[test]
    fn finds_the_installer_for_a_platform() {
        let rel = &parse_releases(LIST).unwrap()[1];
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
        assert_eq!(platform_suffix("linux", "aarch64"), Some("lnx-arm64"));
        assert_eq!(platform_suffix("windows", "aarch64"), None);
    }

    #[test]
    fn reads_sha256sum_output() {
        let h1 = "a".repeat(64);
        let h2 = "B".repeat(64);
        let text = format!("{h1}  qbnex_v2.0.1_lnx-setup\n{h2} *qbnex_v2.0.1_osx-setup\n\nshort  x\n{h1}\n");
        let sums = parse_sums(&text);
        assert_eq!(sums.len(), 2);
        assert_eq!(sums["qbnex_v2.0.1_lnx-setup"], h1);
        assert_eq!(sums["qbnex_v2.0.1_osx-setup"], "b".repeat(64), "digits are lower-cased");
    }
}
