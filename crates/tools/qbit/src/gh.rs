//! What the GitHub releases API says about a repository: its releases and their assets.

use std::collections::HashMap;

use serde_json::Value;

use crate::http::Http;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// The `sha256:<hex>` digest GitHub keeps for an asset, as hex, when it gives one.
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub prerelease: bool,
    pub page: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// `owner/repo` with GitHub's characters only.
pub fn check_repo(repo: &str) -> Result<(), String> {
    let ok_part = |p: &str| !p.is_empty() && p != "." && p != ".." && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    match repo.split_once('/') {
        Some((o, r)) if ok_part(o) && ok_part(r) => Ok(()),
        _ => Err(format!("\"{repo}\" is not a GitHub repository (write it as owner/repo)")),
    }
}

/// The body of `/releases`: every published release (drafts are left out).
pub fn parse_releases(text: &str) -> Result<Vec<Release>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the release list is not JSON: {e}"))?;
    let list = v.as_array().ok_or("the release list is not a list")?;
    let mut out = Vec::new();
    for r in list {
        if r.get("draft").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let Some(tag) = r.get("tag_name").and_then(Value::as_str) else { continue };
        let mut assets = Vec::new();
        for a in r.get("assets").and_then(Value::as_array).into_iter().flatten() {
            let (Some(name), Some(url)) = (a.get("name").and_then(Value::as_str), a.get("browser_download_url").and_then(Value::as_str)) else { continue };
            let sha256 = a.get("digest").and_then(Value::as_str).and_then(|d| d.strip_prefix("sha256:")).filter(|h| crate::registry::is_sha256(h)).map(str::to_ascii_lowercase);
            assets.push(Asset { name: name.into(), url: url.into(), size: a.get("size").and_then(Value::as_u64).unwrap_or(0), sha256 });
        }
        out.push(Release {
            tag: tag.into(),
            prerelease: r.get("prerelease").and_then(Value::as_bool).unwrap_or(false),
            page: r.get("html_url").and_then(Value::as_str).unwrap_or("").into(),
            assets,
        });
    }
    Ok(out)
}

/// The releases of `owner/repo` (the newest 100).
pub fn releases(http: &dyn Http, repo: &str) -> Result<Vec<Release>, String> {
    check_repo(repo)?;
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=100");
    let text = http.text(&url).map_err(|e| format!("cannot read the releases of {repo}: {e}"))?.ok_or(format!("GitHub has no repository {repo} (or it is private)"))?;
    parse_releases(&text).map_err(|e| format!("{repo}: {e}"))
}

/// `sha256sum` output: `<64 hex digits>  <name>` (`*` before the name marks binary mode).
pub fn parse_sums(text: &str) -> HashMap<String, String> {
    let mut sums = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((hash, name)) = line.split_once(char::is_whitespace) else { continue };
        let name = name.trim_start().trim_start_matches('*');
        if crate::registry::is_sha256(hash) && !name.is_empty() {
            sums.insert(name.to_string(), hash.to_ascii_lowercase());
        }
    }
    sums
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_releases() {
        let text = format!(
            r#"[{{"tag_name":"v1.0.0","draft":false,"prerelease":false,"html_url":"p","assets":[
                {{"name":"a.zip","browser_download_url":"https://x/a.zip","size":5,"digest":"sha256:{}"}},
                {{"name":"b.zip","browser_download_url":"https://x/b.zip","size":6}},
                {{"name":"broken"}}]}},
               {{"tag_name":"v2.0.0","draft":true,"assets":[]}},
               {{"tag_name":"v1.1.0-rc.1","prerelease":true,"assets":[]}}]"#,
            "A".repeat(64)
        );
        let r = parse_releases(&text).unwrap();
        assert_eq!(r.len(), 2, "the draft is left out");
        assert_eq!(r[0].assets.len(), 2);
        assert_eq!(r[0].assets[0].sha256.as_deref(), Some("a".repeat(64).as_str()));
        assert_eq!(r[0].assets[1].sha256, None);
        assert!(r[1].prerelease);
        assert!(parse_releases("{}").is_err());
    }

    #[test]
    fn repositories() {
        assert!(check_repo("thirawat27/qbnex-ai").is_ok());
        assert!(check_repo("a/b/c").is_err());
        assert!(check_repo("../x").is_err());
        assert!(check_repo("noslash").is_err());
        assert!(check_repo("o/r?x=1").is_err());
    }

    #[test]
    fn reads_sha256sum_output() {
        let h1 = "a".repeat(64);
        let text = format!("{h1}  qbit-1.0.0-linux-x64.zip\n{} *b.zip\nshort  x\n", "B".repeat(64));
        let sums = parse_sums(&text);
        assert_eq!(sums.len(), 2);
        assert_eq!(sums["qbit-1.0.0-linux-x64.zip"], h1);
        assert_eq!(sums["b.zip"], "b".repeat(64));
    }
}
