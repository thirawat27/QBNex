//! `qb_ml_llm_*` exports for `compiler/stdlib/llm.bas`.
//!
//! Models are the `nn` module's models (the same handles, so NN_Optimizer,
//! NN_Save, NN_Load, NN_Forward and NN_Summary work on a GPT). Tokenizers are
//! handles of their own, numbered from 1.

use std::cell::RefCell;

use super::{put, run, text, user_path};
use crate::llm::{self, GptConfig, Sampling, Tokenizer};
use crate::nn::{self, Layer};
use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

thread_local! {
    static TOKENIZERS: RefCell<Vec<Option<Tokenizer>>> = const { RefCell::new(Vec::new()) };
}

fn add_tokenizer(t: Tokenizer) -> i32 {
    TOKENIZERS.with(|v| put(&mut v.borrow_mut(), t))
}

fn with_tokenizer<T>(h: i32, f: impl FnOnce(&Tokenizer) -> Result<T>) -> Result<T> {
    TOKENIZERS.with(|v| {
        let v = v.borrow();
        let t = v.get((h - 1).max(0) as usize).and_then(Option::as_ref).ok_or_else(|| MlError(format!("tokenizer handle {h} is not a tokenizer")))?;
        f(t)
    })
}

fn ids_tensor(ids: &[u32]) -> Tensor {
    Tensor::from_vec(ids.iter().map(|&i| i as f32).collect())
}

fn sampling(temperature: f64, top_k: i32, top_p: f64) -> Sampling {
    Sampling { temperature: temperature as f32, top_k: top_k.max(0) as usize, top_p: if top_p <= 0.0 { 1.0 } else { top_p as f32 } }
}

// ------------------------------------------------------------ text files

/// The bytes of a text file, in the result buffer (BASIC reads them with one call).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_read_file(p: *const u8, l: i64) -> i64 {
    let path = user_path(&unsafe { text(p, l) });
    run(-1, |st| {
        let b = std::fs::read(&path).map_err(|e| MlError(format!("{}: {e}", path.display())))?;
        st.result = b;
        Ok(st.result.len() as i64)
    })
}

// ------------------------------------------------------------ tokenizers

/// A tokenizer with one token per distinct character of the text.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_char_tokenizer(p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |_| Ok(add_tokenizer(Tokenizer::chars(&s)?)))
}

/// A byte-level BPE of `vocab_size` tokens learned from the text.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_train_bpe(p: *const u8, l: i64, vocab_size: i32, min_count: i32) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |_| Ok(add_tokenizer(Tokenizer::train_bpe(&s, vocab_size.max(0) as usize, min_count.max(1) as usize)?)))
}

/// A tokenizer from a folder: vocab.json + merges.txt (GPT-2), tokenizer.json, or vocab.json alone.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_load_tokenizer(p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |_| Ok(add_tokenizer(Tokenizer::load(&path)?)))
}

/// Writes vocab.json (and merges.txt) into a folder.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_save_tokenizer(tok: i32, p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |_| {
        with_tokenizer(tok, |t| t.save(&path))?;
        Ok(1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_vocab_size(tok: i32) -> i32 {
    run(-1, |_| with_tokenizer(tok, |t| Ok(t.vocab_size() as i32)))
}

/// The token numbers of a text, as a tensor (one axis).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_encode(tok: i32, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| {
        let ids = with_tokenizer(tok, |t| t.encode(&s))?;
        Ok(st.new_t(ids_tensor(&ids)))
    })
}

/// The text of a tensor of token numbers, in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_decode(tok: i32, ids: i32) -> i64 {
    run(-1, |st| {
        let ids = llm::to_ids(st.t(ids)?.data())?;
        let s = with_tokenizer(tok, |t| t.decode(&ids))?;
        Ok(st.text_result(s))
    })
}

/// The text of one token, in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_token_text(tok: i32, id: i32) -> i64 {
    run(-1, |st| {
        if id < 0 {
            bail!("token {id} is not a token number");
        }
        let s = with_tokenizer(tok, |t| t.decode(&[id as u32]))?;
        Ok(st.text_result(s))
    })
}

/// The token number of a piece of text that is one token; -1 when it is not one.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_token_id(tok: i32, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(-1, |_| with_tokenizer(tok, |t| Ok(t.id_of(&s).map_or(-1, |i| i as i32))))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_tokenizer_free(tok: i32) {
    TOKENIZERS.with(|v| {
        if let Some(s) = v.borrow_mut().get_mut((tok - 1).max(0) as usize) {
            *s = None;
        }
    });
}

// ------------------------------------------------------------ models

/// A new GPT (an `nn` model): token numbers (N, T) in, scores (N, T, vocab) out.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_gpt(vocab: i32, context: i32, layers: i32, heads: i32, dims: i32, dropout: f64) -> i32 {
    run(0, |st| {
        let c = GptConfig {
            vocab: vocab.max(0) as usize,
            context: context.max(0) as usize,
            layers: layers.max(0) as usize,
            heads: heads.max(0) as usize,
            dim: dims.max(0) as usize,
            dropout: dropout as f32,
            eps: 1e-5,
        };
        let m = llm::gpt(&mut st.g, &c)?;
        Ok(put(&mut st.models, m))
    })
}

/// A Hugging Face GPT-2 folder (config.json + model.safetensors) as an `nn` model.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_load_gpt2(p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |st| {
        let m = llm::load_gpt2(&mut st.g, &path)?;
        Ok(put(&mut st.models, m))
    })
}

/// Writes a GPT as a Hugging Face GPT-2 folder.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_save_gpt2(m: i32, p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |st| {
        llm::save_gpt2(&st.g, st.model(m)?, &path)?;
        Ok(1)
    })
}

/// The longest sequence the model takes (its positions); 0 when it has none.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_context(m: i32) -> i32 {
    run(-1, |st| Ok(llm::context(&st.g, st.model(m)?).unwrap_or(0) as i32))
}

/// Adds a Transformer layer written as text: "positions 64 128" (context, width),
/// "attention 128 4 dropout=0.1" (width, heads), "block 128 4 dropout=0.1 depth=6"
/// (width, heads; depth scales the output weights as GPT-2 does), "tiedhead"
/// (scores from the model's first embedding layer). Returns the layer's number.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_add(m: i32, p: *const u8, l: i64) -> i32 {
    let spec = unsafe { text(p, l) };
    run(-1, |st| {
        let model = st.model(m)?.clone();
        let mut words = spec.split([' ', ',', '\t']).map(str::trim).filter(|w| !w.is_empty());
        let kind = words.next().unwrap_or("").to_ascii_lowercase();
        let mut nums: Vec<f64> = Vec::new();
        let mut named: Vec<(String, f64)> = Vec::new();
        for w in words {
            let bad = || MlError(format!("layer \"{spec}\": \"{w}\" is not a number"));
            match w.split_once('=') {
                Some((k, v)) => named.push((k.to_ascii_lowercase(), super::basic_num(v).ok_or_else(bad)?)),
                None => nums.push(super::basic_num(w).ok_or_else(bad)?),
            }
        }
        let opt = |k: &str, d: f64| named.iter().find(|(n, _)| n == k).map_or(d, |p| p.1);
        let need = |n: usize, usage: &str| -> Result<()> {
            if nums.len() < n {
                bail!("layer \"{spec}\" needs {usage}");
            }
            Ok(())
        };
        let u = |i: usize| nums[i].max(0.0) as usize;
        let drop = opt("dropout", 0.0) as f32;
        let layer = match kind.as_str() {
            "positions" | "posembedding" | "pos_embedding" => {
                need(2, "the context and the width: \"positions 64 128\"")?;
                nn::pos_embedding(&mut st.g, u(0), u(1))?
            }
            "attention" | "selfattention" | "self_attention" => {
                need(2, "the width and the heads: \"attention 128 4\"")?;
                Layer::SelfAttention(nn::attention(&mut st.g, u(0), u(1), drop, 0.02)?)
            }
            "block" | "transformer" => {
                need(2, "the width and the heads: \"block 128 4\"")?;
                let depth = opt("depth", 1.0).max(1.0) as usize;
                Layer::TransformerBlock(nn::transformer_block(&mut st.g, u(0), u(1), drop, depth)?)
            }
            "tiedhead" | "tied_head" => {
                let Some(w) = model.layers.iter().find_map(|l| if let Layer::Embedding { w } = *l { Some(w) } else { None }) else {
                    bail!("a tied head needs an embedding layer before it");
                };
                Layer::TiedHead { w }
            }
            other => bail!("unknown layer \"{other}\" (positions, attention, block, tiedhead)"),
        };
        let model = st.models[(m - 1) as usize].as_mut().expect("checked above");
        model.add(layer);
        Ok(model.layers.len() as i32 - 1)
    })
}

/// Continues the prompt by up to `max_new` tokens; the new text goes to the
/// result buffer. An empty prompt starts from `<|endoftext|>` (or token 0).
/// Generation stops after `<|endoftext|>`, which is left out of the text.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_generate(m: i32, tok: i32, p: *const u8, l: i64, max_new: i32, temperature: f64, top_k: i32, top_p: f64) -> i64 {
    let prompt = unsafe { text(p, l) };
    run(-1, |st| {
        let model = st.model(m)?.clone();
        let (ids, eos) = with_tokenizer(tok, |t| Ok((t.encode(&prompt)?, t.eos())))?;
        let start = if ids.is_empty() { vec![eos.unwrap_or(0)] } else { ids };
        let mut new = llm::generate(&mut st.g, &model, &start, max_new.max(0) as usize, sampling(temperature, top_k, top_p), eos)?;
        if eos.is_some() && new.last().copied() == eos {
            new.pop();
        }
        let s = with_tokenizer(tok, |t| t.decode(&new))?;
        Ok(st.text_result(s))
    })
}

/// Continues a tensor of token numbers by up to `max_new` tokens (stopping
/// after `stop` when it is 0 or more); returns the whole sequence as a tensor.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_generate_ids(m: i32, ids: i32, max_new: i32, temperature: f64, top_k: i32, top_p: f64, stop: i32) -> i32 {
    run(0, |st| {
        let model = st.model(m)?.clone();
        let mut seq = llm::to_ids(st.t(ids)?.data())?;
        let stop = (stop >= 0).then_some(stop as u32);
        let new = llm::generate(&mut st.g, &model, &seq, max_new.max(0) as usize, sampling(temperature, top_k, top_p), stop)?;
        seq.extend(new);
        Ok(st.new_t(ids_tensor(&seq)))
    })
}

/// Training steps on random windows of a token tensor; returns the mean loss (NaN on error).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_train_text(m: i32, o: i32, data: i32, steps: i32, batch: i32, context: i32, clip: f64) -> f64 {
    run(f64::NAN, |st| {
        let model = st.model(m)?.clone();
        let tokens = st.t(data)?.clone();
        let mut opt = st.opt(o)?.clone();
        let r = llm::train_text(&mut st.g, &model, &mut opt, &tokens, steps.max(1) as usize, batch.max(1) as usize, context.max(0) as usize, clip as f32);
        *st.opt(o)? = opt;
        Ok(r? as f64)
    })
}

/// The mean next-token loss over random batches, without training (NaN on error).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_eval_text(m: i32, data: i32, steps: i32, batch: i32, context: i32) -> f64 {
    run(f64::NAN, |st| {
        let model = st.model(m)?.clone();
        let tokens = st.t(data)?.clone();
        Ok(llm::eval_text(&mut st.g, &model, &tokens, steps.max(1) as usize, batch.max(1) as usize, context.max(0) as usize)? as f64)
    })
}

/// Random windows of a token tensor and the same windows one token later: two
/// (batch, context) tensors, listed for `qb_ml_handle` (inputs first). Returns the inputs.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_batch(data: i32, batch: i32, context: i32) -> i32 {
    run(0, |st| {
        let (x, y) = llm::batch(st.t(data)?, batch.max(0) as usize, context.max(0) as usize)?;
        let (hx, hy) = (st.new_t(x), st.new_t(y));
        st.handles = vec![hx, hy];
        Ok(hx)
    })
}

/// Scores (N, T, vocab) of a model for token numbers (N, T), computed without
/// recording gradients (the fast path for a GPT).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_logits(m: i32, ids: i32) -> i32 {
    run(0, |st| {
        let model = st.model(m)?.clone();
        let x = st.t(ids)?.clone();
        let y = llm::logits(&mut st.g, &model, &x)?;
        Ok(st.new_t(y))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{qb_ml_error_copy, qb_ml_error_len, qb_ml_model_param_count, qb_ml_optimizer, qb_ml_result_copy, qb_ml_result_len};
    use super::*;

    fn s(x: &str) -> (*const u8, i64) {
        (x.as_ptr(), x.len() as i64)
    }

    fn result() -> String {
        let n = qb_ml_result_len();
        let mut buf = vec![0u8; n.max(0) as usize];
        let got = unsafe { qb_ml_result_copy(buf.as_mut_ptr(), n) };
        buf.truncate(got as usize);
        String::from_utf8(buf).unwrap()
    }

    fn error() -> String {
        let n = qb_ml_error_len();
        let mut buf = vec![0u8; n.max(0) as usize];
        let got = unsafe { qb_ml_error_copy(buf.as_mut_ptr(), n) };
        buf.truncate(got as usize);
        String::from_utf8(buf).unwrap()
    }

    fn fixture(rel: &str) -> String {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("llm").join(rel).to_string_lossy().into_owned()
    }

    #[test]
    fn char_gpt_trains_and_generates_through_the_exports() {
        crate::rng::seed(31);
        let corpus = "abcabcabcabcabcabcabcabcabcabcabcabcabcabc".repeat(4);
        let (p, l) = s(&corpus);
        let tok = unsafe { qb_ml_llm_char_tokenizer(p, l) };
        assert!(tok > 0, "{}", error());
        assert_eq!(qb_ml_llm_vocab_size(tok), 3);
        let data = unsafe { qb_ml_llm_encode(tok, p, l) };
        assert!(data > 0);
        let m = qb_ml_llm_gpt(3, 8, 1, 2, 16, 0.0);
        assert!(m > 0, "{}", error());
        assert_eq!(qb_ml_llm_context(m), 8);
        assert!(qb_ml_model_param_count(m) > 0);
        let (kp, kl) = s("adamw");
        let o = unsafe { qb_ml_optimizer(m, kp, kl, 0.01, 0.0) };
        assert!(o > 0, "{}", error());
        let first = qb_ml_llm_eval_text(m, data, 2, 4, 0);
        let mut last = f64::NAN;
        for _ in 0..30 {
            last = qb_ml_llm_train_text(m, o, data, 2, 8, 0, 1.0);
        }
        assert!(last.is_finite(), "{}", error());
        assert!(last < first * 0.5, "loss {first} -> {last}");
        let (pp, pl) = s("abc");
        let n = unsafe { qb_ml_llm_generate(m, tok, pp, pl, 6, 0.0, 0, 1.0) };
        assert!(n >= 0, "{}", error());
        assert_eq!(result(), "abcabc");
        // the same through token tensors
        let ids = unsafe { qb_ml_llm_encode(tok, pp, pl) };
        let all = qb_ml_llm_generate_ids(m, ids, 3, 0.0, 0, 1.0, -1);
        assert!(all > 0, "{}", error());
        assert!(qb_ml_llm_decode(tok, all) > 0);
        assert_eq!(result(), "abcabc");
        let x = qb_ml_llm_batch(data, 4, 8);
        assert!(x > 0 && super::super::qb_ml_handle_count() == 2);
        let scores = qb_ml_llm_logits(m, x);
        assert!(scores > 0, "{}", error());
        qb_ml_llm_tokenizer_free(tok);
        assert_eq!(qb_ml_llm_vocab_size(tok), -1);
        assert!(error().contains("not a tokenizer"));
    }

    #[test]
    fn gpt2_folder_and_bpe_through_the_exports() {
        // the paths are kept in variables: the pointers must outlive the calls
        let model_dir = fixture("tiny_gpt2");
        let (p, l) = s(&model_dir);
        let m = unsafe { qb_ml_llm_load_gpt2(p, l) };
        assert!(m > 0, "{}", error());
        assert_eq!(qb_ml_llm_context(m), 16);
        let bpe_dir = fixture("bpe");
        let (bp, bl) = s(&bpe_dir);
        let tok = unsafe { qb_ml_llm_load_tokenizer(bp, bl) };
        assert!(tok > 0, "{}", error());
        let (hp, hl) = s("Hello world");
        let ids = unsafe { qb_ml_llm_encode(tok, hp, hl) };
        assert!(ids > 0);
        assert!(qb_ml_llm_decode(tok, ids) > 0);
        assert_eq!(result(), "Hello world");
        let (ep, el) = s("<|endoftext|>");
        assert_eq!(unsafe { qb_ml_llm_token_id(tok, ep, el) }, 0);
        assert!(qb_ml_llm_token_text(tok, 0) > 0);
        assert_eq!(result(), "<|endoftext|>");
        // an empty prompt starts from <|endoftext|> (token 0, inside the tiny model's 101)
        let (gp, gl) = s("");
        let n = unsafe { qb_ml_llm_generate(m, tok, gp, gl, 4, 0.8, 10, 0.9) };
        assert!(n >= 0, "{}", error());
        let dir = std::env::temp_dir().join(format!("qbml-ffi-gpt2-{}", std::process::id()));
        let d = dir.to_string_lossy().into_owned();
        let (dp, dl) = s(&d);
        assert_eq!(unsafe { qb_ml_llm_save_gpt2(m, dp, dl) }, 1, "{}", error());
        let m2 = unsafe { qb_ml_llm_load_gpt2(dp, dl) };
        let _ = std::fs::remove_dir_all(&dir);
        assert!(m2 > 0, "{}", error());
        // layers from text
        let e = super::super::qb_ml_model_new();
        let (ap, al) = s("positions 8 16");
        assert_eq!(unsafe { qb_ml_llm_add(e, ap, al) }, 0, "{}", error());
        let (bp2, bl2) = s("block 16 4 dropout=0.1 depth=2");
        assert_eq!(unsafe { qb_ml_llm_add(e, bp2, bl2) }, 1, "{}", error());
        let (cp, cl) = s("block 16");
        assert_eq!(unsafe { qb_ml_llm_add(e, cp, cl) }, -1);
        assert!(error().contains("needs"));
        let (tp, tl) = s("tiedhead");
        assert_eq!(unsafe { qb_ml_llm_add(e, tp, tl) }, -1);
        assert!(error().contains("embedding"));
    }
}
