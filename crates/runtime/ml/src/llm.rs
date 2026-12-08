//! Language models: tokenizers, attention and Transformer blocks, text generation,
//! and loading GPT-2 style weights.
//!
//! - [`Tokenizer`]: characters ([`Tokenizer::chars`]) or GPT-2's byte-level BPE
//!   ([`Tokenizer::load`] reads `vocab.json` + `merges.txt` or a Hugging Face
//!   `tokenizer.json`; [`Tokenizer::train_bpe`] learns one from a text).
//! - [`gpt`]: a GPT as an [`nn::Model`] (token and position embeddings,
//!   Transformer blocks, a final layer norm, scores from the token embedding),
//!   so the optimizers, saving and loading and the training loop of [`nn`] work
//!   on it. The attention and block layers themselves live in [`nn`].
//! - [`load_gpt2`] / [`save_gpt2`]: Hugging Face GPT-2 folders (`config.json` +
//!   `model.safetensors`).
//! - [`load::load_model`]: any supported model (a Hugging Face folder or a
//!   GGUF file) with its tokenizer and chat template.
//! - [`generate`]: greedy or sampled continuation (temperature, top-k, top-p),
//!   computed without a gradient graph and with a key/value cache;
//!   [`GenSession`] gives the same tokens a piece of text at a time.
//! - [`bot::LocalBot`]: a conversation with a local model.
//! - [`train_text`] / [`eval_text`]: steps on random windows of a token sequence.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use serde_json::{Map, Value};

use crate::autograd::{Graph, Unary};
use crate::nn::{self, Block, Layer, Loss, Model, Optimizer};
use crate::tensor::{Tensor, fmt_shape};
use crate::{MlError, Result, bail, rng};

mod arch;
pub mod bot;
pub mod decoder;
pub mod gguf;
mod gpu;
pub(crate) mod iq_tables;
pub mod load;
pub mod serve;
mod spm;
pub mod t5;
pub mod template;
pub mod weights;

pub use arch::*;
pub use decoder::{Decoder, DecoderCache};
pub use weights::{Matrix, WKind, kind_from_ggml};

use rayon::prelude::*;

// ---------------------------------------------------------------- text classes

// Unicode letters (general category L) above ASCII, from Unicode 15.0 as
// "gap.length" pairs in hex: each range starts `gap` after the end of the one
// before and runs `length` more code points. GPT-2's pattern splits on `\p{L}`,
// and Rust's `is_alphabetic` also counts marks (Thai vowel signs, for one), so
// the table is needed to cut text where Python's tokenizers cut it.
const LETTERS: &str = concat!(
    "aa.0,a.0,4.0,5.16,1.1e,1.1c9,4.b,e.4,7.0,1.0,81.4,1.1,2.3,1.0,6.0,1.2,1.0,1.13,1.52,1.8a,8.a5,",
    "1.25,2.0,6.28,47.1a,4.3,2d.2a,23.1,1.62,1.0,f.1,7.1,a.2,2.0,10.0,1.1d,1d.58,b.0,18.20,9.1,4.0,",
    "5.15,4.0,9.0,3.0,17.18,7.a,5.17,1.5,11.29,3a.35,3.0,12.0,7.9,f.f,4.7,2.1,2.15,1.6,1.0,3.3,3.0,",
    "10.0,d.1,1.2,e.1,a.0,8.5,4.1,2.15,1.6,1.1,1.1,1.1,1f.3,1.0,13.2,10.8,1.2,1.15,1.6,1.1,1.4,3.0,",
    "12.0,f.1,17.0,b.7,2.1,2.15,1.6,1.1,1.4,3.0,1e.1,1.2,f.0,11.0,1.5,3.2,1.3,3.1,1.0,1.1,3.1,3.2,3.b,",
    "16.0,34.7,1.2,1.16,1.f,3.0,1a.2,2.0,2.1,1e.0,4.7,1.2,1.16,1.9,1.4,3.0,1f.1,1.1,f.1,11.8,1.2,1.28,",
    "2.0,10.0,5.2,8.2,18.5,5.11,3.17,1.8,1.0,2.6,3a.2f,1.1,c.6,3a.1,1.0,1.4,1.17,1.0,1.9,1.1,9.0,2.4,",
    "1.0,15.3,20.0,3f.7,1.23,1b.4,73.2a,14.0,10.5,4.3,3.0,3.1,7.2,4.c,c.0,11.25,1.0,5.0,2.2a,1.14c,",
    "1.3,2.6,1.0,1.3,2.28,1.3,2.20,1.3,2.6,1.0,1.3,2.e,1.38,1.3,2.42,25.f,10.55,2.5,3.26b,2.10,1.19,",
    "5.4a,6.7,7.11,d.12,e.11,e.c,1.2,f.33,23.0,4.0,43.58,7.4,2.21,1.0,5.45,a.1e,31.1d,2.4,b.2b,4.19,",
    "36.16,9.34,52.0,5d.2e,11.7,36.1d,d.1,a.2b,1a.23,29.2,a.23,2.8,7.2a,2.2,29.3,1.5,1.1,3.0,5.bf,",
    "40.115,2.5,2.25,2.5,2.7,1.0,1.0,1.0,1.1e,2.34,1.6,1.0,3.2,1.6,3.3,2.5,4.c,5.2,1.6,74.0,d.0,10.c,",
    "65.0,4.0,2.9,1.0,3.4,6.0,1.0,1.0,1.3,1.a,2.3,5.4,4.0,34.1,a7b.e4,6.3,3.1,c.25,1.0,5.0,2.37,7.0,",
    "10.16,9.6,1.6,1.6,1.6,1.6,1.6,1.6,1.6,50.0,1d5.1,2a.4,5.1,4.55,6.2,1.59,1.3,5.2a,1.5d,11.1f,30.f,",
    "200.19bf,40.568c,43.2d,2.10c,3.f,a.1,14.2e,10.1e,2.45,31.8,2.66,2.3f,5.1,1.0,1.4,18.f,1.2,1.3,",
    "1.16,1d.33,e.31,3e.5,3.0,1.1,b.1b,a.16,19.1c,7.2e,1c.0,10.4,1.9,a.4,1.28,17.2,1.7,14.16,3.0,3.31,",
    "1.0,3.1,2.4,2.0,1.0,18.2,2.a,7.2,c.5,2.5,2.5,9.6,1.6,1.2a,1.d,6.72,1d.2ba3,c.16,4.30,2104.16d,",
    "2.69,26.6,c.4,5.0,1.9,1.c,1.4,1.0,1.1,1.1,1.6b,21.16a,12.3f,2.35,28.b,74.4,1.86,24.19,6.19,b.58,",
    "3.5,2.5,2.5,2.2,23.b,1.19,1.12,1.1,1.e,2.d,22.7a,185.1c,3.30,2f.1f,d.13,1.7,6.25,a.1d,2.23,4.7,",
    "30.9d,12.23,4.23,4.27,8.33,c.a,1.e,1.6,1.1,1.a,1.e,1.6,1.1,43.136,9.15,a.7,18.5,1.29,1.8,45.5,",
    "2.0,1.2b,1.1,3.0,2.16,a.16,9.1e,41.12,1.1,a.15,a.19,46.37,6.1,40.0,f.3,1.2,1.1c,2a.1c,3.1c,23.7,",
    "1.1b,1b.35,a.15,a.12,d.11,6e.48,37.32,d.32,d.23,15c.29,6.1,4e.1c,a.0,8.15,2a.11,2e.14,1b.16,c.34,",
    "39.1,2.0,d.2c,20.18,1a.23,1d.0,2.0,8.22,3.0,c.2f,e.3,15.0,1.0,23.11,1.18,13.1,3f.6,1.0,1.3,1.e,",
    "1.9,7.2e,26.7,2.1,2.15,1.6,1.1,1.4,3.0,12.0,c.4,9e.34,12.3,14.2,1e.2f,14.1,1.0,b8.2e,29.3,24.2f,",
    "14.0,3b.2a,d.0,47.1a,25.6,b9.2b,74.3f,1f.7,2.0,2.7,1.1,1.17,f.0,1.0,5e.7,2.26,10.0,1.0,1c.0,a.27,",
    "7.0,15.0,b.2d,13.0,12.48,107.8,1.24,11.0,31.1d,70.6,1.1,1.25,15.0,19.5,1.1,1.1f,e.0,147.12,f.0,",
    "1.c,1.21,7c.0,4f.399,e6.c3,a4c.60,f.42f,11.5,fb9.246,21b9.238,7.1e,11.4e,11.1d,12.2f,10.3,1f.14,",
    "5.12,2b0.3f,80.4a,5.0,42.c,40.1,1.0,1c.17f7,8.4d5,2a.8,22e7.3,1.6,1.1,1.122,f.0,1d.2,2.0,e.3,",
    "8.18b,904.6a,5.c,3.8,7.9,1766.54,1.46,1.1,2.0,2.1,2.3,1.b,1.0,1.6,1.40,1.3,2.7,1.6,1.1b,1.3,1.4,",
    "1.0,3.6,1.153,2.18,1.18,1.1e,1.18,1.1e,1.18,1.1e,1.18,1.1e,1.18,1.7,734.1e,6.5,105.3d,92.2c,a.6,",
    "10.0,141.1d,12.2b,1e4.1b,2f4.6,1.3,1.1,1.e,1.c4,3b.43,7.0,4b4.3,1.1a,1.1,1.0,2.0,1.9,1.3,1.0,1.0,",
    "6.0,4.0,1.0,1.0,1.2,1.1,1.0,2.0,1.0,1.0,1.0,1.0,1.1,1.0,2.3,1.6,1.3,1.3,1.0,1.9,1.10,5.2,1.4,",
    "1.10,1144.a6df,20.1039,6.dd,2.1681,e.1d30,c1f.21d,5e2.134a,5.105f",
);

fn letter_ranges() -> &'static [(u32, u32)] {
    static RANGES: OnceLock<Vec<(u32, u32)>> = OnceLock::new();
    RANGES.get_or_init(|| {
        let mut out = Vec::new();
        let mut prev: i64 = -1;
        for part in LETTERS.split(',') {
            let (gap, len) = part.split_once('.').expect("letter table entry");
            let start = prev + 1 + i64::from_str_radix(gap, 16).expect("letter table gap");
            let end = start + i64::from_str_radix(len, 16).expect("letter table length");
            out.push((start as u32, end as u32));
            prev = end;
        }
        out
    })
}

/// `\p{L}`: a Unicode letter (marks and letter-numbers are not).
fn is_letter(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphabetic();
    }
    let u = c as u32;
    letter_ranges()
        .binary_search_by(|&(a, b)| {
            if b < u {
                std::cmp::Ordering::Less
            } else if a > u {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// `\p{N}`: Rust's `is_numeric` is exactly the N categories (Nd, Nl, No).
fn is_number(c: char) -> bool {
    if c.is_ascii() { c.is_ascii_digit() } else { c.is_numeric() }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Letter,
    Number,
    Space,
    Other,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if is_letter(c) {
        Class::Letter
    } else if is_number(c) {
        Class::Number
    } else {
        Class::Other
    }
}

/// Splits text the way GPT-2's pattern does before BPE:
/// `'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+`.
/// The pieces joined give the text back.
pub fn gpt2_pieces(text: &str) -> Vec<&str> {
    let cs: Vec<(usize, char)> = text.char_indices().collect();
    let n = cs.len();
    let byte = |i: usize| if i < n { cs[i].0 } else { text.len() };
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let c = cs[i].1;
        let j = if let Some(len) = contraction(&text[cs[i].0..]) {
            i + len
        } else {
            // a single space joins the word, number or punctuation run after it
            let body = if c == ' ' && i + 1 < n && class(cs[i + 1].1) != Class::Space { i + 1 } else { i };
            let k = class(cs[body].1);
            if k != Class::Space {
                let mut j = body + 1;
                while j < n && class(cs[j].1) == k {
                    j += 1;
                }
                j
            } else {
                let mut j = i + 1;
                while j < n && cs[j].1.is_whitespace() {
                    j += 1;
                }
                // `\s+(?!\S)`: a run before a word leaves its last space to that word
                if j < n && j - i >= 2 { j - 1 } else { j }
            }
        };
        out.push(&text[byte(i)..byte(j)]);
        i = j;
    }
    out
}

/// Splits text the way Llama 3's pattern does, or Qwen2's when `single_digits`
/// (`\p{N}` in place of `\p{N}{1,3}`):
/// `(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}{1,3}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+`.
/// The pieces joined give the text back.
pub fn llama3_pieces(text: &str, single_digits: bool) -> Vec<&str> {
    let cs: Vec<(usize, char, Class)> = text.char_indices().map(|(i, c)| (i, c, class(c))).collect();
    let n = cs.len();
    let byte = |i: usize| if i < n { cs[i].0 } else { text.len() };
    let newline = |i: usize| matches!(cs[i].1, '\r' | '\n');
    let run = |from: usize, k: Class| {
        let mut j = from;
        while j < n && cs[j].2 == k {
            j += 1;
        }
        j
    };
    let most_digits = if single_digits { 1 } else { 3 };
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let (_, c, k) = cs[i];
        let j = if let Some(len) = (c == '\'').then(|| contraction_any_case(&text[byte(i) + 1..])).flatten() {
            i + 1 + len
        } else if k == Class::Letter || (k != Class::Number && !newline(i) && i + 1 < n && cs[i + 1].2 == Class::Letter) {
            // letters, with one character before them that is not a line break or a number
            run(i + 1, Class::Letter)
        } else if k == Class::Number {
            let mut j = i + 1;
            while j < n && j - i < most_digits && cs[j].2 == Class::Number {
                j += 1;
            }
            j
        } else if k == Class::Other || (c == ' ' && i + 1 < n && cs[i + 1].2 == Class::Other) {
            // punctuation, a space before it allowed, and the line breaks after it
            let mut j = run(i + 1, Class::Other);
            while j < n && newline(j) {
                j += 1;
            }
            j
        } else {
            let end = run(i + 1, Class::Space);
            match (i..end).rev().find(|&p| newline(p)) {
                // `\s*[\r\n]+`: up to the last line break of the run
                Some(p) => p + 1,
                // `\s+(?!\S)`: a run before a word leaves its last space to that word
                None if end < n && end - i >= 2 => end - 1,
                None => end,
            }
        };
        out.push(&text[byte(i)..byte(j)]);
        i = j;
    }
    out
}

/// Length of a contraction (`s`, `LL`, `re`, ...) in any case at the start of
/// `rest`, the text after an apostrophe.
fn contraction_any_case(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    let at = |i: usize| b.get(i).map(u8::to_ascii_lowercase);
    match (at(0)?, at(1)) {
        (b's' | b't' | b'm' | b'd', _) => Some(1),
        (b'r' | b'v', Some(b'e')) | (b'l', Some(b'l')) => Some(2),
        _ => None,
    }
}

/// The split patterns of the tokenizer.json files, character for character.
const GPT2_PATTERN: &str = r"'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+";
const LLAMA3_PATTERN: &str = r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}{1,3}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+";
const QWEN2_PATTERN: &str = r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+";

/// The steps of a tokenizer.json part: the part itself, or the list of a `Sequence`.
fn steps<'a>(v: &'a Value, list: &str) -> Vec<&'a Value> {
    match v["type"].as_str() {
        Some("Sequence") => v[list].as_array().map(|a| a.iter().collect()).unwrap_or_default(),
        Some(_) => vec![v],
        None => Vec::new(),
    }
}

/// How a tokenizer.json cuts and prepares text: from its pre-tokenizer, its
/// normalizer (SentencePiece's spaces as `▁`) and its decoder.
fn read_split(v: &Value) -> Result<(Split, spm::Spm)> {
    let mut sp = spm::Spm::default();
    let mut meta = false;
    for n in steps(&v["normalizer"], "normalizers") {
        match n["type"].as_str() {
            Some("Replace") if n["pattern"]["String"] == " " && n["content"] == "\u{2581}" => meta = true,
            Some("Prepend") if n["prepend"] == "\u{2581}" => sp.prepend = spm::Prepend::Forced,
            // SentencePiece's own rules (T5's NFKC and the like)
            Some("Precompiled") => {
                let b = spm::base64(n["precompiled_charsmap"].as_str().unwrap_or("")).map_err(|e| MlError(format!("precompiled_charsmap: {e}")))?;
                if !b.is_empty() {
                    sp.charsmap = Some(Arc::new(spm::Charsmap::parse(&b).map_err(MlError)?));
                }
            }
            // how converters write SentencePiece's removal of extra spaces
            Some("Replace") if n["pattern"]["Regex"] == " {2,}" => sp.squeeze = true,
            _ => {}
        }
    }
    let mut split = None;
    let mut byte_level_regex = None;
    for p in steps(&v["pre_tokenizer"], "pretokenizers") {
        match p["type"].as_str().unwrap_or("") {
            // cutting at whitespace (before the Metaspace step) drops spaces at the ends and squeezes runs of them
            "WhitespaceSplit" => sp.squeeze = true,
            "ByteLevel" => byte_level_regex = Some(p["use_regex"].as_bool().unwrap_or(true)),
            "Split" => {
                let pat = p["pattern"]["Regex"].as_str().or_else(|| p["pattern"]["String"].as_str()).unwrap_or("");
                split = Some(match pat {
                    LLAMA3_PATTERN => Split::Llama3,
                    QWEN2_PATTERN => Split::Qwen2,
                    GPT2_PATTERN => Split::Gpt2,
                    _ => bail!("pre-tokenizer pattern is not supported: {}", pat.chars().take(60).collect::<String>()),
                });
            }
            "Metaspace" => {
                meta = true;
                sp.prepend = match p["prepend_scheme"].as_str() {
                    Some("first") => spm::Prepend::First,
                    Some("never") => spm::Prepend::Never,
                    Some(_) => spm::Prepend::Always,
                    None if p["add_prefix_space"].as_bool().unwrap_or(true) => spm::Prepend::Always,
                    None => spm::Prepend::Never,
                };
                sp.split_words = p["split"].as_bool().unwrap_or(true);
            }
            other => bail!("pre-tokenizer {other} is not supported"),
        }
    }
    for d in steps(&v["decoder"], "decoders") {
        match d["type"].as_str() {
            Some("Strip") if d["content"] == " " && d["start"].as_u64().unwrap_or(0) > 0 => sp.strip_lead = true,
            Some("Metaspace") => sp.strip_lead = d["prepend_scheme"].as_str().map_or(d["add_prefix_space"].as_bool().unwrap_or(true), |s| s != "never"),
            _ => {}
        }
    }
    if meta {
        return Ok((Split::Metaspace, sp));
    }
    match (split, byte_level_regex) {
        (Some(s), _) => Ok((s, sp)),
        (None, Some(false)) => bail!("a ByteLevel pre-tokenizer without a split pattern is not supported"),
        // GPT-2's own files, or no pre-tokenizer named
        (None, _) => Ok((Split::Gpt2, sp)),
    }
}

/// Length in characters of an English contraction (`'s`, `'ll`, ...) at the start of `s`.
fn contraction(s: &str) -> Option<usize> {
    let rest = s.strip_prefix('\'')?;
    ["s", "t", "re", "ve", "m", "ll", "d"].iter().find(|p| rest.starts_with(*p)).map(|p| 1 + p.len())
}

/// GPT-2's map from bytes to printable characters (so a byte-level vocabulary is
/// text): printable Latin-1 bytes stay, the others move to U+0100 and up.
pub fn bytes_to_unicode() -> [char; 256] {
    let mut map = ['\0'; 256];
    let mut n = 0u32;
    for (b, slot) in map.iter_mut().enumerate() {
        let b = b as u32;
        let printable = (0x21..=0x7E).contains(&b) || (0xA1..=0xAC).contains(&b) || (0xAE..=0xFF).contains(&b);
        let code = if printable {
            b
        } else {
            n += 1;
            255 + n
        };
        *slot = char::from_u32(code).expect("byte map");
    }
    map
}

// ---------------------------------------------------------------- tokenizers

const END_OF_TEXT: &str = "<|endoftext|>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One token per character.
    Chars,
    /// GPT-2's byte-level byte-pair encoding.
    Bpe,
    /// SentencePiece's byte-pair encoding: tokens are text with `▁` for a
    /// space, and a character the vocabulary lacks becomes `<0xNN>` byte tokens
    /// (a `tokenizer.json` with `byte_fallback`, or a GGUF "llama" vocabulary).
    Spm,
}

/// How text is cut into pieces before byte-pair encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// GPT-2's pattern.
    Gpt2,
    /// Llama 3's pattern (numbers in runs of up to three digits).
    Llama3,
    /// Qwen2's pattern (Llama 3's with every digit on its own).
    Qwen2,
    /// SentencePiece's: spaces become `▁` and the text is not cut.
    Metaspace,
}

/// Text to token numbers and back.
#[derive(Clone, Debug)]
pub struct Tokenizer {
    kind: Kind,
    /// Token number -> token (byte-level BPE tokens are in GPT-2's byte-as-character form).
    tokens: Vec<String>,
    vocab: HashMap<String, u32>,
    /// (left, right) -> (rank, merged token).
    merges: HashMap<(u32, u32), (u32, u32)>,
    /// The merges in rank order, as text (what `merges.txt` holds).
    merge_list: Vec<(String, String)>,
    /// Tokens matched whole in the text before it is split (`<|endoftext|>`), longest first.
    specials: Vec<(String, u32)>,
    /// The token of each byte, when the vocabulary has one.
    byte_token: [Option<u32>; 256],
    char_byte: HashMap<char, u8>,
    /// Pieces already encoded (text repeats words a lot).
    cache: RefCell<HashMap<String, Vec<u32>>>,
    /// The token a model expects first, and whether a prompt gets it.
    bos: Option<u32>,
    add_bos: bool,
    /// The end-of-text token named by the folder's files, when they name one.
    eos_named: Option<u32>,
    /// More tokens that end a reply (`generation_config.json`'s `eos_token_id`).
    extra_stops: Vec<u32>,
    /// How text is cut before BPE.
    split: Split,
    /// SentencePiece's settings (for [`Kind::Spm`]).
    spm: spm::Spm,
    /// The Jinja chat template the model's files carry, if any.
    chat_template: Option<String>,
}

/// Tokens that end a turn of a chat in the families' templates.
const END_OF_TURN: [&str; 6] = ["<|eot_id|>", "<|im_end|>", "<end_of_turn>", "<|end|>", "<|eot|>", "<|end_of_text|>"];

/// Unused token numbers a vocabulary may skip (added tokens placed past the
/// end); the table of tokens is as long as the largest number.
const MAX_TOKEN_GAPS: usize = 1 << 16;

impl Tokenizer {
    fn base(kind: Kind, vocab: HashMap<String, u32>) -> Result<Tokenizer> {
        let size = vocab.values().map(|&i| i as usize + 1).max().unwrap_or(0);
        if size > vocab.len() + MAX_TOKEN_GAPS {
            bail!("the vocabulary numbers a token {} but holds only {} tokens", size - 1, vocab.len());
        }
        let mut tokens = vec![String::new(); size];
        for (t, &i) in &vocab {
            tokens[i as usize] = t.clone();
        }
        let map = bytes_to_unicode();
        let mut byte_token = [None; 256];
        let mut char_byte = HashMap::new();
        for (b, &ch) in map.iter().enumerate() {
            byte_token[b] = vocab.get(&ch.to_string()).copied();
            char_byte.insert(ch, b as u8);
        }
        Ok(Tokenizer {
            kind,
            tokens,
            vocab,
            merges: HashMap::new(),
            merge_list: Vec::new(),
            specials: Vec::new(),
            byte_token,
            char_byte,
            cache: RefCell::new(HashMap::new()),
            bos: None,
            add_bos: false,
            eos_named: None,
            extra_stops: Vec::new(),
            split: Split::Gpt2,
            spm: spm::Spm::default(),
            chat_template: None,
        })
    }

    /// One token per distinct character of `text`, in character order (nanoGPT's
    /// Shakespeare tokenizer).
    pub fn chars(text: &str) -> Result<Tokenizer> {
        let mut set: Vec<char> = text.chars().collect::<HashSet<char>>().into_iter().collect();
        set.sort_unstable();
        if set.is_empty() {
            bail!("a character tokenizer needs a text with at least one character");
        }
        let vocab = set.iter().enumerate().map(|(i, c)| (c.to_string(), i as u32)).collect();
        Tokenizer::base(Kind::Chars, vocab)
    }

    /// A byte-level BPE from its vocabulary and merges (GPT-2's `vocab.json` and
    /// `merges.txt`). Tokens written like `<|endoftext|>` and those in `specials`
    /// are matched whole in the text.
    pub fn bpe(vocab: HashMap<String, u32>, merges: Vec<(String, String)>, specials: &[String]) -> Result<Tokenizer> {
        let mut t = Tokenizer::base(Kind::Bpe, vocab)?;
        for (rank, (a, b)) in merges.iter().enumerate() {
            let (Some(&ia), Some(&ib)) = (t.vocab.get(a), t.vocab.get(b)) else {
                bail!("merge {} \"{a} {b}\" names a token that is not in the vocabulary", rank + 1);
            };
            let Some(&m) = t.vocab.get(&format!("{a}{b}")) else {
                bail!("merge {} \"{a} {b}\" makes \"{a}{b}\", which is not in the vocabulary", rank + 1);
            };
            t.merges.entry((ia, ib)).or_insert((rank as u32, m));
        }
        t.merge_list = merges;
        let mut sp: Vec<(String, u32)> = t.vocab.iter().filter(|(s, _)| s.starts_with("<|") && s.ends_with("|>") && s.len() > 4).map(|(s, &i)| (s.clone(), i)).collect();
        for s in specials {
            if let Some(&i) = t.vocab.get(s)
                && !sp.iter().any(|(x, _)| x == s)
            {
                sp.push((s.clone(), i));
            }
        }
        sp.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        t.specials = sp;
        Ok(t)
    }

    /// Reads a tokenizer from a folder (or one of its files): `vocab.json` with
    /// `merges.txt` (GPT-2's files), `tokenizer.json` (Hugging Face's), or a
    /// `vocab.json` alone (a character tokenizer saved by [`Tokenizer::save`]).
    pub fn load(path: &Path) -> Result<Tokenizer> {
        let dir = if path.is_dir() { path.to_path_buf() } else { path.parent().map_or_else(PathBuf::new, Path::to_path_buf) };
        let vocab_file = dir.join("vocab.json");
        let merges_file = dir.join("merges.txt");
        let hf_file = dir.join("tokenizer.json");
        let named = path.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        if (named == "tokenizer.json" || !vocab_file.exists()) && hf_file.exists() {
            let mut t = Tokenizer::load_hf(&hf_file)?;
            t.read_settings(&dir)?;
            return Ok(t);
        }
        if !vocab_file.exists() {
            bail!("{}: no vocab.json or tokenizer.json there", dir.display());
        }
        let vocab = read_vocab(&serde_json::from_str(&read_text(&vocab_file)?).map_err(|e| MlError(format!("{}: {e}", vocab_file.display())))?, &vocab_file)?;
        if !merges_file.exists() {
            return Tokenizer::base(Kind::Chars, vocab);
        }
        let mut merges = Vec::new();
        for (n, line) in read_text(&merges_file)?.lines().enumerate() {
            if line.starts_with("#version") || line.trim().is_empty() {
                continue;
            }
            let Some((a, b)) = line.split_once(' ') else { bail!("{}: line {} is not two tokens", merges_file.display(), n + 1) };
            merges.push((a.to_string(), b.to_string()));
        }
        let mut t = Tokenizer::bpe(vocab, merges, &[])?;
        t.read_settings(&dir)?;
        Ok(t)
    }

    /// BOS, EOS, the stop tokens and the chat template from the files beside
    /// the vocabulary: `tokenizer_config.json` (`add_bos_token`, `bos_token`,
    /// `eos_token`, `chat_template`), `tokenizer.json` (its post-processor adds
    /// BOS when it names one), `generation_config.json` (`eos_token_id`, a
    /// number or a list) and `chat_template.jinja` / `chat_template.json`
    /// (where newer folders keep the template).
    fn read_settings(&mut self, dir: &Path) -> Result<()> {
        let json = |name: &str| -> Result<Option<Value>> {
            let p = dir.join(name);
            if !p.exists() {
                return Ok(None);
            }
            serde_json::from_str(&read_text(&p)?).map(Some).map_err(|e| MlError(format!("{}: {e}", p.display())))
        };
        // a special token is written "text" or {"content": "text", ...}
        let token = |v: &Value| v.as_str().or_else(|| v["content"].as_str()).and_then(|s| self.vocab.get(s).copied());
        let cfg = json("tokenizer_config.json")?;
        let hf = json("tokenizer.json")?;
        if let Some(c) = &cfg {
            self.bos = token(&c["bos_token"]);
            self.eos_named = token(&c["eos_token"]);
            self.chat_template = template_of(&c["chat_template"]);
        }
        if self.chat_template.is_none() {
            let jinja = dir.join("chat_template.jinja");
            if jinja.exists() {
                self.chat_template = Some(read_text(&jinja)?);
            } else if let Some(j) = json("chat_template.json")? {
                self.chat_template = template_of(&j["chat_template"]);
            }
        }
        let explicit = cfg.as_ref().and_then(|c| c["add_bos_token"].as_bool());
        // the post-processor's "single" template lists what wraps one text
        let post_bos = hf.as_ref().and_then(|h| {
            let pp = &h["post_processor"];
            let procs: Vec<&Value> = match pp["type"].as_str() {
                Some("Sequence") => pp["processors"].as_array().map(|a| a.iter().collect()).unwrap_or_default(),
                _ => vec![pp],
            };
            procs.iter().find_map(|p| {
                let first = p["single"].as_array()?.first()?;
                let id = first["SpecialToken"]["id"].as_str()?;
                self.vocab.get(id).copied()
            })
        });
        if self.bos.is_none() {
            self.bos = post_bos;
        }
        self.add_bos = self.bos.is_some() && explicit.unwrap_or(post_bos.is_some());
        if let Some(g) = json("generation_config.json")? {
            let ids: Vec<u32> = match &g["eos_token_id"] {
                Value::Array(a) => a.iter().filter_map(Value::as_u64).map(|v| v as u32).collect(),
                v => v.as_u64().map(|v| v as u32).into_iter().collect(),
            };
            self.extra_stops = ids;
        }
        Ok(())
    }

    /// The token a model expects at the start, when the tokenizer names one.
    pub fn bos(&self) -> Option<u32> {
        self.bos
    }

    /// The model's chat template (Jinja), when its files carry one.
    pub fn chat_template(&self) -> Option<&str> {
        self.chat_template.as_deref()
    }

    /// Gives the tokenizer a chat template (a GGUF file keeps it beside the vocabulary).
    pub fn set_chat_template(&mut self, template: Option<String>) {
        self.chat_template = template.filter(|t| !t.is_empty());
    }

    /// The text of the BOS token ("" without one), as a chat template sees it.
    pub fn bos_text(&self) -> &str {
        self.bos.and_then(|i| self.tokens.get(i as usize)).map_or("", String::as_str)
    }

    /// The text of the end-of-text token ("" without one), as a chat template sees it.
    pub fn eos_text(&self) -> &str {
        self.eos().and_then(|i| self.tokens.get(i as usize)).map_or("", String::as_str)
    }

    /// Whether [`Tokenizer::encode_prompt`] puts BOS first.
    pub fn add_bos(&self) -> bool {
        self.add_bos
    }

    /// Tokens that end a reply: EOS, the ones `generation_config.json` lists
    /// and the end-of-turn tokens of the chat formats, those the vocabulary has.
    pub fn stop_ids(&self) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        let mut push = |i: u32| {
            if !out.contains(&i) {
                out.push(i);
            }
        };
        if let Some(e) = self.eos() {
            push(e);
        }
        for &i in &self.extra_stops {
            push(i);
        }
        for s in END_OF_TURN {
            if let Some(&i) = self.vocab.get(s) {
                push(i);
            }
        }
        out
    }

    /// A prompt's tokens, BOS first when the model wants it and the text does not already start with it.
    pub fn encode_prompt(&self, text: &str) -> Result<Vec<u32>> {
        let mut ids = self.encode(text)?;
        if let Some(b) = self.bos
            && self.add_bos
            && ids.first() != Some(&b)
        {
            ids.insert(0, b);
        }
        Ok(ids)
    }

    fn load_hf(file: &Path) -> Result<Tokenizer> {
        let v: Value = serde_json::from_str(&read_text(file)?).map_err(|e| MlError(format!("{}: {e}", file.display())))?;
        let model = &v["model"];
        let (split, mut sp) = read_split(&v)?;
        if model["type"] == "Unigram" {
            return Tokenizer::load_unigram(&v, sp).map_err(|e| MlError(format!("{}: {e}", file.display())));
        }
        if model["type"].as_str().is_some_and(|t| t != "BPE") {
            bail!("{}: a {} tokenizer; only BPE and Unigram tokenizers are supported", file.display(), model["type"]);
        }
        let mut vocab = read_vocab(&model["vocab"], file)?;
        let mut merges = Vec::new();
        for m in model["merges"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let pair = match m {
                Value::String(s) => s.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())),
                Value::Array(p) if p.len() == 2 => p[0].as_str().zip(p[1].as_str()).map(|(a, b)| (a.to_string(), b.to_string())),
                _ => None,
            };
            merges.push(pair.ok_or_else(|| MlError(format!("{}: merge {m} is not two tokens", file.display())))?);
        }
        let mut specials = Vec::new();
        for t in v["added_tokens"].as_array().map(Vec::as_slice).unwrap_or_default() {
            if let (Some(s), Some(id)) = (t["content"].as_str(), t["id"].as_u64()) {
                vocab.entry(s.to_string()).or_insert(id as u32);
                specials.push(s.to_string());
            }
        }
        let mut t = Tokenizer::bpe(vocab, merges, &specials)?;
        t.split = split;
        if split == Split::Metaspace {
            // SentencePiece's tokens are the text itself with `▁` for spaces, not
            // GPT-2's byte characters, so bytes map to `<0xNN>` tokens instead
            t.kind = Kind::Spm;
            t.set_byte_tokens();
            sp.byte_fallback = model["byte_fallback"].as_bool().unwrap_or(false);
            sp.unk = model["unk_token"].as_str().and_then(|u| t.vocab.get(u).copied());
            t.spm = sp;
        }
        Ok(t)
    }

    /// A `tokenizer.json` whose model is "Unigram": its vocabulary is a list of
    /// [piece, score], `unk_id` names the unknown piece, and the added tokens
    /// are matched whole in the text.
    fn load_unigram(v: &Value, sp: spm::Spm) -> Result<Tokenizer> {
        let model = &v["model"];
        let Some(list) = model["vocab"].as_array() else { bail!("the Unigram vocabulary is not a list") };
        let unk = model["unk_id"].as_u64();
        let mut pieces = Vec::with_capacity(list.len());
        for (i, e) in list.iter().enumerate() {
            let (Some(p), Some(score)) = (e[0].as_str(), e[1].as_f64()) else { bail!("vocabulary entry {i} is not [piece, score]") };
            let ty = if unk == Some(i as u64) { 2 } else { 1 };
            pieces.push((p.to_string(), score as f32, ty));
        }
        for t in v["added_tokens"].as_array().map(Vec::as_slice).unwrap_or_default() {
            if let (Some(s), Some(id)) = (t["content"].as_str(), t["id"].as_u64()) {
                let id = id as usize;
                if id >= pieces.len() {
                    pieces.resize(id + 1, (String::new(), 0.0, 5));
                }
                if pieces[id].2 != 2 {
                    pieces[id] = (s.to_string(), 0.0, 3);
                }
            }
        }
        let mut t = Tokenizer::unigram_from_scores(pieces, sp, None)?;
        t.spm.byte_fallback = model["byte_fallback"].as_bool().unwrap_or(false) && t.byte_token.iter().any(Option::is_some);
        Ok(t)
    }

    /// Writes `vocab.json` (and `merges.txt` for a BPE) into the folder `dir`.
    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir).map_err(|e| MlError(format!("{}: {e}", dir.display())))?;
        let mut map = Map::new();
        for (i, t) in self.tokens.iter().enumerate() {
            if self.vocab.get(t) == Some(&(i as u32)) {
                map.insert(t.clone(), Value::from(i as u64));
            }
        }
        let json = serde_json::to_string(&Value::Object(map)).map_err(|e| MlError(e.to_string()))?;
        write_text(&dir.join("vocab.json"), &json)?;
        if self.kind == Kind::Bpe {
            let mut s = String::from("#version: 0.2\n");
            for (a, b) in &self.merge_list {
                s.push_str(a);
                s.push(' ');
                s.push_str(b);
                s.push('\n');
            }
            write_text(&dir.join("merges.txt"), &s)?;
        }
        Ok(())
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// How text is cut before byte-pair encoding.
    pub fn split(&self) -> Split {
        self.split
    }

    /// SentencePiece's BPE from its pieces as a GGUF "llama" vocabulary lists
    /// them: (text, score, type) with llama.cpp's types (1 normal, 2 unknown,
    /// 3 control, 4 user-defined, 5 unused, 6 byte). Merges go by score; a
    /// `▁` goes in front of the text; control, unknown and user-defined
    /// tokens are matched whole in the text.
    pub fn spm_from_scores(pieces: Vec<(String, f32, i32)>, bos: Option<u32>, eos: Option<u32>, add_bos: bool) -> Result<Tokenizer> {
        if pieces.is_empty() {
            bail!("a SentencePiece vocabulary needs at least one piece");
        }
        for (what, id) in [("BOS", bos), ("EOS", eos)] {
            if let Some(i) = id.filter(|&i| i as usize >= pieces.len()) {
                bail!("the {what} token {i} is not in the vocabulary of {} tokens", pieces.len());
            }
        }
        let mut vocab = HashMap::with_capacity(pieces.len());
        for (i, (p, _, _)) in pieces.iter().enumerate() {
            vocab.entry(p.clone()).or_insert(i as u32);
        }
        let mut t = Tokenizer::base(Kind::Spm, vocab)?;
        t.tokens = pieces.iter().map(|p| p.0.clone()).collect();
        let mut sp = spm::Spm { prepend: spm::Prepend::Forced, strip_lead: true, ..spm::Spm::default() };
        let mut specials = Vec::new();
        for (i, (p, score, ty)) in pieces.iter().enumerate() {
            let id = i as u32;
            let mergeable = matches!(ty, 0 | 1 | 4);
            sp.scores.push(if mergeable { *score } else { f32::NAN });
            if matches!(ty, 2..=4) && !p.is_empty() && t.vocab.get(p) == Some(&id) {
                specials.push((p.clone(), id));
            }
            if *ty == 2 && sp.unk.is_none() {
                sp.unk = Some(id);
            }
        }
        specials.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        t.specials = specials;
        t.set_byte_tokens();
        sp.byte_fallback = t.byte_token.iter().any(Option::is_some);
        t.spm = sp;
        t.split = Split::Metaspace;
        t.bos = bos;
        t.add_bos = add_bos && bos.is_some();
        t.eos_named = eos;
        Ok(t)
    }

    /// SentencePiece's Unigram (T5's tokenizer) from its pieces as (text,
    /// score, type) with llama.cpp's types: normal and user-defined pieces
    /// take part in the cut, control, unknown and user-defined ones are
    /// matched whole in the text, and `sp` carries how the text is prepared
    /// (the normalization rules, the `▁` in front, squeezed spaces).
    pub(crate) fn unigram_from_scores(pieces: Vec<(String, f32, i32)>, mut sp: spm::Spm, eos: Option<u32>) -> Result<Tokenizer> {
        if pieces.is_empty() {
            bail!("a Unigram vocabulary needs at least one piece");
        }
        if let Some(i) = eos.filter(|&i| i as usize >= pieces.len()) {
            bail!("the EOS token {i} is not in the vocabulary of {} tokens", pieces.len());
        }
        let mut vocab = HashMap::with_capacity(pieces.len());
        for (i, (p, _, _)) in pieces.iter().enumerate() {
            vocab.entry(p.clone()).or_insert(i as u32);
        }
        let mut t = Tokenizer::base(Kind::Spm, vocab)?;
        t.tokens = pieces.iter().map(|p| p.0.clone()).collect();
        let mut specials = Vec::new();
        sp.scores.clear();
        sp.max_piece = 0;
        let mut lowest = f32::INFINITY;
        for (i, (p, score, ty)) in pieces.iter().enumerate() {
            let id = i as u32;
            let cut = matches!(ty, 0 | 1 | 4) && score.is_finite();
            sp.scores.push(if cut { *score } else { f32::NAN });
            if cut {
                lowest = lowest.min(*score);
                sp.max_piece = sp.max_piece.max(p.len());
            }
            if matches!(ty, 2..=4) && !p.is_empty() && t.vocab.get(p) == Some(&id) {
                specials.push((p.clone(), id));
            }
            if *ty == 2 && sp.unk.is_none() {
                sp.unk = Some(id);
            }
        }
        // SentencePiece's penalty for a character it has no piece for
        sp.unk_score = if lowest.is_finite() { lowest - 10.0 } else { -10.0 };
        sp.unigram = true;
        sp.strip_lead = sp.prepend != spm::Prepend::Never;
        specials.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        t.specials = specials;
        t.set_byte_tokens();
        sp.byte_fallback = pieces.iter().any(|p| p.2 == 6) && t.byte_token.iter().any(Option::is_some);
        t.spm = sp;
        t.split = Split::Metaspace;
        t.eos_named = eos;
        Ok(t)
    }

    /// Points each byte at its `<0xNN>` token (SentencePiece's byte fallback).
    fn set_byte_tokens(&mut self) {
        for (b, slot) in self.byte_token.iter_mut().enumerate() {
            *slot = self.vocab.get(&format!("<0x{b:02X}>")).copied();
        }
    }

    /// Number of token numbers (the largest one + 1).
    pub fn vocab_size(&self) -> usize {
        self.tokens.len()
    }

    /// The end-of-text token: the one the folder's files name, else GPT-2's
    /// `<|endoftext|>` when the vocabulary has it.
    pub fn eos(&self) -> Option<u32> {
        self.eos_named.or_else(|| self.vocab.get(END_OF_TEXT).copied())
    }

    /// The token number of a piece of text that is one token, if it is one.
    pub fn id_of(&self, piece: &str) -> Option<u32> {
        if let Some(&i) = self.vocab.get(piece)
            && (self.kind == Kind::Chars || self.specials.iter().any(|s| s.1 == i))
        {
            return Some(i);
        }
        match self.kind {
            Kind::Chars => None,
            Kind::Bpe => {
                let map = bytes_to_unicode();
                let t: String = piece.bytes().map(|b| map[b as usize]).collect();
                self.vocab.get(&t).copied()
            }
            Kind::Spm => self.vocab.get(&piece.replace(' ', "\u{2581}")).copied(),
        }
    }

    pub fn encode(&self, text: &str) -> Result<Vec<u32>> {
        let mut out = Vec::new();
        match self.kind {
            Kind::Chars => {
                let mut buf = [0u8; 4];
                for c in text.chars() {
                    match self.vocab.get(&*c.encode_utf8(&mut buf)) {
                        Some(&i) => out.push(i),
                        None => bail!("the character {c:?} is not in the tokenizer's vocabulary"),
                    }
                }
            }
            Kind::Bpe | Kind::Spm => {
                let mut buf = String::new();
                for (k, (part, special)) in self.split_specials(text).into_iter().enumerate() {
                    match special {
                        Some(i) => out.push(i),
                        None if self.kind == Kind::Spm => self.encode_spm(part, k == 0, &mut buf, &mut out)?,
                        None => {
                            let pieces = match self.split {
                                Split::Llama3 => llama3_pieces(part, false),
                                Split::Qwen2 => llama3_pieces(part, true),
                                Split::Gpt2 | Split::Metaspace => gpt2_pieces(part),
                            };
                            for piece in pieces {
                                self.encode_piece(piece, &mut out)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// The text cut at the special tokens: (text, None) and (token text, Some(token)).
    fn split_specials<'a>(&self, text: &'a str) -> Vec<(&'a str, Option<u32>)> {
        let mut out = Vec::new();
        let mut rest = text;
        loop {
            // the earliest special token; at one place the longest (they are sorted that way)
            let hit = self.specials.iter().filter_map(|(s, i)| rest.find(s.as_str()).map(|p| (p, s.len(), *i))).min_by_key(|&(p, len, _)| (p, usize::MAX - len));
            let Some((p, len, id)) = hit else { break };
            if p > 0 {
                out.push((&rest[..p], None));
            }
            out.push((&rest[p..p + len], Some(id)));
            rest = &rest[p + len..];
        }
        if !rest.is_empty() {
            out.push((rest, None));
        }
        out
    }

    /// Byte-pair encoding of one piece: start from its bytes and keep merging the
    /// adjacent pair with the lowest rank, every place it occurs, as GPT-2 does.
    fn encode_piece(&self, piece: &str, out: &mut Vec<u32>) -> Result<()> {
        if let Some(ids) = self.cache.borrow().get(piece) {
            out.extend_from_slice(ids);
            return Ok(());
        }
        let mut syms = Vec::with_capacity(piece.len());
        for &b in piece.as_bytes() {
            match self.byte_token[b as usize] {
                Some(i) => syms.push(i),
                None => bail!("the tokenizer has no token for the byte {b:#04x}"),
            }
        }
        spm::rank_merge(&mut syms, &self.merges);
        self.remember(piece, &syms);
        out.extend_from_slice(&syms);
        Ok(())
    }

    /// Keeps the tokens of a piece of text for the next time it comes (text
    /// repeats words a lot); the table is emptied before it grows without bound.
    fn remember(&self, piece: &str, ids: &[u32]) {
        let mut cache = self.cache.borrow_mut();
        if cache.len() > 200_000 {
            cache.clear();
        }
        cache.insert(piece.to_string(), ids.to_vec());
    }

    /// A stretch of text between special tokens, SentencePiece's way: spaces as
    /// `▁`, the prefix the tokenizer wants, then each word (or the whole stretch) merged.
    fn encode_spm(&self, part: &str, first: bool, buf: &mut String, out: &mut Vec<u32>) -> Result<()> {
        self.spm.normalize(part, first, buf);
        if self.spm.split_words {
            for w in spm::words(buf) {
                self.encode_spm_word(w, out)?;
            }
        } else if !buf.is_empty() {
            self.encode_spm_word(buf, out)?;
        }
        Ok(())
    }

    fn encode_spm_word(&self, word: &str, out: &mut Vec<u32>) -> Result<()> {
        if let Some(ids) = self.cache.borrow().get(word) {
            out.extend_from_slice(ids);
            return Ok(());
        }
        let mut ids = Vec::with_capacity(word.len());
        if self.spm.unigram {
            let mut cut = Vec::new();
            spm::unigram(word, &self.vocab, &self.spm.scores, self.spm.max_piece, self.spm.unk_score, &mut cut);
            for (s, l, id) in cut {
                match id {
                    Some(i) => ids.push(i),
                    None => self.spm_fallback(&word[s..s + l], &mut ids)?,
                }
            }
        } else if self.spm.scores.is_empty() {
            // merges by rank start from the characters
            let mut buf = [0u8; 4];
            for c in word.chars() {
                let s = c.encode_utf8(&mut buf);
                match self.vocab.get(&*s) {
                    Some(&i) => ids.push(i),
                    None => self.spm_fallback(s, &mut ids)?,
                }
            }
            spm::rank_merge(&mut ids, &self.merges);
        } else {
            let mut ranges = Vec::new();
            spm::score_merge(word, &self.vocab, &self.spm.scores, &mut ranges);
            for (s, l) in ranges {
                let piece = &word[s..s + l];
                match self.vocab.get(piece) {
                    Some(&i) => ids.push(i),
                    None => self.spm_fallback(piece, &mut ids)?,
                }
            }
        }
        self.remember(word, &ids);
        out.extend_from_slice(&ids);
        Ok(())
    }

    /// Text with no token of its own: its bytes as `<0xNN>` tokens when the
    /// tokenizer has them, else the unknown token.
    fn spm_fallback(&self, s: &str, out: &mut Vec<u32>) -> Result<()> {
        if self.spm.byte_fallback && s.bytes().all(|b| self.byte_token[b as usize].is_some()) {
            out.extend(s.bytes().filter_map(|b| self.byte_token[b as usize]));
            return Ok(());
        }
        match self.spm.unk {
            Some(u) => {
                out.push(u);
                Ok(())
            }
            None => bail!("the tokenizer has no token for {s:?}"),
        }
    }

    /// The byte a `<0xNN>` token stands for.
    fn byte_of(&self, id: u32, t: &str) -> Option<u8> {
        let hex = t.strip_prefix("<0x")?.strip_suffix('>')?;
        let b = u8::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 2)?;
        (self.byte_token[b as usize] == Some(id)).then_some(b)
    }

    /// The bytes one token stands for, added to `bytes` (a token may hold part
    /// of a character; the next ones complete it).
    pub(crate) fn token_bytes(&self, i: u32, bytes: &mut Vec<u8>) -> Result<()> {
        let Some(t) = self.tokens.get(i as usize).filter(|t| !t.is_empty()) else {
            bail!("token {i} is not in the vocabulary of {} tokens", self.tokens.len());
        };
        match self.kind {
            Kind::Chars => bytes.extend_from_slice(t.as_bytes()),
            Kind::Spm => {
                if let Some(b) = self.byte_of(i, t) {
                    bytes.push(b);
                } else if self.spm.unigram && self.spm.unk == Some(i) {
                    // SentencePiece writes the unknown token as " ⁇ "
                    bytes.extend_from_slice(" \u{2047} ".as_bytes());
                } else if self.specials.iter().any(|s| s.1 == i) {
                    bytes.extend_from_slice(t.as_bytes());
                } else {
                    for ch in t.chars() {
                        let c = if ch == spm::SPACE { ' ' } else { ch };
                        bytes.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes());
                    }
                }
            }
            Kind::Bpe => {
                if self.specials.iter().any(|s| s.1 == i) {
                    bytes.extend_from_slice(t.as_bytes());
                    return Ok(());
                }
                for ch in t.chars() {
                    match self.char_byte.get(&ch) {
                        Some(&b) => bytes.push(b),
                        None => bytes.extend_from_slice(ch.encode_utf8(&mut [0u8; 4]).as_bytes()),
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether decoding drops one space at the start of the text (the one
    /// SentencePiece's `▁` prefix put there).
    pub(crate) fn strips_leading_space(&self) -> bool {
        self.kind == Kind::Spm && self.spm.strip_lead
    }

    /// Token numbers back to text (bytes that do not make UTF-8 become U+FFFD).
    pub fn decode(&self, ids: &[u32]) -> Result<String> {
        let mut bytes = Vec::new();
        for &i in ids {
            self.token_bytes(i, &mut bytes)?;
        }
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        // the space the `▁` prefix added in front of the text comes off again
        if self.strips_leading_space() && text.starts_with(' ') {
            text.remove(0);
        }
        Ok(text)
    }

    /// Learns a byte-level BPE of `vocab_size` tokens from `text`: the 256 bytes,
    /// then the most frequent adjacent pair merged again and again (pairs seen
    /// fewer than `min_count` times are not merged), then `<|endoftext|>`.
    pub fn train_bpe(text: &str, vocab_size: usize, min_count: usize) -> Result<Tokenizer> {
        if vocab_size < 257 {
            bail!("a byte-level BPE needs at least 257 tokens (256 bytes and <|endoftext|>), got {vocab_size}");
        }
        let map = bytes_to_unicode();
        let mut tokens: Vec<String> = map.iter().map(|c| c.to_string()).collect();
        let mut vocab: HashMap<String, u32> = tokens.iter().enumerate().map(|(i, t)| (t.clone(), i as u32)).collect();
        // distinct pieces and how often each occurs (sorted, so the result does not depend on hashing)
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for part in text.split(END_OF_TEXT) {
            for p in gpt2_pieces(part) {
                *counts.entry(p).or_default() += 1;
            }
        }
        let mut pieces: Vec<(&str, usize)> = counts.into_iter().collect();
        pieces.sort_unstable();
        let mut words: Vec<(Vec<u32>, i64)> = pieces.iter().map(|&(p, n)| (p.bytes().map(u32::from).collect(), n as i64)).collect();
        let mut pairs: HashMap<(u32, u32), i64> = HashMap::new();
        let mut where_: HashMap<(u32, u32), HashSet<usize>> = HashMap::new();
        for (w, (syms, n)) in words.iter().enumerate() {
            for p in syms.windows(2) {
                *pairs.entry((p[0], p[1])).or_default() += n;
                where_.entry((p[0], p[1])).or_default().insert(w);
            }
        }
        let mut merges = Vec::new();
        while tokens.len() + 1 < vocab_size {
            // the most frequent pair; ties go to the pair whose text sorts first
            let mut best: Option<((u32, u32), i64)> = None;
            for (&p, &c) in &pairs {
                let better = match best {
                    None => true,
                    Some((bp, bc)) => c > bc || (c == bc && (&tokens[p.0 as usize], &tokens[p.1 as usize]) < (&tokens[bp.0 as usize], &tokens[bp.1 as usize])),
                };
                if better {
                    best = Some((p, c));
                }
            }
            let Some(((a, b), c)) = best else { break };
            if c < min_count.max(1) as i64 {
                break;
            }
            let joined = format!("{}{}", tokens[a as usize], tokens[b as usize]);
            let m = match vocab.get(&joined) {
                Some(&m) => m,
                None => {
                    let m = tokens.len() as u32;
                    tokens.push(joined.clone());
                    vocab.insert(joined, m);
                    m
                }
            };
            merges.push((tokens[a as usize].clone(), tokens[b as usize].clone()));
            pairs.remove(&(a, b));
            for w in where_.remove(&(a, b)).unwrap_or_default() {
                let (syms, n) = &mut words[w];
                let n = *n;
                if !syms.windows(2).any(|p| p[0] == a && p[1] == b) {
                    continue;
                }
                for p in syms.windows(2) {
                    if (p[0], p[1]) != (a, b)
                        && let Some(c) = pairs.get_mut(&(p[0], p[1]))
                    {
                        *c -= n;
                    }
                }
                let mut merged = Vec::with_capacity(syms.len());
                let mut i = 0;
                while i < syms.len() {
                    if i + 1 < syms.len() && syms[i] == a && syms[i + 1] == b {
                        merged.push(m);
                        i += 2;
                    } else {
                        merged.push(syms[i]);
                        i += 1;
                    }
                }
                *syms = merged;
                for p in syms.windows(2) {
                    *pairs.entry((p[0], p[1])).or_default() += n;
                    where_.entry((p[0], p[1])).or_default().insert(w);
                }
            }
            pairs.retain(|_, c| *c > 0);
        }
        vocab.insert(END_OF_TEXT.to_string(), tokens.len() as u32);
        Tokenizer::bpe(vocab, merges, &[])
    }
}

/// A `chat_template` entry: the text, or of a list of named templates the one named "default".
fn template_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Array(list) => list.iter().find(|t| t["name"] == "default").and_then(|t| t["template"].as_str()).map(str::to_string),
        _ => None,
    }
}

fn read_text(p: &Path) -> Result<String> {
    std::fs::read_to_string(p).map_err(|e| MlError(format!("{}: {e}", p.display())))
}

fn write_text(p: &Path, s: &str) -> Result<()> {
    std::fs::write(p, s).map_err(|e| MlError(format!("{}: {e}", p.display())))
}

fn read_vocab(v: &Value, file: &Path) -> Result<HashMap<String, u32>> {
    let Some(obj) = v.as_object() else { bail!("{}: the vocabulary is not a {{\"token\": number}} table", file.display()) };
    let mut out = HashMap::with_capacity(obj.len());
    for (k, n) in obj {
        let Some(n) = n.as_u64().filter(|&n| n < u32::MAX as u64) else { bail!("{}: token {k:?} has no number", file.display()) };
        out.insert(k.clone(), n as u32);
    }
    Ok(out)
}

// ---------------------------------------------------------------- models

/// The sizes of a GPT.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GptConfig {
    pub vocab: usize,
    /// Longest sequence (the number of learned positions).
    pub context: usize,
    pub layers: usize,
    pub heads: usize,
    pub dim: usize,
    pub dropout: f32,
    pub eps: f32,
}

fn weight(g: &mut Graph, t: Tensor) -> usize {
    let id = g.leaf(t, true);
    let _ = g.set_keep(id, true);
    id
}

/// A new GPT with GPT-2's layout and initialization (nanoGPT's model):
/// layers `0` token embedding, `1` positions, `2` dropout, `3 ..` Transformer
/// blocks, then a layer norm and scores from the token embedding (tied).
/// It takes token numbers (N, T) and gives scores (N, T, vocab).
pub fn gpt(g: &mut Graph, c: &GptConfig) -> Result<Model> {
    if c.vocab == 0 || c.context == 0 || c.layers == 0 || c.dim == 0 {
        bail!("a GPT needs a vocabulary, a context, layers and a width of at least 1");
    }
    if c.heads == 0 || !c.dim.is_multiple_of(c.heads) {
        bail!("{} heads do not divide the width {}", c.heads, c.dim);
    }
    if !(0.0..1.0).contains(&c.dropout) {
        bail!("dropout must be in 0 .. 1, got {}", c.dropout);
    }
    let mut m = Model::new();
    let wte = weight(g, nn::normal_init(&[c.vocab, c.dim], 0.02));
    m.add(Layer::Embedding { w: wte });
    m.add(nn::pos_embedding(g, c.context, c.dim)?);
    // always there, so a model saved with dropout loads into one without (the layer numbers match)
    m.add(Layer::Dropout(c.dropout));
    for _ in 0..c.layers {
        let mut b = nn::transformer_block(g, c.dim, c.heads, c.dropout, c.layers)?;
        b.eps = c.eps;
        m.add(Layer::TransformerBlock(b));
    }
    m.add(Layer::LayerNorm { gamma: weight(g, Tensor::ones(&[c.dim])), beta: weight(g, Tensor::zeros(&[c.dim])), eps: c.eps });
    m.add(Layer::TiedHead { w: wte });
    Ok(m)
}

/// The number of positions of a model (its longest sequence), if it has
/// position embeddings or is a loaded decoder.
pub fn context(g: &Graph, model: &Model) -> Option<usize> {
    model.layers.iter().find_map(|l| match *l {
        Layer::PosEmbedding { w } => g.value(w).ok().map(|t| t.shape()[0]),
        Layer::Decoder(ref d) => Some(d.cfg.context),
        _ => None,
    })
}

/// The T5 of a model that is one loaded encoder-decoder and nothing else.
pub(crate) fn seq2seq_of(model: &Model) -> Option<&Arc<t5::T5>> {
    match model.layers.as_slice() {
        [Layer::Seq2Seq(t)] => Some(t),
        _ => None,
    }
}

/// One line about a language model, as `LLM_Info$` shows it:
/// `"qwen2: 24 layers, 14 heads (2 kv), 896 wide, 151936 tokens, context 32768, weights q8_0, 494 M, gpu"`.
pub fn model_info(g: &Graph, model: &Model) -> String {
    let millions = |n: usize| match n {
        10_000_000.. => format!("{} M", n / 1_000_000),
        1_000_000.. => format!("{:.1} M", n as f64 / 1e6),
        _ => format!("{:.1} k", n as f64 / 1e3),
    };
    let device = if model.device(g) == crate::backend::Device::Gpu { "gpu" } else { "cpu" };
    if let Some(d) = decoder_of(model) {
        let c = &d.cfg;
        let kv = if c.kv_heads != c.heads { format!(" ({} kv)", c.kv_heads) } else { String::new() };
        return format!(
            "{}: {} layers, {} heads{kv}, {} wide, {} tokens, context {}, weights {}, {}, {device}",
            c.arch,
            c.layers,
            c.heads,
            c.dim,
            c.vocab,
            c.context,
            d.kind_name(),
            millions(d.params())
        );
    }
    if let Some(t) = seq2seq_of(model) {
        let c = &t.cfg;
        return format!("t5: {} + {} layers, {} heads, {} wide, {} tokens, weights {}, {}, {device}", c.enc_layers, c.dec_layers, c.heads, c.dim, c.vocab, t.kind_name(), millions(t.params()));
    }
    let params = model.param_count(g);
    if let Some(v) = view(model)
        && let Ok((width, vocab)) = v.check(g)
    {
        let heads = v.blocks.first().map_or(0, |b| b.attn.heads);
        let ctx = context(g, model).map_or_else(String::new, |c| format!(", context {c}"));
        return format!("gpt2: {} layers, {heads} heads, {width} wide, {vocab} tokens{ctx}, weights f32, {}, {device}", v.blocks.len(), millions(params));
    }
    format!("model: {} layers, {}, {device}", model.layers.len(), millions(params))
}

/// The decoder of a model that is one loaded decoder and nothing else.
pub(crate) fn decoder_of(model: &Model) -> Option<&Arc<Decoder>> {
    match model.layers.as_slice() {
        [Layer::Decoder(d)] => Some(d),
        _ => None,
    }
}

/// Where scores over the vocabulary come from.
#[derive(Clone, Copy, Debug)]
enum Head {
    /// The token embedding [vocab, C].
    Tied(usize),
    /// A linear layer, weight [vocab, C].
    Linear(usize, Option<usize>),
}

/// A model in GPT shape, as the fast inference path and the GPT-2 writer see it.
#[derive(Clone, Debug)]
struct GptView {
    wte: usize,
    wpe: Option<usize>,
    embd_dropout: f32,
    blocks: Vec<Block>,
    ln_f: Option<(usize, usize, f32)>,
    head: Head,
}

fn view(model: &Model) -> Option<GptView> {
    let mut it = model.layers.iter().peekable();
    let Some(&Layer::Embedding { w: wte }) = it.next() else { return None };
    let mut wpe = None;
    if let Some(&&Layer::PosEmbedding { w }) = it.peek() {
        wpe = Some(w);
        it.next();
    }
    let mut v = GptView { wte, wpe, embd_dropout: 0.0, blocks: Vec::new(), ln_f: None, head: Head::Tied(wte) };
    let mut head = None;
    for l in it {
        if head.is_some() {
            return None;
        }
        match *l {
            Layer::Dropout(p) if v.blocks.is_empty() && v.ln_f.is_none() => v.embd_dropout = p,
            Layer::TransformerBlock(b) if v.ln_f.is_none() => v.blocks.push(b),
            Layer::LayerNorm { gamma, beta, eps } if v.ln_f.is_none() => v.ln_f = Some((gamma, beta, eps)),
            Layer::TiedHead { w } => head = Some(Head::Tied(w)),
            Layer::Linear { w, b } => head = Some(Head::Linear(w, b)),
            _ => return None,
        }
    }
    v.head = head?;
    Some(v)
}

impl GptView {
    /// Checks every weight's shape once, so the loops below can index freely.
    fn check(&self, g: &Graph) -> Result<(usize, usize)> {
        let wte = g.value(self.wte)?;
        let &[vocab, c] = wte.shape() else { bail!("the token embedding is not (vocab, width)") };
        let want = |id: usize, shape: &[usize], what: &str| -> Result<()> {
            let s = g.value(id)?.shape();
            if s != shape {
                bail!("{what} has shape {}, the model needs {}", fmt_shape(s), fmt_shape(shape));
            }
            Ok(())
        };
        if let Some(p) = self.wpe {
            let s = g.value(p)?.shape();
            if s.len() != 2 || s[1] != c {
                bail!("the position embedding has shape {}, the model needs (positions, {c})", fmt_shape(s));
            }
        }
        for (i, b) in self.blocks.iter().enumerate() {
            let what = format!("block {i}");
            if b.attn.heads == 0 || !c.is_multiple_of(b.attn.heads) {
                bail!("{what}: {} heads do not divide the width {c}", b.attn.heads);
            }
            for (id, s, name) in [
                (b.ln1.0, vec![c], "ln_1.weight"),
                (b.ln1.1, vec![c], "ln_1.bias"),
                (b.attn.qkv_w, vec![c, 3 * c], "attn.c_attn.weight"),
                (b.attn.qkv_b, vec![3 * c], "attn.c_attn.bias"),
                (b.attn.proj_w, vec![c, c], "attn.c_proj.weight"),
                (b.attn.proj_b, vec![c], "attn.c_proj.bias"),
                (b.ln2.0, vec![c], "ln_2.weight"),
                (b.ln2.1, vec![c], "ln_2.bias"),
                (b.fc_w, vec![c, 4 * c], "mlp.c_fc.weight"),
                (b.fc_b, vec![4 * c], "mlp.c_fc.bias"),
                (b.proj_w, vec![4 * c, c], "mlp.c_proj.weight"),
                (b.proj_b, vec![c], "mlp.c_proj.bias"),
            ] {
                want(id, &s, &format!("{what} {name}"))?;
            }
        }
        if let Some((gm, bt, _)) = self.ln_f {
            want(gm, &[c], "the final layer norm")?;
            want(bt, &[c], "the final layer norm")?;
        }
        let out = match self.head {
            Head::Tied(w) => {
                want(w, &[vocab, c], "the tied output weight")?;
                vocab
            }
            Head::Linear(w, b) => {
                let s = g.value(w)?.shape().to_vec();
                if s.len() != 2 || s[1] != c {
                    bail!("the output layer has shape {}, the model needs (vocab, {c})", fmt_shape(&s));
                }
                if let Some(b) = b {
                    want(b, &[s[0]], "the output bias")?;
                }
                s[0]
            }
        };
        Ok((c, out))
    }
}

// ---------------------------------------------------------------- GPT-2 files

fn cfg_usize(cfg: &Value, keys: &[&str], file: &Path) -> Result<usize> {
    for k in keys {
        if let Some(v) = cfg.get(*k).and_then(Value::as_u64) {
            return Ok(v as usize);
        }
    }
    bail!("{}: no \"{}\"", file.display(), keys[0])
}

/// Every tensor of a Hugging Face checkpoint: `model.safetensors`, or the shards
/// `model.safetensors.index.json` lists.
fn read_checkpoint(dir: &Path) -> Result<Vec<(String, Tensor)>> {
    let single = dir.join("model.safetensors");
    if single.exists() {
        return crate::io::load_safetensors(&single);
    }
    let index = dir.join("model.safetensors.index.json");
    if index.exists() {
        let v: Value = serde_json::from_str(&read_text(&index)?).map_err(|e| MlError(format!("{}: {e}", index.display())))?;
        let mut files: Vec<&str> = v["weight_map"].as_object().map(|m| m.values().filter_map(Value::as_str).collect()).unwrap_or_default();
        files.sort_unstable();
        files.dedup();
        let mut out = Vec::new();
        for f in files {
            out.extend(crate::io::load_safetensors(&dir.join(f))?);
        }
        return Ok(out);
    }
    if dir.join("pytorch_model.bin").exists() {
        bail!("{}: only pytorch_model.bin is there; convert it to model.safetensors (safetensors.torch.save_file) first", dir.display());
    }
    bail!("{}: no model.safetensors there", dir.display())
}

/// Reads a Hugging Face GPT-2 folder (`config.json` + `model.safetensors`, as
/// `save_pretrained` writes it or as the hub has it for gpt2, distilgpt2, ...).
/// The model comes in evaluation mode, as `from_pretrained` gives it.
pub fn load_gpt2(g: &mut Graph, path: &Path) -> Result<Model> {
    let dir = if path.is_dir() { path.to_path_buf() } else { path.parent().map_or_else(PathBuf::new, Path::to_path_buf) };
    let cfg_file = dir.join("config.json");
    let cfg: Value = serde_json::from_str(&read_text(&cfg_file)?).map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?;
    if let Some(t) = cfg.get("model_type").and_then(Value::as_str)
        && t != "gpt2"
    {
        bail!("{}: a \"{t}\" model; this reads GPT-2 models", cfg_file.display());
    }
    let layers = cfg_usize(&cfg, &["n_layer", "num_hidden_layers"], &cfg_file)?;
    let heads = cfg_usize(&cfg, &["n_head", "num_attention_heads"], &cfg_file)?;
    let dim = cfg_usize(&cfg, &["n_embd", "hidden_size"], &cfg_file)?;
    let vocab = cfg_usize(&cfg, &["vocab_size"], &cfg_file)?;
    let positions = cfg_usize(&cfg, &["n_positions", "n_ctx", "max_position_embeddings"], &cfg_file)?;
    let eps = cfg.get("layer_norm_epsilon").and_then(Value::as_f64).unwrap_or(1e-5) as f32;
    let act = cfg.get("activation_function").and_then(Value::as_str).unwrap_or("gelu_new");
    if !matches!(act, "gelu_new" | "gelu_pytorch_tanh" | "gelu_fast") {
        bail!("{}: activation \"{act}\" is not supported (GPT-2 uses gelu_new)", cfg_file.display());
    }
    if cfg.get("n_inner").and_then(Value::as_u64).is_some_and(|n| n as usize != 4 * dim) {
        bail!("{}: n_inner other than 4 * n_embd is not supported", cfg_file.display());
    }
    if cfg.get("scale_attn_by_inverse_layer_idx").and_then(Value::as_bool) == Some(true) || cfg.get("scale_attn_weights").and_then(Value::as_bool) == Some(false) {
        bail!("{}: this attention scaling is not supported", cfg_file.display());
    }
    if heads == 0 || !dim.is_multiple_of(heads) {
        bail!("{}: {heads} heads do not divide n_embd {dim}", cfg_file.display());
    }
    let resid_drop = cfg.get("resid_pdrop").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let embd_drop = cfg.get("embd_pdrop").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let tied = cfg.get("tie_word_embeddings").and_then(Value::as_bool).unwrap_or(true);

    let mut file: HashMap<String, Tensor> = HashMap::new();
    for (name, t) in read_checkpoint(&dir)? {
        let short = name.strip_prefix("transformer.").unwrap_or(&name).to_string();
        file.insert(short, t);
    }
    let mut take = |name: &str, shape: &[usize]| -> Result<usize> {
        let Some(t) = file.remove(name) else { bail!("{}: no tensor \"{name}\"", dir.display()) };
        if t.shape() != shape {
            bail!("{}: \"{name}\" has shape {}, config.json says {}", dir.display(), fmt_shape(t.shape()), fmt_shape(shape));
        }
        Ok(weight(g, t))
    };
    let wte = take("wte.weight", &[vocab, dim])?;
    let wpe = take("wpe.weight", &[positions, dim])?;
    let mut m = Model::new();
    m.add(Layer::Embedding { w: wte });
    m.add(Layer::PosEmbedding { w: wpe });
    m.add(Layer::Dropout(embd_drop));
    for i in 0..layers {
        let p = |s: &str| format!("h.{i}.{s}");
        let ln1 = (take(&p("ln_1.weight"), &[dim])?, take(&p("ln_1.bias"), &[dim])?);
        let attn = nn::Attention {
            qkv_w: take(&p("attn.c_attn.weight"), &[dim, 3 * dim])?,
            qkv_b: take(&p("attn.c_attn.bias"), &[3 * dim])?,
            proj_w: take(&p("attn.c_proj.weight"), &[dim, dim])?,
            proj_b: take(&p("attn.c_proj.bias"), &[dim])?,
            heads,
            dropout: resid_drop,
        };
        let ln2 = (take(&p("ln_2.weight"), &[dim])?, take(&p("ln_2.bias"), &[dim])?);
        let b = Block {
            ln1,
            attn,
            ln2,
            fc_w: take(&p("mlp.c_fc.weight"), &[dim, 4 * dim])?,
            fc_b: take(&p("mlp.c_fc.bias"), &[4 * dim])?,
            proj_w: take(&p("mlp.c_proj.weight"), &[4 * dim, dim])?,
            proj_b: take(&p("mlp.c_proj.bias"), &[dim])?,
            eps,
        };
        m.add(Layer::TransformerBlock(b));
    }
    m.add(Layer::LayerNorm { gamma: take("ln_f.weight", &[dim])?, beta: take("ln_f.bias", &[dim])?, eps });
    let lm_head = file.remove("lm_head.weight");
    match lm_head {
        Some(h) if !tied => {
            if h.shape() != [vocab, dim] {
                bail!("{}: \"lm_head.weight\" has shape {}, config.json says {}", dir.display(), fmt_shape(h.shape()), fmt_shape(&[vocab, dim]));
            }
            let w = weight(g, h);
            m.add(Layer::Linear { w, b: None });
        }
        _ => m.add(Layer::TiedHead { w: wte }),
    }
    m.training = false;
    Ok(m)
}

/// Writes a GPT as a Hugging Face GPT-2 folder (`config.json` + `model.safetensors`),
/// which `GPT2LMHeadModel.from_pretrained` reads.
pub fn save_gpt2(g: &Graph, model: &Model, dir: &Path) -> Result<()> {
    let Some(v) = view(model) else { bail!("only a GPT (made by LLM_GPT, or a GPT-2 read by LLM_Load) can be written in GPT-2's format") };
    let (dim, vocab) = v.check(g)?;
    let Some(wpe) = v.wpe else { bail!("GPT-2's format needs position embeddings") };
    let Some((lg, lb, eps)) = v.ln_f else { bail!("GPT-2's format needs a final layer norm") };
    let Some(first) = v.blocks.first() else { bail!("GPT-2's format needs at least one Transformer block") };
    if v.blocks.iter().any(|b| b.attn.heads != first.attn.heads || b.eps != eps) {
        bail!("GPT-2's format needs every block to have the same heads and layer-norm epsilon");
    }
    let tied = matches!(v.head, Head::Tied(w) if w == v.wte);
    if let Head::Linear(_, Some(_)) = v.head {
        bail!("GPT-2's format has no output bias");
    }
    let mut named: Vec<(String, &Tensor)> = vec![("transformer.wte.weight".into(), g.value(v.wte)?), ("transformer.wpe.weight".into(), g.value(wpe)?)];
    for (i, b) in v.blocks.iter().enumerate() {
        for (name, id, _) in b.tensors() {
            named.push((format!("transformer.h.{i}.{name}"), g.value(id)?));
        }
    }
    named.push(("transformer.ln_f.weight".into(), g.value(lg)?));
    named.push(("transformer.ln_f.bias".into(), g.value(lb)?));
    if let Head::Linear(w, None) = v.head {
        named.push(("lm_head.weight".into(), g.value(w)?));
    }
    std::fs::create_dir_all(dir).map_err(|e| MlError(format!("{}: {e}", dir.display())))?;
    let positions = g.value(wpe)?.shape()[0];
    let drop = first.attn.dropout as f64;
    let cfg = serde_json::json!({
        "architectures": ["GPT2LMHeadModel"],
        "model_type": "gpt2",
        "activation_function": "gelu_new",
        "vocab_size": vocab,
        "n_positions": positions,
        "n_ctx": positions,
        "n_embd": dim,
        "n_layer": v.blocks.len(),
        "n_head": first.attn.heads,
        "n_inner": null,
        "layer_norm_epsilon": eps as f64,
        "resid_pdrop": drop,
        "attn_pdrop": drop,
        "embd_pdrop": v.embd_dropout as f64,
        "tie_word_embeddings": tied,
        "bos_token_id": vocab.saturating_sub(1),
        "eos_token_id": vocab.saturating_sub(1),
    });
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| MlError(e.to_string()))?;
    write_text(&dir.join("config.json"), &text)?;
    crate::io::save_safetensors(&dir.join("model.safetensors"), &named)
}

// ---------------------------------------------------------------- inference

/// Keys and values of the positions seen so far, per block: [heads][capacity][head size].
/// They live on the GPU (`gk`, `gv`) when the model's weights do, else on the CPU.
struct Cache {
    k: Vec<Vec<f32>>,
    v: Vec<Vec<f32>>,
    gk: Vec<std::sync::Arc<crate::gpu::Buf>>,
    gv: Vec<std::sync::Arc<crate::gpu::Buf>>,
    gpu: bool,
    len: usize,
    cap: usize,
}

impl Cache {
    /// A cache of `cap` positions for `v` (width `c`), on the GPU when [`gpu::ready`] says so.
    fn new(g: &Graph, v: &GptView, c: usize, cap: usize) -> Cache {
        let blocks = v.blocks.len();
        if gpu::ready(g, v, c) {
            let (gk, gv) = gpu::cache(blocks, c, cap);
            return Cache { k: Vec::new(), v: Vec::new(), gk, gv, gpu: true, len: 0, cap };
        }
        Cache { k: vec![vec![0.0; cap * c]; blocks], v: vec![vec![0.0; cap * c]; blocks], gk: Vec::new(), gv: Vec::new(), gpu: false, len: 0, cap }
    }
}

fn layer_norm_rows(x: &[f32], c: usize, gamma: &[f32], beta: &[f32], eps: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; x.len()];
    for (row, dst) in x.chunks(c).zip(out.chunks_mut(c)) {
        let mean = row.iter().sum::<f32>() / c as f32;
        let var = row.iter().map(|&v| (v - mean) * (v - mean)).sum::<f32>() / c as f32;
        let inv = 1.0 / (var + eps).sqrt();
        for (((d, &v), &gm), &bt) in dst.iter_mut().zip(row).zip(gamma).zip(beta) {
            *d = (v - mean) * inv * gm + bt;
        }
    }
    out
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    // eight running sums so the loop vectorizes (one sum would be a serial chain)
    let mut acc = [0.0f32; 8];
    let ((ca, ra), (cb, rb)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    for (x, y) in ca.iter().zip(cb) {
        for ((s, &p), &q) in acc.iter_mut().zip(x).zip(y) {
            *s += p * q;
        }
    }
    acc.iter().sum::<f32>() + ra.iter().zip(rb).map(|(x, y)| x * y).sum::<f32>()
}

fn threads_for(work: usize) -> usize {
    if work < 1 << 20 { 1 } else { rayon::current_num_threads() }
}

/// An [m, n] result computed in column blocks over the cores: `part(j0, j1)`
/// gives columns `j0 .. j1` of every row (row-major, `m * (j1 - j0)` values).
fn by_columns(m: usize, n: usize, work: usize, part: impl Fn(usize, usize) -> Vec<f32> + Sync) -> Vec<f32> {
    let threads = threads_for(work).min(n / 64).max(1);
    if threads == 1 {
        return part(0, n);
    }
    let cols = n.div_ceil(threads);
    // the shared pool: one token makes ~50 of these products, and starting fresh
    // threads for each cost more than the products themselves
    let parts: Vec<(usize, Vec<f32>)> = (0..threads)
        .into_par_iter()
        .map(|t| {
            let (j0, j1) = ((t * cols).min(n), ((t + 1) * cols).min(n));
            (j0, part(j0, j1))
        })
        .collect();
    let mut out = vec![0.0f32; m * n];
    for (j0, c) in parts {
        let w = c.len().checked_div(m).unwrap_or(0);
        for i in 0..m {
            out[i * n + j0..i * n + j0 + w].copy_from_slice(&c[i * w..(i + 1) * w]);
        }
    }
    out
}

/// `a` [m, k] times `b` [k, n]. Few rows (one new token) split the columns over
/// the cores; the GPU is not worth a round trip for them. Many rows go to the
/// backend (the GPU for large products).
fn matmul_rows(a: &[f32], m: usize, k: usize, b: &[f32], n: usize) -> Vec<f32> {
    if m >= 16 {
        return crate::backend::matmul(a, b, m, k, n);
    }
    by_columns(m, n, m * k * n, |j0, j1| {
        let w = j1 - j0;
        let mut c = vec![0.0f32; m * w];
        for i in 0..m {
            let crow = &mut c[i * w..(i + 1) * w];
            for p in 0..k {
                let av = a[i * k + p];
                if av == 0.0 {
                    continue;
                }
                for (cv, &bv) in crow.iter_mut().zip(&b[p * n + j0..p * n + j1]) {
                    *cv += av * bv;
                }
            }
        }
        c
    })
}

/// `a` [m, k] times the transpose of `w` [n, k] (scores against an embedding).
fn matmul_bt(a: &[f32], m: usize, k: usize, w: &[f32], n: usize) -> Vec<f32> {
    by_columns(m, n, m * k * n, |j0, j1| {
        let mut c = Vec::with_capacity(m * (j1 - j0));
        for i in 0..m {
            let ar = &a[i * k..(i + 1) * k];
            for j in j0..j1 {
                c.push(dot(ar, &w[j * k..(j + 1) * k]));
            }
        }
        c
    })
}

fn add_bias(y: &mut [f32], b: &[f32]) {
    for row in y.chunks_mut(b.len()) {
        for (v, &bv) in row.iter_mut().zip(b) {
            *v += bv;
        }
    }
}

/// Runs `ids` (the positions after those in the cache) through the model on
/// plain arrays: no gradient records, keys and values kept for the next call.
/// Returns the scores of every new position (`all`) or of the last one.
fn infer(g: &Graph, v: &GptView, dims: (usize, usize), ids: &[u32], cache: &mut Cache, all: bool) -> Result<Vec<f32>> {
    let (c, out_size) = dims;
    let wte = g.value(v.wte)?;
    let vocab = wte.shape()[0];
    let (t, past) = (ids.len(), cache.len);
    if t == 0 || past + t > cache.cap {
        bail!("inference of {t} tokens after {past} with room for {}", cache.cap);
    }
    let wpe = v.wpe.map(|p| g.value(p)).transpose()?;
    if let Some(&id) = ids.iter().find(|&&id| id as usize >= vocab) {
        bail!("token {id} is out of range for a vocabulary of {vocab}");
    }
    if let Some(p) = wpe
        && past + t > p.shape()[0]
    {
        bail!("position {} is past the {} the model has", p.shape()[0].max(past), p.shape()[0]);
    }
    if cache.gpu {
        return gpu::infer(g, v, dims, ids, cache, all);
    }
    let mut h = vec![0.0f32; t * c];
    for (i, &id) in ids.iter().enumerate() {
        let id = id as usize;
        let row = &mut h[i * c..(i + 1) * c];
        row.copy_from_slice(&wte.data()[id * c..(id + 1) * c]);
        if let Some(p) = wpe {
            let pos = past + i;
            for (x, &pv) in row.iter_mut().zip(&p.data()[pos * c..(pos + 1) * c]) {
                *x += pv;
            }
        }
    }
    let val = |id: usize| -> Result<&[f32]> { Ok(g.value(id)?.data()) };
    let mut scores = vec![0.0f32; past + t];
    for (li, b) in v.blocks.iter().enumerate() {
        let heads = b.attn.heads;
        let d = c / heads;
        let scale = 1.0 / (d as f32).sqrt();
        let a = layer_norm_rows(&h, c, val(b.ln1.0)?, val(b.ln1.1)?, b.eps);
        let mut qkv = matmul_rows(&a, t, c, val(b.attn.qkv_w)?, 3 * c);
        add_bias(&mut qkv, val(b.attn.qkv_b)?);
        let (kc, vc) = (&mut cache.k[li], &mut cache.v[li]);
        let cap = cache.cap;
        for i in 0..t {
            for hh in 0..heads {
                let dst = (hh * cap + past + i) * d;
                let src = i * 3 * c + hh * d;
                kc[dst..dst + d].copy_from_slice(&qkv[src + c..src + c + d]);
                vc[dst..dst + d].copy_from_slice(&qkv[src + 2 * c..src + 2 * c + d]);
            }
        }
        let mut y = vec![0.0f32; t * c];
        for i in 0..t {
            let seen = past + i + 1;
            for hh in 0..heads {
                let q = &qkv[i * 3 * c + hh * d..i * 3 * c + (hh + 1) * d];
                let mut m = f32::NEG_INFINITY;
                for (j, s) in scores[..seen].iter_mut().enumerate() {
                    *s = dot(q, &kc[(hh * cap + j) * d..(hh * cap + j + 1) * d]) * scale;
                    m = m.max(*s);
                }
                let mut sum = 0.0f32;
                for s in &mut scores[..seen] {
                    *s = (*s - m).exp();
                    sum += *s;
                }
                let out = &mut y[i * c + hh * d..i * c + (hh + 1) * d];
                for (j, &p) in scores[..seen].iter().enumerate() {
                    let p = p / sum;
                    for (o, &x) in out.iter_mut().zip(&vc[(hh * cap + j) * d..(hh * cap + j + 1) * d]) {
                        *o += p * x;
                    }
                }
            }
        }
        let mut o = matmul_rows(&y, t, c, val(b.attn.proj_w)?, c);
        add_bias(&mut o, val(b.attn.proj_b)?);
        for (x, &ov) in h.iter_mut().zip(&o) {
            *x += ov;
        }
        let a = layer_norm_rows(&h, c, val(b.ln2.0)?, val(b.ln2.1)?, b.eps);
        let mut f = matmul_rows(&a, t, c, val(b.fc_w)?, 4 * c);
        add_bias(&mut f, val(b.fc_b)?);
        for x in &mut f {
            *x = Unary::Gelu.apply(*x);
        }
        let mut o = matmul_rows(&f, t, 4 * c, val(b.proj_w)?, c);
        add_bias(&mut o, val(b.proj_b)?);
        for (x, &ov) in h.iter_mut().zip(&o) {
            *x += ov;
        }
    }
    cache.len += t;
    let rows = if all { &h[..] } else { &h[(t - 1) * c..] };
    let n = rows.len() / c;
    let hn = match v.ln_f {
        Some((gm, bt, eps)) => layer_norm_rows(rows, c, val(gm)?, val(bt)?, eps),
        None => rows.to_vec(),
    };
    Ok(match v.head {
        Head::Tied(w) => matmul_bt(&hn, n, c, val(w)?, out_size),
        Head::Linear(w, b) => {
            let mut y = matmul_bt(&hn, n, c, val(w)?, out_size);
            if let Some(b) = b {
                add_bias(&mut y, val(b)?);
            }
            y
        }
    })
}

/// The scores (N, T, vocab) of a GPT for token numbers (N, T), computed without
/// a gradient graph (the fast path generation uses). Models of other shapes go
/// through their layers with recording off.
pub fn logits(g: &mut Graph, model: &Model, ids: &Tensor) -> Result<Tensor> {
    if let Some(d) = decoder_of(model) {
        return d.logits(ids);
    }
    let s = ids.shape().to_vec();
    if let Some(v) = view(model)
        && s.len() == 2
    {
        let dims = v.check(g)?;
        let (n, t) = (s[0], s[1]);
        let mut rows = Vec::with_capacity(n * t * dims.1);
        for r in 0..n {
            let seq = to_ids(&ids.data()[r * t..(r + 1) * t])?;
            let mut cache = Cache::new(g, &v, dims.0, t.max(1));
            if t > 0 {
                rows.extend(infer(g, &v, dims, &seq, &mut cache, true)?);
            }
        }
        return Tensor::new(&[n, t, dims.1], rows);
    }
    let was = g.set_grad_enabled(false);
    let mark = g.mark();
    let r = (|| {
        let x = g.leaf(ids.clone(), false);
        let y = model.forward_mode(g, x, false)?;
        g.value(y).cloned()
    })();
    g.collect(mark);
    g.set_grad_enabled(was);
    r
}

/// Whole, non-negative numbers as token numbers.
pub fn to_ids(v: &[f32]) -> Result<Vec<u32>> {
    v.iter()
        .map(|&x| {
            if x < 0.0 || x != x.trunc() || x > u32::MAX as f32 {
                Err(MlError(format!("{x} is not a token number (a whole number from 0)")))
            } else {
                Ok(x as u32)
            }
        })
        .collect()
}

/// How the next token is picked from the scores.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sampling {
    /// 0: always the most likely token (greedy); otherwise the scores are divided by it.
    pub temperature: f32,
    /// Only the `top_k` most likely tokens (0: all).
    pub top_k: usize,
    /// Only the most likely tokens whose probabilities add up to `top_p` (1: all).
    pub top_p: f32,
    /// More than 1 makes the tokens already in the sequence less likely, so a
    /// small model stops saying the same thing over and over (1: off).
    pub repetition_penalty: f32,
}

impl Default for Sampling {
    fn default() -> Self {
        Sampling { temperature: 1.0, top_k: 0, top_p: 1.0, repetition_penalty: 1.0 }
    }
}

/// Makes the tokens of `seq` less likely as Hugging Face's
/// `RepetitionPenaltyLogitsProcessor` does: a score above 0 is divided by
/// `penalty`, one below 0 multiplied by it.
fn penalize(scores: &mut [f32], seq: &[u32], penalty: f32) {
    let mut seen = vec![false; scores.len()];
    for &t in seq {
        if let Some(s) = seen.get_mut(t as usize).filter(|s| !**s) {
            *s = true;
            let v = &mut scores[t as usize];
            *v = if *v > 0.0 { *v / penalty } else { *v * penalty };
        }
    }
}

/// [`sample`] after the repetition penalty on the tokens of `seq`.
fn sample_after(scores: &[f32], seq: &[u32], s: Sampling) -> Result<u32> {
    if s.repetition_penalty == 1.0 {
        return sample(scores, s);
    }
    let mut scores = scores.to_vec();
    penalize(&mut scores, seq, s.repetition_penalty);
    sample(&scores, s)
}

fn argmax(x: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in x.iter().enumerate() {
        if v > x[best] {
            best = i;
        }
    }
    best
}

/// Picks a token as Hugging Face's `generate` does: temperature, then top-k,
/// then top-p, then a draw from what is left (this thread's generator, so
/// `Tensor_Seed` repeats it).
pub fn sample(scores: &[f32], s: Sampling) -> Result<u32> {
    if scores.is_empty() {
        bail!("no scores to pick a token from");
    }
    if scores.iter().any(|v| v.is_nan()) {
        bail!("the model gave NaN scores");
    }
    if s.temperature <= 0.0 || s.top_k == 1 {
        return Ok(argmax(scores) as u32);
    }
    let n = scores.len();
    let mut idx: Vec<usize> = (0..n).collect();
    let filtered = (s.top_k > 0 && s.top_k < n) || s.top_p < 1.0;
    if filtered {
        idx.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
        if s.top_k > 0 && s.top_k < n {
            idx.truncate(s.top_k);
        }
    }
    let m = idx.iter().map(|&i| scores[i]).fold(f32::NEG_INFINITY, f32::max);
    let mut p: Vec<f64> = idx.iter().map(|&i| (((scores[i] - m) / s.temperature) as f64).exp()).collect();
    let total: f64 = p.iter().sum();
    if s.top_p < 1.0 {
        // the smallest set of the most likely tokens that reaches top_p (at least one)
        let mut acc = 0.0;
        let mut keep = p.len();
        for (k, v) in p.iter().enumerate() {
            acc += v / total;
            if acc >= s.top_p.max(0.0) as f64 {
                keep = k + 1;
                break;
            }
        }
        p.truncate(keep);
        idx.truncate(keep);
    }
    let total: f64 = p.iter().sum();
    let mut r = rng::with(|g| g.uniform_f64()) * total;
    for (k, v) in p.iter().enumerate() {
        r -= v;
        if r < 0.0 {
            return Ok(idx[k] as u32);
        }
    }
    Ok(idx[idx.len() - 1] as u32)
}

/// Continues `prompt` by up to `max_new` tokens (stopping after any token of
/// `stop`, which is the last one returned) and returns the new tokens. A GPT
/// or a loaded decoder runs on a key/value cache; when its window is full it
/// starts again from the last three quarters of it. Other models that map
/// (1, T) token numbers to (1, T, vocab) scores work too, one full pass per token.
pub fn generate(g: &mut Graph, model: &Model, prompt: &[u32], max_new: usize, s: Sampling, stop: &[u32]) -> Result<Vec<u32>> {
    if prompt.is_empty() {
        bail!("generation needs a prompt of at least one token");
    }
    let mut seq = prompt.to_vec();
    let mut out = Vec::with_capacity(max_new);
    if max_new == 0 {
        return Ok(out);
    }
    let (mut stepper, mut scores) = Stepper::start(g, model, &seq, max_new, &[])?;
    loop {
        let next = sample_after(&scores, &seq, s)?;
        out.push(next);
        seq.push(next);
        if stop.contains(&next) || out.len() == max_new {
            break;
        }
        scores = stepper.step(g, model, &seq)?;
    }
    Ok(out)
}

/// The most decoder positions a T5 answer gets.
const T5_ANSWER_ROOM: usize = 8192;

/// How the scores of the next position are computed, kept between tokens:
/// a loaded decoder or a GPT on its key/value cache (when the window is full
/// it starts again from the last three quarters of it), any other model one
/// full pass per token.
enum Stepper {
    Decoder(Arc<Decoder>, Box<DecoderCache>),
    /// A T5: the prompt went through the encoder once; the decoder writes the answer.
    Seq2Seq(Arc<t5::T5>, Box<t5::T5Cache>),
    Gpt(Box<(GptView, (usize, usize), Cache)>),
    Graph(Option<usize>),
}

impl Stepper {
    /// Runs the prompt `seq` through the model (as much of its end as fits the
    /// window) and returns the scores of the position after it. `pictures`:
    /// the tokens of each picture of the prompt, in order (a model that sees them).
    fn start(g: &mut Graph, model: &Model, seq: &[u32], max_new: usize, pictures: &[decoder::picture::Seen]) -> Result<(Stepper, Vec<f32>)> {
        if let Some(d) = decoder_of(model) {
            let window = d.cfg.context.max(1);
            // room for what this call can use, not the whole context of a long-context model
            let mut cache = d.new_cache(window.min(seq.len() + max_new));
            let start = seq.len().saturating_sub(cache.cap);
            let scores = if pictures.is_empty() {
                d.infer(&seq[start..], &mut cache, false)?
            } else if start > 0 {
                bail!("the conversation and its pictures are longer than the model's window of {window} tokens: forget some of it")
            } else {
                d.infer_pictures(seq, pictures, &mut cache, false)?
            };
            return Ok((Stepper::Decoder(Arc::clone(d), Box::new(cache)), scores));
        }
        if !pictures.is_empty() {
            bail!("this model cannot see pictures");
        }
        if let Some(t) = seq2seq_of(model) {
            // the encoder reads the prompt ended by EOS, as T5's tokenizer gives it;
            // the answer starts from the decoder's own first token
            let mut input = seq.to_vec();
            if input.last() != Some(&t.cfg.eos) {
                input.push(t.cfg.eos);
            }
            // room for the answer, not an unbounded reservation for a huge max_new
            let mut cache = t.encode(&input, (max_new + 1).min(T5_ANSWER_ROOM))?;
            let scores = t.decode(&[t.cfg.start], &mut cache, false)?;
            return Ok((Stepper::Seq2Seq(Arc::clone(t), Box::new(cache)), scores));
        }
        let ctx = context(g, model);
        if let Some(v) = view(model) {
            let dims = v.check(g)?;
            let window = ctx.unwrap_or(seq.len() + max_new).max(1);
            let mut cache = Cache::new(g, &v, dims.0, window);
            let start = seq.len().saturating_sub(window);
            let scores = infer(g, &v, dims, &seq[start..], &mut cache, false)?;
            return Ok((Stepper::Gpt(Box::new((v, dims, cache))), scores));
        }
        let scores = full_pass(g, model, seq, ctx)?;
        Ok((Stepper::Graph(ctx), scores))
    }

    /// The scores after `seq`, whose last token is the one just picked.
    fn step(&mut self, g: &mut Graph, model: &Model, seq: &[u32]) -> Result<Vec<f32>> {
        match self {
            Stepper::Decoder(d, cache) => {
                if cache.len == cache.cap {
                    cache.clear();
                    let keep = (cache.cap * 3 / 4).max(1);
                    // a picture's tokens cannot be run again from their ids
                    if let Some(v) = &d.vision
                        && seq[seq.len() - keep..].contains(&v.cfg.image_token)
                    {
                        bail!("the reply reached the end of the model's window while a picture is still in it");
                    }
                    d.infer(&seq[seq.len() - keep..], cache, false)
                } else {
                    d.infer(&seq[seq.len() - 1..], cache, false)
                }
            }
            Stepper::Seq2Seq(t, cache) => t.decode(&seq[seq.len() - 1..], cache, false),
            Stepper::Gpt(gpt) => {
                let (v, dims, cache) = &mut **gpt;
                if cache.len == cache.cap {
                    cache.len = 0;
                    let keep = (cache.cap * 3 / 4).max(1);
                    infer(g, v, *dims, &seq[seq.len() - keep..], cache, false)
                } else {
                    infer(g, v, *dims, &seq[seq.len() - 1..], cache, false)
                }
            }
            Stepper::Graph(ctx) => full_pass(g, model, seq, *ctx),
        }
    }
}

/// The scores after `seq` (its last `ctx` tokens) from one forward pass of
/// any model that maps (1, T) token numbers to (1, T, vocab) scores.
fn full_pass(g: &mut Graph, model: &Model, seq: &[u32], ctx: Option<usize>) -> Result<Vec<f32>> {
    let was = g.set_grad_enabled(false);
    let start = ctx.map_or(0, |c| seq.len().saturating_sub(c));
    let r = (|| -> Result<Vec<f32>> {
        let x = Tensor::new(&[1, seq.len() - start], seq[start..].iter().map(|&i| i as f32).collect())?;
        let mark = g.mark();
        let row = (|| -> Result<Vec<f32>> {
            let xi = g.leaf(x, false);
            let y = model.forward_mode(g, xi, false)?;
            let yv = g.value(y)?;
            let sh = yv.shape();
            if sh.len() != 3 || sh[0] != 1 {
                bail!("generation needs a model that gives scores (1, T, vocab), this one gives {}", fmt_shape(sh));
            }
            let vsz = sh[2];
            Ok(yv.data()[yv.numel() - vsz..].to_vec())
        })();
        g.collect(mark);
        row
    })();
    g.set_grad_enabled(was);
    r
}

// ---------------------------------------------------------------- streaming

/// Token numbers to text a piece at a time, as they come: only whole UTF-8
/// characters leave it (the bytes of a character cut across tokens wait for
/// the next token), and when there is a stop text, the end that could be its
/// start waits too, so the stop text itself never leaves.
pub struct TextStream {
    /// Bytes of a character not finished yet (at most three).
    bytes: Vec<u8>,
    /// Every whole character so far (cut at the stop text once it is seen).
    text: String,
    /// How much of `text` has been handed out.
    shown: usize,
    stop_text: Option<String>,
    strip_lead: bool,
    stopped: bool,
    ended: bool,
}

impl TextStream {
    pub fn new(tok: &Tokenizer, stop_text: Option<String>) -> TextStream {
        TextStream {
            bytes: Vec::with_capacity(8),
            text: String::new(),
            shown: 0,
            stop_text: stop_text.filter(|s| !s.is_empty()),
            strip_lead: tok.strips_leading_space(),
            stopped: false,
            ended: false,
        }
    }

    /// Adds one token's bytes. Work and memory per token do not grow with the
    /// length of the text: only the new bytes and a tail as long as the stop text are looked at.
    pub fn push(&mut self, tok: &Tokenizer, id: u32) -> Result<()> {
        if self.stopped || self.ended {
            return Ok(());
        }
        let from = self.text.len();
        tok.token_bytes(id, &mut self.bytes)?;
        loop {
            match std::str::from_utf8(&self.bytes) {
                Ok(s) => {
                    self.text.push_str(s);
                    self.bytes.clear();
                    break;
                }
                Err(e) => {
                    let ok = e.valid_up_to();
                    self.text.push_str(std::str::from_utf8(&self.bytes[..ok]).unwrap_or_default());
                    match e.error_len() {
                        // bytes that can never become a character
                        Some(bad) => {
                            self.text.push('\u{FFFD}');
                            self.bytes.drain(..ok + bad);
                        }
                        // the start of a character: wait for the rest
                        None => {
                            self.bytes.drain(..ok);
                            break;
                        }
                    }
                }
            }
        }
        if self.strip_lead && from == 0 && !self.text.is_empty() {
            // only the first character of the reply can be that space
            self.strip_lead = false;
            if self.text.starts_with(' ') {
                self.text.remove(0);
            }
        }
        if let Some(stop) = &self.stop_text
            && let Some(p) = self.text[self.shown..].find(stop.as_str())
        {
            self.text.truncate(self.shown + p);
            self.stopped = true;
        }
        Ok(())
    }

    /// Whether the stop text has come (nothing more is taken after it).
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// No more tokens will come: bytes of an unfinished character become U+FFFD
    /// and the end held back for the stop text is let go.
    pub fn end(&mut self) {
        if !self.bytes.is_empty() && !self.stopped {
            self.text.push('\u{FFFD}');
        }
        self.bytes.clear();
        self.ended = true;
    }

    /// The text that is ready and not handed out yet.
    pub fn take(&mut self) -> String {
        let mut upto = self.text.len();
        if !self.ended
            && !self.stopped
            && let Some(stop) = &self.stop_text
        {
            // the longest end of the text that is a start of the stop text waits
            let tail = &self.text[self.shown..];
            let mut hold = 0;
            for (k, _) in stop.char_indices().skip(1) {
                if k <= tail.len() && tail.ends_with(&stop[..k]) {
                    hold = k;
                }
            }
            upto -= hold;
        }
        let out = self.text[self.shown..upto].to_string();
        self.shown = upto;
        out
    }

    /// Everything so far (with what is still held back).
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// One reply being generated a token at a time, its key/value cache kept
/// between tokens (the prompt is run once, in [`GenSession::new`]).
pub struct GenSession {
    model: Model,
    tok: Rc<Tokenizer>,
    stepper: Option<Stepper>,
    seq: Vec<u32>,
    scores: Vec<f32>,
    /// The scores are those of the token before the last (the model has to run once more).
    behind: bool,
    produced: usize,
    max_new: usize,
    s: Sampling,
    stop: Vec<u32>,
    stream: TextStream,
    finished: bool,
    done: bool,
}

impl GenSession {
    /// Runs the prompt through the model now; the tokens come from [`GenSession::next_piece`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(g: &mut Graph, model: &Model, tok: Rc<Tokenizer>, prompt_ids: Vec<u32>, max_new: usize, s: Sampling, stop: Vec<u32>, stop_text: Option<String>) -> Result<GenSession> {
        GenSession::with_pictures(g, model, tok, prompt_ids, max_new, s, stop, stop_text, &[])
    }

    /// [`GenSession::new`] for a prompt with pictures: `pictures` holds each
    /// one's tokens, in order, for the runs of the picture token in the prompt.
    #[allow(clippy::too_many_arguments)]
    pub fn with_pictures(g: &mut Graph, model: &Model, tok: Rc<Tokenizer>, prompt_ids: Vec<u32>, max_new: usize, s: Sampling, stop: Vec<u32>, stop_text: Option<String>, pictures: &[decoder::picture::Seen]) -> Result<GenSession> {
        if prompt_ids.is_empty() {
            bail!("generation needs a prompt of at least one token");
        }
        let (stepper, scores) = if max_new == 0 { (None, Vec::new()) } else { Stepper::start(g, model, &prompt_ids, max_new, pictures).map(|(st, sc)| (Some(st), sc))? };
        let stream = TextStream::new(&tok, stop_text);
        Ok(GenSession { model: model.clone(), tok, stepper, seq: prompt_ids, scores, behind: false, produced: 0, max_new, s, stop, stream, finished: max_new == 0, done: false })
    }

    /// Makes the next token and returns the text that is now whole characters
    /// ("" while a character is still cut); after the last piece, `None`.
    pub fn next_piece(&mut self, g: &mut Graph) -> Result<Option<String>> {
        if self.done {
            return Ok(None);
        }
        if !self.finished {
            if self.behind
                && let Some(st) = &mut self.stepper
            {
                self.scores = st.step(g, &self.model, &self.seq)?;
                self.behind = false;
            }
            let next = sample_after(&self.scores, &self.seq, self.s)?;
            self.seq.push(next);
            self.produced += 1;
            self.behind = true;
            if self.stop.contains(&next) {
                self.finished = true;
            } else {
                self.stream.push(&self.tok, next)?;
                self.finished = self.stream.stopped() || self.produced >= self.max_new;
            }
        }
        if self.finished {
            self.stream.end();
            self.done = true;
            self.stepper = None;
        }
        Ok(Some(self.stream.take()))
    }

    /// The text of the reply so far.
    pub fn text(&self) -> String {
        self.stream.text().to_string()
    }

    /// How much of [`GenSession::text`] the pieces have handed out (the rest
    /// may be the start of the stop text).
    pub fn given(&self) -> usize {
        self.stream.shown
    }

    /// Tokens made so far (a stop token included).
    pub fn produced(&self) -> usize {
        self.produced
    }
}

// ---------------------------------------------------------------- training

/// `batch` random windows of `context` tokens from the sequence `tokens`, and the
/// same windows one token later (the next-token targets): two (batch, context) tensors.
pub fn batch(tokens: &Tensor, batch: usize, context: usize) -> Result<(Tensor, Tensor)> {
    let data = tokens.data();
    let n = data.len();
    if batch == 0 || context == 0 {
        bail!("a batch needs at least one window of at least one token");
    }
    if n < context + 1 {
        bail!("{n} tokens are too few for windows of {context} (at least {} are needed)", context + 1);
    }
    let starts: Vec<usize> = rng::with(|r| (0..batch).map(|_| r.below(n - context)).collect());
    let mut x = Vec::with_capacity(batch * context);
    let mut y = Vec::with_capacity(batch * context);
    for s in starts {
        x.extend_from_slice(&data[s..s + context]);
        y.extend_from_slice(&data[s + 1..s + context + 1]);
    }
    Ok((Tensor::new(&[batch, context], x)?, Tensor::new(&[batch, context], y)?))
}

fn window(g: &Graph, model: &Model, context_len: usize) -> Result<usize> {
    match (context_len, context(g, model)) {
        (0, Some(c)) => Ok(c),
        (0, None) => bail!("the model has no position embeddings: give the context length"),
        (n, Some(c)) if n > c => bail!("a context of {n} is longer than the {c} positions the model has"),
        (n, _) => Ok(n),
    }
}

/// `steps` training steps, each on `batch` random windows of `context` tokens
/// (0: the model's context) with next-token cross entropy; gradients are
/// scaled to a total length of at most `clip` (0: not at all). Returns the mean loss.
#[allow(clippy::too_many_arguments)]
pub fn train_text(g: &mut Graph, model: &Model, opt: &mut Optimizer, tokens: &Tensor, steps: usize, batch_size: usize, context_len: usize, clip: f32) -> Result<f32> {
    let ctx = window(g, model, context_len)?;
    let dev = model.device(g);
    let was = g.set_grad_enabled(true);
    let mut total = LossSum::default();
    let r = (|| -> Result<()> {
        for _ in 0..steps.max(1) {
            let mark = g.mark();
            let step = (|| -> Result<Tensor> {
                let (x, y) = batch(tokens, batch_size, ctx)?;
                let xi = g.leaf_placed(x.into_device(dev), false);
                let out = model.forward_mode(g, xi, true)?;
                let l = Loss::CrossEntropy.apply(g, out, &y)?;
                let lt = g.value(l)?.clone();
                LossSum::check(&lt)?;
                g.backward(l)?;
                if clip > 0.0 {
                    nn::clip_grad_norm_t(g, &opt.params, clip)?;
                }
                opt.step(g)?;
                opt.zero_grad(g)?;
                Ok(lt)
            })();
            g.collect(mark);
            total.add(step?)?;
        }
        Ok(())
    })();
    g.set_grad_enabled(was);
    r?;
    let sum = total.read()?;
    if !sum.is_finite() {
        bail!("the loss became {sum}; try a smaller learning rate");
    }
    Ok((sum / steps.max(1) as f64) as f32)
}

/// Losses added up where they were computed: a GPU loss is only read once,
/// at the end, so the steps do not wait for each other.
#[derive(Default)]
struct LossSum {
    host: f64,
    dev: Option<Tensor>,
}

impl LossSum {
    /// Fails on a CPU loss that is not finite (a GPU one is checked at the end).
    fn check(t: &Tensor) -> Result<()> {
        if !t.is_gpu() {
            let v = t.item()?;
            if !v.is_finite() {
                bail!("the loss became {v}; try a smaller learning rate");
            }
        }
        Ok(())
    }

    fn add(&mut self, t: Tensor) -> Result<()> {
        if t.is_gpu() {
            self.dev = Some(match self.dev.take() {
                Some(d) => d.add(&t)?,
                None => t,
            });
        } else {
            self.host += t.item()? as f64;
        }
        Ok(())
    }

    fn read(self) -> Result<f64> {
        let mut s = self.host;
        if let Some(d) = self.dev {
            s += d.item()? as f64;
        }
        Ok(s)
    }
}

/// The mean next-token loss over `steps` random batches, without training
/// (evaluation mode, nothing recorded), like nanoGPT's `estimate_loss`.
pub fn eval_text(g: &mut Graph, model: &Model, tokens: &Tensor, steps: usize, batch_size: usize, context_len: usize) -> Result<f32> {
    let ctx = window(g, model, context_len)?;
    let dev = model.device(g);
    let was = g.set_grad_enabled(false);
    let mut total = LossSum::default();
    let r = (|| -> Result<()> {
        for _ in 0..steps.max(1) {
            let mark = g.mark();
            let step = (|| -> Result<Tensor> {
                let (x, y) = batch(tokens, batch_size, ctx)?;
                let xi = g.leaf_placed(x.into_device(dev), false);
                let out = model.forward_mode(g, xi, false)?;
                let l = Loss::CrossEntropy.apply(g, out, &y)?;
                g.value(l).cloned()
            })();
            g.collect(mark);
            total.add(step?)?;
        }
        Ok(())
    })();
    g.set_grad_enabled(was);
    r?;
    Ok((total.read()? / steps.max(1) as f64) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("llm").join(rel)
    }

    fn parity() -> HashMap<String, Tensor> {
        crate::io::load_safetensors(&fixture("tiny_gpt2/parity.safetensors")).unwrap().into_iter().collect()
    }

    fn max_diff(a: &[f32], b: &[f32]) -> f32 {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    /// T5's tokenizer (SentencePiece's Unigram with its NFKC rules), from a
    /// `tokenizer.json` and from a GGUF file, gives sentencepiece's own token
    /// numbers and text back for Thai, full-width forms, emoji, accents, runs of
    /// spaces and characters it has no piece for.
    #[test]
    fn unigram_matches_sentencepiece() {
        let expected: Value = serde_json::from_str(&read_text(&fixture("tiny_unigram/expected.json")).unwrap()).unwrap();
        let hf = Tokenizer::load(&fixture("tiny_unigram/tokenizer.json")).unwrap();
        let gguf = gguf::tokenizer_from_gguf(&gguf::GgufFile::open(&fixture("tiny_unigram/vocab.gguf")).unwrap()).unwrap();
        for (name, t) in [("tokenizer.json", &hf), ("vocab.gguf", &gguf)] {
            assert_eq!(t.vocab_size(), 150, "{name}");
            for case in expected.as_array().unwrap() {
                let text = case["text"].as_str().unwrap();
                let want: Vec<u32> = case["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
                let ids = t.encode(text).unwrap();
                assert_eq!(ids, want, "{name}: {text:?}");
                assert_eq!(t.decode(&ids).unwrap(), case["decoded"].as_str().unwrap(), "{name}: {text:?}");
            }
        }
    }

    #[test]
    fn gpt2_pieces_follow_the_pattern() {
        assert_eq!(gpt2_pieces("Hello world"), ["Hello", " world"]);
        assert_eq!(gpt2_pieces(" Hello  world "), [" Hello", " ", " world", " "]);
        assert_eq!(gpt2_pieces("I'd've it's 42!?"), ["I", "'d", "'ve", " it", "'s", " 42", "!?"]);
        assert_eq!(gpt2_pieces("a\n\n  b\tc  "), ["a", "\n\n ", " b", "\t", "c", "  "]);
        assert_eq!(gpt2_pieces("PANIC'S"), ["PANIC", "'", "S"]);
        // Thai vowel signs are marks, not letters: they split the word as \p{L} does
        assert_eq!(gpt2_pieces("สวัสดี").concat(), "สวัสดี");
        assert!(gpt2_pieces("สวัสดี").len() > 1);
        assert_eq!(gpt2_pieces("Ⅻ ① x²"), ["Ⅻ", " ①", " x", "²"]);
        assert!(gpt2_pieces("").is_empty());
    }

    #[test]
    fn byte_map_is_gpt2s() {
        let m = bytes_to_unicode();
        assert_eq!(m[b'!' as usize], '!');
        assert_eq!(m[b' ' as usize], 'Ġ');
        assert_eq!(m[b'\n' as usize], 'Ċ');
        assert_eq!(m[0], 'Ā');
        let set: HashSet<char> = m.iter().copied().collect();
        assert_eq!(set.len(), 256);
    }

    #[test]
    fn bpe_matches_pythons_gpt2_tokenizer() {
        let tok = Tokenizer::load(&fixture("bpe")).unwrap();
        assert_eq!(tok.kind(), Kind::Bpe);
        let cases: Value = serde_json::from_str(&std::fs::read_to_string(fixture("bpe/encodings.json")).unwrap()).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(cases.len() > 10);
        for c in cases {
            let text = c["text"].as_str().unwrap();
            let want: Vec<u32> = c["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
            let got = tok.encode(text).unwrap();
            assert_eq!(got, want, "encoding {text:?}");
            assert_eq!(tok.decode(&got).unwrap(), c["decoded"].as_str().unwrap(), "decoding {text:?}");
        }
        assert_eq!(tok.eos(), Some(0));
        assert_eq!(tok.id_of("<|endoftext|>"), Some(0));
        // the same files written back read the same
        let dir = std::env::temp_dir().join(format!("qbml-bpe-{}", std::process::id()));
        tok.save(&dir).unwrap();
        let again = Tokenizer::load(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        for c in cases {
            let text = c["text"].as_str().unwrap();
            assert_eq!(again.encode(text).unwrap(), tok.encode(text).unwrap());
        }
    }

    /// The token table is as long as the largest token number: a vocabulary
    /// file that numbers one token 4 000 000 000 is an error, not 96 GB.
    #[test]
    fn sparse_token_numbers_are_an_error() {
        let vocab = HashMap::from([("a".to_string(), 0), ("x".to_string(), 4_000_000_000)]);
        let e = Tokenizer::base(Kind::Chars, vocab).err().unwrap();
        assert!(e.0.contains("4000000000"), "{e}");
        // gaps of a real vocabulary (added tokens past the end) still load
        let vocab = HashMap::from([("a".to_string(), 0), ("<|pad|>".to_string(), 50_000)]);
        assert_eq!(Tokenizer::base(Kind::Chars, vocab).unwrap().vocab_size(), 50_001);
    }

    /// The pieces a [`TextStream`] gives for `ids` fed one at a time, then the end.
    fn stream_pieces(tok: &Tokenizer, ids: &[u32], stop: Option<&str>) -> Vec<String> {
        let mut s = TextStream::new(tok, stop.map(str::to_string));
        let mut out = Vec::new();
        for &i in ids {
            s.push(tok, i).unwrap();
            out.push(s.take());
            if s.stopped() {
                break;
            }
        }
        s.end();
        out.push(s.take());
        out
    }

    #[test]
    fn session_matches_generate() {
        let mut g = Graph::new();
        let m = decoder::model(Decoder::from_hf(&fixture("tiny_llama"), None).unwrap());
        let tok = Rc::new(bot::tests::tok101());
        let prompt = vec![5, 17, 3, 99, 42];
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        let want = generate(&mut g, &m, &prompt, 20, greedy, &[]).unwrap();
        let mut s = GenSession::new(&mut g, &m, Rc::clone(&tok), prompt, 20, greedy, Vec::new(), None).unwrap();
        let mut got = String::new();
        while let Some(p) = s.next_piece(&mut g).unwrap() {
            got.push_str(&p);
        }
        assert_eq!(got, tok.decode(&want).unwrap());
        assert_eq!(s.text(), got);
        assert_eq!(s.produced(), 20);
        // a stop token ends it and is not shown
        let stop = want[6];
        let cut = want.iter().position(|&t| t == stop).unwrap();
        let mut s = GenSession::new(&mut g, &m, Rc::clone(&tok), vec![5, 17, 3, 99, 42], 20, greedy, vec![stop], None).unwrap();
        while s.next_piece(&mut g).unwrap().is_some() {}
        assert_eq!(s.text(), tok.decode(&want[..cut]).unwrap());
    }

    #[test]
    fn stream_never_splits_a_character() {
        let tok = Tokenizer::load(&fixture("tok_qwen2")).unwrap();
        let text = "ภาษาไทยสวัสดี";
        let ids = tok.encode(text).unwrap();
        // each Thai character is three bytes; a byte-level BPE cuts some of them
        let cut = ids.iter().any(|&i| std::str::from_utf8(&{
            let mut b = Vec::new();
            tok.token_bytes(i, &mut b).unwrap();
            b
        })
        .is_err());
        assert!(cut, "the test needs a token that holds part of a character");
        let pieces = stream_pieces(&tok, &ids, None);
        for p in &pieces {
            assert!(std::str::from_utf8(p.as_bytes()).is_ok());
            assert!(!p.contains('\u{FFFD}'), "{p:?}");
        }
        assert_eq!(pieces.concat(), text);
        // bytes left over at the end become one U+FFFD
        let first_cut = ids.iter().position(|&i| {
            let mut b = Vec::new();
            tok.token_bytes(i, &mut b).unwrap();
            std::str::from_utf8(&b).is_err()
        });
        if let Some(k) = first_cut {
            let mut b = Vec::new();
            for &i in &ids[..=k] {
                tok.token_bytes(i, &mut b).unwrap();
            }
            if std::str::from_utf8(&b).is_err() {
                assert!(stream_pieces(&tok, &ids[..=k], None).concat().ends_with('\u{FFFD}'));
            }
        }
    }

    #[test]
    fn stop_text_is_not_shown() {
        let tok = Tokenizer::chars("ok\nUser: xabc").unwrap();
        let ids: Vec<u32> = "ok\nUser: x".chars().map(|c| tok.id_of(&c.to_string()).unwrap()).collect();
        let pieces = stream_pieces(&tok, &ids, Some("\nUser:"));
        assert_eq!(pieces.concat(), "ok");
        assert!(pieces.iter().all(|p| !p.contains('\n')));
        // a start of the stop text that does not go on is shown after all
        let ids: Vec<u32> = "ok\nUsa".chars().map(|c| tok.id_of(&c.to_string()).unwrap()).collect();
        assert_eq!(stream_pieces(&tok, &ids, Some("\nUser:")).concat(), "ok\nUsa");
        // and at the end of the reply too
        let ids: Vec<u32> = "ok\nUs".chars().map(|c| tok.id_of(&c.to_string()).unwrap()).collect();
        assert_eq!(stream_pieces(&tok, &ids, Some("\nUser:")).concat(), "ok\nUs");
    }

    #[test]
    fn char_tokenizer_round_trip() {
        let tok = Tokenizer::chars("hello world").unwrap();
        assert_eq!(tok.vocab_size(), 8);
        let ids = tok.encode("hello").unwrap();
        assert_eq!(tok.decode(&ids).unwrap(), "hello");
        assert!(tok.encode("xyz").is_err());
        let dir = std::env::temp_dir().join(format!("qbml-chars-{}", std::process::id()));
        tok.save(&dir).unwrap();
        let again = Tokenizer::load(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(again.kind(), Kind::Chars);
        assert_eq!(again.encode("world").unwrap(), tok.encode("world").unwrap());
    }

    #[test]
    fn trained_bpe_compresses_and_round_trips() {
        let text = "the cat sat on the mat. the cat ate the rat. ภาษาไทย ภาษาไทย 🙂\n".repeat(20);
        let tok = Tokenizer::train_bpe(&text, 300, 2).unwrap();
        assert!(tok.vocab_size() <= 300 && tok.vocab_size() > 260, "{} tokens", tok.vocab_size());
        let ids = tok.encode(&text).unwrap();
        assert!(ids.len() * 3 < text.len(), "{} tokens for {} bytes", ids.len(), text.len());
        assert_eq!(tok.decode(&ids).unwrap(), text);
        assert_eq!(tok.encode("unseen words: zebra").map(|i| tok.decode(&i).unwrap()).unwrap(), "unseen words: zebra");
        assert_eq!(tok.encode("a<|endoftext|>b").unwrap()[1], tok.eos().unwrap());
        // the same text trains the same tokenizer
        let again = Tokenizer::train_bpe(&text, 300, 2).unwrap();
        assert_eq!(again.encode(&text).unwrap(), ids);
        assert!(Tokenizer::train_bpe(&text, 100, 2).is_err());
    }

    #[test]
    fn gpt2_logits_match_transformers() {
        let p = parity();
        let mut g = Graph::new();
        let m = load_gpt2(&mut g, &fixture("tiny_gpt2")).unwrap();
        assert!(!m.training);
        assert_eq!(context(&g, &m), Some(16));
        // through the layers (the training path)
        let ids = g.leaf(p["ids"].clone(), false);
        let was = g.set_grad_enabled(false);
        let y = m.forward(&mut g, ids).unwrap();
        g.set_grad_enabled(was);
        let want = &p["logits"];
        assert_eq!(g.value(y).unwrap().shape(), want.shape());
        let d = max_diff(g.value(y).unwrap().data(), want.data());
        assert!(d < 1e-4, "graph logits differ by {d}");
        let xb = g.leaf(p["batch"].clone(), false);
        let yb = m.forward_mode(&mut g, xb, false).unwrap();
        let d = max_diff(g.value(yb).unwrap().data(), p["batch_logits"].data());
        assert!(d < 1e-4, "batch logits differ by {d}");
        // the inference path, all positions at once
        let fast = logits(&mut g, &m, &p["batch"]).unwrap();
        let d = max_diff(fast.data(), p["batch_logits"].data());
        assert!(d < 1e-4, "inference logits differ by {d}");
        // and one token at a time through the cache
        let v = view(&m).unwrap();
        let dims = v.check(&g).unwrap();
        let seq = to_ids(p["ids"].data()).unwrap();
        let mut cache = Cache::new(&g, &v, dims.0, 16);
        let mut rows = infer(&g, &v, dims, &seq[..4], &mut cache, true).unwrap();
        for &t in &seq[4..] {
            rows.extend(infer(&g, &v, dims, &[t], &mut cache, false).unwrap());
        }
        let d = max_diff(&rows, want.data());
        assert!(d < 1e-4, "cached logits differ by {d}");
    }

    #[test]
    fn gpt2_greedy_generation_matches_transformers() {
        let p = parity();
        let mut g = Graph::new();
        let m = load_gpt2(&mut g, &fixture("tiny_gpt2")).unwrap();
        let prompt = to_ids(p["ids"].data()).unwrap();
        let want = to_ids(p["greedy"].data()).unwrap();
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        let out = generate(&mut g, &m, &prompt, 5, greedy, &[]).unwrap();
        assert_eq!(out, want[prompt.len()..]);
        // top-k 1 and a tiny top-p are greedy too
        assert_eq!(generate(&mut g, &m, &prompt, 5, Sampling { top_k: 1, ..Sampling::default() }, &[]).unwrap(), out);
        assert_eq!(generate(&mut g, &m, &prompt, 5, Sampling { top_p: 1e-6, ..Sampling::default() }, &[]).unwrap(), out);
        // past the 16 positions: the window slides and generation goes on
        let long = generate(&mut g, &m, &prompt, 20, greedy, &[]).unwrap();
        assert_eq!(long.len(), 20);
        assert_eq!(long[..5], out[..]);
        // a stop token ends it (the stop token is the last one returned)
        let stopped = generate(&mut g, &m, &prompt, 5, greedy, &[out[1]]).unwrap();
        let first = out.iter().position(|&t| t == out[1]).unwrap();
        assert_eq!(stopped, out[..=first]);
    }

    #[test]
    fn repetition_penalty_lowers_the_tokens_already_seen() {
        let mut scores = vec![2.0, -1.0, 3.0, 0.5];
        penalize(&mut scores, &[0, 1, 1], 2.0);
        assert_eq!(scores, [1.0, -2.0, 3.0, 0.5]);
        let mut g = Graph::new();
        let m = load_gpt2(&mut g, &fixture("tiny_gpt2")).unwrap();
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        let prompt = [1, 2, 3];
        let plain = generate(&mut g, &m, &prompt, 12, greedy, &[]).unwrap();
        let mut seen: std::collections::HashSet<u32> = prompt.into_iter().collect();
        assert!(!plain.iter().all(|&t| seen.insert(t)), "greedy does not repeat itself here: {plain:?}");
        // a strong penalty picks a token not yet in the sequence every time
        let strict = generate(&mut g, &m, &prompt, 12, Sampling { repetition_penalty: 1e9, ..greedy }, &[]).unwrap();
        let mut seen: std::collections::HashSet<u32> = prompt.into_iter().collect();
        assert!(strict.iter().all(|&t| seen.insert(t)), "{strict:?}");
    }

    #[test]
    fn sampling_is_repeatable_with_a_seed() {
        let mut g = Graph::new();
        let m = load_gpt2(&mut g, &fixture("tiny_gpt2")).unwrap();
        let s = Sampling { temperature: 0.9, top_k: 20, top_p: 0.95, ..Sampling::default() };
        rng::seed(5);
        let a = generate(&mut g, &m, &[1, 2, 3], 12, s, &[]).unwrap();
        rng::seed(5);
        let b = generate(&mut g, &m, &[1, 2, 3], 12, s, &[]).unwrap();
        assert_eq!(a, b);
        assert!(a.iter().all(|&t| t < 101));
        // top-k keeps the draws among the k best
        let scores: Vec<f32> = (0..10).map(|i| i as f32).collect();
        for _ in 0..50 {
            assert!(sample(&scores, Sampling { temperature: 5.0, top_k: 3, ..Sampling::default() }).unwrap() >= 7);
        }
    }

    #[test]
    fn gpt2_save_and_load_round_trip() {
        let mut g = Graph::new();
        let m = load_gpt2(&mut g, &fixture("tiny_gpt2")).unwrap();
        let dir = std::env::temp_dir().join(format!("qbml-gpt2-{}", std::process::id()));
        save_gpt2(&g, &m, &dir).unwrap();
        let m2 = load_gpt2(&mut g, &dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let ids = Tensor::parse("[[3, 1, 4, 1, 5, 9, 2, 6]]").unwrap();
        let a = logits(&mut g, &m, &ids).unwrap();
        let b = logits(&mut g, &m2, &ids).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn small_gpt_learns_a_repeating_text() {
        rng::seed(21);
        let text = "hello world! ".repeat(40);
        let tok = Tokenizer::chars(&text).unwrap();
        let ids = tok.encode(&text).unwrap();
        let data = Tensor::from_vec(ids.iter().map(|&i| i as f32).collect());
        let mut g = Graph::new();
        let cfg = GptConfig { vocab: tok.vocab_size(), context: 8, layers: 1, heads: 2, dim: 16, dropout: 0.0, eps: 1e-5 };
        let m = gpt(&mut g, &cfg).unwrap();
        let live = g.live();
        let before = eval_text(&mut g, &m, &data, 2, 8, 0).unwrap();
        let mut opt = Optimizer::new(m.params().into_iter().map(|p| p.1).collect(), Optimizer::parse_kind("adamw").unwrap(), 1e-2, 0.0);
        let mut last = 0.0;
        for _ in 0..60 {
            last = train_text(&mut g, &m, &mut opt, &data, 2, 8, 0, 1.0).unwrap();
        }
        assert_eq!(g.live(), live, "training must not leak tensors");
        let after = eval_text(&mut g, &m, &data, 2, 8, 0).unwrap();
        assert!(after < before * 0.4 && last < 1.0, "loss {before} -> {after} (last train {last})");
        let prompt = tok.encode("hello").unwrap();
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        // 13 tokens through a window of 8: the cache starts again on the way
        let out = generate(&mut g, &m, &prompt, 8, greedy, &[]).unwrap();
        assert_eq!(tok.decode(&out).unwrap(), " world! ");
        // the cached path and a plain pass through the layers agree (inside one window)
        let mut plain = m.clone();
        plain.layers.push(Layer::Act(Unary::MulS(1.0)));
        assert!(view(&plain).is_none());
        assert_eq!(generate(&mut g, &plain, &prompt, 3, greedy, &[]).unwrap(), out[..3]);
    }

    /// `got` within 1e-3 of the largest value of `want` (the GPU adds in another order).
    fn close(got: &[f32], want: &[f32], what: &str) {
        let scale = want.iter().fold(1.0f32, |s, v| s.max(v.abs()));
        let d = max_diff(got, want);
        assert!(d <= 1e-3 * scale, "{what}: GPU and CPU differ by {d} (largest value {scale})");
    }

    fn gpu_or_skip() -> bool {
        let ok = crate::gpu::available();
        if !ok {
            eprintln!("no GPU adapter here, nothing to check");
        }
        ok
    }

    /// The prompt's scores (all positions), then one token at a time through the cache.
    fn cached_rows(g: &Graph, m: &Model, seq: &[u32], prompt: usize, cap: usize) -> (Vec<f32>, bool) {
        let v = view(m).unwrap();
        let dims = v.check(g).unwrap();
        let mut cache = Cache::new(g, &v, dims.0, cap);
        let mut rows = infer(g, &v, dims, &seq[..prompt], &mut cache, true).unwrap();
        for &t in &seq[prompt..] {
            rows.extend(infer(g, &v, dims, &[t], &mut cache, false).unwrap());
        }
        (rows, cache.gpu)
    }

    #[test]
    fn gpt2_inference_on_the_gpu_matches_transformers() {
        if !gpu_or_skip() {
            return;
        }
        let p = parity();
        let mut g = Graph::new();
        let m = load_gpt2(&mut g, &fixture("tiny_gpt2")).unwrap();
        m.to(&mut g, crate::backend::Device::Gpu).unwrap();
        let fast = logits(&mut g, &m, &p["batch"]).unwrap();
        close(fast.data(), p["batch_logits"].data(), "batch logits");
        let seq = to_ids(p["ids"].data()).unwrap();
        let (rows, on_gpu) = cached_rows(&g, &m, &seq, 4, 16);
        assert!(on_gpu, "the cache of a GPU model lives on the GPU");
        close(&rows, p["logits"].data(), "cached logits");
        // a prompt of several tokens gives only the last position's scores
        let v = view(&m).unwrap();
        let dims = v.check(&g).unwrap();
        let mut cache = Cache::new(&g, &v, dims.0, 16);
        let last = infer(&g, &v, dims, &seq, &mut cache, false).unwrap();
        close(&last, &p["logits"].data()[(seq.len() - 1) * dims.1..], "last position");
        assert!(infer(&g, &v, dims, &[1000], &mut cache, false).is_err());
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        let want = to_ids(p["greedy"].data()).unwrap();
        assert_eq!(generate(&mut g, &m, &seq, 5, greedy, &[]).unwrap(), want[seq.len()..]);
        // past the 16 positions the window slides, as on the CPU
        let mut gc = Graph::new();
        let mc = load_gpt2(&mut gc, &fixture("tiny_gpt2")).unwrap();
        assert_eq!(generate(&mut g, &m, &seq, 20, greedy, &[]).unwrap(), generate(&mut gc, &mc, &seq, 20, greedy, &[]).unwrap());
    }

    /// Wider than the fixture: products split over many workgroups, heads of
    /// 96 values and more than 256 cached positions (two blocks of keys).
    #[test]
    fn gpu_inference_matches_the_cpu_on_a_wider_model() {
        if !gpu_or_skip() {
            return;
        }
        rng::seed(8);
        let mut g = Graph::new();
        let cfg = GptConfig { vocab: 70, context: 320, layers: 2, heads: 2, dim: 192, dropout: 0.0, eps: 1e-5 };
        let m = gpt(&mut g, &cfg).unwrap();
        let seq: Vec<u32> = (0..300u32).map(|i| (i * 37 + i / 7) % 70).collect();
        let ids = Tensor::new(&[1, 300], seq.iter().map(|&i| i as f32).collect()).unwrap();
        let (cpu_rows, on_gpu) = cached_rows(&g, &m, &seq, 270, 320);
        assert!(!on_gpu);
        let cpu_all = logits(&mut g, &m, &ids).unwrap();
        m.to(&mut g, crate::backend::Device::Gpu).unwrap();
        let (gpu_rows, on_gpu) = cached_rows(&g, &m, &seq, 270, 320);
        assert!(on_gpu);
        close(&gpu_rows, &cpu_rows, "cached rows");
        close(logits(&mut g, &m, &ids).unwrap().data(), cpu_all.data(), "all positions");
    }

    /// GPT-2 small (124M) against PyTorch, and greedy speed on the CPU and the
    /// GPU. The weights are not in the repository: set `QBNEX_GPT2_DIR` to a
    /// folder with `config.json` and `model.safetensors`.
    #[test]
    #[ignore = "needs the GPT-2 small weights (QBNEX_GPT2_DIR)"]
    fn gpt2_small_speed_on_cpu_and_gpu() {
        let Ok(dir) = std::env::var("QBNEX_GPT2_DIR") else {
            eprintln!("QBNEX_GPT2_DIR is not set");
            return;
        };
        // "The meaning of life is"
        let prompt = [464u32, 3616, 286, 1204, 318];
        let torch_next = [407u32, 262, 976, 355, 262, 3616, 286, 1918, 13];
        let torch_scores = [-103.5464f32, -102.3604, -110.1376];
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        let mut speeds = Vec::new();
        for dev in [crate::backend::Device::Cpu, crate::backend::Device::Gpu] {
            let mut g = Graph::new();
            let m = load_gpt2(&mut g, Path::new(&dir)).unwrap();
            m.to(&mut g, dev).unwrap();
            let ids = Tensor::new(&[1, 5], prompt.iter().map(|&i| i as f32).collect()).unwrap();
            let all = logits(&mut g, &m, &ids).unwrap();
            let vocab = all.shape()[2];
            let last = &all.data()[4 * vocab..4 * vocab + 3];
            for (a, b) in last.iter().zip(torch_scores) {
                assert!((a - b).abs() < 2e-2, "{dev:?}: scores {last:?}, PyTorch {torch_scores:?}");
            }
            // the first run compiles the kernels and fills the pools
            let warm = generate(&mut g, &m, &prompt, 40, greedy, &[]).unwrap();
            assert_eq!(warm[..torch_next.len()], torch_next, "{dev:?}");
            let t0 = std::time::Instant::now();
            let out = generate(&mut g, &m, &prompt, 40, greedy, &[]).unwrap();
            let secs = t0.elapsed().as_secs_f64();
            assert_eq!(out, warm);
            eprintln!("{dev:?}: 40 tokens in {secs:.3} s = {:.1} tokens/s, scores {last:?}", 40.0 / secs);
            speeds.push((out, 40.0 / secs));
        }
        assert_eq!(speeds[0].0, speeds[1].0, "the CPU and the GPU continue differently");
    }

    const FAMILIES: [&str; 9] = ["llama", "mistral", "qwen2", "qwen3", "gemma", "gemma2", "gemma3", "phi3", "falcon_new"];

    fn decoder_model(fam: &str) -> (Model, HashMap<String, Tensor>) {
        let d = Decoder::from_hf(&fixture(&format!("tiny_{fam}")), None).unwrap();
        let p = crate::io::load_safetensors(&fixture(&format!("tiny_{fam}/parity.safetensors"))).unwrap().into_iter().collect();
        (decoder::model(d), p)
    }

    #[test]
    fn decoder_greedy_generation_matches_transformers() {
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        for fam in FAMILIES {
            let (m, p) = decoder_model(fam);
            let mut g = Graph::new();
            let prompt = to_ids(p["ids"].data()).unwrap();
            let want = to_ids(p["greedy"].data()).unwrap();
            let out = generate(&mut g, &m, &prompt, 5, greedy, &[]).unwrap();
            assert_eq!(out, want[prompt.len()..], "{fam}");
            // the scores through llm::logits are the decoder's
            let all = logits(&mut g, &m, &p["batch"]).unwrap();
            assert!(max_diff(all.data(), p["batch_logits"].data()) <= 1e-4, "{fam}");
        }
        assert_eq!(context(&Graph::new(), &decoder_model("llama").0), Some(32));
    }

    #[test]
    fn decoder_generation_past_the_context_keeps_going() {
        let (m, _) = decoder_model("llama");
        let mut g = Graph::new();
        let prompt: Vec<u32> = (0..30u32).map(|i| (i * 7 + 3) % 101).collect();
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        let out = generate(&mut g, &m, &prompt, 20, greedy, &[]).unwrap();
        assert_eq!(out.len(), 20);
        // a prompt longer than the whole context is cut to its end
        let long: Vec<u32> = (0..80u32).map(|i| i % 101).collect();
        assert_eq!(generate(&mut g, &m, &long, 3, greedy, &[]).unwrap().len(), 3);
        // sampled, too
        rng::seed(4);
        let s = Sampling { temperature: 0.8, top_k: 20, top_p: 0.9, ..Sampling::default() };
        assert_eq!(generate(&mut g, &m, &prompt, 20, s, &[]).unwrap().len(), 20);
    }

    #[test]
    fn generation_stops_at_any_stop_id() {
        let greedy = Sampling { temperature: 0.0, ..Sampling::default() };
        let (m, p) = decoder_model("qwen2");
        let mut g = Graph::new();
        let prompt = to_ids(p["ids"].data()).unwrap();
        let want = to_ids(p["greedy"].data()).unwrap()[prompt.len()..].to_vec();
        let third = want[2];
        let first = want.iter().position(|&t| t == third).unwrap();
        let out = generate(&mut g, &m, &prompt, 5, greedy, &[1000, third, 99_999]).unwrap();
        assert_eq!(out, want[..=first]);
        assert_eq!(out.last(), Some(&third));
        // the same through a GPT-2
        let gp = parity();
        let gm = load_gpt2(&mut g, &fixture("tiny_gpt2")).unwrap();
        let prompt = to_ids(gp["ids"].data()).unwrap();
        let want = to_ids(gp["greedy"].data()).unwrap()[prompt.len()..].to_vec();
        let out = generate(&mut g, &gm, &prompt, 5, greedy, &[want[2]]).unwrap();
        assert_eq!(out.last(), Some(&want[2]));
        assert!(out.len() <= 3);
    }

    #[test]
    fn tokenizer_bos_and_stop_ids_come_from_the_folder() {
        let dir = std::env::temp_dir().join(format!("qbml-tokcfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["vocab.json", "merges.txt"] {
            std::fs::copy(fixture("bpe").join(f), dir.join(f)).unwrap();
        }
        let plain = Tokenizer::load(&dir).unwrap();
        assert_eq!((plain.bos(), plain.add_bos()), (None, false));
        assert_eq!(plain.stop_ids(), [0]);
        assert_eq!(plain.encode_prompt("Hello").unwrap(), plain.encode("Hello").unwrap());
        let cfg = serde_json::json!({"add_bos_token": true, "bos_token": {"content": "<|endoftext|>"}, "eos_token": "<|endoftext|>"});
        std::fs::write(dir.join("tokenizer_config.json"), cfg.to_string()).unwrap();
        std::fs::write(dir.join("generation_config.json"), r#"{"eos_token_id": [0, 7]}"#).unwrap();
        let tok = Tokenizer::load(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((tok.bos(), tok.add_bos()), (Some(0), true));
        let ids = tok.encode_prompt("Hello").unwrap();
        assert_eq!(ids[0], 0);
        assert_eq!(ids[1..], tok.encode("Hello").unwrap()[..]);
        // a prompt that already starts with BOS does not get a second one
        assert_eq!(tok.encode_prompt("<|endoftext|>Hello").unwrap(), ids);
        assert_eq!(tok.stop_ids(), [0, 7]);
    }

    fn encodings(dir: &str) -> Vec<Value> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(fixture(dir).join("encodings.json")).unwrap()).unwrap();
        v.as_array().unwrap().clone()
    }

    fn ids_of(v: &Value) -> Vec<u32> {
        v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()
    }

    /// Checks every text of a folder's encodings.json against what the tokenizers
    /// package gave (ids, ids of a prompt, decoded text); returns the time spent encoding.
    fn check_hf(tok: &Tokenizer, dir: &str) -> std::time::Duration {
        let cases = encodings(dir);
        assert!(cases.len() >= 15, "{dir}: {} texts", cases.len());
        let mut spent = std::time::Duration::ZERO;
        for c in &cases {
            let text = c["text"].as_str().unwrap();
            let t0 = std::time::Instant::now();
            let got = tok.encode(text).unwrap();
            spent += t0.elapsed();
            assert_eq!(got, ids_of(&c["ids"]), "{dir}: encoding {text:?}");
            // the tokenizers package puts a second BOS before a text that starts with one; a prompt here gets one
            let mut prompt = ids_of(&c["prompt_ids"]);
            if prompt.len() > 1 && prompt[0] == prompt[1] && tok.bos() == Some(prompt[0]) {
                prompt.remove(0);
            }
            assert_eq!(tok.encode_prompt(text).unwrap(), prompt, "{dir}: prompt {text:?}");
            assert_eq!(tok.decode(&got).unwrap(), c["decoded"].as_str().unwrap(), "{dir}: decoding {text:?}");
        }
        println!("{dir}: {} texts encoded in {spent:?}", cases.len());
        spent
    }

    #[test]
    fn llama3_and_qwen2_splits_match_tokenizers() {
        let llama = Tokenizer::load(&fixture("tok_llama3")).unwrap();
        assert_eq!((llama.kind(), llama.split()), (Kind::Bpe, Split::Llama3));
        check_hf(&llama, "tok_llama3");
        assert_eq!(llama.bos(), llama.id_of("<|begin_of_text|>"));
        let qwen = Tokenizer::load(&fixture("tok_qwen2")).unwrap();
        assert_eq!((qwen.kind(), qwen.split()), (Kind::Bpe, Split::Qwen2));
        check_hf(&qwen, "tok_qwen2");
        assert_eq!((qwen.bos(), qwen.add_bos()), (None, false));
        // the two patterns differ in how many digits go together
        assert_ne!(llama.encode("1234567").unwrap().len(), 7);
        assert_eq!(qwen.encode("1234567").unwrap().len(), 7);
    }

    #[test]
    fn spm_bpe_json_matches_tokenizers() {
        let tok = Tokenizer::load(&fixture("tok_spm_bpe")).unwrap();
        assert_eq!((tok.kind(), tok.split()), (Kind::Spm, Split::Metaspace));
        check_hf(&tok, "tok_spm_bpe");
        assert_eq!((tok.bos(), tok.add_bos()), (Some(1), true));
        assert_eq!(tok.eos(), Some(2));
        // the same model behind a Metaspace pre-tokenizer ("first", split at every ▁)
        let dir = std::env::temp_dir().join(format!("qbml-metaspace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut j: Value = serde_json::from_str(&std::fs::read_to_string(fixture("tok_spm_bpe/tokenizer.json")).unwrap()).unwrap();
        j["normalizer"] = Value::Null;
        j["pre_tokenizer"] = serde_json::json!({"type": "Metaspace", "replacement": "▁", "prepend_scheme": "first", "split": true});
        std::fs::write(dir.join("tokenizer.json"), j.to_string()).unwrap();
        let meta = Tokenizer::load(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(meta.split(), Split::Metaspace);
        for c in encodings("tok_spm_bpe") {
            let text = c["text"].as_str().unwrap();
            assert_eq!(meta.encode(text).unwrap(), ids_of(&c["metaspace_ids"]), "metaspace: encoding {text:?}");
        }
    }

    fn spm_scores_tokenizer() -> Tokenizer {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(fixture("tok_spm_scores/tokens.json")).unwrap()).unwrap();
        let pieces = v.as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_f64().unwrap() as f32, p[2].as_i64().unwrap() as i32)).collect();
        Tokenizer::spm_from_scores(pieces, Some(1), Some(2), true).unwrap()
    }

    #[test]
    fn spm_scores_match_sentencepiece() {
        let tok = spm_scores_tokenizer();
        assert_eq!((tok.kind(), tok.split()), (Kind::Spm, Split::Metaspace));
        let cases = encodings("tok_spm_scores");
        assert!(cases.len() >= 15);
        let mut spent = std::time::Duration::ZERO;
        for c in &cases {
            let text = c["text"].as_str().unwrap();
            let t0 = std::time::Instant::now();
            let got = tok.encode(text).unwrap();
            spent += t0.elapsed();
            assert_eq!(got, ids_of(&c["ids"]), "encoding {text:?}");
            assert_eq!(tok.decode(&got).unwrap(), c["decoded"].as_str().unwrap(), "decoding {text:?}");
        }
        println!("tok_spm_scores: {} texts encoded in {spent:?}", cases.len());
        assert_eq!(tok.encode_prompt("Hello").unwrap()[0], 1);
        assert_eq!(tok.stop_ids()[0], 2);
    }

    #[test]
    fn spm_round_trips_thai_and_emoji() {
        let text = "สวัสดีครับ 🙂\n\tx";
        for tok in [Tokenizer::load(&fixture("tok_spm_bpe")).unwrap(), spm_scores_tokenizer()] {
            let ids = tok.encode(text).unwrap();
            assert_eq!(tok.decode(&ids).unwrap(), text);
            // a character the vocabulary lacks goes as its bytes
            let ids = tok.encode("ญ").unwrap();
            assert_eq!(ids.len(), 4, "{ids:?}");
            assert_eq!(tok.decode(&ids).unwrap(), "ญ");
        }
    }

    #[test]
    fn unknown_split_pattern_is_an_error() {
        let dir = std::env::temp_dir().join(format!("qbml-badsplit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut j: Value = serde_json::from_str(&std::fs::read_to_string(fixture("tok_llama3/tokenizer.json")).unwrap()).unwrap();
        let re = j["pre_tokenizer"]["pretokenizers"][0]["pattern"]["Regex"].as_str().unwrap().replace(r"\p{N}{1,3}", r"\p{N}{1,4}");
        j["pre_tokenizer"]["pretokenizers"][0]["pattern"]["Regex"] = Value::from(re.clone());
        std::fs::write(dir.join("tokenizer.json"), j.to_string()).unwrap();
        let e = Tokenizer::load(&dir).err().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let want: String = re.chars().take(60).collect();
        assert_eq!(e.0, format!("pre-tokenizer pattern is not supported: {want}"));
    }
}
