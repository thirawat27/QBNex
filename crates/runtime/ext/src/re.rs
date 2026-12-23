//! Regular expressions (Rust `regex` syntax, byte-oriented: patterns and
//! texts are BASIC byte strings; `(?-u)` turns off Unicode classes).
//!
//! Positions are 1-based byte offsets like `INSTR`; 0 means "no match".

use regex::bytes::{Captures, Match, Regex};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

thread_local! {
    /// Compiled patterns, so loops that use the same pattern compile it once.
    static CACHE: RefCell<HashMap<Vec<u8>, Rc<Regex>>> = RefCell::new(HashMap::new());
}

/// Compiles `pattern` (cached). `Err` holds the regex error message. Every use shares one
/// `Regex`: a clone of it starts with empty scratch memory, which cost more than a match.
fn compile(pattern: &[u8]) -> Result<Rc<Regex>, String> {
    CACHE.with(|c| {
        if let Some(r) = c.borrow().get(pattern) {
            return Ok(r.clone());
        }
        let text = std::str::from_utf8(pattern).map_err(|_| "pattern is not valid UTF-8".to_string())?;
        let r = Rc::new(Regex::new(text).map_err(|e| e.to_string())?);
        let mut c = c.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.insert(pattern.to_vec(), r.clone());
        Ok(r)
    })
}

/// True when `pattern` matches anywhere in `text`.
pub fn is_match(pattern: &[u8], text: &[u8]) -> Result<bool, String> {
    Ok(compile(pattern)?.is_match(text))
}

/// A match: 1-based start, the matched bytes and its capture groups
/// (`None` for a group that did not take part).
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub groups: Vec<Option<Vec<u8>>>,
}

/// First match at or after the 1-based byte position `start`.
pub fn find(pattern: &[u8], text: &[u8], start: usize) -> Result<Option<Found>, String> {
    let r = compile(pattern)?;
    let mut from = start.max(1) - 1;
    while from <= text.len()
        && let Some(c) = r.captures_at(text, from)
    {
        let m = c.get(0).ok_or("a match without its text")?;
        if !cuts(text, &m) {
            return Ok(Some(Found { start: m.start() + 1, groups: c.iter().map(|g| g.map(|m| m.as_bytes().to_vec())).collect() }));
        }
        from = m.start() + 1;
    }
    Ok(None)
}

/// True when `m` is empty and inside a UTF-8 character of `text`, where it would cut the
/// character in two (`regex::bytes` finds one before every byte). Bytes that are no UTF-8
/// character stay apart.
fn cuts(text: &[u8], m: &Match<'_>) -> bool {
    let at = m.start();
    if !m.is_empty() || text.get(at).is_none_or(|b| b & 0xC0 != 0x80) {
        return false;
    }
    // the character starts at most 3 bytes before
    (at.saturating_sub(3)..at).rev().find(|&i| text[i] & 0xC0 != 0x80).is_some_and(|i| {
        let len = match text[i] {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0.. => 4,
            _ => 1,
        };
        i + len > at && text.get(i..i + len).is_some_and(|c| std::str::from_utf8(c).is_ok())
    })
}

/// Replaces the first (or every) match. In `replacement`, `$1`, `${name}`
/// insert groups and `$$` is a dollar sign.
pub fn replace(pattern: &[u8], text: &[u8], replacement: &[u8], all: bool) -> Result<Vec<u8>, String> {
    let r = compile(pattern)?;
    if !r.find_iter(text).any(|m| cuts(text, &m)) {
        return Ok(if all { r.replace_all(text, replacement).into_owned() } else { r.replace(text, replacement).into_owned() });
    }
    let (mut out, mut last) = (Vec::with_capacity(text.len()), 0);
    let whole = r.captures_iter(text).filter(|c: &Captures<'_>| c.get(0).is_some_and(|m| !cuts(text, &m)));
    for c in whole.take(if all { usize::MAX } else { 1 }) {
        let Some(m) = c.get(0) else { continue };
        out.extend_from_slice(&text[last..m.start()]);
        c.expand(replacement, &mut out);
        last = m.end();
    }
    out.extend_from_slice(&text[last..]);
    Ok(out)
}

/// Splits `text` at every match.
pub fn split(pattern: &[u8], text: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let r = compile(pattern)?;
    let (mut out, mut last) = (Vec::new(), 0);
    for m in r.find_iter(text).filter(|m| !cuts(text, m)) {
        out.push(text[last..m.start()].to_vec());
        last = m.end();
    }
    out.push(text[last..].to_vec());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_find_groups() {
        assert_eq!(is_match(br"^\d{3}-\d{4}$", b"555-1234"), Ok(true));
        assert_eq!(is_match(br"^\d+$", b"12a"), Ok(false));
        let f = find(br"(\w+)@(\w+)\.com", b"mail bob@example.com now", 1).unwrap().unwrap();
        assert_eq!(f.start, 6);
        assert_eq!(f.groups[0].as_deref(), Some(&b"bob@example.com"[..]));
        assert_eq!(f.groups[2].as_deref(), Some(&b"example"[..]));
        assert_eq!(find(br"a", b"banana", 3).unwrap().unwrap().start, 4);
        assert_eq!(find(br"a", b"banana", 7).unwrap(), None);
        assert_eq!(find(br"a", b"banana", 99).unwrap(), None);
        let opt = find(br"(x)?y", b"y", 1).unwrap().unwrap();
        assert_eq!(opt.groups[1], None);
        assert!(is_match(b"(", b"").is_err());
    }

    #[test]
    fn replace_and_split() {
        assert_eq!(replace(br"(\d+)", b"a1b22", b"<$1>", true).unwrap(), b"a<1>b<22>");
        assert_eq!(replace(br"\d", b"a1b2", b"#", false).unwrap(), b"a#b2");
        assert_eq!(replace(br"x", b"x", b"$$", true).unwrap(), b"$");
        assert_eq!(split(br"\s*,\s*", b"a , b,c").unwrap(), vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()]);
        assert_eq!(split(br",", b"").unwrap(), vec![Vec::<u8>::new()]);
        // Non-UTF-8 bytes in the text are fine.
        assert_eq!(is_match(br"(?-u)\xff", &[0x41, 0xff]), Ok(true));
    }

    /// An empty match never falls inside a character of UTF-8 text.
    #[test]
    fn empty_matches_keep_characters_whole() {
        let th = "\u{e01}x\u{e02}".as_bytes();
        let s = |v: &str| v.as_bytes().to_vec();
        assert_eq!(replace(b"z*", th, b"-", true).unwrap(), s("-\u{e01}-x-\u{e02}-"));
        assert_eq!(replace(b"z*", th, b"-", false).unwrap(), s("-\u{e01}x\u{e02}"));
        assert_eq!(replace(b"(x*)", th, b"[$1]", true).unwrap(), s("[]\u{e01}[x]\u{e02}[]"));
        assert_eq!(split(b"", "\u{e01}\u{e02}".as_bytes()).unwrap(), [s(""), s("\u{e01}"), s("\u{e02}"), s("")]);
        assert_eq!(split(b"x*", th).unwrap(), [s(""), s("\u{e01}"), s("\u{e02}"), s("")]);
        // the search starts inside the first character: the next match is after it
        assert_eq!(find(b"", th, 2).unwrap().unwrap().start, 4);
        assert_eq!(find(b"z*", th, 9).unwrap(), None);
        // bytes that are not UTF-8 text have no characters to keep
        assert_eq!(split(b"", &[0xE0, 0x41]).unwrap().len(), 4);
        assert_eq!(replace(b"(?-u:)", &[0xE0, 0xB8], b"-", true).unwrap(), b"-\xE0-\xB8-");
    }
}
