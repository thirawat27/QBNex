//! Version ranges in npm's syntax: `^1.2`, `~1.2.3`, `>=1.0 <2`, `1.x`, `*`,
//! `1.2.3 - 2.0`, `^1 || ^2`. Versions are semver (the `semver` crate parses them).
//!
//! As in npm, a pre-release such as `2.0.0-beta.1` only matches a range that names a
//! pre-release of the same `2.0.0` (`>=2.0.0-beta`), so `^1.0` never picks a beta by
//! accident. Build metadata (`+abc`) plays no part in ordering.

use std::cmp::Ordering;
use std::fmt;

use semver::{Prerelease, Version};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Eq,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Comparator {
    op: Op,
    v: Version,
}

impl Comparator {
    fn test(&self, v: &Version) -> bool {
        let o = precedence(v, &self.v);
        match self.op {
            Op::Eq => o == Ordering::Equal,
            Op::Gt => o == Ordering::Greater,
            Op::Ge => o != Ordering::Less,
            Op::Lt => o == Ordering::Less,
            Op::Le => o != Ordering::Greater,
        }
    }
}

/// A parsed range: any of the sets matches when all of its comparators do.
#[derive(Clone, Debug)]
pub struct Range {
    text: String,
    sets: Vec<Vec<Comparator>>,
}

impl PartialEq for Range {
    fn eq(&self, other: &Self) -> bool {
        self.sets == other.sets
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Semver precedence: major, minor, patch, then pre-release; build metadata ignored.
pub fn precedence(a: &Version, b: &Version) -> Ordering {
    (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch)).then_with(|| a.pre.cmp(&b.pre))
}

/// A version as written in a package.toml, an index or a command line (`v` in front allowed).
pub fn parse_version(s: &str) -> Result<Version, String> {
    let t = s.trim();
    let t = t.strip_prefix('v').or_else(|| t.strip_prefix('V')).unwrap_or(t);
    Version::parse(t).map_err(|_| format!("\"{s}\" is not a version (use three numbers, for example 2.1.0)"))
}

fn ver(major: u64, minor: u64, patch: u64) -> Version {
    Version::new(major, minor, patch)
}

/// `major.minor.patch-0`: the lowest pre-release of a version, used as an exclusive upper
/// bound so that `<2.0.0-0` keeps out every 2.0.0 pre-release as well.
fn floor(major: u64, minor: u64, patch: u64) -> Version {
    let mut v = ver(major, minor, patch);
    v.pre = Prerelease::new("0").expect("0 is a valid pre-release");
    v
}

/// A version with parts that may be missing or wildcards (`1`, `1.2`, `1.x`, `*`).
struct Partial {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
    pre: Prerelease,
}

impl Partial {
    fn full(&self) -> Option<Version> {
        let mut v = ver(self.major?, self.minor?, self.patch?);
        v.pre = self.pre.clone();
        Some(v)
    }
    fn low(&self) -> Version {
        let mut v = ver(self.major.unwrap_or(0), self.minor.unwrap_or(0), self.patch.unwrap_or(0));
        if self.patch.is_some() {
            v.pre = self.pre.clone();
        }
        v
    }
}

fn parse_partial(s: &str, whole: &str) -> Result<Partial, String> {
    let bad = || format!("\"{whole}\" is not a version range (examples: ^2.1, ~2.1.0, >=2.0 <3, 2.x, *)");
    let s = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
    if s.is_empty() {
        return Err(bad());
    }
    // build metadata is ignored in ranges, as npm does
    let s = s.split_once('+').map_or(s, |(a, _)| a);
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, Prerelease::new(p).map_err(|_| bad())?),
        None => (s, Prerelease::EMPTY),
    };
    let mut parts = core.split('.');
    let field = |p: Option<&str>| -> Result<Option<u64>, String> {
        match p {
            None | Some("x" | "X" | "*") => Ok(None),
            Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && (n == "0" || !n.starts_with('0')) => {
                n.parse::<u64>().map(Some).map_err(|_| bad())
            }
            Some(_) => Err(bad()),
        }
    };
    let major = field(parts.next())?;
    let minor = field(parts.next())?;
    let patch = field(parts.next())?;
    if parts.next().is_some() {
        return Err(bad());
    }
    // a wildcard cannot be followed by a number (1.x.3), nor carry a pre-release
    if (major.is_none() && (minor.is_some() || patch.is_some())) || (minor.is_none() && patch.is_some()) {
        return Err(bad());
    }
    if !pre.is_empty() && patch.is_none() {
        return Err(bad());
    }
    Ok(Partial { major, minor, patch, pre })
}

fn any() -> Vec<Comparator> {
    Vec::new()
}

fn none() -> Vec<Comparator> {
    vec![Comparator { op: Op::Lt, v: floor(0, 0, 0) }]
}

fn c(op: Op, v: Version) -> Comparator {
    Comparator { op, v }
}

/// `n + 1`, refused when `n` is the largest number a version part can hold: wrapping to 0
/// would turn a bound like `>18446744073709551615` into one every version passes.
fn next(n: u64, whole: &str) -> Result<u64, String> {
    n.checked_add(1).ok_or_else(|| format!("\"{whole}\" has a version number too large to go above ({n})"))
}

/// Upper bound for an x-range: `1` -> `<2.0.0-0`, `1.2` -> `<1.3.0-0`.
fn x_upper(p: &Partial, whole: &str) -> Result<Option<Version>, String> {
    Ok(match (p.major, p.minor, p.patch) {
        (None, _, _) => None,
        (Some(m), None, _) => Some(floor(next(m, whole)?, 0, 0)),
        (Some(m), Some(n), None) => Some(floor(m, next(n, whole)?, 0)),
        _ => None,
    })
}

/// One comparator as written (`^1.2`, `>=2`, `1.x`) into the plain comparators it means.
fn desugar(op: &str, p: &Partial, whole: &str) -> Result<Vec<Comparator>, String> {
    let wildcard = p.major.is_none();
    Ok(match op {
        "" | "=" => match (p.full(), x_upper(p, whole)?) {
            (Some(v), _) => vec![c(Op::Eq, v)],
            (None, Some(up)) => vec![c(Op::Ge, p.low()), c(Op::Lt, up)],
            (None, None) => any(),
        },
        "^" => {
            if wildcard {
                return Ok(any());
            }
            let (m, n, pa) = (p.major.unwrap_or(0), p.minor, p.patch);
            let up = match (m, n, pa) {
                (0, Some(0), Some(pa)) => floor(0, 0, next(pa, whole)?),
                (0, Some(n), _) => floor(0, next(n, whole)?, 0),
                (0, None, _) => floor(1, 0, 0),
                (m, _, _) => floor(next(m, whole)?, 0, 0),
            };
            vec![c(Op::Ge, p.low()), c(Op::Lt, up)]
        }
        "~" | "~>" => {
            if wildcard {
                return Ok(any());
            }
            let m = p.major.unwrap_or(0);
            let up = match p.minor {
                None => floor(next(m, whole)?, 0, 0),
                Some(n) => floor(m, next(n, whole)?, 0),
            };
            vec![c(Op::Ge, p.low()), c(Op::Lt, up)]
        }
        ">" => match (p.full(), p.major, p.minor) {
            (Some(v), _, _) => vec![c(Op::Gt, v)],
            (None, None, _) => none(),
            (None, Some(m), None) => vec![c(Op::Ge, ver(next(m, whole)?, 0, 0))],
            (None, Some(m), Some(n)) => vec![c(Op::Ge, ver(m, next(n, whole)?, 0))],
        },
        ">=" => {
            if wildcard {
                any()
            } else {
                vec![c(Op::Ge, p.low())]
            }
        }
        "<" => match p.full() {
            Some(v) => vec![c(Op::Lt, v)],
            None if wildcard => none(),
            None => vec![c(Op::Lt, floor(p.major.unwrap_or(0), p.minor.unwrap_or(0), 0))],
        },
        "<=" => match (p.full(), x_upper(p, whole)?) {
            (Some(v), _) => vec![c(Op::Le, v)],
            (None, Some(up)) => vec![c(Op::Lt, up)],
            (None, None) => any(),
        },
        _ => unreachable!("only known operators reach here"),
    })
}

fn split_op(tok: &str) -> (&str, &str) {
    for op in [">=", "<=", "~>", ">", "<", "=", "^", "~"] {
        if let Some(rest) = tok.strip_prefix(op) {
            return (op, rest);
        }
    }
    ("", tok)
}

fn parse_set(text: &str, whole: &str) -> Result<Vec<Comparator>, String> {
    let words: Vec<&str> = text.split(|ch: char| ch.is_whitespace() || ch == ',').filter(|w| !w.is_empty()).collect();
    // hyphen range: `1.2.3 - 2.3.4`
    if words.len() == 3 && words[1] == "-" {
        let lo = parse_partial(words[0], whole)?;
        let hi = parse_partial(words[2], whole)?;
        let mut out = Vec::new();
        if lo.major.is_some() {
            out.push(c(Op::Ge, lo.low()));
        }
        match (hi.full(), x_upper(&hi, whole)?) {
            (Some(v), _) => out.push(c(Op::Le, v)),
            (None, Some(up)) => out.push(c(Op::Lt, up)),
            (None, None) => {}
        }
        return Ok(out);
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut tok = words[i].to_string();
        // `>= 1.2` is one comparator written with a space
        if matches!(tok.as_str(), ">=" | "<=" | ">" | "<" | "=" | "^" | "~" | "~>") {
            i += 1;
            let next = words.get(i).ok_or_else(|| format!("\"{whole}\" ends with an operator; add a version after {tok}"))?;
            tok.push_str(next);
        }
        if tok == "-" {
            return Err(format!("\"{whole}\" is not a version range: write a hyphen range as 1.0.0 - 2.0.0"));
        }
        let (op, rest) = split_op(&tok);
        let p = parse_partial(rest, whole)?;
        out.extend(desugar(op, &p, whole)?);
        i += 1;
    }
    Ok(out)
}

impl Range {
    pub fn parse(text: &str) -> Result<Range, String> {
        let trimmed = text.trim();
        let mut sets = Vec::new();
        for part in trimmed.split("||") {
            let part = part.trim();
            if part.is_empty() && trimmed.contains("||") {
                return Err(format!("\"{text}\" has an empty side of ||"));
            }
            sets.push(parse_set(part, text)?);
        }
        Ok(Range { text: if trimmed.is_empty() { "*".into() } else { trimmed.to_string() }, sets })
    }

    /// `*`: every release version.
    pub fn any() -> Range {
        Range { text: "*".into(), sets: vec![any()] }
    }

    /// `^v` for a version, the range written into qbnex.toml by `qbit install name`.
    pub fn caret(v: &Version) -> Range {
        let mut plain = v.clone();
        plain.build = semver::BuildMetadata::EMPTY;
        Range::parse(&format!("^{plain}")).expect("a caret of a version is a valid range")
    }

    /// Exactly this version (build metadata aside).
    pub fn exact(v: &Version) -> Range {
        Range { text: format!("={v}"), sets: vec![vec![c(Op::Eq, v.clone())]] }
    }

    pub fn matches(&self, v: &Version) -> bool {
        self.sets.iter().any(|set| {
            set.iter().all(|cmp| cmp.test(v))
                && (v.pre.is_empty() || set.iter().any(|cmp| !cmp.v.pre.is_empty() && (cmp.v.major, cmp.v.minor, cmp.v.patch) == (v.major, v.minor, v.patch)))
        })
    }

    /// Like `matches`, but a pre-release counts as its release would. Used for the QBNex
    /// version a package asks for: a development build 2.3.0-dev still satisfies `>=2.0`.
    pub fn matches_including_pre(&self, v: &Version) -> bool {
        self.sets.iter().any(|set| set.iter().all(|cmp| cmp.test(v)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(range: &str, v: &str) -> bool {
        Range::parse(range).unwrap_or_else(|e| panic!("{range}: {e}")).matches(&Version::parse(v).unwrap())
    }

    #[test]
    fn the_npm_table() {
        let yes = [
            ("*", "1.2.3"),
            ("", "0.0.1"),
            ("1.2.3", "1.2.3"),
            ("=1.2.3", "1.2.3"),
            ("v1.2.3", "1.2.3"),
            ("1.2.3", "1.2.3+build.5"),
            ("^1.2.3", "1.9.9"),
            ("^1.2.3", "1.2.3"),
            ("^1.2", "1.2.0"),
            ("^1", "1.99.0"),
            ("^0.2.3", "0.2.9"),
            ("^0.0.3", "0.0.3"),
            ("^0.0", "0.0.7"),
            ("^0", "0.9.0"),
            ("^1.x", "1.5.0"),
            ("~1.2.3", "1.2.9"),
            ("~1.2", "1.2.0"),
            ("~1", "1.9.0"),
            ("~>1.2", "1.2.5"),
            (">=1.2.3", "1.2.3"),
            (">=1.2", "1.2.0"),
            (">= 1.2", "5.0.0"),
            (">1.2.3", "1.2.4"),
            (">1.2", "1.3.0"),
            (">1", "2.0.0"),
            ("<1.2.3", "1.2.2"),
            ("<1.2", "1.1.9"),
            ("<=1.2.3", "1.2.3"),
            ("<=1.2", "1.2.9"),
            ("<=1", "1.9.9"),
            ("1.x", "1.0.0"),
            ("1.2.x", "1.2.7"),
            ("1.X", "1.4.0"),
            ("1.*", "1.4.0"),
            ("1", "1.0.0"),
            (">=1.0.0 <2.0.0", "1.5.0"),
            (">=1.0.0, <2.0.0", "1.5.0"),
            ("1.2.3 - 2.3.4", "2.3.4"),
            ("1.2 - 2.3.4", "1.2.0"),
            ("1.2.3 - 2.3", "2.3.9"),
            ("1.2.3 - 2", "2.9.9"),
            ("^1.0 || ^3.0", "3.1.0"),
            ("<1 || >=2.5", "2.5.0"),
            (">=2.0.0-beta", "2.0.0-beta.2"),
            ("^2.0.0-rc.1", "2.0.0-rc.2"),
            ("^2.0.0-rc.1", "2.1.0"),
            ("~1.2.3-beta.2", "1.2.3-beta.4"),
        ];
        for (r, v) in yes {
            assert!(m(r, v), "{r} should match {v}");
        }
        let no = [
            ("1.2.3", "1.2.4"),
            ("^1.2.3", "2.0.0"),
            ("^1.2.3", "1.2.2"),
            ("^0.2.3", "0.3.0"),
            ("^0.0.3", "0.0.4"),
            ("^0", "1.0.0"),
            ("~1.2.3", "1.3.0"),
            ("~1", "2.0.0"),
            (">1.2.3", "1.2.3"),
            (">1.2", "1.2.9"),
            ("<1.2.3", "1.2.3"),
            ("<1.2", "1.2.0"),
            ("<=1.2", "1.3.0"),
            ("1.x", "2.0.0"),
            (">=1.0.0 <2.0.0", "2.0.0"),
            ("1.2.3 - 2.3.4", "2.3.5"),
            ("1.2.3 - 2.3", "2.4.0"),
            ("^1.0 || ^3.0", "2.0.0"),
            ("<*", "0.0.0"),
            (">*", "9.9.9"),
            // a pre-release needs a range that names a pre-release of the same version
            ("*", "1.0.0-beta"),
            ("^1.0", "1.5.0-beta"),
            ("^1.0", "2.0.0-alpha"),
            ("<2.0.0", "2.0.0-alpha"),
            (">=2.0.0-beta", "2.1.0-alpha"),
            ("~1.2.3-beta.2", "1.2.3-beta.1"),
        ];
        for (r, v) in no {
            assert!(!m(r, v), "{r} should not match {v}");
        }
    }

    #[test]
    fn bad_ranges_are_refused() {
        for r in ["abc", "1.2.3.4", "^", ">= ", "1.x.3", "01.2.3", "1.2.3 -", "^1.0 ||", "1.2-beta", "- 1.0", "=>1.0"] {
            assert!(Range::parse(r).is_err(), "{r} should be refused");
        }
    }

    /// A bound one above the largest version number cannot be written: it is refused, not
    /// wrapped round to a bound that every version passes.
    #[test]
    fn a_bound_above_the_largest_number_is_refused() {
        let max = u64::MAX;
        for r in [format!(">{max}"), format!("^{max}"), format!("~{max}"), format!("{max}"), format!("<={max}"), format!(">1.{max}"), format!("^0.{max}"), format!("^0.0.{max}"), format!("~1.{max}"), format!("1.0.0 - {max}")] {
            let e = Range::parse(&r).unwrap_err();
            assert!(e.contains("too large"), "{r}: {e}");
        }
        // a full version needs no bound above it
        assert!(m(&format!(">={max}.0.0"), &format!("{max}.0.0")));
        assert!(!m(&format!(">{max}.0.0"), "1.0.0"));
    }

    #[test]
    fn qbnex_version_check_counts_development_builds() {
        let r = Range::parse(">=2.0.0").unwrap();
        let dev = Version::parse("2.3.0-dev").unwrap();
        assert!(!r.matches(&dev));
        assert!(r.matches_including_pre(&dev));
    }

    #[test]
    fn caret_and_text() {
        let v = Version::parse("2.1.0+abc").unwrap();
        assert_eq!(Range::caret(&v).to_string(), "^2.1.0");
        assert_eq!(Range::parse("  ").unwrap().to_string(), "*");
        assert!(Range::exact(&Version::parse("1.0.0").unwrap()).matches(&Version::parse("1.0.0").unwrap()));
    }

    #[test]
    fn versions_parse_with_a_v() {
        assert_eq!(parse_version("v2.1.0").unwrap(), Version::new(2, 1, 0));
        assert!(parse_version("2.1").is_err());
    }
}
