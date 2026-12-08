//! `qb_ml_llm_*` exports for `compiler/stdlib/llm.bas`.
//!
//! Models are the `nn` module's models (the same handles, so NN_Optimizer,
//! NN_Save, NN_Load, NN_Forward and NN_Summary work on a GPT). Tokenizers are
//! handles of their own, numbered from 1; a model loaded with its tokenizer
//! keeps it (tokenizer 0 in a call means the model's own). Chat bots are
//! handles too, kept in this thread like the graph they run on.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::{Map, Value, json};

use super::{put, run, text, user_path};
use crate::llm::bot::LocalBot;
use crate::llm::serve::Server;
use crate::llm::gguf::{self, GgufFile};
use crate::llm::template::{fallback_prompt, render_chat};
use crate::llm::{self, GptConfig, Sampling, Tokenizer};
use crate::nn::{self, Layer};
use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

thread_local! {
    static TOKENIZERS: RefCell<Vec<Option<Rc<Tokenizer>>>> = const { RefCell::new(Vec::new()) };
    /// model handle -> (its tokenizer's handle, whether loading the model made that tokenizer)
    static MODEL_TOKENIZER: RefCell<HashMap<i32, (i32, bool)>> = RefCell::new(HashMap::new());
    static BOTS: RefCell<Vec<Option<LocalBot>>> = const { RefCell::new(Vec::new()) };
    /// Chats served to other programs, numbered from 1.
    static SERVERS: RefCell<Vec<Option<Server>>> = const { RefCell::new(Vec::new()) };
    /// The warning of the last load (too little memory, an unreadable tokenizer).
    static LOAD_WARNING: RefCell<String> = const { RefCell::new(String::new()) };
}

const NO_TOKENIZER: &str = "this model has no tokenizer: pass one or use LLM_SetTokenizer";

fn add_tokenizer(t: Tokenizer) -> i32 {
    TOKENIZERS.with(|v| put(&mut v.borrow_mut(), Rc::new(t)))
}

fn tokenizer_rc(h: i32) -> Result<Rc<Tokenizer>> {
    TOKENIZERS.with(|v| v.borrow().get((h - 1).max(0) as usize).and_then(Option::clone).ok_or_else(|| MlError(format!("tokenizer handle {h} is not a tokenizer"))))
}

fn with_tokenizer<T>(h: i32, f: impl FnOnce(&Tokenizer) -> Result<T>) -> Result<T> {
    let t = tokenizer_rc(h)?;
    f(&t)
}

fn free_tokenizer(tok: i32) {
    TOKENIZERS.with(|v| {
        if let Some(s) = v.borrow_mut().get_mut((tok - 1).max(0) as usize) {
            *s = None;
        }
    });
}

/// The tokenizer handle of model `m` (0 when it has none).
fn model_tokenizer(m: i32) -> i32 {
    MODEL_TOKENIZER.with(|t| t.borrow().get(&m).map_or(0, |p| p.0))
}

/// `tok`, or the model's own tokenizer when `tok` is 0.
fn tokenizer_for(m: i32, tok: i32) -> Result<i32> {
    if tok != 0 {
        return Ok(tok);
    }
    match model_tokenizer(m) {
        0 => bail!("{NO_TOKENIZER}"),
        t => Ok(t),
    }
}

/// Forgets the tokenizer of a freed model (and frees it when loading made it).
pub(super) fn model_freed(m: i32) {
    if let Some((tok, owned)) = MODEL_TOKENIZER.with(|t| t.borrow_mut().remove(&m))
        && owned
    {
        free_tokenizer(tok);
    }
}

/// Forgets every tokenizer, bot and binding (with the rest of the state).
pub(super) fn reset() {
    TOKENIZERS.with(|v| v.borrow_mut().clear());
    MODEL_TOKENIZER.with(|t| t.borrow_mut().clear());
    BOTS.with(|b| b.borrow_mut().clear());
}

fn is_gguf(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
}

fn ids_tensor(ids: &[u32]) -> Tensor {
    Tensor::from_vec(ids.iter().map(|&i| i as f32).collect())
}

/// The sampling of LLM_Generate: a repetition penalty of 0 or less is off.
fn sampling(temperature: f64, top_k: i32, top_p: f64, repetition_penalty: f64) -> Sampling {
    Sampling {
        temperature: temperature as f32,
        top_k: top_k.max(0) as usize,
        top_p: if top_p <= 0.0 { 1.0 } else { top_p as f32 },
        repetition_penalty: if repetition_penalty > 0.0 && repetition_penalty.is_finite() { repetition_penalty as f32 } else { 1.0 },
    }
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

/// A tokenizer from a folder (vocab.json + merges.txt as GPT-2 has them,
/// tokenizer.json, or vocab.json alone) or from a GGUF file.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_load_tokenizer(p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |_| {
        if is_gguf(&path) {
            let f = GgufFile::open(&path)?;
            let mut t = gguf::tokenizer_from_gguf(&f)?;
            t.set_chat_template(gguf::chat_template_from_gguf(&f));
            return Ok(add_tokenizer(t));
        }
        Ok(add_tokenizer(Tokenizer::load(&path)?))
    })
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
    free_tokenizer(tok);
    // a model that pointed at it has no tokenizer now
    MODEL_TOKENIZER.with(|t| t.borrow_mut().retain(|_, v| v.0 != tok));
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

/// Any supported model as an `nn` model: a Hugging Face folder (GPT-2 or a
/// decoder family, chosen by config.json's model_type) or a .gguf file, with
/// the tokenizer its files hold attached. Options (words): "q8_0" quantizes a
/// folder's weights while loading, "cpu"/"gpu" choose the device (otherwise
/// the GPU when there is one and the weights can go there). A warning (too
/// little free memory) is kept for [`qb_ml_llm_load_warning`]; the load goes on.
///
/// # Safety
/// `p` readable for `l` bytes, `op` for `ol`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_load(p: *const u8, l: i64, op: *const u8, ol: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    let options = unsafe { text(op, ol) };
    LOAD_WARNING.with(|w| w.borrow_mut().clear());
    run(0, |st| {
        let loaded = llm::load::load_model(&mut st.g, &path, &options)?;
        let m = put(&mut st.models, loaded.model);
        if let Some(t) = loaded.tokenizer {
            let h = add_tokenizer(t);
            MODEL_TOKENIZER.with(|map| map.borrow_mut().insert(m, (h, true)));
        }
        if let Some(w) = loaded.warning {
            LOAD_WARNING.with(|lw| *lw.borrow_mut() = w);
        }
        Ok(m)
    })
}

/// The warning of the last [`qb_ml_llm_load`], in the result buffer ("" when there was none).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_load_warning() -> i64 {
    let w = LOAD_WARNING.with(|w| w.borrow().clone());
    run(-1, |st| Ok(st.text_result(w)))
}

/// The tokenizer attached to model `m`; 0 when it has none.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_tokenizer(m: i32) -> i32 {
    run(0, |st| {
        st.model(m)?;
        Ok(model_tokenizer(m))
    })
}

/// Attaches tokenizer `tok` to model `m` (0 detaches); 1 = done.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_set_tokenizer(m: i32, tok: i32) -> i32 {
    run(0, |st| {
        st.model(m)?;
        if tok != 0 {
            tokenizer_rc(tok)?;
        }
        let old = MODEL_TOKENIZER.with(|t| if tok == 0 { t.borrow_mut().remove(&m) } else { t.borrow_mut().insert(m, (tok, false)) });
        if let Some((h, true)) = old
            && h != tok
        {
            free_tokenizer(h);
        }
        Ok(1)
    })
}

/// One line about model `m`: its shape, weights, device and chat format, in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_info(m: i32) -> i64 {
    run(-1, |st| {
        let mut s = llm::model_info(&st.g, st.model(m)?);
        match model_tokenizer(m) {
            0 => s.push_str(", no tokenizer, fallback chat format"),
            t => s.push_str(if tokenizer_rc(t)?.chat_template().is_some() { ", chat template" } else { ", fallback chat format" }),
        }
        Ok(st.text_result(s))
    })
}

/// The prompt text model `m` gets for a system text ("" for none) and one
/// user message: its chat template's, or the fallback format's.
///
/// # Safety
/// `sp` readable for `sl` bytes, `tp` for `tl`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_chat_prompt(m: i32, sp: *const u8, sl: i64, tp: *const u8, tl: i64) -> i64 {
    let system = unsafe { text(sp, sl) };
    let user = unsafe { text(tp, tl) };
    run(-1, |st| {
        st.model(m)?;
        let mut messages = Vec::with_capacity(2);
        if !system.is_empty() {
            messages.push(json!({"role": "system", "content": system}));
        }
        messages.push(json!({"role": "user", "content": user}));
        let messages = Value::Array(messages);
        let tok = match model_tokenizer(m) {
            0 => None,
            t => Some(tokenizer_rc(t)?),
        };
        let s = match tok.as_deref().and_then(|t| t.chat_template().map(|tmpl| (t, tmpl))) {
            Some((t, tmpl)) => render_chat(tmpl, &messages, t.bos_text(), t.eos_text(), true, &Map::new())?,
            None => fallback_prompt(&messages),
        };
        Ok(st.text_result(s))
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
/// result buffer. The prompt gets the model's BOS when its tokenizer asks for
/// one; an empty prompt starts from BOS or end-of-text (or token 0).
/// Generation stops after any of the tokenizer's stop tokens, which is left
/// out of the text.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_generate(m: i32, tok: i32, p: *const u8, l: i64, max_new: i32, temperature: f64, top_k: i32, top_p: f64, repetition_penalty: f64) -> i64 {
    let prompt = unsafe { text(p, l) };
    run(-1, |st| {
        let model = st.model(m)?.clone();
        let tok = tokenizer_for(m, tok)?;
        let (ids, first, stops) = with_tokenizer(tok, |t| Ok((t.encode_prompt(&prompt)?, t.bos().or(t.eos()), t.stop_ids())))?;
        let start = if ids.is_empty() { vec![first.unwrap_or(0)] } else { ids };
        let mut new = llm::generate(&mut st.g, &model, &start, max_new.max(0) as usize, sampling(temperature, top_k, top_p, repetition_penalty), &stops)?;
        if new.last().is_some_and(|t| stops.contains(t)) {
            new.pop();
        }
        let s = with_tokenizer(tok, |t| t.decode(&new))?;
        Ok(st.text_result(s))
    })
}

/// Continues a tensor of token numbers by up to `max_new` tokens (stopping
/// after `stop` when it is 0 or more); returns the whole sequence as a tensor.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_generate_ids(m: i32, ids: i32, max_new: i32, temperature: f64, top_k: i32, top_p: f64, repetition_penalty: f64, stop: i32) -> i32 {
    run(0, |st| {
        let model = st.model(m)?.clone();
        let mut seq = llm::to_ids(st.t(ids)?.data())?;
        let stop: Vec<u32> = (stop >= 0).then_some(stop as u32).into_iter().collect();
        let new = llm::generate(&mut st.g, &model, &seq, max_new.max(0) as usize, sampling(temperature, top_k, top_p, repetition_penalty), &stop)?;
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

// ------------------------------------------------------------ chat bots

fn with_bot<T>(b: i64, f: impl FnOnce(&mut LocalBot) -> Result<T>) -> Result<T> {
    BOTS.with(|v| {
        let mut v = v.borrow_mut();
        let bot = v.get_mut((b - 1).max(0) as usize).and_then(Option::as_mut).ok_or_else(|| MlError(format!("chat handle {b} is not a chat")))?;
        f(bot)
    })
}

fn chat_err(e: String) -> MlError {
    MlError(e)
}

/// A chat with model `m`, which needs a tokenizer (its own or one attached).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_new(m: i32) -> i64 {
    run(0, |st| {
        let model = st.model(m)?.clone();
        let tok = match model_tokenizer(m) {
            0 => bail!("{NO_TOKENIZER}"),
            t => tokenizer_rc(t)?,
        };
        let bot = LocalBot::new(model, tok);
        Ok(BOTS.with(|v| put(&mut v.borrow_mut(), bot)) as i64)
    })
}

/// One setting of a chat: temperature, max_tokens, top_k or top_p; 1 = done.
///
/// # Safety
/// `np` readable for `nl` bytes, `vp` for `vl`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_set(b: i64, np: *const u8, nl: i64, vp: *const u8, vl: i64) -> i32 {
    let name = unsafe { text(np, nl) };
    let value = unsafe { text(vp, vl) };
    run(0, |_| with_bot(b, |bot| bot.set(&name, &value).map(|_| 1).map_err(chat_err)))
}

/// The system text of a chat; 1 = done.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_system(b: i64, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |_| {
        with_bot(b, |bot| {
            bot.system(&s);
            Ok(1)
        })
    })
}

/// Adds a message ("user", "ai" or "assistant") without asking; 1 = done.
///
/// # Safety
/// `rp` readable for `rl` bytes, `tp` for `tl`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_add(b: i64, rp: *const u8, rl: i64, tp: *const u8, tl: i64) -> i32 {
    let role = unsafe { text(rp, rl) };
    let t = unsafe { text(tp, tl) };
    run(0, |_| with_bot(b, |bot| bot.add(&role, &t).map(|_| 1).map_err(chat_err)))
}

/// Adds a picture file to the next question (a model that sees pictures); 1 = done.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_picture(b: i64, p: *const u8, l: i64) -> i32 {
    let path = unsafe { text(p, l) };
    run(0, |_| with_bot(b, |bot| bot.picture(&path).map(|_| 1).map_err(chat_err)))
}
/// Asks the chat and returns the whole answer in the result buffer.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_ask(b: i64, p: *const u8, l: i64) -> i64 {
    let q = unsafe { text(p, l) };
    run(-1, |st| {
        let answer = with_bot(b, |bot| bot.ask(&mut st.g, &q).map_err(chat_err))?;
        Ok(st.text_result(answer))
    })
}

/// Asks the chat and starts the answer (the prompt runs through the model
/// now); `qb_ml_llm_bot_more` makes the rest. 1 = started.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_start(b: i64, p: *const u8, l: i64) -> i32 {
    let q = unsafe { text(p, l) };
    run(0, |st| with_bot(b, |bot| bot.start(&mut st.g, &q).map(|_| 1).map_err(chat_err)))
}

/// Makes tokens of the answer until there is text for `qb_ml_llm_bot_piece`
/// (1) or the answer is finished (0); -1 on an error.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_more(b: i64) -> i32 {
    run(-1, |st| with_bot(b, |bot| bot.more(&mut st.g).map(i32::from).map_err(chat_err)))
}

/// The text made since the last call, in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_piece(b: i64) -> i64 {
    run(-1, |st| {
        let s = with_bot(b, |bot| Ok(bot.piece()))?;
        Ok(st.text_result(s))
    })
}

/// Forgets the conversation (the system text and settings stay); 1 = done.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_forget(b: i64) -> i32 {
    run(0, |_| {
        with_bot(b, |bot| {
            bot.forget();
            Ok(1)
        })
    })
}

/// The conversation as JSON, in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_history(b: i64) -> i64 {
    run(-1, |st| {
        let s = with_bot(b, |bot| Ok(bot.history()))?;
        Ok(st.text_result(s))
    })
}

/// Puts back a conversation `qb_ml_llm_bot_history` gave; 1 = done.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_restore(b: i64, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |_| with_bot(b, |bot| bot.restore(&s).map(|_| 1).map_err(chat_err)))
}

/// The last finished answer, in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_last(b: i64) -> i64 {
    run(-1, |st| {
        let s = with_bot(b, |bot| Ok(bot.last().to_string()))?;
        Ok(st.text_result(s))
    })
}

/// Tokens the chat has read (`which` 0: prompts) or written (1: answers).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_tokens(b: i64, which: i32) -> i64 {
    run(-1, |_| with_bot(b, |bot| Ok(if which == 0 { bot.tokens().0 } else { bot.tokens().1 } as i64)))
}

/// Offers a tool with every later question: its name, what it does, and its
/// arguments (names separated by commas, or a whole JSON schema); 1 = done.
///
/// # Safety
/// Each pointer readable for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_tool(b: i64, np: *const u8, nl: i64, dp: *const u8, dl: i64, pp: *const u8, pl: i64) -> i32 {
    let (name, desc, params) = unsafe { (text(np, nl), text(dp, dl), text(pp, pl)) };
    run(0, |_| with_bot(b, |bot| bot.tool(&name, &desc, &params).map(|_| 1).map_err(chat_err)))
}

/// 1 when the last answer asked for a tool that has no result yet, else 0.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_tool_called(b: i64) -> i32 {
    run(-1, |_| with_bot(b, |bot| Ok(i32::from(bot.tool_waiting().is_some()))))
}

/// The name of the tool waiting for a result ("" when none), in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_tool_name(b: i64) -> i64 {
    run(-1, |st| {
        let s = with_bot(b, |bot| Ok(bot.tool_waiting().map(|c| c.name.clone()).unwrap_or_default()))?;
        Ok(st.text_result(s))
    })
}

/// One argument of the tool waiting for a result, in the result buffer.
///
/// # Safety
/// `np` readable for `nl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_tool_arg(b: i64, np: *const u8, nl: i64) -> i64 {
    let name = unsafe { text(np, nl) };
    run(-1, |st| {
        let s = with_bot(b, |bot| Ok(bot.tool_waiting().map(|c| crate::llm::bot::tool_arg(&c.args, &name)).unwrap_or_default()))?;
        Ok(st.text_result(s))
    })
}

/// All arguments of the tool waiting for a result (JSON), in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_tool_args(b: i64) -> i64 {
    run(-1, |st| {
        let s = with_bot(b, |bot| Ok(bot.tool_waiting().map(|c| c.args.clone()).unwrap_or_default()))?;
        Ok(st.text_result(s))
    })
}

/// Gives the result of the tool waiting for one; 1 = done.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_tool_result(b: i64, p: *const u8, l: i64) -> i32 {
    let t = unsafe { text(p, l) };
    run(0, |_| with_bot(b, |bot| bot.tool_result(&t).map(|_| 1).map_err(chat_err)))
}

/// Adds the tool results and makes the next answer, in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_continue(b: i64) -> i64 {
    run(-1, |st| {
        let answer = with_bot(b, |bot| bot.resume(&mut st.g).map_err(chat_err))?;
        Ok(st.text_result(answer))
    })
}

/// Keeps an example for training: a question and the answer to learn; 1 = done.
///
/// # Safety
/// `qp` readable for `ql` bytes, `ap` for `al`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_example(b: i64, qp: *const u8, ql: i64, ap: *const u8, al: i64) -> i32 {
    let (q, a) = unsafe { (text(qp, ql), text(ap, al)) };
    run(0, |_| {
        with_bot(b, |bot| {
            bot.example(&q, &a);
            Ok(1)
        })
    })
}

/// Reads training examples from a JSON Lines file; how many were added, -1 on an error.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_examples_from(b: i64, p: *const u8, l: i64) -> i64 {
    let path = unsafe { text(p, l) };
    run(-1, |_| {
        let body = std::fs::read_to_string(&path).map_err(|e| MlError(format!("{path}: {e}")))?;
        with_bot(b, |bot| bot.examples_from(&body).map(|n| n as i64).map_err(|e| MlError(format!("{path}: {e}"))))
    })
}

/// Steps of training in one pass over the examples (0 without examples).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_train_steps(b: i64) -> i64 {
    run(-1, |_| with_bot(b, |bot| Ok(bot.steps_per_epoch() as i64)))
}

/// One step of training on the chat's next examples: the step's loss (a
/// pass over them all is `qb_ml_llm_bot_train_steps` steps); -1 on an error.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_train(b: i64) -> f64 {
    run(-1.0, |_| with_bot(b, |bot| bot.train_step().map(|s| f64::from(s.loss)).map_err(chat_err)))
}

/// Warnings about the chat's training (memory, a model too big for a CPU),
/// made at its first step; "" for none. In the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_train_warning(b: i64) -> i64 {
    run(-1, |st| {
        let s = with_bot(b, |bot| Ok(bot.train_warning().to_string()))?;
        Ok(st.text_result(s))
    })
}

/// Writes the chat's adapter to folder `dp` (PEFT's files), naming the model
/// `np`; 1 = done.
///
/// # Safety
/// `dp` readable for `dl` bytes, `np` for `nl`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_bot_save_lora(b: i64, dp: *const u8, dl: i64, np: *const u8, nl: i64) -> i32 {
    let (dir, base) = unsafe { (text(dp, dl), text(np, nl)) };
    run(0, |_| with_bot(b, |bot| bot.save_lora(std::path::Path::new(&dir), &base).map(|_| 1).map_err(chat_err)))
}

/// Starts serving with OpenAI's chat API at `port` on `listen` ("" = this
/// computer only); with a key, requests need it. Returns the server's handle.
///
/// # Safety
/// Each pointer readable for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_llm_serve_open(port: i32, lp: *const u8, ll: i64, kp: *const u8, kl: i64, np: *const u8, nl: i64) -> i64 {
    let (listen, key, name) = unsafe { (text(lp, ll), text(kp, kl), text(np, nl)) };
    run(0, |_| {
        let port = u16::try_from(port).map_err(|_| MlError(format!("port {port} is not between 0 and 65535")))?;
        let s = Server::open(port, &listen, &key, &name).map_err(chat_err)?;
        Ok(SERVERS.with(|v| put(&mut v.borrow_mut(), s)) as i64)
    })
}

fn with_server<T>(s: i64, f: impl FnOnce(&mut Server) -> Result<T>) -> Result<T> {
    SERVERS.with(|v| {
        let mut v = v.borrow_mut();
        let server = v.get_mut((s - 1).max(0) as usize).and_then(Option::as_mut).ok_or_else(|| MlError(format!("server handle {s} is not a server")))?;
        f(server)
    })
}

/// Where a server listens (host:port), in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_serve_address(s: i64) -> i64 {
    run(-1, |st| {
        let a = with_server(s, |server| Ok(server.address()))?;
        Ok(st.text_result(a))
    })
}

/// Waits up to `wait_ms` for one request and answers it with chat `b`; a line
/// for the log ("" when nobody came) in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_serve_step(s: i64, b: i64, wait_ms: i32) -> i64 {
    run(-1, |st| {
        let wait = std::time::Duration::from_millis(wait_ms.max(0) as u64);
        let line = with_server(s, |server| with_bot(b, |bot| Ok(server.step(bot, &mut st.g, wait))))?;
        Ok(st.text_result(line))
    })
}

/// Stops a server.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_serve_close(s: i64) {
    SERVERS.with(|v| {
        if let Some(x) = v.borrow_mut().get_mut((s - 1).max(0) as usize) {
            *x = None;
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_llm_bot_free(b: i64) {
    BOTS.with(|v| {
        if let Some(s) = v.borrow_mut().get_mut((b - 1).max(0) as usize) {
            *s = None;
        }
    });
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
        let n = unsafe { qb_ml_llm_generate(m, tok, pp, pl, 6, 0.0, 0, 1.0, 1.0) };
        assert!(n >= 0, "{}", error());
        assert_eq!(result(), "abcabc");
        // the same through token tensors
        let ids = unsafe { qb_ml_llm_encode(tok, pp, pl) };
        let all = qb_ml_llm_generate_ids(m, ids, 3, 0.0, 0, 1.0, 1.0, -1);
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
        // the paths must outlive the raw pointers handed to the exports
        let model_dir = fixture("tiny_gpt2");
        let (p, l) = s(&model_dir);
        let m = unsafe { qb_ml_llm_load(p, l, std::ptr::null(), 0) };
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
        let n = unsafe { qb_ml_llm_generate(m, tok, gp, gl, 4, 0.8, 10, 0.9, 1.0) };
        assert!(n >= 0, "{}", error());
        let dir = std::env::temp_dir().join(format!("qbml-ffi-gpt2-{}", std::process::id()));
        let d = dir.to_string_lossy().into_owned();
        let (dp, dl) = s(&d);
        assert_eq!(unsafe { qb_ml_llm_save_gpt2(m, dp, dl) }, 1, "{}", error());
        let m2 = unsafe { qb_ml_llm_load(dp, dl, std::ptr::null(), 0) };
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

    fn load(rel: &str, options: &str) -> i32 {
        let path = fixture(rel);
        let (p, l) = s(&path);
        let (op, ol) = s(options);
        unsafe { qb_ml_llm_load(p, l, op, ol) }
    }

    fn info(m: i32) -> String {
        assert!(qb_ml_llm_info(m) >= 0, "{}", error());
        result()
    }

    fn chat_prompt(m: i32, system: &str, user: &str) -> String {
        let ((sp, sl), (tp, tl)) = (s(system), s(user));
        assert!(unsafe { qb_ml_llm_chat_prompt(m, sp, sl, tp, tl) } >= 0, "{}", error());
        result()
    }

    #[test]
    fn load_any_model_through_ffi() {
        for rel in ["tiny_gpt2", "tiny_qwen2", "gguf/tiny_llama_q4_0.gguf"] {
            let m = load(rel, "cpu");
            assert!(m > 0, "{rel}: {}", error());
        }
        let q = load("tiny_qwen2", "");
        assert!(q > 0, "{}", error());
        let i = info(q);
        assert!(i.starts_with("qwen2:"), "{i}");
        assert!(i.contains("2 layers") && i.contains("101 tokens"), "{i}");
        let q8 = load("tiny_llama", "q8_0 cpu");
        assert!(q8 > 0, "{}", error());
        assert!(info(q8).contains("weights q8_0"), "{}", info(q8));
        assert!(info(load("gguf/tiny_llama_q4_0.gguf", "")).contains("weights q4_0"));
        assert_eq!(load("no_such_model.gguf", ""), 0);
        assert!(error().contains("model file not found"), "{}", error());
        assert_eq!(load("tiny_llama", "fast"), 0);
        assert!(error().contains("q8_0"), "{}", error());
        assert!(qb_ml_llm_load_warning() >= 0);
    }

    #[test]
    fn loaded_models_carry_their_tokenizer() {
        // tiny_qwen2 has no tokenizer files of its own: the GGUF qwen2 does
        let m = load("gguf/tiny_qwen2_f16.gguf", "cpu");
        assert!(m > 0, "{}", error());
        let tok = qb_ml_llm_tokenizer(m);
        assert!(tok > 0, "{}", error());
        let (pp, pl) = s("Hello");
        assert!(unsafe { qb_ml_llm_generate(m, 0, pp, pl, 5, 0.0, 0, 1.0, 1.0) } >= 0, "{}", error());
        let own = result();
        assert!(unsafe { qb_ml_llm_generate(m, tok, pp, pl, 5, 0.0, 0, 1.0, 1.0) } >= 0, "{}", error());
        assert_eq!(result(), own);
        // a folder with tokenizer files gets them too
        let dir = std::env::temp_dir().join(format!("qbml-ffi-tok-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["config.json", "model.safetensors"] {
            std::fs::copy(std::path::Path::new(&fixture("tiny_qwen2")).join(f), dir.join(f)).unwrap();
        }
        for f in ["tokenizer.json", "tokenizer_config.json"] {
            std::fs::copy(std::path::Path::new(&fixture("tok_qwen2")).join(f), dir.join(f)).unwrap();
        }
        let d = dir.to_string_lossy().into_owned();
        let (dp, dl) = s(&d);
        let folder = unsafe { qb_ml_llm_load(dp, dl, std::ptr::null(), 0) };
        assert!(folder > 0, "{}", error());
        // tok_qwen2 has 400 tokens and tiny_qwen2 only 101 rows: the loader
        // keeps the model, leaves the tokenizer off and says why, rather than
        // failing in the middle of a chat on a token the model cannot read
        assert_eq!(qb_ml_llm_tokenizer(folder), 0);
        assert!(qb_ml_llm_load_warning() > 0);
        assert!(result().contains("400 tokens but the model only 101"), "{}", result());
        // the same tokenizer with a model of 400 rows is attached
        let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
        cfg["vocab_size"] = 400.into();
        std::fs::write(dir.join("config.json"), cfg.to_string()).unwrap();
        let st = crate::io::load_safetensors(&dir.join("model.safetensors")).unwrap();
        let grown: Vec<(String, crate::Tensor)> = st
            .into_iter()
            .map(|(n, t)| {
                if n.ends_with("embed_tokens.weight") || n.ends_with("lm_head.weight") {
                    let cols = t.shape()[1];
                    let mut v = t.data().to_vec();
                    v.resize(400 * cols, 0.01);
                    (n, crate::Tensor::new(&[400, cols], v).unwrap())
                } else {
                    (n, t)
                }
            })
            .collect();
        let refs: Vec<(String, &crate::Tensor)> = grown.iter().map(|(n, t)| (n.clone(), t)).collect();
        crate::io::save_safetensors(&dir.join("model.safetensors"), &refs).unwrap();
        let folder = unsafe { qb_ml_llm_load(dp, dl, std::ptr::null(), 0) };
        let _ = std::fs::remove_dir_all(&dir);
        assert!(folder > 0, "{}", error());
        assert!(qb_ml_llm_tokenizer(folder) > 0);
        // a model made here has none until one is attached
        let gpt = qb_ml_llm_gpt(101, 8, 1, 2, 16, 0.0);
        assert_eq!(qb_ml_llm_tokenizer(gpt), 0);
        assert_eq!(unsafe { qb_ml_llm_generate(gpt, 0, pp, pl, 3, 0.0, 0, 1.0, 1.0) }, -1);
        assert_eq!(error(), NO_TOKENIZER);
        assert_eq!(qb_ml_llm_bot_new(gpt), 0);
        assert_eq!(qb_ml_llm_set_tokenizer(gpt, tok), 1);
        assert_eq!(qb_ml_llm_tokenizer(gpt), tok);
        assert!(unsafe { qb_ml_llm_generate(gpt, 0, pp, pl, 3, 0.0, 0, 1.0, 1.0) } >= 0, "{}", error());
        // freeing the model frees the tokenizer loading made
        super::super::qb_ml_model_free(m);
        assert_eq!(qb_ml_llm_vocab_size(tok), -1);
    }

    #[test]
    fn chat_prompt_through_ffi() {
        let m = load("gguf/tiny_qwen2_f16.gguf", "cpu");
        assert!(m > 0, "{}", error());
        let cases: Value = serde_json::from_str(&std::fs::read_to_string(fixture("templates/qwen25.json")).unwrap()).unwrap();
        let case = cases["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["add_generation_prompt"] == true && c["messages"].as_array().unwrap().len() == 1 && c["messages"][0]["role"] == "user")
            .unwrap();
        let want = case["want"].as_str().unwrap().replace(case["messages"][0]["content"].as_str().unwrap(), "hi");
        assert_eq!(chat_prompt(m, "", "hi"), want);
        assert!(info(m).ends_with(", chat template"), "{}", info(m));
    }

    #[test]
    fn chat_without_template_uses_the_fallback() {
        let m = load("tiny_gpt2", "cpu");
        assert!(m > 0, "{}", error());
        assert_eq!(chat_prompt(m, "Be brief.", "hi"), "Be brief.\n\nUser: hi\nAssistant:");
        assert!(info(m).contains("fallback chat format"), "{}", info(m));
        assert!(info(m).starts_with("gpt2:"), "{}", info(m));
    }

    #[test]
    fn chat_bot_through_ffi() {
        let m = load("tiny_llama", "cpu");
        assert!(m > 0, "{}", error());
        // a character tokenizer exactly as large as the tiny model's vocabulary (101)
        let mut chars: String = (32u8..127).map(char::from).collect();
        chars.push_str("\nกขคงจ");
        let (cp, cl) = s(&chars);
        let tok = unsafe { qb_ml_llm_char_tokenizer(cp, cl) };
        assert_eq!(qb_ml_llm_vocab_size(tok), 101);
        assert_eq!(qb_ml_llm_set_tokenizer(m, tok), 1);
        let b = qb_ml_llm_bot_new(m);
        assert!(b > 0, "{}", error());
        let ((np, nl), (vp, vl)) = (s("temperature"), s("0"));
        assert_eq!(unsafe { qb_ml_llm_bot_set(b, np, nl, vp, vl) }, 1);
        let ((np, nl), (vp, vl)) = (s("max_tokens"), s("6"));
        assert_eq!(unsafe { qb_ml_llm_bot_set(b, np, nl, vp, vl) }, 1);
        let (qp, ql) = s("hi");
        assert!(unsafe { qb_ml_llm_bot_ask(b, qp, ql) } >= 0, "{}", error());
        let asked = result();
        assert!(qb_ml_llm_bot_last(b) >= 0);
        assert_eq!(result(), asked);
        assert!(qb_ml_llm_bot_tokens(b, 0) > 0 && qb_ml_llm_bot_tokens(b, 1) > 0);
        assert!(qb_ml_llm_bot_history(b) > 0);
        let saved = result();
        assert_eq!(qb_ml_llm_bot_forget(b), 1);
        let (hp, hl) = s(&saved);
        assert_eq!(unsafe { qb_ml_llm_bot_restore(b, hp, hl) }, 1, "{}", error());
        // streamed: the same answer to the same question after the same history
        let b2 = qb_ml_llm_bot_new(m);
        let ((np, nl), (vp, vl)) = (s("temperature"), s("0"));
        assert_eq!(unsafe { qb_ml_llm_bot_set(b2, np, nl, vp, vl) }, 1);
        let ((np, nl), (vp, vl)) = (s("max_tokens"), s("6"));
        assert_eq!(unsafe { qb_ml_llm_bot_set(b2, np, nl, vp, vl) }, 1);
        assert_eq!(unsafe { qb_ml_llm_bot_start(b2, qp, ql) }, 1, "{}", error());
        let mut got = String::new();
        while qb_ml_llm_bot_more(b2) == 1 {
            assert!(qb_ml_llm_bot_piece(b2) >= 0);
            got.push_str(&result());
        }
        assert!(qb_ml_llm_bot_piece(b2) >= 0);
        got.push_str(&result());
        assert_eq!(got, asked);
        let ((np, nl), (vp, vl)) = (s("colour"), s("red"));
        assert_eq!(unsafe { qb_ml_llm_bot_set(b, np, nl, vp, vl) }, 0);
        assert!(error().contains("temperature"));
        qb_ml_llm_bot_free(b);
        assert_eq!(qb_ml_llm_bot_forget(b), 0);
        assert!(error().contains("not a chat"));
    }
}
