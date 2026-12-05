//! Semantic versions (`MAJOR.MINOR.PATCH[-pre.release][+build]`), ordered as semver.org says:
//! a pre-release is older than its release, numeric identifiers compare as numbers and are
//! older than text ones, and build metadata is ignored.

use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Ident {
    Num(u64),
    Text(String),
}

impl Ord for Ident {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Ident::Num(a), Ident::Num(b)) => a.cmp(b),
            (Ident::Num(_), Ident::Text(_)) => Ordering::Less,
            (Ident::Text(_), Ident::Num(_)) => Ordering::Greater,
            (Ident::Text(a), Ident::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for Ident {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<Ident>,
}

impl Version {
    /// Reads `2.1.0`, `v2.1.0`, `2.1.0-preview.2`, `2.1.0+build5`. A missing patch
    /// number (`2.1`) counts as 0.
    pub fn parse(text: &str) -> Option<Version> {
        let t = text.trim();
        let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
        let t = t.split('+').next()?;
        let (core, pre) = match t.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (t, None),
        };
        let mut nums = core.split('.');
        let major = number(nums.next()?)?;
        let minor = number(nums.next()?)?;
        let patch = match nums.next() {
            Some(p) => number(p)?,
            None => 0,
        };
        if nums.next().is_some() {
            return None;
        }
        let mut idents = Vec::new();
        if let Some(pre) = pre {
            for part in pre.split('.') {
                if part.is_empty() || !part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    return None;
                }
                idents.push(match part.parse::<u64>() {
                    Ok(n) if !part.starts_with('0') || part == "0" => Ident::Num(n),
                    _ => Ident::Text(part.to_string()),
                });
            }
        }
        Some(Version { major, minor, patch, pre: idents })
    }

    pub fn is_pre(&self) -> bool {
        !self.pre.is_empty()
    }
}

fn number(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, id) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match id {
                Ident::Num(n) => write!(f, "{n}")?,
                Ident::Text(t) => f.write_str(t)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap_or_else(|| panic!("{s} should parse"))
    }

    #[test]
    fn parses_tags_and_plain_versions() {
        assert_eq!(v("v2.1.0").to_string(), "2.1.0");
        assert_eq!(v("2.1").to_string(), "2.1.0");
        assert_eq!(v("2.1.0-preview.2+abc").to_string(), "2.1.0-preview.2");
        assert!(Version::parse("").is_none());
        assert!(Version::parse("2").is_none());
        assert!(Version::parse("2.x.0").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
        assert!(Version::parse("1.2.3-").is_none());
        assert!(Version::parse("nightly").is_none());
    }

    #[test]
    fn orders_numbers_as_numbers() {
        assert!(v("2.10.0") > v("2.9.9"));
        assert!(v("3.0.0") > v("2.99.99"));
        assert_eq!(v("2.0.1").cmp(&v("v2.0.1+build")), Ordering::Equal);
    }

    #[test]
    fn a_pre_release_is_older_than_its_release() {
        assert!(v("2.1.0-preview") < v("2.1.0"));
        assert!(v("2.1.0-preview") > v("2.0.9"));
        assert!(v("2.1.0-rc.1") > v("2.1.0-beta.11"));
        assert!(v("2.1.0-preview.2") > v("2.1.0-preview.1"));
        assert!(v("2.1.0-preview.10") > v("2.1.0-preview.9"));
        assert!(v("2.1.0-preview.1") > v("2.1.0-preview"));
        assert!(v("2.1.0-1") < v("2.1.0-alpha"));
        assert!(v("2.1.0-preview").is_pre());
        assert!(!v("2.1.0").is_pre());
    }
}
