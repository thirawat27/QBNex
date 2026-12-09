//! What the GitHub releases API says about a repository (read with `qb_net::release`).

use crate::http::Http;

pub use qb_net::release::{Asset, Release};
use qb_net::release::{parse_page, parse_release};

/// `owner/repo` with GitHub's characters only.
pub fn check_repo(repo: &str) -> Result<(), String> {
    let ok_part = |p: &str| !p.is_empty() && p != "." && p != ".." && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    match repo.split_once('/') {
        Some((o, r)) if ok_part(o) && ok_part(r) => Ok(()),
        _ => Err(format!("\"{repo}\" is not a GitHub repository (write it as owner/repo)")),
    }
}

/// Releases GitHub gives per page at most.
const PER_PAGE: usize = 100;
/// Pages read at most: a repository with more releases than this is refused rather than
/// read in part, since the registry checks must see every release.
const MAX_PAGES: usize = 100;

fn api(repo: &str, path: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases{path}")
}

/// Every release of `owner/repo`, newest first, page after page. For the registry checks,
/// which must see each release; an update check asks for `latest` or `recent` instead,
/// one request, so it stays inside GitHub's limit for requests without a token.
pub fn releases(http: &dyn Http, repo: &str) -> Result<Vec<Release>, String> {
    check_repo(repo)?;
    let mut all = Vec::new();
    for page in 1..=MAX_PAGES {
        let mut url = api(repo, &format!("?per_page={PER_PAGE}"));
        if page > 1 {
            url += &format!("&page={page}");
        }
        let text = match http.text(&url).map_err(|e| format!("cannot read the releases of {repo}: {e}"))? {
            Some(t) => t,
            None if page == 1 => return Err(format!("GitHub has no repository {repo} (or it is private)")),
            // the page after a full last one
            None => return Ok(all),
        };
        let (releases, entries) = parse_page(&text).map_err(|e| format!("{repo}: {e}"))?;
        all.extend(releases);
        if entries < PER_PAGE {
            return Ok(all);
        }
    }
    Err(format!("{repo} has more than {} releases; qbit reads at most that many", PER_PAGE * MAX_PAGES))
}

/// The newest published release that is not a pre-release (`/releases/latest`); none when
/// the repository has no such release.
pub fn latest(http: &dyn Http, repo: &str) -> Result<Vec<Release>, String> {
    check_repo(repo)?;
    match http.text(&api(repo, "/latest")).map_err(|e| format!("cannot read the newest release of {repo}: {e}"))? {
        Some(t) => Ok(vec![parse_release(&t).map_err(|e| format!("{repo}: {e}"))?]),
        None => Ok(Vec::new()),
    }
}

/// The newest releases, pre-releases included: the first page of the list.
pub fn recent(http: &dyn Http, repo: &str) -> Result<Vec<Release>, String> {
    check_repo(repo)?;
    match http.text(&api(repo, &format!("?per_page={PER_PAGE}"))).map_err(|e| format!("cannot read the releases of {repo}: {e}"))? {
        Some(t) => Ok(parse_page(&t).map_err(|e| format!("{repo}: {e}"))?.0),
        None => Err(format!("GitHub has no repository {repo} (or it is private)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page_of(first: usize, n: usize) -> String {
        let items: Vec<String> = (first..first + n).map(|i| format!(r#"{{"tag_name":"v{i}.0.0","assets":[]}}"#)).collect();
        format!("[{}]", items.join(","))
    }

    /// A repository with more releases than one page holds: the older ones on the next
    /// pages are read too, so the registry checks see every release.
    #[test]
    fn every_page_of_releases_is_read() {
        let base = "https://api.github.com/repos/o/r/releases?per_page=100";
        let mut fake = crate::http::Fake::default();
        fake.put(base, page_of(0, 100));
        fake.put(&format!("{base}&page=2"), page_of(100, 100));
        fake.put(&format!("{base}&page=3"), page_of(200, 7));
        let all = releases(&fake, "o/r").unwrap();
        assert_eq!(all.len(), 207);
        assert_eq!(all.last().unwrap().tag, "v206.0.0");
        assert_eq!(recent(&fake, "o/r").unwrap().len(), 100, "one page only");

        // a last page that is exactly full: the next one is not there
        let mut fake = crate::http::Fake::default();
        fake.put(base, page_of(0, 100));
        assert_eq!(releases(&fake, "o/r").unwrap().len(), 100);
        assert!(releases(&crate::http::Fake::default(), "o/r").unwrap_err().contains("no repository"));
        assert!(recent(&crate::http::Fake::default(), "o/r").unwrap_err().contains("no repository"));
    }

    #[test]
    fn the_latest_release_is_one_request() {
        let mut fake = crate::http::Fake::default();
        fake.put("https://api.github.com/repos/o/r/releases/latest", r#"{"tag_name":"v2.3.0","assets":[]}"#);
        let l = latest(&fake, "o/r").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].tag, "v2.3.0");
        assert!(latest(&crate::http::Fake::default(), "o/r").unwrap().is_empty(), "no release yet");
        assert!(latest(&fake, "o/r/x").is_err());
    }

    #[test]
    fn repositories() {
        assert!(check_repo("thirawat27/qbnex-ai").is_ok());
        assert!(check_repo("a/b/c").is_err());
        assert!(check_repo("../x").is_err());
        assert!(check_repo("noslash").is_err());
        assert!(check_repo("o/r?x=1").is_err());
    }
}
