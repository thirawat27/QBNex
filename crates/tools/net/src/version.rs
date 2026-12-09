//! Versions as qbit and qb-update read them: semver (the `semver` crate), with a `v` in
//! front allowed, compared by semver's precedence (build metadata does not count).

use std::cmp::Ordering;

pub use semver::Version;

/// A version as written in a package.toml, an index or a command line (`v` in front
/// allowed): all three numbers.
pub fn parse_version(s: &str) -> Result<Version, String> {
    let t = s.trim();
    let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
    Version::parse(t).map_err(|_| format!("\"{s}\" is not a version (use three numbers, for example 2.1.0)"))
}

/// A release tag or a version someone typed: `v2.1.0`, `2.1.0-preview.2`, `2.1` (a
/// missing patch number counts as 0). Build metadata (`+abc`) is dropped, so two tags of
/// the same release compare equal with `==` as well as with `precedence`.
pub fn parse_tag(s: &str) -> Option<Version> {
    let t = s.trim();
    let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
    let t = t.split('+').next()?;
    let core_end = t.find('-').unwrap_or(t.len());
    let padded = if t[..core_end].matches('.').count() == 1 { format!("{}.0{}", &t[..core_end], &t[core_end..]) } else { t.to_string() };
    let mut v = Version::parse(&padded).ok()?;
    v.build = semver::BuildMetadata::EMPTY;
    Some(v)
}

/// semver.org's order: the numbers, then the pre-release (a pre-release is older than its
/// release); build metadata is ignored.
pub fn precedence(a: &Version, b: &Version) -> Ordering {
    (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch)).then_with(|| a.pre.cmp(&b.pre))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        parse_tag(s).unwrap_or_else(|| panic!("{s} should parse"))
    }

    #[test]
    fn tags_and_typed_versions() {
        assert_eq!(v("v2.1.0").to_string(), "2.1.0");
        assert_eq!(v("2.1").to_string(), "2.1.0");
        assert_eq!(v("2.1-rc.1").to_string(), "2.1.0-rc.1");
        assert_eq!(v("2.1.0-preview.2+abc").to_string(), "2.1.0-preview.2");
        for bad in ["", "2", "2.x.0", "1.2.3.4", "1.2.3-", "nightly", "v"] {
            assert!(parse_tag(bad).is_none(), "{bad}");
        }
        assert!(parse_version("2.1").is_err(), "a package version has three numbers");
        assert_eq!(parse_version("V1.2.3").unwrap(), Version::new(1, 2, 3));
    }

    #[test]
    fn order() {
        assert!(v("2.10.0") > v("2.9.9"));
        assert_eq!(v("2.0.1"), v("v2.0.1+build"));
        assert!(v("2.1.0-preview") < v("2.1.0"));
        assert!(v("2.1.0-rc.1") > v("2.1.0-beta.11"));
        assert!(v("2.1.0-preview.10") > v("2.1.0-preview.9"));
        assert!(v("2.1.0-1") < v("2.1.0-alpha"));
        let a = Version::parse("1.0.0+a").unwrap();
        let b = Version::parse("1.0.0+b").unwrap();
        assert!(precedence(&a, &b).is_eq());
    }
}
