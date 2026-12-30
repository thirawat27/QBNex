//! UTF-8 helpers for BASIC byte strings: counting and slicing by code point,
//! case mapping, Unicode normalization and CP437 <-> UTF-8 conversion.
//!
//! Invalid UTF-8 is never rejected: every byte of an invalid sequence counts
//! as one "character" and slicing keeps those bytes unchanged, so text that
//! is not valid UTF-8 survives a round trip.

use unicode_normalization::UnicodeNormalization;

/// Byte ranges of the characters of `s` (see the module docs), produced as they
/// are walked: a list of them would take 16 bytes per byte of text, and the
/// callers stop at the character they need.
pub fn char_ranges(s: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut pos = 0;
    s.utf8_chunks().flat_map(move |chunk| {
        let base = pos;
        let valid = chunk.valid().len();
        let invalid = chunk.invalid().len();
        pos += valid + invalid;
        let chars = chunk.valid().char_indices().map(move |(i, c)| (base + i, base + i + c.len_utf8()));
        chars.chain((base + valid..base + valid + invalid).map(|p| (p, p + 1)))
    })
}

/// Number of characters.
pub fn len(s: &[u8]) -> usize {
    s.utf8_chunks().map(|c| c.valid().chars().count() + c.invalid().len()).sum()
}

/// `MID$` by character: `start` is 1-based, `count` < 0 means "to the end".
pub fn mid(s: &[u8], start: i64, count: i64) -> Vec<u8> {
    // `as usize` would wrap a large start or count on a 32-bit target (wasm32)
    let first = usize::try_from(start.max(1) - 1).unwrap_or(usize::MAX);
    // characters before the first one count too, as in `MID$("abc", 0, 3)` = "ab"
    let count = if start < 1 && count >= 0 { count.saturating_add(start.saturating_sub(1)).max(0) } else { count };
    if count == 0 {
        return Vec::new();
    }
    let mut chars = char_ranges(s).skip(first);
    let Some((a, b)) = chars.next() else { return Vec::new() };
    let end = if count < 0 {
        s.len()
    } else {
        let more = usize::try_from(count).unwrap_or(usize::MAX) - 1;
        chars.take(more).last().map_or(b, |(_, e)| e)
    };
    s[a..end].to_vec()
}

/// `LEFT$` by character.
pub fn left(s: &[u8], count: i64) -> Vec<u8> {
    if count <= 0 { Vec::new() } else { mid(s, 1, count) }
}

/// `RIGHT$` by character.
pub fn right(s: &[u8], count: i64) -> Vec<u8> {
    let n = len(s) as i64;
    if count <= 0 {
        Vec::new()
    } else if count >= n {
        s.to_vec()
    } else {
        mid(s, n - count + 1, -1)
    }
}

/// Applies `f` to every valid UTF-8 run, keeping invalid bytes.
fn map_valid(s: &[u8], f: impl Fn(&str) -> String) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for chunk in s.utf8_chunks() {
        out.extend_from_slice(f(chunk.valid()).as_bytes());
        out.extend_from_slice(chunk.invalid());
    }
    out
}

/// Unicode upper case (e.g. "straße" -> "STRASSE").
pub fn upper(s: &[u8]) -> Vec<u8> {
    map_valid(s, str::to_uppercase)
}

/// Unicode lower case.
pub fn lower(s: &[u8]) -> Vec<u8> {
    map_valid(s, str::to_lowercase)
}

/// Unicode normalization forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Nfc = 1,
    Nfd = 2,
    Nfkc = 3,
    Nfkd = 4,
}

impl Form {
    pub fn from_code(c: i32) -> Option<Self> {
        Some(match c {
            1 => Self::Nfc,
            2 => Self::Nfd,
            3 => Self::Nfkc,
            4 => Self::Nfkd,
            _ => return None,
        })
    }
}

/// Normalizes every valid UTF-8 run.
pub fn normalize(s: &[u8], form: Form) -> Vec<u8> {
    map_valid(s, |t| match form {
        Form::Nfc => t.nfc().collect(),
        Form::Nfd => t.nfd().collect(),
        Form::Nfkc => t.nfkc().collect(),
        Form::Nfkd => t.nfkd().collect(),
    })
}

/// True when `s` is valid UTF-8.
pub fn is_valid(s: &[u8]) -> bool {
    std::str::from_utf8(s).is_ok()
}

/// Unicode code point of the `index`-th (1-based) character; -1 if there is
/// none, the byte value for a byte of an invalid sequence.
pub fn codepoint(s: &[u8], index: i64) -> i64 {
    let Some((a, b)) = index.checked_sub(1).and_then(|i| usize::try_from(i).ok()).and_then(|i| char_ranges(s).nth(i)) else { return -1 };
    match std::str::from_utf8(&s[a..b]) {
        Ok(t) => t.chars().next().map_or(-1, |c| i64::from(u32::from(c))),
        Err(_) => i64::from(s[a]),
    }
}

/// UTF-8 encoding of a code point ("" for surrogates and values > 0x10FFFF).
pub fn from_codepoint(cp: i64) -> Vec<u8> {
    u32::try_from(cp).ok().and_then(char::from_u32).map(|c| c.to_string().into_bytes()).unwrap_or_default()
}

/// Code page 437 as `_MAPUNICODE` starts with (0x01-0x1F and 0x7F are the PC graphic
/// symbols), except for 0xFF: a no-break space here, a plain space there.
pub const CP437: [u16; 256] = include!("../../cp437.in");

/// CP437 bytes to UTF-8. With `graphics`, bytes 0x01-0x1F and 0x7F become
/// the PC symbols (☺ ♥ ...); otherwise bytes 0x00-0x7F stay ASCII (text with
/// tabs and line breaks). Byte 0xFF is U+00A0 (no-break space).
pub fn cp437_to_utf8(s: &[u8], graphics: bool) -> Vec<u8> {
    let mut out = String::with_capacity(s.len());
    for &b in s {
        let cp = if b < 0x80 && !(graphics && (b != 0 && (b < 0x20 || b == 0x7F))) { u32::from(b) } else { u32::from(CP437[b as usize]) };
        out.push(char::from_u32(cp).unwrap_or('?'));
    }
    out.into_bytes()
}

/// UTF-8 to CP437. ASCII stays as is (also control characters); the PC
/// symbols map back to 0x01-0x1F/0x7F; anything without a CP437 form
/// becomes `replacement` (`?` by default). Invalid UTF-8 bytes too.
pub fn utf8_to_cp437(s: &[u8], replacement: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for chunk in s.utf8_chunks() {
        for c in chunk.valid().chars() {
            let cp = u32::from(c);
            if cp < 0x80 {
                out.push(cp as u8);
            } else if cp == 0xA0 {
                out.push(0xFF);
            } else if let Some(i) = CP437.iter().position(|&u| u32::from(u) == cp && u != 0x20) {
                out.push(i as u8);
            } else {
                out.push(replacement);
            }
        }
        out.extend(std::iter::repeat_n(replacement, chunk.invalid().len()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting_and_slicing() {
        let s = "aé€😀b".as_bytes();
        assert_eq!(len(s), 5);
        assert_eq!(mid(s, 2, 2), "é€".as_bytes());
        assert_eq!(mid(s, 4, -1), "😀b".as_bytes());
        assert_eq!(mid(s, 9, 1), b"");
        // as MID$: the characters before the first one count
        assert_eq!(mid(s, 0, 3), "aé".as_bytes());
        assert_eq!(mid(s, -5, 5), b"");
        assert_eq!(mid(s, i64::MIN, i64::MAX), b"");
        assert_eq!(mid(s, -5, -1), s);
        assert_eq!(left(s, 3), "aé€".as_bytes());
        assert_eq!(right(s, 2), "😀b".as_bytes());
        assert_eq!(right(s, 99), s);
        assert_eq!(codepoint(s, 4), 0x1F600);
        assert_eq!(codepoint(s, 6), -1);
        assert_eq!(from_codepoint(0x20AC), "€".as_bytes());
        assert_eq!(from_codepoint(0xD800), b"");
        // Invalid bytes count one each and are kept.
        let bad = [b'x', 0xFF, 0xC3, b'y'];
        assert_eq!(len(&bad), 4);
        assert_eq!(mid(&bad, 2, 2), [0xFF, 0xC3]);
        assert!(!is_valid(&bad));
        assert_eq!(codepoint(&bad, 2), 0xFF);
    }

    /// Every character's range listed up front: what the walking code must agree with.
    fn listed(s: &[u8]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut pos = 0;
        for chunk in s.utf8_chunks() {
            for (i, c) in chunk.valid().char_indices() {
                out.push((pos + i, pos + i + c.len_utf8()));
            }
            pos += chunk.valid().len();
            for _ in chunk.invalid() {
                out.push((pos, pos + 1));
                pos += 1;
            }
        }
        out
    }

    #[test]
    fn walking_agrees_with_the_full_list() {
        let texts: [&[u8]; 5] = [b"", "aé€😀b".as_bytes(), &[0xE2, 0x82, b'x', 0xF0, 0x9F, 0x98], &[0xFF, 0xFE, b'a'], "กข\u{301}".as_bytes()];
        for s in texts {
            let r = listed(s);
            assert_eq!(char_ranges(s).collect::<Vec<_>>(), r);
            assert_eq!(len(s), r.len());
            for start in -1..=r.len() as i64 + 2 {
                for count in -2..=r.len() as i64 + 2 {
                    let asked = count;
                    // what stands before the first character counts, as in MID$
                    let count = if start < 1 && count >= 0 { (count + start - 1).max(0) } else { count };
                    let first = (start.max(1) - 1) as usize;
                    let want = if first >= r.len() || count == 0 {
                        Vec::new()
                    } else {
                        let last = if count < 0 { r.len() } else { (first + count as usize).min(r.len()) };
                        s[r[first].0..r[last - 1].1].to_vec()
                    };
                    assert_eq!(mid(s, start, asked), want, "{s:?} {start} {asked}");
                }
                assert_eq!(codepoint(s, start), r.get((start - 1).max(-1) as usize).map_or(-1, |&(a, b)| match std::str::from_utf8(&s[a..b]) {
                    Ok(t) => i64::from(u32::from(t.chars().next().unwrap())),
                    Err(_) => i64::from(s[a]),
                }));
            }
            assert_eq!(mid(s, i64::MAX, i64::MAX), b"");
            assert_eq!(mid(s, 1, i64::MAX), s);
        }
    }

    #[test]
    fn case_and_normalization() {
        assert_eq!(upper("straße ǆ".as_bytes()), "STRASSE Ǆ".as_bytes());
        assert_eq!(lower("ÀÉÎ İ".as_bytes()), "àéî i̇".as_bytes());
        assert_eq!(upper(&[b'a', 0xFF]), [b'A', 0xFF]);
        let decomposed = "e\u{301}";
        assert_eq!(normalize(decomposed.as_bytes(), Form::Nfc), "é".as_bytes());
        assert_eq!(normalize("é".as_bytes(), Form::Nfd), decomposed.as_bytes());
        assert_eq!(normalize("ﬁ①".as_bytes(), Form::Nfkc), b"fi1");
        assert_eq!(Form::from_code(5), None);
    }

    #[test]
    fn cp437_round_trip() {
        let all: Vec<u8> = (0u8..=255).collect();
        let u = cp437_to_utf8(&all, true);
        assert_eq!(utf8_to_cp437(&u, b'?'), all);
        assert_eq!(cp437_to_utf8(&[0x01, 0x0D, 0x0A, 0x82, 0xDB], false), "\u{1}\r\né█".as_bytes());
        assert_eq!(cp437_to_utf8(&[0x01, 0x7F], true), "☺⌂".as_bytes());
        assert_eq!(utf8_to_cp437("Grüße €".as_bytes(), b'?'), [b'G', b'r', 0x81, 0xE1, b'e', b' ', b'?']);
        assert_eq!(utf8_to_cp437(&[0xFF], b'#'), b"#");
    }
}
