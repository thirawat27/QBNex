//! What the GitHub releases API says: releases and their assets, as qbit and qb-update
//! both read them, and the checked checksum list of a release.

use std::collections::HashMap;

use serde_json::Value;

use crate::version::Version;

/// The checksum list every QBNex release carries.
pub const SUMS_ASSET: &str = "SHA256SUMS.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    /// 0 when GitHub does not give it.
    pub size: u64,
    /// The `sha256:<hex>` digest GitHub keeps for an asset, as lower-case hex, when it
    /// gives one.
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub prerelease: bool,
    /// The release page; empty when the API gave none.
    pub page: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// The version of the tag (`v2.1.0`, `2.1.0`); `None` for a tag that is no version.
    pub fn version(&self) -> Option<Version> {
        crate::version::parse_tag(&self.tag)
    }
}

/// One release object of the API; `None` for a draft or an object without a tag.
fn release_from(r: &Value) -> Option<Release> {
    if r.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let tag = r.get("tag_name")?.as_str()?;
    let mut assets = Vec::new();
    for a in r.get("assets").and_then(Value::as_array).into_iter().flatten() {
        let (Some(name), Some(url)) = (a.get("name").and_then(Value::as_str), a.get("browser_download_url").and_then(Value::as_str)) else { continue };
        let sha256 = a.get("digest").and_then(Value::as_str).and_then(|d| d.strip_prefix("sha256:")).filter(|h| crate::is_sha256(h)).map(str::to_ascii_lowercase);
        assets.push(Asset { name: name.into(), url: url.into(), size: a.get("size").and_then(Value::as_u64).unwrap_or(0), sha256 });
    }
    Some(Release {
        tag: tag.into(),
        prerelease: r.get("prerelease").and_then(Value::as_bool).unwrap_or(false),
        page: r.get("html_url").and_then(Value::as_str).unwrap_or("").into(),
        assets,
    })
}

/// The body of `/releases/latest` or `/releases/tags/<tag>`.
pub fn parse_release(text: &str) -> Result<Release, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the release data is not JSON: {e}"))?;
    release_from(&v).ok_or_else(|| "the release data names no published release".to_string())
}

/// One page of `/releases`: its published releases (drafts left out), and how many
/// entries the page had with the drafts (a full page means there may be another).
pub fn parse_page(text: &str) -> Result<(Vec<Release>, usize), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the release list is not JSON: {e}"))?;
    let list = v.as_array().ok_or("the release list is not a list")?;
    Ok((list.iter().filter_map(release_from).collect(), list.len()))
}

/// The SHA-256 of each file of a release, from its checksum list, once the list's
/// signature is checked (see `sign::check_sums`). `version` and `tag` are the release's.
/// Returns the sums and whether they were signed (false only for a release from before
/// signing began, which the caller tells the user about).
pub fn checked_sums(version: &Version, tag: &str, sums_name: &str, sums: &str, signature: Option<&str>) -> Result<(HashMap<String, String>, bool), String> {
    let signed = crate::sign::check_sums(version, tag, sums_name, sums.as_bytes(), signature)?;
    Ok((crate::parse_sums(sums), signed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_page_of_releases() {
        let text = format!(
            r#"[{{"tag_name":"v1.0.0","draft":false,"prerelease":false,"html_url":"p","assets":[
                {{"name":"a.zip","browser_download_url":"https://x/a.zip","size":5,"digest":"sha256:{}"}},
                {{"name":"b.zip","browser_download_url":"https://x/b.zip","size":6}},
                {{"name":"broken"}}]}},
               {{"tag_name":"v2.0.0","draft":true,"assets":[]}},
               {{"tag_name":"nightly","assets":[]}},
               {{"tag_name":"v1.1.0-rc.1","prerelease":true,"assets":[]}}]"#,
            "A".repeat(64)
        );
        let (r, entries) = parse_page(&text).unwrap();
        assert_eq!(entries, 4);
        assert_eq!(r.len(), 3, "the draft is left out");
        assert_eq!(r[0].assets.len(), 2, "an asset without a url is dropped");
        assert_eq!(r[0].assets[0].sha256.as_deref(), Some("a".repeat(64).as_str()));
        assert_eq!(r[0].assets[1].sha256, None);
        assert_eq!(r[0].asset("b.zip").unwrap().size, 6);
        assert_eq!(r[1].version(), None, "a tag that is no version");
        assert!(r[2].prerelease);
        assert_eq!(r[2].version().unwrap().to_string(), "1.1.0-rc.1");
        assert!(parse_page("{}").is_err());
    }

    #[test]
    fn one_release_and_bad_data() {
        let one = r#"{"tag_name":"v2.0.1","html_url":"u","assets":[]}"#;
        assert_eq!(parse_release(one).unwrap().version().unwrap().to_string(), "2.0.1");
        assert!(parse_release("{\"message\":\"Not Found\"}").is_err());
        assert!(parse_release(r#"{"tag_name":"v3.0.0","draft":true}"#).is_err());
        assert!(parse_release("not json").is_err());
    }
}
