//! SentencePiece-style byte-pair encoding: text with `▁` for its spaces, merged
//! by merge rank (a `tokenizer.json`) or by piece score (a SentencePiece model
//! as a GGUF file lists it), with `<0xNN>` byte tokens for characters the
//! vocabulary lacks. Both merges work from a priority queue over a linked list
//! of symbols, so a long text costs n log n, not n².

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};
use std::sync::Arc;

/// The character SentencePiece writes for a space.
pub(crate) const SPACE: char = '\u{2581}';

/// When a `▁` goes in front of a piece of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Prepend {
    /// Never.
    #[default]
    Never,
    /// At the start of the text only, unless it already starts with a space.
    First,
    /// Before every stretch between special tokens, unless it starts with a space.
    Always,
    /// Before every stretch, even one that starts with a space (SentencePiece's
    /// dummy prefix, and the `Prepend` normalizer of a `tokenizer.json`).
    Forced,
}

/// How a SentencePiece-style tokenizer prepares and merges text.
#[derive(Clone, Debug, Default)]
pub(crate) struct Spm {
    pub prepend: Prepend,
    /// Cut the text before every `▁` and encode each word on its own.
    pub split_words: bool,
    /// Decoding drops one space at the very start (the one the prefix added).
    pub strip_lead: bool,
    /// Characters with no token become their `<0xNN>` byte tokens.
    pub byte_fallback: bool,
    pub unk: Option<u32>,
    /// Score of each token when merges go by score; NaN marks a token that is
    /// never the result of a merge (control, unused, byte). Empty: merges go by rank.
    pub scores: Vec<f32>,
    /// The text is cut by Unigram (the cut whose pieces' scores add up highest)
    /// rather than merged, as T5's SentencePiece models do.
    pub unigram: bool,
    /// Unigram's longest piece in bytes, and the score of a character it has no piece for.
    pub max_piece: usize,
    pub unk_score: f32,
    /// The model's normalization rules (NFKC and the like), applied first.
    pub charsmap: Option<Arc<Charsmap>>,
    /// Spaces at either end go and runs of spaces become one (SentencePiece's
    /// `remove_extra_whitespaces`).
    pub squeeze: bool,
}

impl Spm {
    /// The text a stretch between special tokens becomes: spaces as `▁`, and a
    /// `▁` in front when the tokenizer wants one. `first`: the stretch starts the text.
    pub fn normalize(&self, part: &str, first: bool, out: &mut String) {
        out.clear();
        let cleaned;
        let part = if self.charsmap.is_some() || self.squeeze {
            cleaned = self.clean(part);
            cleaned.as_str()
        } else {
            part
        };
        if part.is_empty() {
            return;
        }
        let spaced = part.starts_with([' ', SPACE]);
        let lead = match self.prepend {
            Prepend::Never => false,
            Prepend::First => first && !spaced,
            Prepend::Always => !spaced,
            Prepend::Forced => true,
        };
        if lead {
            out.push(SPACE);
        }
        for (i, chunk) in part.split(' ').enumerate() {
            if i > 0 {
                out.push(SPACE);
            }
            out.push_str(chunk);
        }
    }

    /// The text through the normalization rules, longest rule first at each
    /// place as SentencePiece applies them, then its spaces squeezed when the
    /// tokenizer wants that.
    fn clean(&self, part: &str) -> String {
        let mut s = String::with_capacity(part.len());
        match &self.charsmap {
            Some(map) => {
                let bytes = part.as_bytes();
                let mut i = 0;
                while i < bytes.len() {
                    let rule = map.longest(&bytes[i..]).filter(|&(len, _)| part.is_char_boundary(i + len)).and_then(|(len, to)| std::str::from_utf8(to).ok().map(|t| (len, t)));
                    match rule {
                        Some((len, to)) => {
                            s.push_str(to);
                            i += len;
                        }
                        None => {
                            let c = part[i..].chars().next().unwrap_or(' ');
                            s.push(c);
                            i += c.len_utf8();
                        }
                    }
                }
            }
            None => s.push_str(part),
        }
        if !self.squeeze {
            return s;
        }
        let mut out = String::with_capacity(s.len());
        for word in s.split(' ').filter(|w| !w.is_empty()) {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
        out
    }
}

/// SentencePiece's normalization rules as a model stores them
/// (`precompiled_charsmap`): a double-array trie over the UTF-8 of the text
/// they apply to, whose values point into a block of zero-ended replacements.
#[derive(Debug)]
pub(crate) struct Charsmap {
    trie: Vec<u32>,
    text: Vec<u8>,
}

impl Charsmap {
    pub fn parse(b: &[u8]) -> Result<Charsmap, String> {
        let bad = || "the normalization rules (precompiled_charsmap) are cut short or damaged".to_string();
        let size = u32::from_le_bytes(b.get(..4).ok_or_else(bad)?.try_into().map_err(|_| bad())?) as usize;
        if !size.is_multiple_of(4) || b.len() < 4 + size {
            return Err(bad());
        }
        let trie = b[4..4 + size].as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
        Ok(Charsmap { trie, text: b[4 + size..].to_vec() })
    }

    /// The longest rule that matches the start of `s`: the bytes it takes and
    /// what they become.
    fn longest(&self, s: &[u8]) -> Option<(usize, &[u8])> {
        let units = &self.trie;
        // a unit's next offset, its label and whether a value hangs off it
        let offset = |u: u32| ((u >> 10) << ((u & (1 << 9)) >> 6)) as usize;
        let mut pos = offset(*units.first()?);
        let mut best = None;
        for (i, &c) in s.iter().enumerate() {
            if c == 0 {
                break;
            }
            pos ^= c as usize;
            let Some(&u) = units.get(pos) else { break };
            if u & ((1 << 31) | 0xFF) != c as u32 {
                break;
            }
            pos ^= offset(u);
            if (u >> 8) & 1 == 1 {
                let Some(&leaf) = units.get(pos) else { break };
                best = Some((i + 1, (leaf & 0x7FFF_FFFF) as usize));
            }
        }
        let (len, at) = best?;
        let rest = self.text.get(at..)?;
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        Some((len, &rest[..end]))
    }
}

/// Standard base64 (how a `tokenizer.json` writes the normalization rules).
pub(crate) fn base64(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|&c| c != b'=' && !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(format!("{:?} is not a base64 character", c as char)),
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

/// Unigram's cut of `text`: of all the ways to cut it into pieces of the
/// vocabulary, the one whose scores add up highest (on a tie, the one whose
/// last piece starts first, as SentencePiece picks). A character no piece
/// starts with is unknown at `unk_score`; a run of unknown characters stays
/// one piece. Gives (start, length, token or None for unknown).
pub(crate) fn unigram(text: &str, vocab: &HashMap<String, u32>, scores: &[f32], max_piece: usize, unk_score: f32, out: &mut Vec<(usize, usize, Option<u32>)>) {
    out.clear();
    let n = text.len();
    if n == 0 {
        return;
    }
    // best[end] = (score of the best cut of text[..end], where its last piece starts, that piece)
    let mut best: Vec<(f32, usize, Option<u32>)> = vec![(f32::NEG_INFINITY, 0, None); n + 1];
    best[0].0 = 0.0;
    for (s, c) in text.char_indices() {
        let base = best[s].0;
        if base == f32::NEG_INFINITY {
            continue;
        }
        let first_end = s + c.len_utf8();
        let mut single = false;
        let mut e = first_end;
        loop {
            if let Some(&id) = vocab.get(&text[s..e])
                && let Some(&score) = scores.get(id as usize)
                && !score.is_nan()
            {
                single |= e == first_end;
                if base + score > best[e].0 {
                    best[e] = (base + score, s, Some(id));
                }
            }
            match text[e..].chars().next() {
                Some(ch) if e + ch.len_utf8() - s <= max_piece => e += ch.len_utf8(),
                _ => break,
            }
        }
        if !single && base + unk_score > best[first_end].0 {
            best[first_end] = (base + unk_score, s, None);
        }
    }
    let mut end = n;
    while end > 0 {
        let (_, start, id) = best[end];
        out.push((start, end - start, id));
        end = start;
    }
    out.reverse();
    // unknown characters next to each other make one unknown piece
    let mut k = 0;
    for i in 0..out.len() {
        if k > 0 && out[i].2.is_none() && out[k - 1].2.is_none() {
            out[k - 1].1 += out[i].1;
        } else {
            out[k] = out[i];
            k += 1;
        }
    }
    out.truncate(k);
}

/// The text cut before every `▁` (each `▁` starts the word after it).
pub(crate) fn words(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, _) in s.match_indices(SPACE) {
        if i > start {
            out.push(&s[start..i]);
            start = i;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

const NONE: usize = usize::MAX;
const DEAD: u32 = u32::MAX;

/// Merges adjacent symbols by merge rank, the lowest rank first and the
/// leftmost among equal ranks, until no pair has a merge (what Hugging Face's
/// BPE and GPT-2's encoder both give). `merges`: (left, right) -> (rank, merged).
pub(crate) fn rank_merge(syms: &mut Vec<u32>, merges: &HashMap<(u32, u32), (u32, u32)>) {
    let n = syms.len();
    if n < 2 {
        return;
    }
    let mut next: Vec<usize> = (1..=n).collect();
    next[n - 1] = NONE;
    let mut prev: Vec<usize> = (0..n).map(|i| i.wrapping_sub(1)).collect();
    let mut heap = BinaryHeap::with_capacity(n);
    for i in 0..n - 1 {
        if let Some(&(r, m)) = merges.get(&(syms[i], syms[i + 1])) {
            heap.push(Reverse((r, i, syms[i], syms[i + 1], m)));
        }
    }
    while let Some(Reverse((_, i, a, b, m))) = heap.pop() {
        let j = next[i];
        // an entry is stale once either symbol has changed
        if j == NONE || syms[i] != a || syms[j] != b {
            continue;
        }
        syms[i] = m;
        syms[j] = DEAD;
        let k = next[j];
        next[i] = k;
        if k != NONE {
            prev[k] = i;
            if let Some(&(r, mm)) = merges.get(&(m, syms[k])) {
                heap.push(Reverse((r, i, m, syms[k], mm)));
            }
        }
        let p = prev[i];
        if p != NONE
            && let Some(&(r, mm)) = merges.get(&(syms[p], m))
        {
            heap.push(Reverse((r, p, syms[p], m, mm)));
        }
    }
    syms.retain(|&s| s != DEAD);
}

#[derive(Clone, Copy)]
struct Sym {
    start: usize,
    len: usize,
    prev: usize,
    next: usize,
}

struct Bigram {
    score: f32,
    left: usize,
    size: usize,
}

impl PartialEq for Bigram {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Bigram {}
impl PartialOrd for Bigram {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Bigram {
    /// The higher score first, then the one further left. Scores compare as
    /// numbers (so -0.0 ties with 0.0, as in SentencePiece and llama.cpp).
    fn cmp(&self, o: &Self) -> Ordering {
        self.score.partial_cmp(&o.score).unwrap_or(Ordering::Equal).then_with(|| o.left.cmp(&self.left))
    }
}

/// SentencePiece's BPE by score: start from the characters of `text` and keep
/// merging the adjacent pair whose joined text is the token with the highest
/// score (leftmost among equal scores). Gives the byte ranges (start, length)
/// of the pieces left.
pub(crate) fn score_merge(text: &str, vocab: &HashMap<String, u32>, scores: &[f32], out: &mut Vec<(usize, usize)>) {
    out.clear();
    let mut syms: Vec<Sym> = Vec::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        let k = syms.len();
        syms.push(Sym { start: i, len: c.len_utf8(), prev: k.wrapping_sub(1), next: k + 1 });
    }
    let Some(last) = syms.last_mut() else { return };
    last.next = NONE;
    let mut heap = BinaryHeap::with_capacity(syms.len());
    let bigram = |syms: &[Sym], left: usize, heap: &mut BinaryHeap<Bigram>| {
        if left == NONE {
            return;
        }
        let right = syms[left].next;
        if right == NONE {
            return;
        }
        let (a, b) = (syms[left], syms[right]);
        if let Some(&id) = vocab.get(&text[a.start..b.start + b.len])
            && let Some(&score) = scores.get(id as usize)
            && !score.is_nan()
        {
            heap.push(Bigram { score, left, size: a.len + b.len });
        }
    };
    for i in 1..syms.len() {
        bigram(&syms, i - 1, &mut heap);
    }
    while let Some(g) = heap.pop() {
        let l = g.left;
        let r = syms[l].next;
        // stale once either side has been merged into something else
        if r == NONE || syms[l].len == 0 || syms[r].len == 0 || syms[l].len + syms[r].len != g.size {
            continue;
        }
        syms[l].len += syms[r].len;
        syms[r].len = 0;
        let nx = syms[r].next;
        syms[l].next = nx;
        if nx != NONE {
            syms[nx].prev = l;
        }
        bigram(&syms, syms[l].prev, &mut heap);
        bigram(&syms, l, &mut heap);
    }
    let mut i = 0;
    while i != NONE {
        out.push((syms[i].start, syms[i].len));
        i = syms[i].next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_merge_takes_the_lowest_rank_leftmost() {
        // a=0 b=1 ab=2 bb=3; "abb": (a,b) rank 0 wins over (b,b) rank 1
        let merges = HashMap::from([((0, 1), (0, 2)), ((1, 1), (1, 3))]);
        let mut s = vec![0, 1, 1];
        rank_merge(&mut s, &merges);
        assert_eq!(s, [2, 1]);
        // "bbb": the left pair goes first
        let mut s = vec![1, 1, 1];
        rank_merge(&mut s, &merges);
        assert_eq!(s, [3, 1]);
    }

    #[test]
    fn words_cut_before_each_space_mark() {
        assert_eq!(words("▁a▁▁b"), ["▁a", "▁", "▁b"]);
        assert_eq!(words("ab▁c"), ["ab", "▁c"]);
        assert!(words("").is_empty());
    }
}
