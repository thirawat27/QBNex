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
}

impl Msg {
    fn new(role: Role, content: impl Into<String>) -> Msg {
        Msg { role, content: content.into(), calls: Vec::new(), name: String::new() }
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
        self.messages.push(Msg::new(Role::User, text));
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
        self.shown = 0;
        let s = GenSession::new(g, &self.model, Rc::clone(&self.tok), ids, self.max_tokens, self.sampling, self.tok.stop_ids(), stop_text).map_err(|e| e.0)?;
        self.session = Some(s);
        Ok(())
    }

    /// The prompt text for the conversation and where the reply stops in text.
    fn prompt(&self) -> Result<(String, Option<String>), String> {
        let messages = self.messages_json();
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
                    if self.tools.is_empty() {
                        self.pending.push_str(&p);
                        return Ok(true);
                    }
                    // a call is not shown: text that may be the start of one waits
                    let full = s.text();
                    let end = visible_end(&full);
                    if end > self.shown {
                        self.pending.push_str(&full[self.shown..end]);
                        self.shown = end;
                        return Ok(true);
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) => {
                    let reply = s.text();
                    self.tokens_out += s.produced() as u64;
                    self.session = None;
                    let (content, calls) = if self.tools.is_empty() { (reply, Vec::new()) } else { parse_calls(&reply, &self.tools) };
                    // the text that was held back and turned out not to be a call
                    if !self.tools.is_empty() && content.len() > self.shown && content.is_char_boundary(self.shown) {
                        self.pending.push_str(&content[self.shown..]);
                    }
                    self.shown = 0;
                    let mut m = Msg::new(Role::Assistant, content.clone());
                    m.calls.clone_from(&calls);
                    self.messages.push(m);
                    self.waiting = calls;
                    self.answers.clear();
                    self.last = content;
                    return Ok(!self.pending.is_empty());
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
        self.waiting.clear();
        self.answers.clear();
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
        let mut out = Vec::with_capacity(self.messages.len() + 1);
        if !self.system.is_empty() {
            out.push(json!({"role": Role::System.name(), "content": self.system}));
        }
        for m in &self.messages {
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

    /// The last finished reply.
    pub fn last(&self) -> &str {
        &self.last
    }

    /// Tokens read (prompts) and written (replies) so far.
    pub fn tokens(&self) -> (u64, u64) {
        (self.tokens_in, self.tokens_out)
    }

    /// Answers one OpenAI-style chat request (`messages`, `tools`,
    /// `temperature`, `top_p`, `max_completion_tokens` / `max_tokens`) on its
    /// own: the bot's conversation, tools and settings are the same afterwards.
    /// `emit` gets the text as it is made and returns false to stop early.
    pub fn serve(&mut self, g: &mut Graph, req: &Value, emit: &mut dyn FnMut(&str) -> bool) -> Result<Served, String> {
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
        let r = self.serve_request(g, req, emit);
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

    fn serve_request(&mut self, g: &mut Graph, req: &Value, emit: &mut dyn FnMut(&str) -> bool) -> Result<Served, String> {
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
        if let Some(n) = number("max_completion_tokens")?.or(number("max_tokens")?) {
            self.max_tokens = n.max(1.0) as usize;
        }
        let (tin, tout) = (self.tokens_in, self.tokens_out);
        self.open(g)?;
        let mut stopped = false;
        loop {
            let more = self.more(g)?;
            let p = self.piece();
            if !p.is_empty() && !emit(&p) {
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
        Ok(Served { text: std::mem::take(&mut self.last), calls, finish, tokens_in: self.tokens_in - tin, tokens_out: self.tokens_out - tout })
    }
}

/// The answer to one served request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Served {
    pub text: String,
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
/// (the arguments may also be a string holding JSON).
fn call_from_json(text: &str) -> Option<LocalCall> {
    let v: Value = serde_json::from_str(text.trim()).ok()?;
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

    fn weather() -> Vec<Value> {
        vec![json!({"type": "function", "function": {"name": "weather", "description": "", "parameters": tool_schema("city").unwrap()}})]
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
}
