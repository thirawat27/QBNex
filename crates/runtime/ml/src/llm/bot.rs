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
use crate::llm::decoder::lora::Lora;
use crate::llm::decoder::train::{self, Example, Trainer};
use crate::nn::Model;
use crate::rng::Rng;

/// Where the fallback format stops a reply: the model starting the user's next line.
pub const FALLBACK_STOP: &str = "\nUser:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
    /// The result of one tool the answer before asked for.
    Tool,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        }
    }
}

/// The model asking for a tool: its name and the arguments as JSON text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalCall {
    pub name: String,
    pub args: String,
}

/// One message of the conversation. `calls` are the tools an answer asked
/// for; `name` is the tool a [`Role::Tool`] message answers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Msg {
    role: Role,
    content: String,
    calls: Vec<LocalCall>,
    name: String,
    /// The pictures sent with a question, as the model's tokens.
    pictures: Vec<Picture>,
}

/// A picture's tokens (one row of the model's width each), shared, not copied.
#[derive(Clone, Debug)]
struct Picture(std::sync::Arc<crate::llm::decoder::picture::Seen>);

impl PartialEq for Picture {
    fn eq(&self, o: &Picture) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &o.0)
    }
}

impl Eq for Picture {}

impl Msg {
    fn new(role: Role, content: impl Into<String>) -> Msg {
        Msg { role, content: content.into(), calls: Vec::new(), name: String::new(), pictures: Vec::new() }
    }
}

/// Where Qwen and Hermes-style models put a call.
const CALL_OPEN: &str = "<tool_call>";
const CALL_CLOSE: &str = "</tool_call>";
/// The token Llama 3.1 writes before a call, when it is decoded as text.
const PYTHON_TAG: &str = "<|python_tag|>";
/// What a result says when the program asked something new without giving it.
const NO_RESULT: &str = "the program gave no result for this tool";

pub struct LocalBot {
    model: Model,
    tok: Rc<Tokenizer>,
    messages: Vec<Msg>,
    /// Tools offered with every question, as chat templates take them.
    tools: Vec<Value>,
    /// The calls of the last answer, and the results given so far in order.
    waiting: Vec<LocalCall>,
    answers: Vec<String>,
    /// Bytes of the reply being made that were handed out already.
    shown: usize,
    system: String,
    sampling: Sampling,
    max_tokens: usize,
    last: String,
    tokens_in: u64,
    tokens_out: u64,
    session: Option<GenSession>,
    /// Text made and not yet handed out by [`LocalBot::piece`].
    pending: String,
    /// While a request is served, the reasoning is kept apart instead of
    /// dropped: what is not yet handed out, how many bytes of the reply were
    /// handed out as reasoning, and all of it once the reply is finished.
    keep_thought: bool,
    thought: String,
    thought_shown: usize,
    reasoning: String,
    /// Conversations to learn from, each ending with the answer to learn,
    /// and the system text each was given with.
    examples: Vec<(String, Vec<Msg>)>,
    teach: Teach,
    /// The training under way: kept between steps so a later Train goes on from it.
    training: Option<Training>,
    /// Warnings about the training made when it started ("" for none).
    train_warning: String,
    /// Pictures for the next question.
    pictures: Vec<Picture>,
}

/// How an adapter is made and trained.
#[derive(Clone, Debug)]
struct Teach {
    rank: usize,
    alpha: f32,
    lr: f32,
    batch: usize,
    /// The projections a new adapter sits on; `None` for every one of the attention.
    targets: Option<Vec<String>>,
}

impl Default for Teach {
    fn default() -> Teach {
        Teach { rank: 8, alpha: 16.0, lr: 2e-4, batch: 4, targets: None }
    }
}

struct Training {
    trainer: Trainer,
    /// The examples as token numbers, in this epoch's order.
    data: Vec<Example>,
    /// Where the next step starts in `data`.
    at: usize,
    rng: Rng,
    /// How many examples the data was made from (more were added: made again).
    from: usize,
}

/// What one step of training did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// The mean loss of the step's answer tokens.
    pub loss: f32,
    /// The step finished a pass over every example.
    pub epoch_end: bool,
}

impl LocalBot {
    /// A bot for `model`, which reads and writes text with `tok`.
    pub fn new(model: Model, tok: Rc<Tokenizer>) -> LocalBot {
        LocalBot {
            model,
            tok,
            messages: Vec::new(),
            tools: Vec::new(),
            waiting: Vec::new(),
            answers: Vec::new(),
            shown: 0,
            system: String::new(),
            sampling: Sampling { temperature: 0.7, top_k: 40, top_p: 0.95, repetition_penalty: 1.0 },
            max_tokens: 512,
            last: String::new(),
            tokens_in: 0,
            tokens_out: 0,
            session: None,
            pending: String::new(),
            keep_thought: false,
            thought: String::new(),
            thought_shown: 0,
            reasoning: String::new(),
            examples: Vec::new(),
            teach: Teach::default(),
            training: None,
            train_warning: String::new(),
            pictures: Vec::new(),
        }
    }

    /// One setting: temperature, max_tokens, top_k, top_p, repetition_penalty
    /// or one of the training.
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
            "repetition_penalty" | "repeat_penalty" => self.sampling.repetition_penalty = penalty(num()?)?,
            // a new shape of adapter starts the training over
            "lora_rank" => {
                self.teach.rank = num()?.clamp(1.0, 1024.0) as usize;
                self.training = None;
            }
            "lora_alpha" => {
                self.teach.alpha = num()?.max(0.0) as f32;
                self.training = None;
            }
            "lora_targets" => {
                let t: Vec<String> = value.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
                if let Some(bad) = t.iter().find(|n| !crate::llm::decoder::lora::TARGETS.contains(&n.as_str())) {
                    return Err(format!("unknown target \"{bad}\"; these are: {}", crate::llm::decoder::lora::TARGETS.join(", ")));
                }
                if t.is_empty() {
                    return Err("lora_targets needs at least one projection, such as q_proj,v_proj".into());
                }
                self.teach.targets = Some(t);
                self.training = None;
            }
            "learning_rate" => {
                self.teach.lr = num()?.max(0.0) as f32;
                if let Some(t) = &mut self.training {
                    t.trainer.lr = self.teach.lr;
                }
            }
            "batch" => self.teach.batch = num()?.clamp(1.0, 4096.0) as usize,
            _ => return Err(format!("unknown setting \"{name}\": use temperature, max_tokens, top_k, top_p, repetition_penalty, lora_rank, lora_alpha, lora_targets, learning_rate or batch")),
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
            self.messages.push(Msg::new(r, text));
        }
        Ok(())
    }

    /// Offers a tool with every later question (one of the same name is
    /// replaced). `params`: names separated by commas (each a required
    /// string), or a whole JSON schema; "" for none. Only a model whose chat
    /// template takes tools can call them.
    pub fn tool(&mut self, name: &str, description: &str, params: &str) -> Result<(), String> {
        if !self.tok.chat_template().is_some_and(|t| t.contains("tools")) {
            return Err("this model was not trained to call tools".into());
        }
        let name = name.trim();
        check_tool_name(name)?;
        let t = json!({"type": "function", "function": {"name": name, "description": description.trim(), "parameters": tool_schema(params)?}});
        match self.tools.iter_mut().find(|x| x["function"]["name"] == name) {
            Some(x) => *x = t,
            None => self.tools.push(t),
        }
        Ok(())
    }

    /// The first call of the last answer that has no result yet.
    pub fn tool_waiting(&self) -> Option<&LocalCall> {
        self.waiting.get(self.answers.len())
    }

    /// Gives the result of the call [`LocalBot::tool_waiting`] shows.
    pub fn tool_result(&mut self, text: &str) -> Result<(), String> {
        if self.tool_waiting().is_none() {
            return Err("no tool call is waiting for a result".into());
        }
        self.answers.push(text.to_string());
        Ok(())
    }

    /// Adds the tool results to the conversation and makes the next answer
    /// (which may ask for tools again).
    pub fn resume(&mut self, g: &mut Graph) -> Result<String, String> {
        if self.waiting.is_empty() {
            return Err("no tool call is waiting: ask a question first".into());
        }
        if let Some(c) = self.tool_waiting() {
            return Err(format!("the result of tool {} is missing: give it with ToolResult first", c.name));
        }
        let at = self.messages.len();
        let (waiting, answers) = (std::mem::take(&mut self.waiting), std::mem::take(&mut self.answers));
        self.push_results(&waiting, &answers);
        self.session = None;
        self.pending.clear();
        if let Err(e) = self.open(g) {
            self.messages.truncate(at);
            self.waiting = waiting;
            self.answers = answers;
            return Err(e);
        }
        self.finish_reply(g)
    }

    fn push_results(&mut self, calls: &[LocalCall], answers: &[String]) {
        for (c, a) in calls.iter().zip(answers) {
            let mut m = Msg::new(Role::Tool, a.clone());
            m.name.clone_from(&c.name);
            self.messages.push(m);
        }
    }

    /// Before a new question: every call of the last answer needs a result.
    fn close_tools(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        let waiting = std::mem::take(&mut self.waiting);
        let mut answers = std::mem::take(&mut self.answers);
        answers.resize(waiting.len(), NO_RESULT.to_string());
        self.push_results(&waiting, &answers);
    }

    /// Makes the rest of a started reply and returns all its text.
    fn finish_reply(&mut self, g: &mut Graph) -> Result<String, String> {
        let mut answer = String::new();
        while self.more(g)? {
            answer.push_str(&self.piece());
        }
        answer.push_str(&self.piece());
        Ok(answer)
    }

    /// Adds `text` from the user, answers it and adds the answer.
    pub fn ask(&mut self, g: &mut Graph, text: &str) -> Result<String, String> {
        self.start(g, text)?;
        self.finish_reply(g)
    }

    /// Adds `text` from the user and starts the answer (the prompt runs through
    /// the model now); [`LocalBot::more`] makes the rest. A reply still being
    /// made is dropped, with the question it answered.
    pub fn start(&mut self, g: &mut Graph, text: &str) -> Result<(), String> {
        if self.session.take().is_some() && self.messages.last().is_some_and(|m| m.role == Role::User) {
            self.messages.pop();
        }
        self.pending.clear();
        self.close_tools();
        let mut m = Msg::new(Role::User, text);
        m.pictures = std::mem::take(&mut self.pictures);
        self.messages.push(m);
        let r = self.open(g);
        if r.is_err() {
            // the pictures wait for the next try
            self.pictures = self.messages.pop().map(|m| m.pictures).unwrap_or_default();
        }
        r
    }

    /// Adds a picture (a .png, .jpg or .bmp file) to the next question; call
    /// it again for more. Only a model that sees pictures (Gemma 3, LLaVA, Qwen2-VL) takes them.
    pub fn picture(&mut self, path: &str) -> Result<(), String> {
        let Some(d) = crate::llm::decoder_of(&self.model).filter(|d| d.vision.is_some()) else {
            return Err("this model cannot see pictures: use one that can, such as Gemma 3 (4B or larger), LLaVA 1.5 or Qwen2-VL, or an API service".into());
        };
        if d.on_gpu() {
            return Err("pictures run on the CPU only for now: load the model with \"cpu\"".into());
        }
        let Some(v) = d.vision.clone() else { return Err("this model cannot see pictures".into()) };
        let p = path.trim();
        if p.starts_with("http://") || p.starts_with("https://") {
            return Err("a model on this computer reads pictures from files, not from the web".into());
        }
        let img = crate::vision::load(std::path::Path::new(p)).map_err(|e| e.0)?;
        let seen = v.see(&img).map_err(|e| e.0)?;
        self.pictures.push(Picture(std::sync::Arc::new(seen)));
        Ok(())
    }

    /// The prompt's ids with each picture where its mark is in the text: the
    /// text between marks is read as usual (BOS only before the first part),
    /// and each mark becomes what the model's processor makes of it.
    fn picture_prompt(&self, prompt: &str, pictures: &[crate::llm::decoder::picture::Seen]) -> Result<Vec<u32>, String> {
        let count = pictures.len();
        let Some(v) = crate::llm::decoder_of(&self.model).and_then(|d| d.vision.clone()) else { return Err("this model cannot see pictures".into()) };
        let parts: Vec<&str> = prompt.split(v.cfg.mark()).collect();
        if parts.len() - 1 != count {
            return Err(format!("the chat format kept {} of the conversation's {count} pictures", parts.len() - 1));
        }
        let gap = self.tok.encode("\n\n").map_err(|e| e.0)?;
        let mut ids = self.tok.encode_prompt(parts[0]).map_err(|e| e.0)?;
        for (part, seen) in parts[1..].iter().zip(pictures) {
            ids.extend(v.cfg.picture_ids(&gap, seen.grid.0 * seen.grid.1));
            ids.extend(self.tok.encode(part).map_err(|e| e.0)?);
        }
        Ok(ids)
    }

    fn open(&mut self, g: &mut Graph) -> Result<(), String> {
        let (prompt, stop_text) = self.prompt()?;
        let pictures: Vec<crate::llm::decoder::picture::Seen> = self.messages.iter().flat_map(|m| m.pictures.iter().map(|p| (*p.0).clone())).collect();
        let mut ids = if pictures.is_empty() { self.tok.encode_prompt(&prompt).map_err(|e| e.0)? } else { self.picture_prompt(&prompt, &pictures)? };
        if ids.is_empty() {
            ids.push(self.tok.bos().or(self.tok.eos()).unwrap_or(0));
        }
        self.tokens_in += ids.len() as u64;
        self.shown = 0;
        self.thought_shown = 0;
        self.thought.clear();
        self.reasoning.clear();
        let s = GenSession::with_pictures(g, &self.model, Rc::clone(&self.tok), ids, self.max_tokens, self.sampling, self.tok.stop_ids(), stop_text, &pictures).map_err(|e| e.0)?;
        self.session = Some(s);
        Ok(())
    }

    /// The prompt text for the conversation and where the reply stops in text.
    fn prompt(&self) -> Result<(String, Option<String>), String> {
        // an encoder-decoder (T5) reads one input and writes its answer: no
        // chat format, no earlier turns
        if crate::llm::seq2seq_of(&self.model).is_some() {
            let last = self.messages.iter().rev().find(|m| m.role == Role::User).map_or("", |m| m.content.as_str());
            return Ok((last.to_string(), None));
        }
        // a picture is its mark before the question's text, as the model's processor writes it
        let messages = if self.messages.iter().any(|m| !m.pictures.is_empty()) {
            let lead = crate::llm::decoder_of(&self.model).and_then(|d| d.vision.as_ref().map(|v| v.cfg.lead())).ok_or("this model cannot see pictures")?;
            let marked: Vec<Msg> = self.messages.iter().map(|m| Msg { content: lead.repeat(m.pictures.len()) + &m.content, ..m.clone() }).collect();
            json_of(&self.system, &marked)
        } else {
            self.messages_json()
        };
        let mut extra = Map::new();
        if !self.tools.is_empty() {
            extra.insert("tools".into(), Value::Array(self.tools.clone()));
        }
        match self.tok.chat_template() {
            Some(t) => Ok((render_chat(t, &messages, self.tok.bos_text(), self.tok.eos_text(), true, &extra).map_err(|e| e.0)?, None)),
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
                    // the reasoning and a call are not shown: text that may
                    // be the start of one waits
                    let full = s.text();
                    let mut made = false;
                    if self.keep_thought
                        && let Some((rs, re)) = reasoning_span(&full)
                    {
                        let (from, re) = (self.thought_shown.max(rs), re.min(s.given()));
                        if re > from {
                            self.thought.push_str(&full[from..re]);
                            self.thought_shown = re;
                            made = true;
                        }
                    }
                    let (start, end) = visible(&full, !self.tools.is_empty());
                    let end = end.min(s.given());
                    self.shown = self.shown.max(start);
                    if end > self.shown {
                        self.pending.push_str(&full[self.shown..end]);
                        self.shown = end;
                        made = true;
                    }
                    if made {
                        return Ok(true);
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) => {
                    let full = s.text();
                    self.tokens_out += s.produced() as u64;
                    self.session = None;
                    let finished = thinking_end(&full);
                    if self.keep_thought {
                        if let Some((rs, mut re)) = reasoning_span(&full) {
                            if finished.is_none() {
                                re = rs + full[rs..].trim_end().len();
                            }
                            let from = self.thought_shown.max(rs);
                            if re > from {
                                self.thought.push_str(&full[from..re]);
                            }
                            self.reasoning = full[rs..re].to_string();
                        }
                        self.thought_shown = 0;
                    }
                    // reasoning cut off by the token limit: its text is all
                    // there is, unless it is kept apart
                    let start = finished.unwrap_or_else(|| match full.find(THINK_OPEN) {
                        Some(_) if self.keep_thought => full.len(),
                        Some(p) => p + THINK_OPEN.len(),
                        None => 0,
                    });
                    let reply = full[start..].to_string();
                    let (content, calls) = if self.tools.is_empty() { (reply, Vec::new()) } else { parse_calls(&reply, &self.tools) };
                    // the text that was held back: the end of the answer, or
                    // what turned out not to be a call
                    let shown = self.shown.max(start) - start;
                    if content.len() > shown && content.is_char_boundary(shown) {
                        self.pending.push_str(&content[shown..]);
                    }
                    self.shown = 0;
                    let mut m = Msg::new(Role::Assistant, content.clone());
                    m.calls.clone_from(&calls);
                    self.messages.push(m);
                    self.waiting = calls;
                    self.answers.clear();
                    self.last = content;
                    return Ok(!self.pending.is_empty() || !self.thought.is_empty());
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

    /// The reasoning made since the last call, while a request is served.
    fn thought_piece(&mut self) -> String {
        std::mem::take(&mut self.thought)
    }

    /// Forgets the conversation (the system text and the settings stay).
    pub fn forget(&mut self) {
        self.session = None;
        self.pending.clear();
        self.messages.clear();
        self.waiting.clear();
        self.answers.clear();
        self.pictures.clear();
        self.shown = 0;
    }

    /// The conversation as JSON: `[{"role": ..., "content": ...}, ...]`, the system text first.
    pub fn history(&self) -> String {
        self.messages_json().to_string()
    }

    /// Puts back a conversation [`LocalBot::history`] gave.
    pub fn restore(&mut self, text: &str) -> Result<(), String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("a conversation is a JSON list of messages: {e}"))?;
        let Some(list) = v.as_array() else { return Err("a conversation is a JSON list of {\"role\", \"content\"} messages".into()) };
        let (system, messages) = parse_messages(list)?;
        self.forget();
        self.system = system;
        // an answer whose calls have no results yet still waits for them
        if let Some(last) = messages.last().filter(|m| m.role == Role::Assistant) {
            self.waiting.clone_from(&last.calls);
        }
        self.messages = messages;
        Ok(())
    }

    /// The messages the chat template sees: the system text (when there is one) and the conversation.
    pub fn messages_json(&self) -> Value {
        json_of(&self.system, &self.messages)
    }

    /// Keeps an example to learn from: `question` answered with `answer`,
    /// under the current system text.
    pub fn example(&mut self, question: &str, answer: &str) {
        self.examples.push((self.system.clone(), vec![Msg::new(Role::User, question), Msg::new(Role::Assistant, answer)]));
    }

    /// Reads examples from a JSON Lines file, one a line: `{"q": ..., "a": ...}`
    /// or `{"messages": [...]}` (whose last message is the answer to learn).
    /// Returns how many were added.
    pub fn examples_from(&mut self, text: &str) -> Result<usize, String> {
        let mut added = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }
            let at = |e: String| format!("line {}: {e}", n + 1);
            let v: Value = serde_json::from_str(line).map_err(|e| at(e.to_string()))?;
            if let Some(list) = v["messages"].as_array() {
                let (system, msgs) = parse_messages(list).map_err(at)?;
                if msgs.last().is_none_or(|m| m.role != Role::Assistant) {
                    return Err(at("the last message is the answer to learn, so it is the assistant's".into()));
                }
                added.push((if system.is_empty() { self.system.clone() } else { system }, msgs));
            } else {
                let field = |k: &[&str]| k.iter().find_map(|k| v[*k].as_str()).map(String::from);
                let (Some(q), Some(a)) = (field(&["q", "question", "prompt"]), field(&["a", "answer", "completion"])) else {
                    return Err(at("each line is {\"q\": \"...\", \"a\": \"...\"} or {\"messages\": [...]}".into()));
                };
                added.push((self.system.clone(), vec![Msg::new(Role::User, q), Msg::new(Role::Assistant, a)]));
            }
        }
        let n = added.len();
        self.examples.extend(added);
        Ok(n)
    }

    /// Examples kept so far.
    pub fn example_count(&self) -> usize {
        self.examples.len()
    }

    /// The text of a conversation as the model reads it: with `open` for the
    /// answer to start (the prompt), or with the whole last message.
    fn render(&self, system: &str, msgs: &[Msg], open: bool) -> Result<String, String> {
        let m = json_of(system, msgs);
        match self.tok.chat_template() {
            Some(t) => render_chat(t, &m, self.tok.bos_text(), self.tok.eos_text(), open, &Map::new()).map_err(|e| e.0),
            // the plain format stops where the model starts the user's next line, so that is learned too
            None => Ok(match msgs.split_last() {
                Some((last, before)) if !open => format!("{} {}{FALLBACK_STOP}", fallback_prompt(&json_of(system, before)), last.content),
                _ => fallback_prompt(&m),
            }),
        }
    }

    /// The examples as token numbers, each with where its answer starts.
    fn tokenized(&self, context: usize) -> Result<Vec<Example>, String> {
        let mut out = Vec::with_capacity(self.examples.len());
        for (n, (system, msgs)) in self.examples.iter().enumerate() {
            let at = |e: String| format!("example {}: {e}", n + 1);
            let prompt = self.render(system, &msgs[..msgs.len() - 1], true).map_err(at)?;
            let full = self.render(system, msgs, false).map_err(at)?;
            let p = self.tok.encode_prompt(&prompt).map_err(|e| at(e.0))?;
            let ids = self.tok.encode_prompt(&full).map_err(|e| at(e.0))?;
            // the answer starts where the two first differ (a template may join the last prompt token to the answer)
            let answer_from = p.iter().zip(&ids).take_while(|(a, b)| a == b).count().max(1);
            if answer_from >= ids.len() {
                return Err(at("the answer is empty".into()));
            }
            if ids.len() > context {
                return Err(at(format!("{} tokens is longer than the model's context of {context}", ids.len())));
            }
            out.push(Example { ids, answer_from });
        }
        Ok(out)
    }

    /// Steps in one pass over the examples.
    pub fn steps_per_epoch(&self) -> usize {
        self.examples.len().div_ceil(self.teach.batch.max(1))
    }

    /// One step of training on the next `batch` examples. The adapter (new
    /// at the first step) is in use from then on, for the chat too; a model
    /// on the GPU moves to the CPU, where adapters and training run.
    pub fn train_step(&mut self) -> Result<Step, String> {
        let Some(d) = crate::llm::decoder_of(&self.model).cloned() else { return Err("only the decoder models (llama, qwen, mistral, gemma, ...) can be trained, not GPT-2 or models built here".into()) };
        if self.examples.is_empty() {
            return Err("there is nothing to learn: add examples with Example or ExamplesFrom first".into());
        }
        self.session = None;
        if self.training.as_ref().is_none_or(|t| t.from != self.examples.len()) {
            let data = self.tokenized(d.cfg.context)?;
            match &mut self.training {
                // more examples: the same adapter goes on learning, with them too
                Some(t) => {
                    t.data = data;
                    t.at = 0;
                    t.from = self.examples.len();
                }
                None => {
                    let lora = match d.lora() {
                        // an adapter loaded with the model goes on learning
                        Some(l) => (*l).clone(),
                        None => {
                            let targets = self.teach.targets.clone().unwrap_or_else(|| crate::llm::decoder::lora::default_targets(&d));
                            Lora::new(&d, self.teach.rank, self.teach.alpha, &targets, 0x5eed).map_err(|e| e.0)?
                        }
                    };
                    self.training = Some(Training { trainer: Trainer::new(lora, self.teach.lr), data, at: 0, rng: Rng::new(0x5eed), from: self.examples.len() });
                }
            }
        }
        let batch = self.teach.batch.max(1);
        let Some(t) = &mut self.training else { unreachable!() };
        if t.at == 0 && t.trainer.steps() == 0 {
            let longest = t.data.iter().map(|e| e.ids.len()).max().unwrap_or(0);
            let answer = t.data.iter().map(|e| e.ids.len() - e.answer_from).max().unwrap_or(0);
            self.train_warning = train::warnings(&d, &t.trainer.lora, longest, answer).join("; ");
        }
        if t.at == 0 {
            // a new pass goes over the examples in a new order
            for i in (1..t.data.len()).rev() {
                let j = (t.rng.uniform() * (i + 1) as f32) as usize % (i + 1);
                t.data.swap(i, j);
            }
        }
        let end = (t.at + batch).min(t.data.len());
        let loss = t.trainer.step(&d, &t.data[t.at..end]).map_err(|e| e.0)?;
        t.at = if end == t.data.len() { 0 } else { end };
        d.set_lora(Some(t.trainer.lora.clone())).map_err(|e| e.0)?;
        Ok(Step { loss, epoch_end: t.at == 0 })
    }

    /// Warnings about the training, made at its first step ("" for none).
    pub fn train_warning(&self) -> &str {
        &self.train_warning
    }

    /// Writes the adapter in use as a PEFT folder; `base` names the model.
    pub fn save_lora(&self, dir: &std::path::Path, base: &str) -> Result<(), String> {
        let Some(d) = crate::llm::decoder_of(&self.model) else { return Err("only the decoder models can have an adapter".into()) };
        let Some(l) = d.lora() else { return Err("there is no adapter to save: train first".into()) };
        l.save(dir, base, d).map_err(|e| e.0)
    }
}

/// A repetition penalty: 1 is off, more makes repeating less likely.
fn penalty(p: f64) -> Result<f32, String> {
    if p > 0.0 { Ok(p as f32) } else { Err(format!("repetition_penalty must be more than 0 (1 is off, 1.1 a light one), not {p}")) }
}

/// The messages a chat template sees: the system text (when there is one) and the conversation.
fn json_of(system: &str, msgs: &[Msg]) -> Value {
    let mut out = Vec::with_capacity(msgs.len() + 1);
    if !system.is_empty() {
        out.push(json!({"role": Role::System.name(), "content": system}));
    }
    for m in msgs {
        let mut v = json!({"role": m.role.name(), "content": m.content});
        if !m.calls.is_empty() {
            // the form chat templates read: arguments as an object
            v["tool_calls"] = m
                .calls
                .iter()
                .map(|c| json!({"type": "function", "function": {"name": c.name, "arguments": serde_json::from_str::<Value>(&c.args).unwrap_or_else(|_| json!({}))}}))
                .collect();
        }
        if m.role == Role::Tool {
            v["name"] = json!(m.name);
        }
        out.push(v);
    }
    Value::Array(out)
}

impl LocalBot {
    /// The last finished reply.
    pub fn last(&self) -> &str {
        &self.last
    }

    /// Tokens read (prompts) and written (replies) so far.
    pub fn tokens(&self) -> (u64, u64) {
        (self.tokens_in, self.tokens_out)
    }

    /// Answers one OpenAI-style chat request (`messages`, `tools`,
    /// `temperature`, `top_p`, `repetition_penalty` / `repeat_penalty`,
    /// `max_completion_tokens` / `max_tokens`) on its
    /// own: the bot's conversation, tools and settings are the same afterwards.
    /// `emit` gets the text, and apart from it the reasoning, as they are
    /// made, and returns false to stop early.
    pub fn serve(&mut self, g: &mut Graph, req: &Value, emit: &mut dyn FnMut(Part) -> bool) -> Result<Served, String> {
        let saved = Saved {
            messages: std::mem::take(&mut self.messages),
            tools: std::mem::take(&mut self.tools),
            waiting: std::mem::take(&mut self.waiting),
            answers: std::mem::take(&mut self.answers),
            system: std::mem::take(&mut self.system),
            sampling: self.sampling,
            max_tokens: self.max_tokens,
            last: std::mem::take(&mut self.last),
        };
        self.session = None;
        self.pending.clear();
        self.keep_thought = true;
        let r = self.serve_request(g, req, emit);
        self.keep_thought = false;
        self.thought.clear();
        self.thought_shown = 0;
        self.reasoning.clear();
        self.session = None;
        self.pending.clear();
        self.shown = 0;
        self.messages = saved.messages;
        self.tools = saved.tools;
        self.waiting = saved.waiting;
        self.answers = saved.answers;
        self.system = saved.system;
        self.sampling = saved.sampling;
        self.max_tokens = saved.max_tokens;
        self.last = saved.last;
        r
    }

    fn serve_request(&mut self, g: &mut Graph, req: &Value, emit: &mut dyn FnMut(Part) -> bool) -> Result<Served, String> {
        let Some(list) = req["messages"].as_array().filter(|l| !l.is_empty()) else { return Err("the request needs \"messages\": a list of {\"role\", \"content\"}".into()) };
        let (system, messages) = parse_messages(list)?;
        self.system = system;
        self.messages = messages;
        if let Some(tools) = req["tools"].as_array().filter(|t| !t.is_empty()) {
            if !self.tok.chat_template().is_some_and(|t| t.contains("tools")) {
                return Err("this model was not trained to call tools".into());
            }
            for t in tools {
                let name = t["function"]["name"].as_str().unwrap_or_default();
                check_tool_name(name)?;
            }
            self.tools.clone_from(tools);
        }
        let number = |key: &str| req.get(key).filter(|v| !v.is_null()).map(|v| v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| format!("\"{key}\" must be a number"))).transpose();
        if let Some(t) = number("temperature")? {
            self.sampling.temperature = t.max(0.0) as f32;
        }
        if let Some(p) = number("top_p")? {
            self.sampling.top_p = if p <= 0.0 { 1.0 } else { p.min(1.0) as f32 };
        }
        if let Some(p) = number("repetition_penalty")?.or(number("repeat_penalty")?) {
            self.sampling.repetition_penalty = penalty(p)?;
        }
        if let Some(n) = number("max_completion_tokens")?.or(number("max_tokens")?) {
            self.max_tokens = n.max(1.0) as usize;
        }
        let (tin, tout) = (self.tokens_in, self.tokens_out);
        self.open(g)?;
        let mut stopped = false;
        loop {
            let more = self.more(g)?;
            let t = self.thought_piece();
            let p = self.piece();
            if (!t.is_empty() && !emit(Part::Reasoning(&t))) || (!p.is_empty() && !emit(Part::Text(&p))) {
                stopped = true;
                break;
            }
            if !more {
                break;
            }
        }
        let made = self.tokens_out - tout;
        if stopped {
            // the finished part still counts
            if let Some(s) = self.session.take() {
                self.tokens_out += s.produced() as u64;
            }
        }
        let calls = std::mem::take(&mut self.waiting);
        let finish = if !calls.is_empty() {
            "tool_calls"
        } else if !stopped && made >= self.max_tokens as u64 {
            "length"
        } else {
            "stop"
        };
        Ok(Served {
            text: std::mem::take(&mut self.last),
            reasoning: std::mem::take(&mut self.reasoning),
            calls,
            finish,
            tokens_in: self.tokens_in - tin,
            tokens_out: self.tokens_out - tout,
        })
    }
}

/// A piece of a served answer as it is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// What a model such as Qwen 3 or DeepSeek-R1 thinks before it answers.
    Reasoning(&'a str),
    Text(&'a str),
}

/// The answer to one served request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Served {
    pub text: String,
    /// The reasoning written before the answer ("" for none).
    pub reasoning: String,
    pub calls: Vec<LocalCall>,
    /// "stop", "length" or "tool_calls", as OpenAI's `finish_reason`.
    pub finish: &'static str,
    pub tokens_in: u64,
    pub tokens_out: u64,
}

/// What [`LocalBot::serve`] puts back after a request.
struct Saved {
    messages: Vec<Msg>,
    tools: Vec<Value>,
    waiting: Vec<LocalCall>,
    answers: Vec<String>,
    system: String,
    sampling: Sampling,
    max_tokens: usize,
    last: String,
}

/// A message's text: a string, or OpenAI's list of parts (the text parts joined).
fn message_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect(),
        _ => String::new(),
    }
}

/// The system text and the conversation of a JSON list of messages.
fn parse_messages(list: &[Value]) -> Result<(String, Vec<Msg>), String> {
    let mut system = String::new();
    let mut messages = Vec::with_capacity(list.len());
    for m in list {
        let content = message_text(&m["content"]);
        match m["role"].as_str().unwrap_or_default() {
            "system" | "developer" => system = content,
            "user" => messages.push(Msg::new(Role::User, content)),
            "assistant" | "ai" => {
                let mut msg = Msg::new(Role::Assistant, content);
                for c in m["tool_calls"].as_array().map(Vec::as_slice).unwrap_or_default() {
                    let f = &c["function"];
                    // OpenAI sends the arguments as JSON text, chat templates as an object
                    let args = match &f["arguments"] {
                        Value::String(s) => s.clone(),
                        Value::Null => "{}".to_string(),
                        v => v.to_string(),
                    };
                    msg.calls.push(LocalCall { name: f["name"].as_str().unwrap_or_default().to_string(), args });
                }
                messages.push(msg);
            }
            "tool" => {
                let mut msg = Msg::new(Role::Tool, content);
                msg.name = match m["name"].as_str() {
                    Some(n) => n.to_string(),
                    // OpenAI's results carry only the call's id: they answer the calls in order
                    None => {
                        let at = messages.iter().rposition(|x: &Msg| x.role != Role::Tool);
                        let k = at.map_or(0, |a| messages.len() - a - 1);
                        at.and_then(|a| messages[a].calls.get(k)).map(|c| c.name.clone()).unwrap_or_default()
                    }
                };
                messages.push(msg);
            }
            other => return Err(format!("unknown role \"{other}\" in the conversation: use system, user, assistant or tool")),
        }
    }
    Ok((system, messages))
}

/// Checks a tool name: 1 to 64 letters, digits, `_` or `-`.
fn check_tool_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok { Ok(()) } else { Err(format!("tool name \"{name}\" must be 1 to 64 letters, digits, _ or -")) }
}

/// The argument schema of a tool: "" for none, names separated by commas
/// (each a required string), or a whole JSON schema starting with "{". The
/// same rules as the online services in qb-ext, so one BASIC program works
/// with both.
fn tool_schema(params: &str) -> Result<Value, String> {
    let p = params.trim();
    if p.starts_with('{') {
        let v: Value = serde_json::from_str(p).map_err(|e| format!("the tool's JSON schema does not parse: {e}"))?;
        return if v.is_object() { Ok(v) } else { Err("the tool's JSON schema must be an object".into()) };
    }
    let mut props = Map::new();
    let mut required = Vec::new();
    for name in p.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        check_tool_name(name).map_err(|_| format!("tool argument \"{name}\" must be letters, digits, _ or -"))?;
        props.insert(name.to_string(), json!({"type": "string"}));
        required.push(name.to_string());
    }
    Ok(json!({"type": "object", "properties": props, "required": required}))
}

/// One argument of a call: a string as it is, anything else as JSON text,
/// "" when it is missing.
pub fn tool_arg(args: &str, name: &str) -> String {
    match serde_json::from_str::<Value>(args).ok().as_ref().and_then(|v| v.get(name.trim())) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

const THINK_OPEN: &str = "<think>";
const THINK_CLOSE: &str = "</think>";

/// Where the answer starts after the reasoning a model such as Qwen 3 or
/// DeepSeek-R1 writes first in `<think>` tags, which is not shown (0 when the
/// reply has none); `None` while the reasoning is still being written.
fn thinking_end(text: &str) -> Option<usize> {
    let t = text.trim_start();
    if !t.starts_with(THINK_OPEN) {
        // spaces alone may come before the tag: wait for the first letter
        return (!THINK_OPEN.starts_with(t)).then_some(0);
    }
    let close = text.find(THINK_CLOSE)? + THINK_CLOSE.len();
    Some(text.len() - text[close..].trim_start().len())
}

/// The reasoning in `<think>` tags at the start of a reply: where its text
/// starts and how far it can be handed out yet, without the spaces around it
/// and a closing tag that may be starting.
fn reasoning_span(text: &str) -> Option<(usize, usize)> {
    let body = text.trim_start().strip_prefix(THINK_OPEN)?;
    let start = text.len() - body.trim_start().len();
    let end = match text[start..].find(THINK_CLOSE) {
        Some(p) => start + p,
        None => (1..THINK_CLOSE.len()).rev().find(|&k| text.ends_with(&THINK_CLOSE[..k])).map_or(text.len(), |k| text.len() - k),
    };
    Some((start, start + text[start..end].trim_end().len()))
}

/// The part of a reply being made that can be shown: after the reasoning,
/// and while tools are offered, before a call.
fn visible(text: &str, tools: bool) -> (usize, usize) {
    let Some(start) = thinking_end(text) else { return (0, 0) };
    (start, if tools { start + visible_end(&text[start..]) } else { text.len() })
}

/// How much of a reply being made can be shown while tools are offered:
/// everything before a call, and nothing of a tail that may become one.
fn visible_end(text: &str) -> usize {
    if let Some(p) = text.find(CALL_OPEN) {
        return p;
    }
    let t = text.trim_start();
    // a reply that is a JSON call (Llama 3.1) shows nothing until it is over
    if t.starts_with('{') || t.starts_with(PYTHON_TAG) || (!t.is_empty() && PYTHON_TAG.starts_with(t)) {
        return 0;
    }
    for k in (1..CALL_OPEN.len()).rev() {
        if text.ends_with(&CALL_OPEN[..k]) {
            return text.len() - k;
        }
    }
    text.len()
}

/// A call written as JSON: `{"name": ..., "arguments" | "parameters": {...}}`
/// (the arguments may also be a string holding JSON). Qwen 2.5's own template
/// shows the call as `{{"name": ...}}`, and small models copy the doubled
/// braces, so one extra pair around the call is taken off.
fn call_from_json(text: &str) -> Option<LocalCall> {
    let t = text.trim();
    let v: Value = serde_json::from_str(t)
        .ok()
        .or_else(|| serde_json::from_str(t.strip_prefix('{')?.strip_suffix('}')?).ok())?;
    let name = v.get("name")?.as_str()?.to_string();
    let args = match v.get("arguments").or_else(|| v.get("parameters")) {
        None | Some(Value::Null) => json!({}),
        Some(Value::String(s)) => serde_json::from_str(s).ok().filter(Value::is_object)?,
        Some(a) if a.is_object() => a.clone(),
        Some(_) => return None,
    };
    Some(LocalCall { name, args: args.to_string() })
}

/// The visible text of a finished reply and the calls it makes: calls in
/// `<tool_call>` tags (Qwen and Hermes-style models), or a reply that is one
/// JSON call of an offered tool (Llama 3.1).
fn parse_calls(reply: &str, tools: &[Value]) -> (String, Vec<LocalCall>) {
    if let Some(p) = reply.find(CALL_OPEN) {
        let mut calls = Vec::new();
        let mut rest = &reply[p..];
        while let Some(s) = rest.find(CALL_OPEN) {
            let after = &rest[s + CALL_OPEN.len()..];
            let (body, next) = match after.find(CALL_CLOSE) {
                Some(e) => (&after[..e], &after[e + CALL_CLOSE.len()..]),
                None => (after, ""),
            };
            calls.extend(call_from_json(body));
            rest = next;
        }
        if !calls.is_empty() {
            return (reply[..p].trim_end().to_string(), calls);
        }
    }
    let t = reply.trim();
    let t = t.strip_prefix(PYTHON_TAG).unwrap_or(t).trim();
    if t.starts_with('{')
        && let Some(c) = call_from_json(t)
        && tools.iter().any(|x| x["function"]["name"] == c.name.as_str())
    {
        return (String::new(), vec![c]);
    }
    (reply.to_string(), Vec::new())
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

    pub(crate) fn bot(g: &mut Graph) -> LocalBot {
        let m = load_model(g, &fixture("tiny_llama"), "cpu").unwrap().model;
        let mut b = LocalBot::new(m, Rc::new(tok101()));
        b.set("temperature", "0").unwrap();
        b.set("max_tokens", "8").unwrap();
        b
    }

    /// A tiny bot taught to reason first, as Qwen 3 does: it answers "a" with
    /// "<think>hm</think>ok", and its conversation is empty.
    pub(crate) fn thinking_bot(g: &mut Graph) -> LocalBot {
        let m = load_model(g, &fixture("tiny_llama_rope_linear"), "cpu").unwrap().model;
        let mut b = LocalBot::new(m, Rc::new(tok101()));
        for (k, v) in [("temperature", "0"), ("max_tokens", "40"), ("learning_rate", "0.01"), ("batch", "1"), ("lora_targets", "q_proj,k_proj,v_proj,o_proj,gate_proj,up_proj,down_proj")] {
            b.set(k, v).unwrap();
        }
        b.example("a", "<think>hm</think>ok");
        for _ in 0..200 {
            b.train_step().unwrap();
        }
        // nothing of the reasoning, not even the space before it, is shown
        assert_eq!(b.ask(g, "a").unwrap(), "ok");
        b.forget();
        b
    }

    #[test]
    fn repetition_penalty_setting_changes_the_reply() {
        let mut g = Graph::new();
        let mut b = bot(&mut g);
        b.set("max_tokens", "10").unwrap();
        let plain = b.ask(&mut g, "hi").unwrap();
        b.forget();
        // 1 is off: the reply is the same as without the setting
        b.set("repetition_penalty", "1").unwrap();
        assert_eq!(b.ask(&mut g, "hi").unwrap(), plain);
        b.forget();
        b.set("repetition_penalty", "1e9").unwrap();
        assert_ne!(b.ask(&mut g, "hi").unwrap(), plain);
        assert!(b.set("repetition_penalty", "0").unwrap_err().contains("more than 0"));
        // a served request may ask for one too, as llama.cpp and vLLM take it
        b.forget();
        b.set("repetition_penalty", "1").unwrap();
        let req = json!({"messages": [{"role": "user", "content": "hi"}], "repeat_penalty": 1e9});
        let served = b.serve(&mut g, &req, &mut |_| true).unwrap();
        assert_ne!(served.text, plain);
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
    fn bot_learns_examples_and_saves_them() {
        // a tiny model with room for a whole example (and the plain format's "User:" after it)
        let mut g = Graph::new();
        let fresh = |g: &mut Graph, opts: &str| {
            let m = load_model(g, &fixture("tiny_llama_rope_linear"), opts).unwrap().model;
            let mut b = LocalBot::new(m, Rc::new(tok101()));
            b.set("temperature", "0").unwrap();
            b.set("max_tokens", "12").unwrap();
            b
        };
        let mut b = fresh(&mut g, "cpu");
        assert!(b.train_step().unwrap_err().contains("nothing to learn"));
        b.example("a", "yes");
        assert_eq!(b.examples_from("{\"q\": \"b\", \"a\": \"no\"}\n\n").unwrap(), 1);
        assert!(b.examples_from("{\"x\": 1}").unwrap_err().starts_with("line 1"));
        for (k, v) in [("learning_rate", "0.01"), ("batch", "2"), ("lora_targets", "q_proj,k_proj,v_proj,o_proj,gate_proj,up_proj,down_proj")] {
            b.set(k, v).unwrap();
        }
        assert!(b.set("lora_targets", "wings").is_err());
        assert_eq!(b.steps_per_epoch(), 1);
        let first = b.train_step().unwrap();
        assert!(first.epoch_end);
        let mut last = first.loss;
        for _ in 0..79 {
            last = b.train_step().unwrap().loss;
        }
        assert!(last < first.loss / 4.0, "loss {} to {last}", first.loss);
        assert_eq!(b.ask(&mut g, "a").unwrap().trim(), "yes");
        assert_eq!(b.ask(&mut g, "b").unwrap().trim(), "no");
        let dir = std::env::temp_dir().join(format!("qb_bot_skill_{}", std::process::id()));
        b.save_lora(&dir, "tiny_llama").unwrap();
        let mut again = fresh(&mut g, &format!("cpu lora={}", dir.display()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(again.ask(&mut g, "a").unwrap().trim(), "yes");
        assert!(load_model(&mut g, &fixture("tiny_llama"), "lora=").is_err());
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

    fn weather() -> Vec<Value> {
        vec![json!({"type": "function", "function": {"name": "weather", "description": "", "parameters": tool_schema("city").unwrap()}})]
    }

    #[test]
    fn reasoning_is_not_shown() {
        // Qwen 3 writes <think>...</think> before the answer, empty with /no_think
        let r = "<think>\n\n</think>\n\nกรุงเทพมหานคร";
        assert_eq!(&r[thinking_end(r).unwrap()..], "กรุงเทพมหานคร");
        assert_eq!(thinking_end("plain answer"), Some(0));
        assert_eq!(thinking_end("<thi"), None);
        assert_eq!(thinking_end(" "), None);
        assert_eq!(thinking_end(" <think>a</think>b"), Some(17));
        assert_eq!(thinking_end("<think>still going"), None);
        assert_eq!(thinking_end("a <think> in the middle"), Some(0));
        let (s, e) = visible("<think>x</think> Sure. <tool_call>{", true);
        assert_eq!(&"<think>x</think> Sure. <tool_call>{"[s..e], "Sure. ");
        assert_eq!(visible("<think>x", false), (0, 0));
        // kept apart while served: no spaces around it, no closing tag that may be starting
        let span = |t: &'static str| reasoning_span(t).map(|(s, e)| &t[s..e]);
        assert_eq!(span("<think>\nhm, so\n</think>\n\nok"), Some("hm, so"));
        assert_eq!(span("<think>\nhm </"), Some("hm"));
        assert_eq!(span("<think>\n\n</think>ok"), Some(""));
        assert_eq!(span("<think>\n"), Some(""));
        assert_eq!(span("plain"), None);
    }

    #[test]
    fn local_tool_calls_are_parsed() {
        let tools = weather();
        // Qwen 2.5 / Hermes: text, then calls in tags (the last one may lack its closing tag)
        let q = "Let me check.\n<tool_call>\n{\"name\": \"weather\", \"arguments\": {\"city\": \"เชียงใหม่\"}}\n</tool_call>\n<tool_call>\n{\"name\": \"clock\", \"arguments\": {}}";
        let (text, calls) = parse_calls(q, &tools);
        assert_eq!(text, "Let me check.");
        assert_eq!(calls, vec![
            LocalCall { name: "weather".into(), args: r#"{"city":"เชียงใหม่"}"#.into() },
            LocalCall { name: "clock".into(), args: "{}".into() }
        ]);
        assert_eq!(tool_arg(&calls[0].args, "city"), "เชียงใหม่");
        // the doubled braces Qwen 2.5's template shows, as qwen2.5-0.5b copies them
        let doubled = "<tool_call>\n{{\"name\": \"weather\", \"arguments\": {\"city\": \"1234\"}}}\n</tool_call>";
        assert_eq!(parse_calls(doubled, &tools).1, vec![LocalCall { name: "weather".into(), args: r#"{"city":"1234"}"#.into() }]);
        // Llama 3.1: the whole reply is one JSON call, with "parameters"
        let l = "<|python_tag|>{\"name\": \"weather\", \"parameters\": {\"city\": \"Bangkok\"}}";
        assert_eq!(parse_calls(l, &tools).1, vec![LocalCall { name: "weather".into(), args: r#"{"city":"Bangkok"}"#.into() }]);
        // JSON that names no offered tool, or broken tags, is plain text
        for plain in ["{\"name\": \"other\", \"parameters\": {}}", "an answer with <tool_call> broken json", "just text"] {
            assert_eq!(parse_calls(plain, &tools), (plain.to_string(), vec![]), "{plain}");
        }
        // what may be shown while the reply is being made
        assert_eq!(visible_end("Sure. <tool"), 6);
        assert_eq!(visible_end("Sure. <tool_call>{\"na"), 6);
        assert_eq!(visible_end("{\"name\""), 0);
        assert_eq!(visible_end("<|pyth"), 0);
        assert_eq!(visible_end("a < b"), 5);
    }

    #[test]
    fn local_tools_go_into_the_template() {
        let qwen: Value = serde_json::from_str(&std::fs::read_to_string(fixture("templates/qwen25.json")).unwrap()).unwrap();
        let mut g = Graph::new();
        let m = load_model(&mut g, &fixture("tiny_llama"), "cpu").unwrap().model;
        // no template that takes tools: refused
        let mut plain = LocalBot::new(m.clone(), Rc::new(tok101()));
        assert_eq!(plain.tool("weather", "", "city").unwrap_err(), "this model was not trained to call tools");
        let mut tok = tok101();
        tok.set_chat_template(Some(qwen["template"].as_str().unwrap().to_string()));
        let mut b = LocalBot::new(m, Rc::new(tok));
        b.tool("weather", "The weather now", "city").unwrap();
        assert!(b.tool("bad name", "", "").is_err());
        b.messages = vec![Msg::new(Role::User, "rain?")];
        let prompt = b.prompt().unwrap().0;
        assert!(prompt.contains("# Tools") && prompt.contains("\"name\": \"weather\""), "{prompt}");
        // a call and its result go back the way the template writes them
        let mut call = Msg::new(Role::Assistant, "");
        call.calls.push(LocalCall { name: "weather".into(), args: r#"{"city":"x"}"#.into() });
        let mut result = Msg::new(Role::Tool, "sunny");
        result.name = "weather".into();
        b.messages = vec![Msg::new(Role::User, "rain?"), call, result];
        let prompt = b.prompt().unwrap().0;
        assert!(prompt.contains("<tool_call>\n{\"name\": \"weather\", \"arguments\": {\"city\": \"x\"}}\n</tool_call>"), "{prompt}");
        assert!(prompt.contains("<tool_response>\nsunny\n</tool_response>"), "{prompt}");
        b.messages.clear();
        // results are needed before going on, and a new question fills in the missing ones
        b.waiting = vec![LocalCall { name: "weather".into(), args: "{}".into() }];
        let e = b.resume(&mut g).unwrap_err();
        assert!(e.contains("weather"), "{e}");
        b.set("max_tokens", "3").unwrap();
        b.set("temperature", "0").unwrap();
        b.start(&mut g, "hi").unwrap();
        b.finish_reply(&mut g).unwrap();
        let roles: Vec<&str> = b.messages.iter().map(|m| m.role.name()).collect();
        assert_eq!(roles, ["tool", "user", "assistant"]);
        assert_eq!(b.messages[0].content, NO_RESULT);
        // a conversation with calls survives history and restore
        let mut c = Msg::new(Role::Assistant, "");
        c.calls.push(LocalCall { name: "weather".into(), args: r#"{"city":"x"}"#.into() });
        b.messages.push(c);
        let saved = b.history();
        b.restore(&saved).unwrap();
        assert_eq!(b.history(), saved);
        assert_eq!(b.tool_waiting().map(|c| c.name.as_str()), Some("weather"));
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

    #[test]
    fn a_picture_goes_with_the_next_question() {
        let mut g = Graph::new();
        let m = load_model(&mut g, &fixture("tiny_gemma3_vision"), "cpu").unwrap().model;
        // the character tokenizer's ids 98, 99 and 100 are the model's picture marks
        let mut b = LocalBot::new(m, Rc::new(tok101()));
        b.set("temperature", "0").unwrap();
        b.set("max_tokens", "3").unwrap();
        let dir = std::env::temp_dir().join(format!("qb_picture_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("dot.png");
        let px: Vec<f32> = (0..20 * 20 * 3).map(|i| (i % 7) as f32 / 7.0).collect();
        crate::vision::save(&file, &crate::Tensor::new(&[20, 20, 3], px).unwrap()).unwrap();
        b.ask(&mut g, "hi").unwrap();
        let plain = b.tokens().0;
        b.forget();
        b.picture(file.to_str().unwrap()).unwrap();
        b.ask(&mut g, "hi").unwrap();
        // the mark becomes a blank line, the mark, 4 picture tokens, the closing mark and a blank line
        assert_eq!(b.tokens().0 - plain, plain + 1 + 9);
        assert!(b.pictures.is_empty() && b.messages[0].pictures.len() == 1);
        // the picture stays in the conversation for the next question
        b.ask(&mut g, "and?").unwrap();
        assert!(b.picture("https://example.com/a.png").unwrap_err().contains("from files"));
        let mut text = bot(&mut g);
        assert!(text.picture(file.to_str().unwrap()).unwrap_err().contains("cannot see pictures"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn qwen2_vl_takes_a_picture_of_its_own_shape() {
        let mut g = Graph::new();
        let m = load_model(&mut g, &fixture("tiny_qwen2_vl"), "cpu").unwrap().model;
        let mut b = LocalBot::new(m, Rc::new(tok101()));
        b.set("temperature", "0").unwrap();
        b.set("max_tokens", "3").unwrap();
        let dir = std::env::temp_dir().join(format!("qb_qwen2_vl_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 20×30 becomes 16×32 (whole squares of 8 pixels): 2×4 tokens
        let file = dir.join("wide.png");
        let px: Vec<f32> = (0..20 * 30 * 3).map(|i| (i % 11) as f32 / 11.0).collect();
        crate::vision::save(&file, &crate::Tensor::new(&[20, 30, 3], px).unwrap()).unwrap();
        b.ask(&mut g, "hi").unwrap();
        let plain = b.tokens().0;
        b.forget();
        b.picture(file.to_str().unwrap()).unwrap();
        b.ask(&mut g, "hi").unwrap();
        // the opening id, 8 picture tokens and the closing id
        assert_eq!(b.tokens().0 - plain, plain + 10);
        // the picture stays for the next question, which goes on from its place
        b.ask(&mut g, "and?").unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn llava_reads_its_picture_before_the_question() {
        let mut g = Graph::new();
        let m = load_model(&mut g, &fixture("tiny_llava"), "cpu").unwrap().model;
        let mut b = LocalBot::new(m, Rc::new(tok101()));
        b.set("temperature", "0").unwrap();
        b.set("max_tokens", "3").unwrap();
        let dir = std::env::temp_dir().join(format!("qb_llava_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // not square: the shorter side is scaled to 16 and the middle cut out
        let file = dir.join("wide.png");
        let px: Vec<f32> = (0..20 * 30 * 3).map(|i| (i % 5) as f32 / 5.0).collect();
        crate::vision::save(&file, &crate::Tensor::new(&[20, 30, 3], px).unwrap()).unwrap();
        b.ask(&mut g, "hi").unwrap();
        let plain = b.tokens().0;
        b.forget();
        b.picture(file.to_str().unwrap()).unwrap();
        b.picture(file.to_str().unwrap()).unwrap();
        b.ask(&mut g, "hi").unwrap();
        // "<image>\n" twice: 16 picture tokens and a line break each
        assert_eq!(b.tokens().0 - plain, plain + 2 * 17);
        std::fs::remove_dir_all(&dir).ok();
    }
}