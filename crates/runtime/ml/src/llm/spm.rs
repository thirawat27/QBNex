//! SentencePiece-style byte-pair encoding: text with `▁` for its spaces, merged
//! by merge rank (a `tokenizer.json`) or by piece score (a SentencePiece model
//! as a GGUF file lists it), with `<0xNN>` byte tokens for characters the
//! vocabulary lacks. Both merges work from a priority queue over a linked list
//! of symbols, so a long text costs n log n, not n².

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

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
}

impl Spm {
    /// The text a stretch between special tokens becomes: spaces as `▁`, and a
    /// `▁` in front when the tokenizer wants one. `first`: the stretch starts the text.
    pub fn normalize(&self, part: &str, first: bool, out: &mut String) {
        out.clear();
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
