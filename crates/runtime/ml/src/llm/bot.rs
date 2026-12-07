//! A chat with a local model: the conversation so far, the sampling settings,
//! and the reply generated a piece at a time in the program's own thread.
//!
//! The prompt comes from the model's chat template (rendered from the cached,
//! compiled template), or from the plain `User:` / `Assistant:` format for a
//! model without one, which then stops where the model starts a `User:` line.

use std::rc::Rc;

use serde_json::{Map, Value, json};

use super::template::{fallback_prompt, render_chat};
use super::{GenSession, Sampling, Tokenizer};
use crate::autograd::Graph;
use crate::nn::Model;

/// Where the fallback format stops a reply: the model starting the user's next line.
pub const FALLBACK_STOP: &str = "\nUser:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

pub struct LocalBot {
    model: Model,
    tok: Rc<Tokenizer>,
    messages: Vec<(Role, String)>,
    system: String,
    sampling: Sampling,
    max_tokens: usize,
    last: String,
    tokens_in: u64,
    tokens_out: u64,
    session: Option<GenSession>,
    /// Text made and not yet handed out by [`LocalBot::piece`].
    pending: String,
}

impl LocalBot {
    /// A bot for `model`, which reads and writes text with `tok`.
    pub fn new(model: Model, tok: Rc<Tokenizer>) -> LocalBot {
        LocalBot {
            model,
            tok,
            messages: Vec::new(),
            system: String::new(),
            sampling: Sampling { temperature: 0.7, top_k: 40, top_p: 0.95 },
            max_tokens: 512,
            last: String::new(),
            tokens_in: 0,
            tokens_out: 0,
            session: None,
            pending: String::new(),
        }
    }

    /// One setting: temperature, max_tokens, top_k or top_p.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let key = name.trim().to_ascii_lowercase();
        let num = || -> Result<f64, String> { value.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("{name} must be a number, not \"{value}\"")) };
        match key.as_str() {
            "temperature" => self.sampling.temperature = num()?.max(0.0) as f32,
            "max_tokens" | "maxtokens" => self.max_tokens = num()?.max(1.0) as usize,
            "top_k" | "topk" => self.sampling.top_k = num()?.max(0.0) as usize,
            "top_p" | "topp" => {
                let p = num()?;
                self.sampling.top_p = if p <= 0.0 { 1.0 } else { p.min(1.0) as f32 };
            }
            _ => return Err(format!("unknown setting \"{name}\": use temperature, max_tokens, top_k or top_p")),
        }
        Ok(())
    }

    /// The system text (\"\" for none); it stays when the conversation is forgotten.
    pub fn system(&mut self, text: &str) {
        self.system = text.to_string();
    }

    /// Adds a message to the conversation without asking anything.
    pub fn add(&mut self, role: &str, text: &str) -> Result<(), String> {
        let r = match role.trim().to_ascii_lowercase().as_str() {
            "user" => Role::User,
            "ai" | "assistant" => Role::Assistant,
            "system" => Role::System,
            _ => return Err(format!("unknown role \"{role}\": use user, ai or assistant")),
        };
        if r == Role::System {
            self.system = text.to_string();
        } else {
            self.messages.push((r, text.to_string()));
        }
        Ok(())
    }

    /// Adds `text` from the user, answers it and adds the answer.
    pub fn ask(&mut self, g: &mut Graph, text: &str) -> Result<String, String> {
        self.start(g, text)?;
        let mut answer = String::new();
        while self.more(g)? {
            answer.push_str(&self.piece());
        }
        answer.push_str(&self.piece());
        Ok(answer)
    }

    /// Adds `text` from the user and starts the answer (the prompt runs through
    /// the model now); [`LocalBot::more`] makes the rest. A reply still being
    /// made is dropped, with the question it answered.
    pub fn start(&mut self, g: &mut Graph, text: &str) -> Result<(), String> {
        if self.session.take().is_some() && self.messages.last().is_some_and(|m| m.0 == Role::User) {
            self.messages.pop();
        }
        self.pending.clear();
        self.messages.push((Role::User, text.to_string()));
        let r = self.open(g);
        if r.is_err() {
            self.messages.pop();
        }
        r
    }

    fn open(&mut self, g: &mut Graph) -> Result<(), String> {
        let (prompt, stop_text) = self.prompt()?;
        let mut ids = self.tok.encode_prompt(&prompt).map_err(|e| e.0)?;
        if ids.is_empty() {
            ids.push(self.tok.bos().or(self.tok.eos()).unwrap_or(0));
        }
        self.tokens_in += ids.len() as u64;
        let s = GenSession::new(g, &self.model, Rc::clone(&self.tok), ids, self.max_tokens, self.sampling, self.tok.stop_ids(), stop_text).map_err(|e| e.0)?;
        self.session = Some(s);
        Ok(())
    }

    /// The prompt text for the conversation and where the reply stops in text.
    fn prompt(&self) -> Result<(String, Option<String>), String> {
        let messages = self.messages_json();
        match self.tok.chat_template() {
            Some(t) => Ok((render_chat(t, &messages, self.tok.bos_text(), self.tok.eos_text(), true, &Map::new()).map_err(|e| e.0)?, None)),
            None => Ok((fallback_prompt(&messages), Some(FALLBACK_STOP.to_string()))),
        }
    }

    /// Makes tokens until there is text to hand out (true) or the reply is
    /// finished (false; the reply is then added to the conversation).
    pub fn more(&mut self, g: &mut Graph) -> Result<bool, String> {
        let Some(s) = self.session.as_mut() else { return Ok(false) };
        loop {
            match s.next_piece(g) {
                Ok(Some(p)) if !p.is_empty() => {
                    self.pending.push_str(&p);
                    return Ok(true);
                }
                Ok(Some(_)) => {}
                Ok(None) => {
                    let reply = s.text();
                    self.tokens_out += s.produced() as u64;
                    self.session = None;
                    self.messages.push((Role::Assistant, reply.clone()));
                    self.last = reply;
                    return Ok(false);
                }
                Err(e) => {
                    self.session = None;
                    self.messages.pop();
                    return Err(e.0);
                }
            }
        }
    }

    /// The text made since the last call.
    pub fn piece(&mut self) -> String {
        std::mem::take(&mut self.pending)
    }

    /// Forgets the conversation (the system text and the settings stay).
    pub fn forget(&mut self) {
        self.session = None;
        self.pending.clear();
        self.messages.clear();
    }

    /// The conversation as JSON: `[{"role": ..., "content": ...}, ...]`, the system text first.
    pub fn history(&self) -> String {
        self.messages_json().to_string()
    }

    /// Puts back a conversation [`LocalBot::history`] gave.
    pub fn restore(&mut self, text: &str) -> Result<(), String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("a conversation is a JSON list of messages: {e}"))?;
        let Some(list) = v.as_array() else { return Err("a conversation is a JSON list of {\"role\", \"content\"} messages".into()) };
        let mut system = String::new();
        let mut messages = Vec::with_capacity(list.len());
        for m in list {
            let content = m["content"].as_str().unwrap_or_default().to_string();
            match m["role"].as_str().unwrap_or_default() {
                "system" => system = content,
                "user" => messages.push((Role::User, content)),
                "assistant" | "ai" => messages.push((Role::Assistant, content)),
                other => return Err(format!("unknown role \"{other}\" in the conversation: use system, user or assistant")),
            }
        }
        self.forget();
        self.system = system;
        self.messages = messages;
        Ok(())
    }

    /// The messages the chat template sees: the system text (when there is one) and the conversation.
    pub fn messages_json(&self) -> Value {
        let mut out = Vec::with_capacity(self.messages.len() + 1);
        if !self.system.is_empty() {
            out.push(json!({"role": Role::System.name(), "content": self.system}));
        }
        for (r, c) in &self.messages {
            out.push(json!({"role": r.name(), "content": c}));
        }
        Value::Array(out)
    }

    /// The last finished reply.
    pub fn last(&self) -> &str {
        &self.last
    }

    /// Tokens read (prompts) and written (replies) so far.
    pub fn tokens(&self) -> (u64, u64) {
        (self.tokens_in, self.tokens_out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::llm::load::load_model;
    use std::path::Path;

    fn fixture(rel: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm").join(rel)
    }

    /// A character tokenizer with exactly as many tokens as the tiny models
    /// have (101), so any token they pick is text.
    pub(crate) fn tok101() -> Tokenizer {
        let mut chars: String = (32u8..127).map(char::from).collect();
        chars.push_str("\nกขคงจ");
        let t = Tokenizer::chars(&chars).unwrap();
        assert_eq!(t.vocab_size(), 101);
        t
    }

    fn bot(g: &mut Graph) -> LocalBot {
        let m = load_model(g, &fixture("tiny_llama"), "cpu").unwrap().model;
        let mut b = LocalBot::new(m, Rc::new(tok101()));
        b.set("temperature", "0").unwrap();
        b.set("max_tokens", "8").unwrap();
        b
    }

    #[test]
    fn local_bot_remembers_the_conversation() {
        let mut g = Graph::new();
        let mut b = bot(&mut g);
        b.system("Be brief.");
        let a1 = b.ask(&mut g, "hi").unwrap();
        let a2 = b.ask(&mut g, "and you?").unwrap();
        assert!(!a1.contains("\nUser:") && !a2.contains("\nUser:"));
        let m = b.messages_json();
        let roles: Vec<&str> = m.as_array().unwrap().iter().map(|x| x["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user", "assistant"]);
        assert_eq!(m[2]["content"], a1.as_str());
        assert_eq!(b.last(), a2);
        let (tin, tout) = b.tokens();
        assert!(tin > 0 && tout > 0);
        let saved = b.history();
        b.forget();
        assert_eq!(b.messages_json(), json!([{"role": "system", "content": "Be brief."}]));
        b.restore(&saved).unwrap();
        assert_eq!(b.history(), saved);
        assert!(b.add("robot", "x").unwrap_err().contains("user"));
        let e = b.set("colour", "red").unwrap_err();
        assert!(e.contains("temperature"), "{e}");
        assert!(b.set("top_p", "abc").is_err());
    }

    #[test]
    fn bot_stream_equals_ask() {
        let mut g = Graph::new();
        let (mut a, mut s) = (bot(&mut g), bot(&mut g));
        for q in ["hi", "tell me more"] {
            let want = a.ask(&mut g, q).unwrap();
            s.start(&mut g, q).unwrap();
            let mut got = String::new();
            while s.more(&mut g).unwrap() {
                got.push_str(&s.piece());
            }
            got.push_str(&s.piece());
            assert_eq!(got, want);
        }
        assert_eq!(a.history(), s.history());
    }

    /// Time to the first piece and tokens per second of a bot on tiny_llama
    /// (printed; run with --nocapture to see them).
    #[test]
    fn bot_speed_on_tiny_llama() {
        let mut g = Graph::new();
        let mut b = bot(&mut g);
        b.set("max_tokens", "12").unwrap();
        b.set("temperature", "0.7").unwrap();
        crate::rng::seed(5);
        let (mut first, mut total) = (0.0f64, 0.0f64);
        for _ in 0..20 {
            b.forget();
            let t = std::time::Instant::now();
            b.start(&mut g, "hi").unwrap();
            let mut seen = false;
            while b.more(&mut g).unwrap() {
                if !seen {
                    first += t.elapsed().as_secs_f64();
                    seen = true;
                }
                b.piece();
            }
            total += t.elapsed().as_secs_f64();
        }
        let out = b.tokens().1;
        eprintln!("local bot on tiny_llama: first piece {:.3} ms, {:.0} tokens/s", first / 20.0 * 1e3, out as f64 / total);
    }
}
