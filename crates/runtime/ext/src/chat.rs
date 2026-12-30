//! Chat with hosted language models over HTTP: Anthropic Messages, OpenAI
//! Chat Completions (and the servers that speak it: OpenRouter, Groq,
//! Mistral, DeepSeek, Ollama, LM Studio, llama.cpp) and Gemini
//! generateContent. Builds the request, sends it, reads the reply (whole or
//! as a server-sent event stream) and keeps the conversation.
//!
//! The API key never leaves this module inside an error or an info string:
//! every message handed back has it replaced by `***`.

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// The wire format a service speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Anthropic,
    OpenAi,
    Gemini,
}

impl Api {
    /// Lower-case name used in messages.
    pub fn name(self) -> &'static str {
        match self {
            Api::Anthropic => "anthropic",
            Api::OpenAi => "openai",
            Api::Gemini => "gemini",
        }
    }
}

/// A known service.
#[derive(Debug)]
pub struct Preset {
    pub name: &'static str,
    pub api: Api,
    pub base_url: &'static str,
    /// Environment variables holding the key, read in order: the first one set wins.
    pub key_env: &'static [&'static str],
    pub key_required: bool,
    pub default_model: Option<&'static str>,
}

const fn p(
    name: &'static str,
    api: Api,
    base_url: &'static str,
    key_env: &'static [&'static str],
    key_required: bool,
    default_model: Option<&'static str>,
) -> Preset {
    Preset { name, api, base_url, key_env, key_required, default_model }
}

/// Known services. Local servers (ollama, lmstudio, llamacpp) need no key; their
/// ports are the defaults and can be changed with the base_url setting.
pub const PRESETS: &[Preset] = &[
    p("anthropic", Api::Anthropic, "https://api.anthropic.com/v1", &["ANTHROPIC_API_KEY"], true, Some("claude-opus-5-5")),
    p("openai", Api::OpenAi, "https://api.openai.com/v1", &["OPENAI_API_KEY"], true, None),
    // Google's documentation: GOOGLE_API_KEY wins when both are set
    p("gemini", Api::Gemini, "https://generativelanguage.googleapis.com/v1beta", &["GOOGLE_API_KEY", "GEMINI_API_KEY"], true, None),
    p("openrouter", Api::OpenAi, "https://openrouter.ai/api/v1", &["OPENROUTER_API_KEY"], true, None),
    p("groq", Api::OpenAi, "https://api.groq.com/openai/v1", &["GROQ_API_KEY"], true, None),
    p("mistral", Api::OpenAi, "https://api.mistral.ai/v1", &["MISTRAL_API_KEY"], true, None),
    // DeepSeek documents its base URL without /v1
    p("deepseek", Api::OpenAi, "https://api.deepseek.com", &["DEEPSEEK_API_KEY"], true, None),
    p("ollama", Api::OpenAi, "http://localhost:11434/v1", &["OLLAMA_API_KEY"], false, None),
    p("lmstudio", Api::OpenAi, "http://localhost:1234/v1", &[], false, None),
    // the default port of the llama.cpp server; the key is only checked when it was started with --api-key.
    // It and bot.Serve answer with the one model they hold whatever the request names
    p("llamacpp", Api::OpenAi, "http://127.0.0.1:9931/v1", &["LLAMA_API_KEY"], false, Some("local")),
];

/// The preset called `name` (any case).
pub fn preset(name: &str) -> Result<&'static Preset, String> {
    let name = name.trim();
    PRESETS.iter().find(|p| p.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
        let known: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
        format!("unknown chat service \"{name}\"; known: {}", known.join(", "))
    })
}

/// An environment variable, unset when empty. Tests replace variables per thread,
/// since changing the real environment races with tests running beside them.
fn env_var(name: &str) -> Option<String> {
    #[cfg(test)]
    if let Some(v) = TEST_ENV.with(|m| m.borrow().get(name).cloned()) {
        return v;
    }
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

#[cfg(test)]
thread_local! {
    static TEST_ENV: std::cell::RefCell<std::collections::HashMap<String, Option<String>>> = Default::default();
}

/// Makes this thread see `name` as `value` (None: unset).
#[cfg(test)]
pub(crate) fn env_override(name: &str, value: Option<&str>) {
    TEST_ENV.with(|m| m.borrow_mut().insert(name.to_string(), value.map(str::to_string)));
}

/// `msg` with every copy of `key` replaced by `***`.
fn hide(msg: String, key: Option<&str>) -> String {
    match key {
        Some(k) if !k.is_empty() && msg.contains(k) => msg.replace(k, "***"),
        _ => msg,
    }
}

/// At most `n` bytes of `s`, cut at a character boundary.
fn clip(s: &str, n: usize) -> &str {
    if s.len() <= n {
        return s;
    }
    let mut end = n;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// How long a request may take when the program sets nothing: a whole answer of a
/// large model can take minutes.
const DEFAULT_TIMEOUT_MS: i64 = 300_000;

/// Who said a line of the conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    /// The program's results for the tools the answer before asked for; the
    /// text of the line is unused (the results are in [`Chat::results`]).
    Tool,
}

/// A tool the program offers the model: its name, what it does and the JSON
/// schema of its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

/// The model asking for a tool instead of (or after) answering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// The arguments as JSON text (an object).
    pub args: String,
    /// Gemini's whole part, sent back unchanged: it may carry a thought
    /// signature the service checks when the conversation goes on.
    pub raw: Option<Value>,
}

/// The program's answer to one [`ToolCall`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub id: String,
    pub name: String,
    pub text: String,
}

/// What a result says when the program asked something new without giving
/// it: every call needs a result before the conversation can go on.
const NO_RESULT: &str = "the program gave no result for this tool";

/// Checks a tool name: 1 to 64 letters, digits, `_` or `-` (what all three APIs accept).
pub fn check_tool_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok { Ok(()) } else { Err(format!("tool name \"{}\" must be 1 to 64 letters, digits, _ or -", clip(name, 80))) }
}

/// The argument schema of a tool from what the program wrote: "" for no
/// arguments, names separated by commas (each a required string), or a whole
/// JSON schema starting with "{".
pub fn tool_schema(params: &str) -> Result<Value, String> {
    let p = params.trim();
    if p.starts_with('{') {
        let v: Value = serde_json::from_str(p).map_err(|e| format!("the tool's JSON schema does not parse: {e}"))?;
        if !v.is_object() {
            return Err("the tool's JSON schema must be an object".into());
        }
        return Ok(v);
    }
    let mut props = serde_json::Map::new();
    let mut required = Vec::new();
    for name in p.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        check_tool_name(name).map_err(|_| format!("tool argument \"{}\" must be letters, digits, _ or -", clip(name, 80)))?;
        props.insert(name.to_string(), json!({"type": "string"}));
        required.push(name.to_string());
    }
    Ok(json!({"type": "object", "properties": props, "required": required}))
}

/// What a service calls the writer of a line: the program's side is "user" everywhere.
fn role_name(r: Role, assistant: &'static str) -> &'static str {
    if r == Role::User { "user" } else { assistant }
}

/// The arguments of a call as JSON (an empty object when they do not parse).
fn args_value(args: &str) -> Value {
    serde_json::from_str::<Value>(args).ok().filter(Value::is_object).unwrap_or_else(|| json!({}))
}

/// One argument of a call: a string as it is, anything else as JSON text,
/// "" when it is missing.
pub fn tool_arg(args: &str, name: &str) -> String {
    match args_value(args).get(name.trim()) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

/// One conversation with one service.
pub struct Chat {
    pub preset: &'static Preset,
    pub model: String,
    pub base_url: String,
    pub key: Option<String>,
    pub system: String,
    pub history: Vec<(Role, String)>,
    /// Images sent with a user line: (index in `history`, paths or URLs). Kept
    /// beside the history so the text of each line stays a plain string.
    pub images: Vec<(usize, Vec<String>)>,
    /// Images attached with [`Chat::image`] for the next question.
    pub next_images: Vec<String>,
    /// 0: the service's default.
    pub max_tokens: u32,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub timeout_ms: i64,
    /// The last complete answer.
    pub last: Reply,
    /// The tools offered with every question.
    pub tools: Vec<Tool>,
    /// The tool calls of an answer: (index in `history`, the calls).
    pub calls: Vec<(usize, Vec<ToolCall>)>,
    /// The results of a [`Role::Tool`] line: (index in `history`, the results).
    pub results: Vec<(usize, Vec<ToolResult>)>,
    /// The calls of the last answer, and the results given so far in order.
    waiting: Vec<ToolCall>,
    answers: Vec<String>,
    pending: Option<Pending>,
}

/// A request ready for [`crate::http::request`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    /// "Name: value\r\n" lines.
    pub headers: String,
    pub body: String,
}

/// An answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    pub text: String,
    pub stop: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// The tools the model asked for (none: the answer is complete).
    pub calls: Vec<ToolCall>,
}

/// A streamed answer that has not been written into the history yet.
struct Pending {
    user: String,
    images: Vec<String>,
    /// The tool calls the question closed.
    closed: Option<OpenCalls>,
    stream: Stream,
}

/// The tool calls of the last answer and the results given so far, taken out while a
/// request is under way.
struct OpenCalls {
    waiting: Vec<ToolCall>,
    answers: Vec<String>,
}

/// Settings [`Chat::set`] knows.
const SETTINGS: &str = "key, base_url, model, max_tokens, temperature, top_p, timeout";

/// A setting value that goes into a header line or the URL must stay on one line.
fn one_line(v: &str) -> bool {
    !v.chars().any(char::is_control)
}

impl Chat {
    /// A conversation with `service`; `model` "" takes the service's default model.
    pub fn new(service: &str, model: &str) -> Result<Chat, String> {
        let preset = preset(service)?;
        let model = match model.trim() {
            "" => preset.default_model.ok_or_else(|| format!("model is required for {}: write it after the service, as \"{}:<model>\"", preset.name, preset.name))?,
            m => m,
        };
        if !one_line(model) {
            return Err("the model name must be one line".into());
        }
        Ok(Chat {
            preset,
            model: model.to_string(),
            base_url: preset.base_url.to_string(),
            key: None,
            system: String::new(),
            history: Vec::new(),
            images: Vec::new(),
            next_images: Vec::new(),
            max_tokens: 0,
            temperature: None,
            top_p: None,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            last: Reply::default(),
            tools: Vec::new(),
            calls: Vec::new(),
            results: Vec::new(),
            waiting: Vec::new(),
            answers: Vec::new(),
            pending: None,
        })
    }

    /// Changes a setting: key, base_url, model, max_tokens, temperature,
    /// top_p, timeout (seconds). An empty value puts key, temperature and
    /// top_p back to unset and max_tokens back to the service's default.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let v = value.trim();
        let number = |what: &str| -> Result<Option<f64>, String> {
            if v.is_empty() {
                return Ok(None);
            }
            match v.parse::<f64>() {
                Ok(x) if x.is_finite() && x >= 0.0 => Ok(Some(x)),
                _ => Err(format!("{what} must be a number of 0 or more, not \"{}\"", clip(v, 40))),
            }
        };
        match name.trim().to_ascii_lowercase().as_str() {
            // the value is never repeated in a message: it is a secret
            "key" if !one_line(v) => return Err("the key must be one line".into()),
            "key" => self.key = (!v.is_empty()).then(|| v.to_string()),
            "base_url" | "server" => {
                if !one_line(v) || !(v.starts_with("http://") || v.starts_with("https://")) {
                    return Err(format!("base_url must start with http:// or https://, not \"{}\"", clip(v, 80)));
                }
                self.base_url = v.trim_end_matches('/').to_string();
            }
            "model" => {
                if v.is_empty() || !one_line(v) {
                    return Err("the model name must be one non-empty line".into());
                }
                self.model = v.to_string();
            }
            "max_tokens" => {
                self.max_tokens = if v.is_empty() {
                    0
                } else {
                    v.parse().map_err(|_| format!("max_tokens must be a whole number of 0 or more, not \"{}\"", clip(v, 40)))?
                }
            }
            "temperature" => self.temperature = number("temperature")?,
            "top_p" => self.top_p = number("top_p")?,
            "timeout" => match number("timeout")? {
                Some(s) if s > 0.0 => self.timeout_ms = ((s * 1000.0).round() as i64).max(1),
                _ => self.timeout_ms = DEFAULT_TIMEOUT_MS,
            },
            other => return Err(format!("unknown chat setting \"{}\"; known: {SETTINGS}", clip(other, 40))),
        }
        Ok(())
    }

    /// The key to send: the one set, else the first environment variable of
    /// the preset that holds one.
    fn resolved_key(&self) -> Option<String> {
        self.key.clone().or_else(|| self.preset.key_env.iter().find_map(|n| env_var(n)))
    }

    /// The request for the conversation so far.
    pub fn request(&self, stream: bool) -> Result<Request, String> {
        let key = self.resolved_key();
        if key.is_none() && self.preset.key_required {
            let env = self.preset.key_env.first().copied().unwrap_or("API_KEY");
            return Err(format!("no API key: set the {env} environment variable or the \"key\" setting"));
        }
        let base = self.base_url.trim_end_matches('/');
        let mut headers = String::from("content-type: application/json\r\n");
        let (url, body) = match self.preset.api {
            Api::Anthropic => self.anthropic_request(base, key.as_deref(), &mut headers, stream),
            Api::OpenAi => self.openai_request(base, key.as_deref(), &mut headers, stream),
            Api::Gemini => self.gemini_request(base, key.as_deref(), &mut headers, stream),
        }?;
        let body = body.to_string();
        if body.len() > self.request_limit() {
            return Err(format!(
                "the images are too big for {}: the request may be at most {} MB (send smaller or fewer images)",
                self.preset.name,
                self.request_limit() / 1_000_000
            ));
        }
        Ok(Request { url, headers, body })
    }

    /// Address and body for Anthropic's Messages API; its headers are added to `headers`.
    fn anthropic_request(&self, base: &str, key: Option<&str>, headers: &mut String, stream: bool) -> Result<(String, Value), String> {
        if let Some(k) = key {
            headers.push_str(&format!("x-api-key: {k}\r\n"));
        }
        headers.push_str("anthropic-version: 2026-10-21\r\n");
        let mut messages = Vec::with_capacity(self.history.len());
        for (i, (r, t)) in self.history.iter().enumerate() {
            if *r == Role::Tool {
                let content: Vec<Value> =
                    self.results_of(i).iter().map(|x| json!({"type": "tool_result", "tool_use_id": x.id, "content": x.text})).collect();
                messages.push(json!({"role": "user", "content": content}));
                continue;
            }
            let calls = self.calls_of(i);
            if !calls.is_empty() {
                let mut content = Vec::with_capacity(calls.len() + 1);
                if !t.is_empty() {
                    content.push(json!({"type": "text", "text": t}));
                }
                for c in calls {
                    content.push(json!({"type": "tool_use", "id": c.id, "name": c.name, "input": args_value(&c.args)}));
                }
                messages.push(json!({"role": "assistant", "content": content}));
                continue;
            }
            // an answer may be empty, but the service refuses to get an empty one back
            if *r == Role::Assistant && t.is_empty() {
                continue;
            }
            let pics = self.images_of(i);
            if pics.is_empty() {
                messages.push(json!({"role": role_name(*r, "assistant"), "content": t}));
                continue;
            }
            // images first: Anthropic's guide says Claude reads them best before the text
            let mut content = Vec::with_capacity(pics.len() + 1);
            for p in pics {
                content.push(match image_source(p)? {
                    ImageData::Url(u) => json!({"type": "image", "source": {"type": "url", "url": u}}),
                    ImageData::Inline { mime, base64 } => json!({"type": "image", "source": {"type": "base64", "media_type": mime, "data": base64}}),
                });
            }
            content.push(json!({"type": "text", "text": t}));
            messages.push(json!({"role": role_name(*r, "assistant"), "content": content}));
        }
        let max = match (self.max_tokens, stream) {
            (0, false) => 16_000,
            (0, true) => 64_000,
            (n, _) => n,
        };
        let mut b = json!({"model": self.model, "max_tokens": max});
        if !self.system.is_empty() {
            b["system"] = json!(self.system);
        }
        b["messages"] = Value::Array(messages);
        if !self.tools.is_empty() {
            b["tools"] = self.tools.iter().map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.schema})).collect();
        }
        // no temperature or top_p: this API version answers 400 to them
        if stream {
            b["stream"] = json!(true);
        }
        Ok((format!("{base}/messages"), b))
    }

    /// Address and body for the Chat Completions API of OpenAI and the servers that follow it; its headers are added to `headers`.
    fn openai_request(&self, base: &str, key: Option<&str>, headers: &mut String, stream: bool) -> Result<(String, Value), String> {
        if let Some(k) = key {
            headers.push_str(&format!("Authorization: Bearer {k}\r\n"));
        }
        let mut messages = Vec::with_capacity(self.history.len() + 1);
        if !self.system.is_empty() {
            messages.push(json!({"role": "system", "content": self.system}));
        }
        for (i, (r, t)) in self.history.iter().enumerate() {
            if *r == Role::Tool {
                for x in self.results_of(i) {
                    messages.push(json!({"role": "tool", "tool_call_id": x.id, "content": x.text}));
                }
                continue;
            }
            let calls = self.calls_of(i);
            if !calls.is_empty() {
                let list: Vec<Value> =
                    calls.iter().map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.args}})).collect();
                let content = if t.is_empty() { Value::Null } else { json!(t) };
                messages.push(json!({"role": "assistant", "content": content, "tool_calls": list}));
                continue;
            }
            let pics = self.images_of(i);
            if pics.is_empty() {
                messages.push(json!({"role": role_name(*r, "assistant"), "content": t}));
                continue;
            }
            let mut content = vec![json!({"type": "text", "text": t})];
            for p in pics {
                let url = match image_source(p)? {
                    ImageData::Url(u) => u,
                    ImageData::Inline { mime, base64 } => format!("data:{mime};base64,{base64}"),
                };
                content.push(json!({"type": "image_url", "image_url": {"url": url}}));
            }
            messages.push(json!({"role": role_name(*r, "assistant"), "content": content}));
        }
        let mut b = json!({"model": self.model, "messages": messages});
        if !self.tools.is_empty() {
            b["tools"] = self
                .tools
                .iter()
                .map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.schema}}))
                .collect();
        }
        if self.max_tokens > 0 {
            // OpenAI has deprecated max_tokens (o-series models refuse it); the
            // other servers document max_tokens
            let name = if self.preset.name == "openai" { "max_completion_tokens" } else { "max_tokens" };
            b[name] = json!(self.max_tokens);
        }
        // sampling settings only when asked for: some reasoning models refuse them
        if let Some(t) = self.temperature {
            b["temperature"] = json!(t);
        }
        if let Some(p) = self.top_p {
            b["top_p"] = json!(p);
        }
        if stream {
            b["stream"] = json!(true);
            // the token counts only come in a stream when asked for
            b["stream_options"] = json!({"include_usage": true});
        }
        Ok((format!("{base}/chat/completions"), b))
    }

    /// Address and body for Google's `generateContent`; its headers are added to `headers`.
    fn gemini_request(&self, base: &str, key: Option<&str>, headers: &mut String, stream: bool) -> Result<(String, Value), String> {
        // a header keeps the key out of the URL (and so out of any message that shows it)
        if let Some(k) = key {
            headers.push_str(&format!("x-goog-api-key: {k}\r\n"));
        }
        let model = self.model.strip_prefix("models/").unwrap_or(&self.model);
        let mut contents = Vec::with_capacity(self.history.len());
        for (i, (r, t)) in self.history.iter().enumerate() {
            if *r == Role::Tool {
                let parts: Vec<Value> = self
                    .results_of(i)
                    .iter()
                    .map(|x| {
                        let mut f = json!({"name": x.name, "response": {"result": x.text}});
                        if !x.id.is_empty() {
                            f["id"] = json!(x.id);
                        }
                        json!({"functionResponse": f})
                    })
                    .collect();
                contents.push(json!({"role": "user", "parts": parts}));
                continue;
            }
            let calls = self.calls_of(i);
            if !calls.is_empty() {
                let mut parts = Vec::with_capacity(calls.len() + 1);
                if !t.is_empty() {
                    parts.push(json!({"text": t}));
                }
                for c in calls {
                    parts.push(c.raw.clone().unwrap_or_else(|| json!({"functionCall": {"name": c.name, "args": args_value(&c.args)}})));
                }
                contents.push(json!({"role": "model", "parts": parts}));
                continue;
            }
            let mut parts = Vec::new();
            for p in self.images_of(i) {
                parts.push(match image_source(p)? {
                    // Gemini fetches http(s) files itself through file_data
                    ImageData::Url(u) => json!({"file_data": {"mime_type": mime_of_name(&u), "file_uri": u}}),
                    ImageData::Inline { mime, base64 } => json!({"inline_data": {"mime_type": mime, "data": base64}}),
                });
            }
            parts.push(json!({"text": t}));
            contents.push(json!({"role": role_name(*r, "model"), "parts": parts}));
        }
        let mut b = json!({});
        if !self.system.is_empty() {
            b["systemInstruction"] = json!({"parts": [{"text": self.system}]});
        }
        b["contents"] = Value::Array(contents);
        if !self.tools.is_empty() {
            let decls: Vec<Value> = self
                .tools
                .iter()
                .map(|t| {
                    let mut d = json!({"name": t.name, "description": t.description});
                    // Gemini refuses an object schema without properties: a tool without
                    // arguments leaves the schema out
                    if t.schema.get("properties").and_then(Value::as_object).is_some_and(|p| !p.is_empty()) {
                        d["parameters"] = t.schema.clone();
                    }
                    d
                })
                .collect();
            b["tools"] = json!([{"functionDeclarations": decls}]);
        }
        let mut config = serde_json::Map::new();
        if self.max_tokens > 0 {
            config.insert("maxOutputTokens".into(), json!(self.max_tokens));
        }
        if let Some(t) = self.temperature {
            config.insert("temperature".into(), json!(t));
        }
        if let Some(p) = self.top_p {
            config.insert("topP".into(), json!(p));
        }
        if !config.is_empty() {
            b["generationConfig"] = Value::Object(config);
        }
        let method = if stream { "streamGenerateContent?alt=sse" } else { "generateContent" };
        Ok((format!("{base}/models/{model}:{method}"), b))
    }

    /// The largest request body the service takes, from its documentation:
    /// Gemini 100 MB of inline data, Anthropic a 128 MB request (10 MB per
    /// image, checked when the image is read), OpenAI a 512 MB request.
    fn request_limit(&self) -> usize {
        match self.preset.api {
            Api::Gemini => 100_000_000,
            Api::Anthropic => 128_000_000,
            Api::OpenAi => 512_000_000,
        }
    }

    fn images_of(&self, line: usize) -> &[String] {
        self.images.iter().find(|(i, _)| *i == line).map_or(&[], |(_, v)| v.as_slice())
    }

    fn calls_of(&self, line: usize) -> &[ToolCall] {
        self.calls.iter().find(|(i, _)| *i == line).map_or(&[], |(_, v)| v.as_slice())
    }

    fn results_of(&self, line: usize) -> &[ToolResult] {
        self.results.iter().find(|(i, _)| *i == line).map_or(&[], |(_, v)| v.as_slice())
    }

    /// Offers a tool with every later question (a tool of the same name is
    /// replaced). `params`: see [`tool_schema`].
    pub fn tool(&mut self, name: &str, description: &str, params: &str) -> Result<(), String> {
        let name = name.trim();
        check_tool_name(name)?;
        let t = Tool { name: name.to_string(), description: description.trim().to_string(), schema: tool_schema(params)? };
        match self.tools.iter_mut().find(|x| x.name == t.name) {
            Some(x) => *x = t,
            None => self.tools.push(t),
        }
        Ok(())
    }

    /// The first call of the last answer that has no result yet.
    pub fn tool_waiting(&mut self) -> Option<&ToolCall> {
        self.catch_up();
        self.waiting.get(self.answers.len())
    }

    /// Gives the result of the call [`Chat::tool_waiting`] shows; the next call
    /// then waits for its own.
    pub fn tool_result(&mut self, text: &str) -> Result<(), String> {
        if self.tool_waiting().is_none() {
            return Err("no tool call is waiting for a result".into());
        }
        self.answers.push(text.to_string());
        Ok(())
    }

    /// Sends the results of the tools the last answer asked for and waits for
    /// the next answer (which may ask for tools again).
    pub fn resume(&mut self) -> Result<Reply, String> {
        self.settle();
        if self.waiting.is_empty() {
            return Err("no tool call is waiting: ask a question first".into());
        }
        if let Some(c) = self.waiting.get(self.answers.len()) {
            return Err(format!("the result of tool {} is missing: give it with ToolResult first", c.name));
        }
        let closed = self.close_tools();
        match self.send() {
            Ok(r) => {
                self.record(r.clone());
                Ok(r)
            }
            Err(e) => {
                self.reopen_tools(closed);
                Err(self.clean(e))
            }
        }
    }

    fn push_results(&mut self, calls: &[ToolCall], answers: &[String]) {
        self.history.push((Role::Tool, String::new()));
        let at = self.history.len() - 1;
        let list = calls.iter().zip(answers).map(|(c, a)| ToolResult { id: c.id.clone(), name: c.name.clone(), text: a.clone() }).collect();
        self.results.push((at, list));
    }

    /// Before a request: every call of the last answer needs a result in the
    /// conversation, so the ones the program did not give say so. The calls are
    /// returned for [`Chat::reopen_tools`].
    fn close_tools(&mut self) -> Option<OpenCalls> {
        if self.waiting.is_empty() {
            return None;
        }
        let open = OpenCalls { waiting: std::mem::take(&mut self.waiting), answers: std::mem::take(&mut self.answers) };
        let mut answers = open.answers.clone();
        answers.resize(open.waiting.len(), NO_RESULT.to_string());
        self.push_results(&open.waiting, &answers);
        Some(open)
    }

    /// Adds a line to the history without sending it. As before a question, the calls
    /// that wait get their results first: they belong right after the call.
    pub fn add(&mut self, role: Role, text: &str) {
        self.settle();
        self.close_tools();
        self.history.push((role, text.to_string()));
    }

    /// Undoes [`Chat::close_tools`] when the request got no answer; the line it
    /// added is the last one of the history again.
    fn reopen_tools(&mut self, closed: Option<OpenCalls>) {
        if let Some(open) = closed {
            self.history.pop();
            self.results.pop();
            self.waiting = open.waiting;
            self.answers = open.answers;
        }
    }

    /// Adds a complete answer (and the calls it asks for) to the history.
    fn record(&mut self, r: Reply) {
        self.history.push((Role::Assistant, r.text.clone()));
        if !r.calls.is_empty() {
            self.calls.push((self.history.len() - 1, r.calls.clone()));
        }
        self.waiting = r.calls.clone();
        self.answers.clear();
        self.last = r;
    }

    /// Attaches an image (a file, or an http(s) URL) to the next question. The
    /// file is checked now so a wrong path is reported at once, and read again
    /// when each request is built: the history keeps only the path.
    pub fn image(&mut self, path: &str) -> Result<(), String> {
        let p = path.trim();
        if p.is_empty() {
            return Err("the image path is empty".into());
        }
        image_source(p)?;
        self.next_images.push(p.to_string());
        Ok(())
    }

    /// Moves the attached images onto the question just pushed to the history.
    fn take_images(&mut self) {
        if !self.next_images.is_empty() {
            let at = self.history.len() - 1;
            self.images.push((at, std::mem::take(&mut self.next_images)));
        }
    }

    /// Undoes [`Chat::take_images`] when the question did not go into the history.
    fn give_back_images(&mut self) {
        let at = self.history.len();
        if let Some(pos) = self.images.iter().position(|(i, _)| *i == at) {
            self.next_images = self.images.remove(pos).1;
        }
    }

    /// `msg` as handed to the program: named after the service ("ollama: ..."
    /// rather than "openai: ...") and without the key.
    pub fn clean(&self, msg: String) -> String {
        tidy(msg, self.preset, self.resolved_key().as_deref())
    }

    /// Asks `text` and waits for the whole answer. On success the question and
    /// the answer join the history; on failure the history is left as it was.
    pub fn ask(&mut self, text: &str) -> Result<Reply, String> {
        self.settle();
        let closed = self.close_tools();
        self.history.push((Role::User, text.to_string()));
        self.take_images();
        match self.send() {
            Ok(r) => {
                self.record(r.clone());
                Ok(r)
            }
            Err(e) => {
                self.history.pop();
                self.give_back_images();
                self.reopen_tools(closed);
                Err(self.clean(e))
            }
        }
    }

    fn send(&self) -> Result<Reply, String> {
        let req = self.request(false)?;
        let api = self.preset.api;
        let resp = crate::http::request("POST", &req.url, &req.headers, req.body.as_bytes(), self.timeout_ms)
            .map_err(|e| format!("{}: {e}", self.preset.name))?;
        parse_reply(api, resp.status, &resp.body).map_err(|_| error_reply(api, resp.status, &resp.headers, &resp.body, self.resolved_key().as_deref()))
    }

    /// Asks `text` and returns at once; the answer arrives piece by piece in
    /// a background thread. Once it is complete, [`Chat::settle`] (which every
    /// later question calls) writes the question and the answer into the history.
    pub fn start(&mut self, text: &str) -> Result<Stream, String> {
        self.settle();
        let closed = self.close_tools();
        self.history.push((Role::User, text.to_string()));
        self.take_images();
        let req = self.request(true);
        self.history.pop();
        self.give_back_images();
        let req = match req {
            Ok(r) => r,
            Err(e) => {
                self.reopen_tools(closed);
                return Err(self.clean(e));
            }
        };
        let images = std::mem::take(&mut self.next_images);
        let stream = Stream::new();
        let job = StreamJob {
            shared: stream.shared.clone(),
            preset: self.preset,
            key: self.resolved_key(),
            req,
            timeout_ms: self.timeout_ms,
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || job.run());
        // a browser build has neither threads nor sockets: the stream ends at once
        // with the error a request gets there
        #[cfg(target_arch = "wasm32")]
        job.run();
        self.pending = Some(Pending { user: text.to_string(), images, closed, stream: stream.clone() });
        Ok(stream)
    }

    /// Writes a complete streamed answer into the history (with its question)
    /// and makes it the last answer. A stream still running is abandoned: its
    /// thread stops at its next piece and nothing joins the history.
    pub fn settle(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let st = p.stream.shared.lock();
        if !st.finished {
            p.stream.shared.cancel.store(true, Ordering::Relaxed);
            drop(st);
            self.reopen_tools(p.closed);
            return;
        }
        let reply = st.error.is_none().then(|| st.reply.clone());
        drop(st);
        if let Some(reply) = reply {
            self.history.push((Role::User, p.user));
            if !p.images.is_empty() {
                self.images.push((self.history.len() - 1, p.images));
            }
            self.record(reply);
        } else {
            self.reopen_tools(p.closed);
        }
    }

    /// Like [`Chat::settle`], but leaves a stream that is still running alone.
    pub fn catch_up(&mut self) {
        if self.pending.as_ref().is_some_and(|p| p.stream.shared.lock().finished) {
            self.settle();
        }
    }

    /// A stream started by [`Chat::start`] that has not been settled yet.
    pub fn running(&self) -> Option<&Stream> {
        self.pending.as_ref().map(|p| &p.stream)
    }

    /// "service model", for showing: never the key.
    pub fn info(&self) -> String {
        self.clean(format!("{} {}", self.preset.name, self.model))
    }

    /// Starts a new conversation: the history and the last answer go, the
    /// system prompt and the settings stay. A running stream is abandoned.
    pub fn forget(&mut self) {
        self.settle();
        self.history.clear();
        self.images.clear();
        self.next_images.clear();
        self.calls.clear();
        self.results.clear();
        self.waiting.clear();
        self.answers.clear();
        self.last = Reply::default();
    }

    /// The conversation as a JSON array of `{"role", "content"}` (roles
    /// "system", "user", "assistant"; the system prompt first when there is one).
    pub fn history_json(&mut self) -> String {
        self.catch_up();
        let mut v = Vec::with_capacity(self.history.len() + 1);
        if !self.system.is_empty() {
            v.push(json!({"role": "system", "content": self.system}));
        }
        for (i, (r, t)) in self.history.iter().enumerate() {
            let role = match r {
                Role::User => "user",
                Role::Assistant => "assistant",
                Role::Tool => "tool",
            };
            let mut m = json!({"role": role, "content": t});
            // the paths, never the image bytes: the file stays small
            let pics = self.images_of(i);
            if !pics.is_empty() {
                m["images"] = json!(pics);
            }
            let calls = self.calls_of(i);
            if !calls.is_empty() {
                m["tool_calls"] = calls
                    .iter()
                    .map(|c| {
                        let mut x = json!({"id": c.id, "name": c.name, "arguments": args_value(&c.args)});
                        if let Some(raw) = &c.raw {
                            x["raw"] = raw.clone();
                        }
                        x
                    })
                    .collect();
            }
            if *r == Role::Tool {
                m["results"] = self.results_of(i).iter().map(|x| json!({"id": x.id, "name": x.name, "content": x.text})).collect();
            }
            v.push(m);
        }
        Value::Array(v).to_string()
    }

    /// Replaces the conversation with one written by [`Chat::history_json`]
    /// (roles "ai" and "model" are read as "assistant"). The system prompt is
    /// replaced only when the JSON holds one. Nothing changes on an error.
    pub fn restore(&mut self, text: &str) -> Result<(), String> {
        let v: Value = serde_json::from_str(text).map_err(|_| "the conversation to restore is not JSON".to_string())?;
        let items = v.as_array().ok_or("the conversation to restore must be a JSON array of {\"role\", \"content\"}")?;
        let mut system = None;
        let mut history = Vec::with_capacity(items.len());
        let mut images = Vec::new();
        let (mut calls, mut results) = (Vec::new(), Vec::new());
        let text_of = |x: &Value, key: &str| x.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        for (i, item) in items.iter().enumerate() {
            let role = item.get("role").and_then(Value::as_str).unwrap_or("");
            let content = item.get("content").and_then(Value::as_str).ok_or_else(|| format!("message {} of the conversation has no text \"content\"", i + 1))?;
            // the system prompt is not a line of the history: images or calls on it
            // would otherwise land on the message after it
            let is_system = role.eq_ignore_ascii_case("system");
            if !is_system && let Some(list) = item.get("images").and_then(Value::as_array) {
                let pics: Vec<String> = list.iter().filter_map(Value::as_str).map(str::to_string).collect();
                if !pics.is_empty() {
                    images.push((history.len(), pics));
                }
            }
            if !is_system && let Some(list) = item.get("tool_calls").and_then(Value::as_array) {
                let found: Vec<ToolCall> = list
                    .iter()
                    .map(|c| ToolCall {
                        id: text_of(c, "id"),
                        name: text_of(c, "name"),
                        args: c.get("arguments").filter(|a| a.is_object()).map_or_else(|| "{}".to_string(), Value::to_string),
                        raw: c.get("raw").cloned(),
                    })
                    .collect();
                if !found.is_empty() {
                    calls.push((history.len(), found));
                }
            }
            match role.to_ascii_lowercase().as_str() {
                "system" => system = Some(content.to_string()),
                "user" => history.push((Role::User, content.to_string())),
                "assistant" | "ai" | "model" => history.push((Role::Assistant, content.to_string())),
                "tool" => {
                    let list = item.get("results").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                    let found = list.iter().map(|x| ToolResult { id: text_of(x, "id"), name: text_of(x, "name"), text: text_of(x, "content") }).collect();
                    results.push((history.len(), found));
                    history.push((Role::Tool, String::new()));
                }
                _ => return Err(format!("message {} of the conversation has role \"{}\"; known: user, assistant, tool, system", i + 1, clip(role, 40))),
            }
        }
        self.settle();
        // an answer whose calls have no results yet still waits for them
        self.waiting = match calls.last() {
            Some((at, c)) if at + 1 == history.len() => c.clone(),
            _ => Vec::new(),
        };
        self.answers.clear();
        self.history = history;
        self.images = images;
        self.calls = calls;
        self.results = results;
        self.next_images.clear();
        if let Some(s) = system {
            self.system = s;
        }
        self.last = Reply::default();
        Ok(())
    }
}

/// An image as it goes into a request.
enum ImageData {
    Url(String),
    Inline { mime: &'static str, base64: String },
}

/// The largest image file sent inline: Anthropic takes 10 MB of base64 per
/// image, which is 7.5 MB of file; the other services take more.
const MAX_IMAGE_BYTES: u64 = 7_500_000;

/// The media type from the first bytes of the file: a renamed file is
/// still sent as what it really is.
fn sniff_image(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// The media type a URL's name suggests (Gemini wants one for a file it fetches).
fn mime_of_name(u: &str) -> &'static str {
    let path = u.split(['?', '#']).next().unwrap_or(u).to_ascii_lowercase();
    if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".gif") {
        "image/gif"
    } else if path.ends_with(".webp") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

/// Reads an image file (or passes a URL on).
fn image_source(p: &str) -> Result<ImageData, String> {
    if p.starts_with("http://") || p.starts_with("https://") {
        if !one_line(p) {
            return Err("an image URL must be one line".into());
        }
        return Ok(ImageData::Url(p.to_string()));
    }
    let size = std::fs::metadata(p).map_err(|e| format!("image {p}: {e}"))?.len();
    if size > MAX_IMAGE_BYTES {
        return Err(format!("image {p} is {:.1} MB; the services take at most {:.1} MB per image", size as f64 / 1e6, MAX_IMAGE_BYTES as f64 / 1e6));
    }
    let bytes = std::fs::read(p).map_err(|e| format!("image {p}: {e}"))?;
    let mime = sniff_image(&bytes).ok_or_else(|| format!("image {p} is not a PNG, JPEG, GIF or WebP file"))?;
    Ok(ImageData::Inline { mime, base64: crate::codec::base64_encode(&bytes) })
}

/// `msg` named after the service rather than its wire format ("ollama: ..."
/// rather than "openai: ...") and with the key replaced by `***`.
fn tidy(msg: String, preset: &Preset, key: Option<&str>) -> String {
    let api = preset.api.name();
    let msg = match msg.strip_prefix(api) {
        Some(rest) if preset.name != api && (rest.starts_with(' ') || rest.starts_with(':')) => format!("{}{rest}", preset.name),
        _ => msg,
    };
    hide(msg, key)
}

/// " (retry after N s)" when a 429 or 503 answer says when to try again.
fn retry_note(status: u16, headers: &[u8]) -> String {
    if !matches!(status, 429 | 503) {
        return String::new();
    }
    crate::http::header(headers, "retry-after")
        .filter(|v| !v.is_empty())
        .map_or(String::new(), |v| format!(" (retry after {} s)", clip(&v, 40)))
}

/// The message of an error body: `error.message`, `error` as a string, or
/// `message`; else the first 200 bytes of the body.
fn error_message(v: Option<&Value>, body: &[u8]) -> String {
    let found = v.and_then(|v| {
        v.pointer("/error/message").and_then(Value::as_str).or_else(|| v.get("error").and_then(Value::as_str)).or_else(|| v.get("message").and_then(Value::as_str))
    });
    match found {
        Some(m) => m.to_string(),
        None => clip(String::from_utf8_lossy(body).trim(), 200).to_string(),
    }
}

fn u64_at(v: &Value, path: &str) -> Option<u64> {
    v.pointer(path).and_then(Value::as_u64)
}

fn str_at<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}

/// Gemini finish reasons that mean the answer was withheld.
const GEMINI_BLOCKED: &[&str] = &["SAFETY", "PROHIBITED_CONTENT", "BLOCKLIST", "SPII"];

/// The visible text of a Gemini candidate (thinking parts left out).
fn gemini_text(v: &Value) -> String {
    let mut text = String::new();
    if let Some(parts) = v.pointer("/candidates/0/content/parts").and_then(Value::as_array) {
        for p in parts {
            if p.get("thought").and_then(Value::as_bool) != Some(true) {
                text.push_str(str_at(p, "/text"));
            }
        }
    }
    text
}

/// The function calls of a Gemini candidate. Each keeps its whole part, which
/// goes back unchanged in the next request.
fn gemini_calls(v: &Value) -> Vec<ToolCall> {
    let mut calls = Vec::new();
    for p in v.pointer("/candidates/0/content/parts").and_then(Value::as_array).into_iter().flatten() {
        if let Some(f) = p.get("functionCall") {
            calls.push(ToolCall {
                id: str_at(f, "/id").to_string(),
                name: str_at(f, "/name").to_string(),
                args: f.get("args").filter(|a| a.is_object()).map_or_else(|| "{}".to_string(), Value::to_string),
                raw: Some(p.clone()),
            });
        }
    }
    calls
}

/// An error when a Gemini answer was blocked.
fn gemini_blocked(v: &Value) -> Result<(), String> {
    let reason = str_at(v, "/candidates/0/finishReason");
    if GEMINI_BLOCKED.contains(&reason) {
        return Err(format!("gemini blocked the answer ({reason})"));
    }
    if v.get("candidates").is_none() {
        let r = str_at(v, "/promptFeedback/blockReason");
        if !r.is_empty() {
            return Err(format!("gemini blocked the answer ({r})"));
        }
    }
    Ok(())
}

/// The error [`parse_reply`] finds in an answer. The key goes out of the answer first: a
/// message cut in the middle of it would show the rest.
fn error_reply(api: Api, status: u16, headers: &[u8], body: &[u8], key: Option<&str>) -> String {
    let body = hide(String::from_utf8_lossy(body).into_owned(), key);
    parse_reply(api, status, body.as_bytes()).err().unwrap_or_default() + &retry_note(status, headers)
}

/// Reads a whole (non-streamed) answer.
pub fn parse_reply(api: Api, status: u16, body: &[u8]) -> Result<Reply, String> {
    let name = api.name();
    let v: Option<Value> = serde_json::from_slice(body).ok();
    if (300..400).contains(&status) {
        // `http` does not send a question on to another server
        return Err(format!("{name} {status}: the service has moved to another address"));
    }
    if status >= 400 {
        return Err(format!("{name} {status}: {}", error_message(v.as_ref(), body)));
    }
    let Some(v) = v else { return Err(format!("{name}: the answer is not JSON")) };
    if v.get("error").is_some_and(|e| !e.is_null()) {
        return Err(format!("{name} {status}: {}", error_message(Some(&v), body)));
    }
    let mut r = Reply::default();
    match api {
        Api::Anthropic => {
            r.stop = str_at(&v, "/stop_reason").to_string();
            if r.stop == "refusal" {
                return Err("anthropic declined the request (refusal)".into());
            }
            for block in v.get("content").and_then(Value::as_array).into_iter().flatten() {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => r.text.push_str(str_at(block, "/text")),
                    Some("tool_use") => r.calls.push(ToolCall {
                        id: str_at(block, "/id").to_string(),
                        name: str_at(block, "/name").to_string(),
                        args: block.get("input").filter(|a| a.is_object()).map_or_else(|| "{}".to_string(), Value::to_string),
                        raw: None,
                    }),
                    _ => {}
                }
            }
            r.input_tokens = u64_at(&v, "/usage/input_tokens").unwrap_or(0);
            r.output_tokens = u64_at(&v, "/usage/output_tokens").unwrap_or(0);
        }
        Api::OpenAi => {
            if v.pointer("/choices/0").is_none() {
                return Err(format!("{name}: the answer holds no choices"));
            }
            // content is null when the model only called a tool
            r.text = str_at(&v, "/choices/0/message/content").to_string();
            for c in v.pointer("/choices/0/message/tool_calls").and_then(Value::as_array).into_iter().flatten() {
                let args = str_at(c, "/function/arguments");
                r.calls.push(ToolCall {
                    id: str_at(c, "/id").to_string(),
                    name: str_at(c, "/function/name").to_string(),
                    args: if args.trim().is_empty() { "{}".to_string() } else { args.to_string() },
                    raw: None,
                });
            }
            r.stop = str_at(&v, "/choices/0/finish_reason").to_string();
            r.input_tokens = u64_at(&v, "/usage/prompt_tokens").unwrap_or(0);
            r.output_tokens = u64_at(&v, "/usage/completion_tokens").unwrap_or(0);
        }
        Api::Gemini => {
            gemini_blocked(&v)?;
            if v.pointer("/candidates/0").is_none() {
                return Err(format!("{name}: the answer holds no candidates"));
            }
            r.text = gemini_text(&v);
            r.calls = gemini_calls(&v);
            r.stop = str_at(&v, "/candidates/0/finishReason").to_string();
            // thinking tokens are not part of the answer
            r.input_tokens = u64_at(&v, "/usageMetadata/promptTokenCount").unwrap_or(0);
            r.output_tokens = u64_at(&v, "/usageMetadata/candidatesTokenCount").unwrap_or(0);
        }
    }
    Ok(r)
}

/// Splits a server-sent event stream into events. Bytes are kept until their
/// line is complete, so a character split between two reads stays whole.
#[derive(Default)]
pub struct SseParser {
    buf: Vec<u8>,
    event: String,
    data: String,
    has_data: bool,
    /// How much of `buf` is known to hold no line end: a long line arriving in
    /// many reads is searched once, not again from its start on every read.
    scanned: usize,
}

impl SseParser {
    /// Every (event, data) completed by `bytes`. Lines may end in LF or CR LF;
    /// several data lines join with LF; an event without a name is "message".
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(String, String)> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut start = 0;
        let mut from = self.scanned;
        while let Some(n) = self.buf[from..].iter().position(|&b| b == b'\n') {
            let end = from + n;
            let mut line = &self.buf[start..end];
            start = end + 1;
            from = start;
            if let [rest @ .., b'\r'] = line {
                line = rest;
            }
            if line.is_empty() {
                if self.has_data {
                    let event = if self.event.is_empty() { "message".to_string() } else { std::mem::take(&mut self.event) };
                    out.push((event, std::mem::take(&mut self.data)));
                }
                self.event.clear();
                self.data.clear();
                self.has_data = false;
                continue;
            }
            if line[0] == b':' {
                continue;
            }
            let line = String::from_utf8_lossy(line);
            let (field, value) = match line.split_once(':') {
                Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
                None => (line.as_ref(), ""),
            };
            match field {
                "event" => self.event = value.to_string(),
                "data" => {
                    if self.has_data {
                        self.data.push('\n');
                    }
                    self.data.push_str(value);
                    self.has_data = true;
                }
                _ => {}
            }
        }
        self.buf.drain(..start);
        self.scanned = self.buf.len();
        out
    }
}

/// What one streamed event means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamStep {
    Text(String),
    Usage { input: Option<u64>, output: Option<u64> },
    Stop(String),
    Done,
    /// A tool call begins. `index` names it for the [`StreamStep::ToolArgs`]
    /// that follow (None: a whole call that nothing continues); a call already
    /// begun under the same index is continued instead.
    ToolStart { index: Option<usize>, id: String, name: String, args: String, raw: Option<Value> },
    /// More of the JSON text of a call's arguments.
    ToolArgs { index: usize, json: String },
}

/// What one event of a stream of `api` means: text to show, token counts, why
/// the answer stopped and whether it is complete.
pub fn stream_piece(api: Api, event: &str, data: &str) -> Result<Vec<StreamStep>, String> {
    let name = api.name();
    let data = data.trim();
    if api == Api::OpenAi && data == "[DONE]" {
        return Ok(vec![StreamStep::Done]);
    }
    if data.is_empty() {
        return Ok(Vec::new());
    }
    let v: Value = serde_json::from_str(data).map_err(|_| format!("{name}: a piece of the answer is not JSON"))?;
    if event == "error" || v.get("error").is_some_and(|e| !e.is_null()) {
        return Err(format!("{name}: {}", error_message(Some(&v), data.as_bytes())));
    }
    let mut steps = Vec::new();
    let text = |steps: &mut Vec<StreamStep>, t: &str| {
        if !t.is_empty() {
            steps.push(StreamStep::Text(t.to_string()));
        }
    };
    match api {
        Api::Anthropic => {
            let kind = v.get("type").and_then(Value::as_str).unwrap_or(event);
            match kind {
                "message_start" => steps.push(StreamStep::Usage {
                    input: u64_at(&v, "/message/usage/input_tokens"),
                    output: u64_at(&v, "/message/usage/output_tokens"),
                }),
                "content_block_delta" if str_at(&v, "/delta/type") == "text_delta" => text(&mut steps, str_at(&v, "/delta/text")),
                "content_block_start" if str_at(&v, "/content_block/type") == "tool_use" => {
                    // the input starts as {} and arrives in pieces; one given whole is kept
                    let input = v.pointer("/content_block/input").filter(|i| i.as_object().is_some_and(|o| !o.is_empty()));
                    steps.push(StreamStep::ToolStart {
                        index: Some(u64_at(&v, "/index").unwrap_or(0) as usize),
                        id: str_at(&v, "/content_block/id").to_string(),
                        name: str_at(&v, "/content_block/name").to_string(),
                        args: input.map_or_else(String::new, Value::to_string),
                        raw: None,
                    });
                }
                "content_block_delta" if str_at(&v, "/delta/type") == "input_json_delta" => {
                    let json = str_at(&v, "/delta/partial_json");
                    if !json.is_empty() {
                        steps.push(StreamStep::ToolArgs { index: u64_at(&v, "/index").unwrap_or(0) as usize, json: json.to_string() });
                    }
                }
                "message_delta" => {
                    let stop = str_at(&v, "/delta/stop_reason");
                    if stop == "refusal" {
                        return Err("anthropic declined the request (refusal)".into());
                    }
                    if !stop.is_empty() {
                        steps.push(StreamStep::Stop(stop.to_string()));
                    }
                    if v.get("usage").is_some() {
                        steps.push(StreamStep::Usage { input: u64_at(&v, "/usage/input_tokens"), output: u64_at(&v, "/usage/output_tokens") });
                    }
                }
                "message_stop" => steps.push(StreamStep::Done),
                _ => {}
            }
        }
        Api::OpenAi => {
            // the first piece only names the role; the last one (choices empty) holds the counts
            text(&mut steps, str_at(&v, "/choices/0/delta/content"));
            for (pos, c) in v.pointer("/choices/0/delta/tool_calls").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let index = u64_at(c, "/index").map_or(pos, |i| i as usize);
                let (id, name, args) = (str_at(c, "/id"), str_at(c, "/function/name"), str_at(c, "/function/arguments"));
                if !id.is_empty() || !name.is_empty() {
                    steps.push(StreamStep::ToolStart { index: Some(index), id: id.into(), name: name.into(), args: args.into(), raw: None });
                } else if !args.is_empty() {
                    steps.push(StreamStep::ToolArgs { index, json: args.into() });
                }
            }
            let stop = str_at(&v, "/choices/0/finish_reason");
            if !stop.is_empty() {
                steps.push(StreamStep::Stop(stop.to_string()));
            }
            if v.get("usage").is_some_and(|u| !u.is_null()) {
                steps.push(StreamStep::Usage { input: u64_at(&v, "/usage/prompt_tokens"), output: u64_at(&v, "/usage/completion_tokens") });
            }
        }
        Api::Gemini => {
            // every event is a whole response; the stream has no end marker, so a
            // finish reason is what says the answer is complete
            gemini_blocked(&v)?;
            text(&mut steps, &gemini_text(&v));
            for c in gemini_calls(&v) {
                steps.push(StreamStep::ToolStart { index: None, id: c.id, name: c.name, args: c.args, raw: c.raw });
            }
            if v.get("usageMetadata").is_some() {
                steps.push(StreamStep::Usage {
                    input: u64_at(&v, "/usageMetadata/promptTokenCount"),
                    output: u64_at(&v, "/usageMetadata/candidatesTokenCount"),
                });
            }
            let stop = str_at(&v, "/candidates/0/finishReason");
            if !stop.is_empty() {
                steps.push(StreamStep::Stop(stop.to_string()));
                steps.push(StreamStep::Done);
            }
        }
    }
    Ok(steps)
}

#[derive(Default)]
struct StreamState {
    queue: VecDeque<String>,
    finished: bool,
    error: Option<String>,
    /// The answer so far: all its text and the counts seen.
    reply: Reply,
}

struct Shared {
    state: Mutex<StreamState>,
    ready: Condvar,
    cancel: AtomicBool,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, StreamState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The background half of a stream: sends the request and feeds the pieces in.
struct StreamJob {
    shared: Arc<Shared>,
    preset: &'static Preset,
    key: Option<String>,
    req: Request,
    timeout_ms: i64,
}

/// How much of an answer is kept to explain a failed status.
const ERROR_BODY_LIMIT: usize = 64 * 1024;

impl StreamJob {
    fn run(self) {
        let api = self.preset.api;
        let mut parser = SseParser::default();
        let (mut complete, mut failed, mut received) = (false, None::<String>, false);
        let mut raw = Vec::new();
        // (index in the stream, position in reply.calls) of each call begun
        let mut slots: Vec<(usize, usize)> = Vec::new();
        let shared = &self.shared;
        let result = crate::http::request_stream("POST", &self.req.url, &self.req.headers, self.req.body.as_bytes(), self.timeout_ms, &mut |bytes| {
            received = true;
            if raw.len() < ERROR_BODY_LIMIT {
                raw.extend_from_slice(&bytes[..bytes.len().min(ERROR_BODY_LIMIT - raw.len())]);
            }
            for (event, data) in parser.feed(bytes) {
                let steps = match stream_piece(api, &event, &data) {
                    Ok(s) => s,
                    Err(e) => {
                        failed = Some(e);
                        return false;
                    }
                };
                let mut st = shared.lock();
                let mut added = false;
                for step in steps {
                    match step {
                        StreamStep::Text(t) => {
                            st.reply.text.push_str(&t);
                            st.queue.push_back(t);
                            added = true;
                        }
                        StreamStep::Usage { input, output } => {
                            st.reply.input_tokens = input.unwrap_or(st.reply.input_tokens);
                            st.reply.output_tokens = output.unwrap_or(st.reply.output_tokens);
                        }
                        StreamStep::Stop(s) => st.reply.stop = s,
                        StreamStep::Done => complete = true,
                        StreamStep::ToolStart { index, id, name, args, raw } => {
                            match index.and_then(|i| slots.iter().find(|s| s.0 == i).map(|s| s.1)) {
                                Some(k) => {
                                    let c = &mut st.reply.calls[k];
                                    if !id.is_empty() {
                                        c.id = id;
                                    }
                                    if !name.is_empty() {
                                        c.name = name;
                                    }
                                    c.args.push_str(&args);
                                }
                                None => {
                                    if let Some(i) = index {
                                        slots.push((i, st.reply.calls.len()));
                                    }
                                    st.reply.calls.push(ToolCall { id, name, args, raw });
                                }
                            }
                        }
                        StreamStep::ToolArgs { index, json } => {
                            if let Some(&(_, k)) = slots.iter().find(|s| s.0 == index) {
                                st.reply.calls[k].args.push_str(&json);
                            }
                        }
                    }
                }
                drop(st);
                if added {
                    shared.ready.notify_all();
                }
                if complete {
                    return false;
                }
            }
            !shared.cancel.load(Ordering::Relaxed)
        });
        let name = self.preset.name;
        let error = match result {
            Ok((status, head)) if status >= 300 => Some(error_reply(api, status, &head, &raw, self.key.as_deref())),
            _ if failed.is_some() => failed,
            _ if complete => None,
            Err(e) if !received => Some(format!("{name}: {e}")),
            _ => Some(format!("the {name} stream ended before the answer was complete")),
        };
        let mut st = shared.lock();
        // a call whose arguments never came has none
        for c in &mut st.reply.calls {
            if c.args.trim().is_empty() {
                c.args = "{}".into();
            }
        }
        st.error = error.map(|e| tidy(e, self.preset, self.key.as_deref()));
        st.finished = true;
        drop(st);
        shared.ready.notify_all();
    }
}

/// An answer arriving piece by piece.
#[derive(Clone)]
pub struct Stream {
    shared: Arc<Shared>,
}

impl Stream {
    fn new() -> Stream {
        Stream { shared: Arc::new(Shared { state: Mutex::new(StreamState::default()), ready: Condvar::new(), cancel: AtomicBool::new(false) }) }
    }
    /// The next piece, without waiting.
    pub fn next(&self) -> Option<String> {
        self.shared.lock().queue.pop_front()
    }
    /// Waits (asleep, not polling) until a piece is there (true) or the stream
    /// has ended and every piece was taken (false).
    pub fn wait(&self) -> bool {
        let mut st = self.shared.lock();
        while st.queue.is_empty() && !st.finished {
            st = self.shared.ready.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        !st.queue.is_empty()
    }
    /// The stream has ended and every piece was taken.
    pub fn done(&self) -> bool {
        let st = self.shared.lock();
        st.finished && st.queue.is_empty()
    }
    /// Why the stream ended early.
    pub fn error(&self) -> Option<String> {
        self.shared.lock().error.clone()
    }
}

#[doc(hidden)]
pub mod testserver {
    //! A chat service on 127.0.0.1 for tests (no internet needed), also
    //! reachable from BASIC through `qb_ext_test_chat_server`. Every answer
    //! counts 5 input and 7 output tokens.
    use super::Api;
    use crate::http::testserver::{Script, serve};
    use serde_json::{Value, json};

    /// Body of a whole answer saying `text`.
    pub fn reply_body(api: Api, text: &str) -> String {
        match api {
            Api::Anthropic => json!({"id": "msg_test", "type": "message", "role": "assistant", "model": "test",
                "content": [{"type": "text", "text": text}], "stop_reason": "end_turn",
                "usage": {"input_tokens": 5, "output_tokens": 7}}),
            Api::OpenAi => json!({"id": "chatcmpl-test", "object": "chat.completion",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 5, "completion_tokens": 7, "total_tokens": 12}}),
            Api::Gemini => json!({"candidates": [{"content": {"role": "model", "parts": [{"text": text}]}, "finishReason": "STOP"}],
                "usageMetadata": {"promptTokenCount": 5, "candidatesTokenCount": 7}}),
        }
        .to_string()
    }

    /// `text` in at most three pieces, cut where a word starts.
    fn split3(text: &str) -> Vec<&str> {
        let starts: Vec<usize> = text.char_indices().filter(|&(i, c)| i > 0 && c.is_whitespace() && !text[..i].ends_with(char::is_whitespace)).map(|(i, _)| i).collect();
        let words = starts.len() + 1;
        let groups = words.min(3);
        let mut cuts = vec![0];
        for g in 1..groups {
            cuts.push(starts[g * words / groups - 1]);
        }
        cuts.push(text.len());
        cuts.windows(2).map(|w| &text[w[0]..w[1]]).collect()
    }

    /// The stream of an answer saying `text`, as the network pieces the server
    /// writes: one piece of text in each.
    pub fn stream_body(api: Api, text: &str) -> Vec<Vec<u8>> {
        let pieces = split3(text);
        let last = pieces.len() - 1;
        let ev = |name: &str, v: Value| format!("event: {name}\ndata: {v}\n\n");
        let data = |v: Value| format!("data: {v}\n\n");
        pieces
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut s = String::new();
                match api {
                    Api::Anthropic => {
                        if i == 0 {
                            s += &ev("message_start", json!({"type": "message_start", "message": {"id": "msg_test", "type": "message", "role": "assistant",
                                "content": [], "model": "test", "stop_reason": null, "usage": {"input_tokens": 5, "output_tokens": 1}}}));
                            s += &ev("content_block_start", json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}));
                        }
                        s += &ev("content_block_delta", json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": t}}));
                        if i == last {
                            s += &ev("content_block_stop", json!({"type": "content_block_stop", "index": 0}));
                            s += &ev("message_delta", json!({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": null}, "usage": {"output_tokens": 7}}));
                            s += &ev("message_stop", json!({"type": "message_stop"}));
                        }
                    }
                    Api::OpenAi => {
                        if i == 0 {
                            s += &data(json!({"choices": [{"index": 0, "delta": {"role": "assistant", "content": ""}, "finish_reason": null}]}));
                        }
                        s += &data(json!({"choices": [{"index": 0, "delta": {"content": t}, "finish_reason": null}]}));
                        if i == last {
                            s += &data(json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}));
                            s += &data(json!({"choices": [], "usage": {"prompt_tokens": 5, "completion_tokens": 7, "total_tokens": 12}}));
                            s += "data: [DONE]\n\n";
                        }
                    }
                    Api::Gemini => {
                        let mut v = json!({"candidates": [{"content": {"role": "model", "parts": [{"text": t}]}}]});
                        if i == last {
                            v["candidates"][0]["finishReason"] = json!("STOP");
                            v["usageMetadata"] = json!({"promptTokenCount": 5, "candidatesTokenCount": 7});
                        }
                        s += &format!("data: {v}\r\n\r\n");
                    }
                }
                s.into_bytes()
            })
            .collect()
    }

    /// The first tool a request offers: its name and argument names.
    fn first_tool(api: Api, body: &Value) -> Option<(String, Vec<String>)> {
        let (name, schema) = match api {
            Api::Anthropic => (body.pointer("/tools/0/name")?, body.pointer("/tools/0/input_schema")),
            Api::OpenAi => (body.pointer("/tools/0/function/name")?, body.pointer("/tools/0/function/parameters")),
            Api::Gemini => (body.pointer("/tools/0/functionDeclarations/0/name")?, body.pointer("/tools/0/functionDeclarations/0/parameters")),
        };
        let args = schema.and_then(|s| s.get("properties")).and_then(Value::as_object).map(|p| p.keys().cloned().collect()).unwrap_or_default();
        Some((name.as_str()?.to_string(), args))
    }

    /// The tool results a request ends with (None: it ends with something else).
    fn results_sent(api: Api, body: &Value) -> Option<Vec<String>> {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let found: Vec<String> = match api {
            Api::Anthropic => {
                let last = body["messages"].as_array()?.last()?;
                last["content"].as_array()?.iter().filter(|b| b["type"] == "tool_result").map(|b| s(&b["content"])).collect()
            }
            Api::OpenAi => {
                let msgs = body["messages"].as_array()?;
                let tail: Vec<&Value> = msgs.iter().rev().take_while(|m| m["role"] == "tool").collect();
                tail.into_iter().rev().map(|m| s(&m["content"])).collect()
            }
            Api::Gemini => {
                let last = body["contents"].as_array()?.last()?;
                last["parts"].as_array()?.iter().filter_map(|p| p.get("functionResponse")).map(|f| s(&f["response"]["result"])).collect()
            }
        };
        (!found.is_empty()).then_some(found)
    }

    /// Body of a whole answer that says "Checking." and asks for tool `name`.
    pub fn tool_reply_body(api: Api, name: &str, args: &Value) -> String {
        match api {
            Api::Anthropic => json!({"id": "msg_test", "type": "message", "role": "assistant", "model": "test",
                "content": [{"type": "text", "text": "Checking."}, {"type": "tool_use", "id": "toolu_test1", "name": name, "input": args}],
                "stop_reason": "tool_use", "usage": {"input_tokens": 5, "output_tokens": 7}}),
            Api::OpenAi => json!({"id": "chatcmpl-test", "object": "chat.completion",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "Checking.",
                    "tool_calls": [{"id": "call_test1", "type": "function", "function": {"name": name, "arguments": args.to_string()}}]},
                    "finish_reason": "tool_calls"}],
                "usage": {"prompt_tokens": 5, "completion_tokens": 7, "total_tokens": 12}}),
            Api::Gemini => json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Checking."},
                    {"functionCall": {"name": name, "args": args}, "thoughtSignature": "sig-test"}]}, "finishReason": "STOP"}],
                "usageMetadata": {"promptTokenCount": 5, "candidatesTokenCount": 7}}),
        }
        .to_string()
    }

    /// The stream of an answer that asks for tool `name`, its arguments split
    /// over two pieces where the API sends them in pieces.
    pub fn tool_stream_body(api: Api, name: &str, args: &Value) -> Vec<Vec<u8>> {
        let text = args.to_string();
        let mut mid = text.len() / 2;
        while !text.is_char_boundary(mid) {
            mid -= 1;
        }
        let (a, b) = text.split_at(mid);
        let ev = |n: &str, v: Value| format!("event: {n}\ndata: {v}\n\n");
        let data = |v: Value| format!("data: {v}\n\n");
        let pieces: Vec<String> = match api {
            Api::Anthropic => vec![
                ev("message_start", json!({"type": "message_start", "message": {"id": "msg_test", "type": "message", "role": "assistant",
                    "content": [], "model": "test", "stop_reason": null, "usage": {"input_tokens": 5, "output_tokens": 1}}}))
                    + &ev("content_block_start", json!({"type": "content_block_start", "index": 0, "content_block": {"type": "tool_use", "id": "toolu_test1", "name": name, "input": {}}})),
                ev("content_block_delta", json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": a}})),
                ev("content_block_delta", json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": b}}))
                    + &ev("content_block_stop", json!({"type": "content_block_stop", "index": 0}))
                    + &ev("message_delta", json!({"type": "message_delta", "delta": {"stop_reason": "tool_use", "stop_sequence": null}, "usage": {"output_tokens": 7}}))
                    + &ev("message_stop", json!({"type": "message_stop"})),
            ],
            Api::OpenAi => vec![
                data(json!({"choices": [{"index": 0, "delta": {"role": "assistant", "content": null,
                    "tool_calls": [{"index": 0, "id": "call_test1", "type": "function", "function": {"name": name, "arguments": ""}}]}, "finish_reason": null}]})),
                data(json!({"choices": [{"index": 0, "delta": {"tool_calls": [{"index": 0, "function": {"arguments": a}}]}, "finish_reason": null}]})),
                data(json!({"choices": [{"index": 0, "delta": {"tool_calls": [{"index": 0, "function": {"arguments": b}}]}, "finish_reason": null}]}))
                    + &data(json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]}))
                    + &data(json!({"choices": [], "usage": {"prompt_tokens": 5, "completion_tokens": 7, "total_tokens": 12}}))
                    + "data: [DONE]\n\n",
            ],
            Api::Gemini => {
                let v = json!({"candidates": [{"content": {"role": "model", "parts": [{"functionCall": {"name": name, "args": args}, "thoughtSignature": "sig-test"}]},
                    "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 5, "candidatesTokenCount": 7}});
                vec![format!("data: {v}\r\n\r\n")]
            }
        };
        pieces.into_iter().map(String::into_bytes).collect()
    }

    /// Serves `count` requests in the format of `api`, whole or streamed as the
    /// request asks, each answering `reply` with "{count}" replaced by the
    /// number of messages the request carried (the system prompt not counted),
    /// "{images}" by the images it carried and "{results}" by the tool results
    /// it ends with (joined with " | "). A request that offers tools and ends
    /// with a question gets a call of the first tool instead, each argument
    /// set to "x-" and its name. Streamed pieces are `gap` apart. Returns the
    /// base URL ("" when no port can be bound).
    pub fn start(api: Api, reply: &str, gap: std::time::Duration, count: usize) -> String {
        let reply = reply.to_string();
        let (base, _seen) = serve(count, move |seen| {
            let body: Value = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
            let stream = body["stream"] == json!(true) || seen.path.contains(":streamGenerateContent");
            let results = results_sent(api, &body);
            if let (None, Some((name, names))) = (&results, first_tool(api, &body)) {
                let args: serde_json::Map<String, Value> = names.iter().map(|n| (n.clone(), json!(format!("x-{n}")))).collect();
                let args = Value::Object(args);
                return if stream {
                    Script { status: 200, content_type: "text/event-stream".into(), pieces: tool_stream_body(api, &name, &args), cut: false, gap }
                } else {
                    Script { status: 200, content_type: "application/json".into(), pieces: vec![tool_reply_body(api, &name, &args).into_bytes()], cut: false, gap }
                };
            }
            let messages = match api {
                Api::Anthropic => body["messages"].as_array().map_or(0, Vec::len),
                Api::OpenAi => body["messages"].as_array().map_or(0, |m| m.iter().filter(|m| m["role"] != "system").count()),
                Api::Gemini => body["contents"].as_array().map_or(0, Vec::len),
            };
            // the images of every message, with the media type each one was sent as
            let raw = body.to_string();
            let mut kinds: Vec<&str> = Vec::new();
            for t in ["image/png", "image/jpeg", "image/gif", "image/webp"] {
                for _ in 0..raw.matches(t).count() {
                    kinds.push(t);
                }
            }
            let text = reply
                .replace("{count}", &messages.to_string())
                .replace("{images}", format!("{} {}", kinds.len(), kinds.join(",")).trim())
                .replace("{results}", &results.unwrap_or_default().join(" | "));
            if stream {
                Script { status: 200, content_type: "text/event-stream".into(), pieces: stream_body(api, &text), cut: false, gap }
            } else {
                Script { status: 200, content_type: "application/json".into(), pieces: vec![reply_body(api, &text).into_bytes()], cut: false, gap }
            }
        });
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::testserver::start_scripted;
    use std::time::{Duration, Instant};

    fn chat(service: &str, model: &str) -> Chat {
        let mut c = Chat::new(service, model).unwrap();
        c.set("key", "k-1").unwrap();
        c
    }
    fn body(r: &Request) -> Value {
        serde_json::from_str(&r.body).unwrap()
    }
    fn has_header(h: &str, line: &str) -> bool {
        h.split("\r\n").any(|l| l == line)
    }
    fn hist(lines: &[(Role, &str)]) -> Vec<(Role, String)> {
        lines.iter().map(|(r, t)| (*r, t.to_string())).collect()
    }
    use Role::{Assistant, User};

    /// A small file with the first bytes of `kind` and `size` bytes in all.
    fn picture(name: &str, kind: &str, size: usize) -> String {
        let head: &[u8] = match kind {
            "png" => b"\x89PNG\r\n\x1a\n",
            "jpeg" => &[0xFF, 0xD8, 0xFF, 0xE0],
            "gif" => b"GIF89a",
            "webp" => b"RIFF\x10\0\0\0WEBPVP8 ",
            _ => b"not an image",
        };
        let mut b = head.to_vec();
        b.resize(size.max(head.len()), 7);
        let p = std::env::temp_dir().join(format!("qbext-img-{}-{name}", std::process::id()));
        std::fs::write(&p, b).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn image_parts_per_api() {
        // named .jpg but holding PNG bytes: sent as PNG
        let png = picture("cat.jpg", "png", 40);
        let webp = picture("w.bin", "webp", 30);
        let b64 = crate::codec::base64_encode(&std::fs::read(&png).unwrap());
        for svc in ["anthropic", "openai:gpt-x", "gemini:g"] {
            let (s, m) = svc.split_once(':').unwrap_or((svc, ""));
            let mut c = chat(s, m);
            c.image(&png).unwrap();
            c.image(&webp).unwrap();
            c.image("https://example.com/a/dog.gif?x=1").unwrap();
            c.history.push((User, "what is this".into()));
            c.take_images();
            let b = body(&c.request(false).unwrap());
            match c.preset.api {
                Api::Anthropic => {
                    let content = &b["messages"][0]["content"];
                    assert_eq!(content[0], json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": b64}}));
                    assert_eq!(content[1]["source"]["media_type"], "image/webp");
                    assert_eq!(content[2], json!({"type": "image", "source": {"type": "url", "url": "https://example.com/a/dog.gif?x=1"}}));
                    assert_eq!(content[3], json!({"type": "text", "text": "what is this"}));
                }
                Api::OpenAi => {
                    let content = &b["messages"][0]["content"];
                    assert_eq!(content[0], json!({"type": "text", "text": "what is this"}));
                    assert_eq!(content[1], json!({"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{b64}")}}));
                    assert!(content[2]["image_url"]["url"].as_str().unwrap().starts_with("data:image/webp;base64,"));
                    assert_eq!(content[3]["image_url"]["url"], "https://example.com/a/dog.gif?x=1");
                }
                Api::Gemini => {
                    let parts = &b["contents"][0]["parts"];
                    assert_eq!(parts[0], json!({"inline_data": {"mime_type": "image/png", "data": b64}}));
                    assert_eq!(parts[1]["inline_data"]["mime_type"], "image/webp");
                    assert_eq!(parts[2], json!({"file_data": {"mime_type": "image/gif", "file_uri": "https://example.com/a/dog.gif?x=1"}}));
                    assert_eq!(parts[3], json!({"text": "what is this"}));
                }
            }
        }
        // the history keeps the paths, not the bytes, and gives them back
        let mut c = chat("anthropic", "");
        c.image(&png).unwrap();
        c.history.push((User, "q".into()));
        c.take_images();
        c.history.push((Assistant, "a".into()));
        let h = c.history_json();
        assert!(h.contains("\"images\"") && !h.contains(&b64), "{h}");
        let mut d = chat("anthropic", "");
        d.restore(&h).unwrap();
        assert_eq!(d.images, vec![(0, vec![png.clone()])]);
        assert!(body(&d.request(false).unwrap())["messages"][0]["content"][0]["type"] == "image");
        d.forget();
        assert!(d.images.is_empty());
        let _ = std::fs::remove_file(&png);
        let _ = std::fs::remove_file(&webp);
    }

    #[test]
    fn restore_ignores_images_and_calls_on_the_system_prompt() {
        let text = r#"[{"role":"system","content":"s","images":["a.png"],"tool_calls":[{"id":"1","name":"t"}]},
            {"role":"user","content":"u","images":["b.png"]},{"role":"assistant","content":"x"}]"#;
        let mut c = chat("anthropic", "");
        c.restore(text).unwrap();
        assert_eq!(c.system, "s");
        assert_eq!(c.images, vec![(0, vec!["b.png".to_string()])]);
        assert!(c.calls.is_empty() && c.waiting.is_empty());
    }

    #[test]
    fn too_large_image_is_refused() {
        let mut c = chat("anthropic", "");
        let big = picture("big.png", "png", MAX_IMAGE_BYTES as usize + 1);
        let e = c.image(&big).unwrap_err();
        assert!(e.contains("at most 7.5 MB"), "{e}");
        let _ = std::fs::remove_file(&big);
        let text = picture("t.png", "text", 20);
        let e = c.image(&text).unwrap_err();
        assert!(e.contains("not a PNG, JPEG, GIF or WebP"), "{e}");
        let _ = std::fs::remove_file(&text);
        let e = c.image("no_such_picture.png").unwrap_err();
        assert!(e.contains("no_such_picture.png"), "{e}");
        assert!(c.next_images.is_empty());
    }

    #[test]
    fn failed_ask_keeps_the_images_for_the_next_try() {
        let png = picture("retry.png", "png", 20);
        let mut c = Chat::new("anthropic", "").unwrap();
        env_override("ANTHROPIC_API_KEY", None);
        c.image(&png).unwrap();
        assert!(c.ask("q").is_err());
        assert_eq!(c.next_images, vec![png.clone()]);
        assert!(c.images.is_empty() && c.history.is_empty());
        let _ = std::fs::remove_file(&png);
    }

    #[test]
    fn anthropic_request_shape() {
        let mut c = chat("anthropic", "");
        c.system = "be brief".into();
        c.history = hist(&[(User, "hi"), (Assistant, "hello"), (User, "2+2?")]);
        let r = c.request(false).unwrap();
        assert_eq!(r.url, "https://api.anthropic.com/v1/messages");
        assert!(has_header(&r.headers, "x-api-key: k-1"), "{}", r.headers);
        assert!(has_header(&r.headers, "anthropic-version: 2026-10-21"), "{}", r.headers);
        assert!(has_header(&r.headers, "content-type: application/json"), "{}", r.headers);
        assert_eq!(
            body(&r),
            json!({"model": "claude-opus-5-5", "max_tokens": 16000, "system": "be brief", "messages": [
                {"role": "user", "content": "hi"}, {"role": "assistant", "content": "hello"}, {"role": "user", "content": "2+2?"}]})
        );
        c.set("temperature", "0.2").unwrap();
        c.set("top_p", "0.9").unwrap();
        let b = body(&c.request(true).unwrap());
        assert!(b.get("temperature").is_none() && b.get("top_p").is_none(), "{b}");
        assert_eq!((b["max_tokens"].clone(), b["stream"].clone()), (json!(64000), json!(true)));
        c.set("max_tokens", "300").unwrap();
        assert_eq!(body(&c.request(true).unwrap())["max_tokens"], json!(300));
    }

    #[test]
    fn openai_request_shape() {
        let mut c = chat("openai", "gpt-x");
        c.system = "sys".into();
        c.history = hist(&[(User, "hi")]);
        c.set("max_tokens", "100").unwrap();
        let r = c.request(false).unwrap();
        assert_eq!(r.url, "https://api.openai.com/v1/chat/completions");
        assert!(has_header(&r.headers, "Authorization: Bearer k-1"), "{}", r.headers);
        assert_eq!(
            body(&r),
            json!({"model": "gpt-x", "messages": [{"role": "system", "content": "sys"}, {"role": "user", "content": "hi"}], "max_completion_tokens": 100})
        );
        c.set("temperature", "0.2").unwrap();
        let b = body(&c.request(true).unwrap());
        assert_eq!(b["temperature"], json!(0.2));
        assert_eq!(b["stream"], json!(true));
        assert_eq!(b["stream_options"], json!({"include_usage": true}));

        env_override("OLLAMA_API_KEY", None);
        let mut o = Chat::new("ollama", "llama3.2").unwrap();
        o.history = hist(&[(User, "hi")]);
        o.set("max_tokens", "50").unwrap();
        let r = o.request(false).unwrap();
        assert_eq!(r.url, "http://localhost:11434/v1/chat/completions");
        assert!(!r.headers.to_ascii_lowercase().contains("authorization"), "{}", r.headers);
        let b = body(&r);
        assert_eq!(b["max_tokens"], json!(50));
        assert!(b.get("max_completion_tokens").is_none() && b.get("temperature").is_none(), "{b}");
    }

    #[test]
    fn gemini_request_shape() {
        let mut c = chat("gemini", "gemini-3.6-flash");
        c.system = "sys".into();
        c.history = hist(&[(User, "hi"), (Assistant, "hello"), (User, "more")]);
        let r = c.request(false).unwrap();
        assert_eq!(r.url, "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.6-flash:generateContent");
        assert!(has_header(&r.headers, "x-goog-api-key: k-1"), "{}", r.headers);
        assert!(!r.url.contains("key="));
        assert_eq!(
            body(&r),
            json!({"systemInstruction": {"parts": [{"text": "sys"}]}, "contents": [
                {"role": "user", "parts": [{"text": "hi"}]}, {"role": "model", "parts": [{"text": "hello"}]},
                {"role": "user", "parts": [{"text": "more"}]}]})
        );
        c.set("max_tokens", "64").unwrap();
        c.set("temperature", "0.5").unwrap();
        let r = c.request(true).unwrap();
        assert!(r.url.ends_with("/models/gemini-3.6-flash:streamGenerateContent?alt=sse"), "{}", r.url);
        assert_eq!(body(&r)["generationConfig"], json!({"maxOutputTokens": 64, "temperature": 0.5}));
    }

    #[test]
    fn replies_of_each_api() {
        let a = br#"{"id":"m","type":"message","role":"assistant","content":[{"type":"thinking","thinking":"","signature":"x"},
            {"type":"text","text":"Hello "},{"type":"text","text":"there"}],"stop_reason":"end_turn","usage":{"input_tokens":12,"output_tokens":5}}"#;
        let r = parse_reply(Api::Anthropic, 200, a).unwrap();
        assert_eq!(r, Reply { text: "Hello there".into(), stop: "end_turn".into(), input_tokens: 12, output_tokens: 5, ..Reply::default() });
        let o = br#"{"choices":[{"index":0,"message":{"role":"assistant","content":"Hi!"},"finish_reason":"stop"}],"usage":{"prompt_tokens":9,"completion_tokens":3}}"#;
        assert_eq!(parse_reply(Api::OpenAi, 200, o).unwrap(), Reply { text: "Hi!".into(), stop: "stop".into(), input_tokens: 9, output_tokens: 3, ..Reply::default() });
        let n = br#"{"choices":[{"index":0,"message":{"role":"assistant","content":null,"tool_calls":[]},"finish_reason":"tool_calls"}]}"#;
        assert_eq!(parse_reply(Api::OpenAi, 200, n).unwrap(), Reply { text: "".into(), stop: "tool_calls".into(), ..Reply::default() });
        let g = br#"{"candidates":[{"content":{"role":"model","parts":[{"thought":true,"text":"let me think"},{"text":"Sawasdee"}]},"finishReason":"STOP"}],
            "usageMetadata":{"promptTokenCount":4,"candidatesTokenCount":2,"thoughtsTokenCount":30}}"#;
        assert_eq!(parse_reply(Api::Gemini, 200, g).unwrap(), Reply { text: "Sawasdee".into(), stop: "STOP".into(), input_tokens: 4, output_tokens: 2, ..Reply::default() });
    }

    #[test]
    fn tool_schemas_and_arguments() {
        assert_eq!(
            tool_schema("city, days").unwrap(),
            json!({"type": "object", "properties": {"city": {"type": "string"}, "days": {"type": "string"}}, "required": ["city", "days"]})
        );
        assert_eq!(tool_schema("").unwrap(), json!({"type": "object", "properties": {}, "required": []}));
        let full = r#"{"type":"object","properties":{"n":{"type":"integer"}}}"#;
        assert_eq!(tool_schema(full).unwrap()["properties"]["n"]["type"], "integer");
        assert!(tool_schema("{not json").unwrap_err().contains("does not parse"));
        assert!(tool_schema("a b").is_err());
        assert!(check_tool_name("get weather").is_err() && check_tool_name("").is_err() && check_tool_name("get_weather-2").is_ok());
        let args = r#"{"city":"เชียงใหม่","n":3,"x":null}"#;
        assert_eq!((tool_arg(args, "city"), tool_arg(args, "n"), tool_arg(args, "x"), tool_arg(args, "none")), ("เชียงใหม่".into(), "3".into(), "".into(), "".into()));
        assert_eq!(tool_arg("not json", "a"), "");
    }

    #[test]
    fn tool_requests_and_results_round_trip() {
        for (svc, model) in [("anthropic", ""), ("openai", "gpt-x"), ("gemini", "gem-1")] {
            let mut c = chat(svc, model);
            let api = c.preset.api;
            let base = testserver::start(api, "result: {results}", Duration::ZERO, 8);
            c.set("base_url", &base).unwrap();
            c.tool("weather", "The weather of a city now", "city").unwrap();
            c.tool("clock", "The time now", "").unwrap();
            // the request offers both tools in the API's own shape
            c.history.push((User, "q".into()));
            let b = body(&c.request(false).unwrap());
            c.history.clear();
            match api {
                Api::Anthropic => {
                    assert_eq!(b["tools"][0]["name"], "weather");
                    assert_eq!(b["tools"][0]["input_schema"]["required"], json!(["city"]));
                }
                Api::OpenAi => {
                    assert_eq!(b["tools"][0], json!({"type": "function", "function": {"name": "weather", "description": "The weather of a city now",
                        "parameters": {"type": "object", "properties": {"city": {"type": "string"}}, "required": ["city"]}}}));
                }
                Api::Gemini => {
                    let d = &b["tools"][0]["functionDeclarations"];
                    assert_eq!(d[0]["parameters"]["properties"]["city"]["type"], "string");
                    assert!(d[1].get("parameters").is_none(), "{d}");
                }
            }
            let r = c.ask("Does it rain in Chiang Mai?").unwrap();
            assert_eq!(r.calls.len(), 1, "{svc}");
            assert_eq!(r.calls[0].name, "weather");
            assert_eq!(tool_arg(&r.calls[0].args, "city"), "x-city", "{svc}");
            assert_eq!(r.text, "Checking.", "{svc}");
            assert_eq!(c.tool_waiting().map(|t| t.name.clone()), Some("weather".into()));
            let e = c.resume().unwrap_err();
            assert!(e.contains("weather") && e.contains("ToolResult"), "{e}");
            c.tool_result("light rain, 24 C").unwrap();
            assert!(c.tool_waiting().is_none());
            assert!(c.tool_result("again").is_err());
            // what goes back: the call as the model made it and the result
            let r2 = c.resume().unwrap();
            assert_eq!(r2.text, "result: light rain, 24 C", "{svc}");
            assert!(r2.calls.is_empty());
            c.history.push((User, "next".into()));
            let b = body(&c.request(false).unwrap());
            c.history.pop();
            match api {
                Api::Anthropic => {
                    assert_eq!(b["messages"][1]["content"][1], json!({"type": "tool_use", "id": "toolu_test1", "name": "weather", "input": {"city": "x-city"}}));
                    assert_eq!(b["messages"][2], json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_test1", "content": "light rain, 24 C"}]}));
                }
                Api::OpenAi => {
                    assert_eq!(b["messages"][1]["tool_calls"][0]["function"], json!({"name": "weather", "arguments": "{\"city\":\"x-city\"}"}));
                    assert_eq!(b["messages"][2], json!({"role": "tool", "tool_call_id": "call_test1", "content": "light rain, 24 C"}));
                }
                Api::Gemini => {
                    // the thought signature goes back with the call
                    assert_eq!(b["contents"][1]["parts"][1]["thoughtSignature"], "sig-test");
                    assert_eq!(b["contents"][2]["parts"][0], json!({"functionResponse": {"name": "weather", "response": {"result": "light rain, 24 C"}}}));
                }
            }
            // a new question while a call waits: the call gets a result that says none was given
            let r3 = c.ask("and tomorrow?").unwrap();
            assert_eq!(r3.calls.len(), 1);
            c.ask("never mind").unwrap();
            assert_eq!(c.results.last().unwrap().1[0].text, NO_RESULT, "{svc}");
            // the history keeps calls and results, and gives them back
            let h = c.history_json();
            let mut d = chat(svc, model);
            d.restore(&h).unwrap();
            assert_eq!((d.history.clone(), d.calls.clone(), d.results.clone()), (c.history.clone(), c.calls.clone(), c.results.clone()), "{svc}");
            assert!(d.tool_waiting().is_some(), "{svc}: the last answer still waits for its tool");
        }
    }

    #[test]
    fn streamed_tool_arguments_are_joined() {
        for (svc, model) in [("anthropic", ""), ("openai", "gpt-x"), ("gemini", "gem-1")] {
            let mut c = chat(svc, model);
            let base = testserver::start(c.preset.api, "done: {results}", Duration::from_millis(10), 4);
            c.set("base_url", &base).unwrap();
            c.tool("weather", "", "city, unit").unwrap();
            let s = c.start("q").unwrap();
            collect(&s);
            assert_eq!(s.error(), None, "{svc}");
            let call = c.tool_waiting().cloned().unwrap_or_else(|| panic!("{svc}: no call"));
            assert_eq!(call.name, "weather");
            assert_eq!(serde_json::from_str::<Value>(&call.args).unwrap(), json!({"city": "x-city", "unit": "x-unit"}), "{svc}");
            c.tool_result("sunny").unwrap();
            assert_eq!(c.resume().unwrap().text, "done: sunny", "{svc}");
        }
        // a call whose arguments never come has none
        let steps = stream_piece(Api::Anthropic, "", r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t","name":"n","input":{}}}"#).unwrap();
        assert_eq!(steps, vec![StreamStep::ToolStart { index: Some(1), id: "t".into(), name: "n".into(), args: String::new(), raw: None }]);
    }

    #[test]
    fn gemini_safety_block_is_an_error() {
        let g = br#"{"candidates":[{"content":{"parts":[]},"finishReason":"SAFETY"}]}"#;
        let e = parse_reply(Api::Gemini, 200, g).unwrap_err();
        assert!(e.contains("SAFETY") && e.contains("gemini blocked the answer"), "{e}");
        let p = br#"{"promptFeedback":{"blockReason":"PROHIBITED_CONTENT"}}"#;
        assert!(parse_reply(Api::Gemini, 200, p).unwrap_err().contains("PROHIBITED_CONTENT"));
    }

    #[test]
    fn deepseek_and_llamacpp_urls() {
        let mut d = chat("deepseek", "deepseek-chat");
        d.history = hist(&[(User, "hi")]);
        assert_eq!(d.request(false).unwrap().url, "https://api.deepseek.com/chat/completions");
        // bot.Use "llamacpp" needs no model: the server answers with the one it holds
        assert!(Chat::new("llamacpp", "").is_ok());
        let mut l = chat("llamacpp", "local");
        l.history = hist(&[(User, "hi")]);
        assert_eq!(l.request(false).unwrap().url, "http://127.0.0.1:9931/v1/chat/completions");
        l.set("base_url", "http://localhost:8080/v1/").unwrap();
        assert_eq!(l.request(false).unwrap().url, "http://localhost:8080/v1/chat/completions");
    }

    #[test]
    fn errors_and_refusals() {
        let a = br#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        assert_eq!(parse_reply(Api::Anthropic, 401, a).unwrap_err(), "anthropic 401: invalid x-api-key");
        let o = br#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error","code":"invalid_api_key"}}"#;
        assert_eq!(parse_reply(Api::OpenAi, 401, o).unwrap_err(), "openai 401: Incorrect API key provided");
        let g = br#"{"error":{"code":401,"message":"API key not valid","status":"UNAUTHENTICATED"}}"#;
        assert_eq!(parse_reply(Api::Gemini, 401, g).unwrap_err(), "gemini 401: API key not valid");
        // http hands a question's redirect to another server back instead of following it
        assert_eq!(parse_reply(Api::OpenAi, 307, b"").unwrap_err(), "openai 307: the service has moved to another address");
        // Ollama's own error shape: a plain string
        assert_eq!(parse_reply(Api::OpenAi, 404, br#"{"error":"model not found"}"#).unwrap_err(), "openai 404: model not found");
        let e = parse_reply(Api::OpenAi, 502, b"<html>bad gateway</html>").unwrap_err();
        assert!(e.starts_with("openai 502: ") && e.contains("bad gateway"), "{e}");
        let long = vec![b'x'; 1000];
        assert!(parse_reply(Api::OpenAi, 500, &long).unwrap_err().len() < 230);
        let r = br#"{"content":[],"stop_reason":"refusal","usage":{"input_tokens":1,"output_tokens":0}}"#;
        assert_eq!(parse_reply(Api::Anthropic, 200, r).unwrap_err(), "anthropic declined the request (refusal)");
        assert_eq!(parse_reply(Api::Anthropic, 200, b"<html>").unwrap_err(), "anthropic: the answer is not JSON");
    }

    #[test]
    fn missing_key_and_unknown_service() {
        env_override("ANTHROPIC_API_KEY", None);
        let mut c = Chat::new("anthropic", "").unwrap();
        c.history = hist(&[(User, "hi")]);
        assert_eq!(c.request(false).unwrap_err(), "no API key: set the ANTHROPIC_API_KEY environment variable or the \"key\" setting");
        env_override("ANTHROPIC_API_KEY", Some("env-key"));
        assert!(has_header(&c.request(false).unwrap().headers, "x-api-key: env-key"));
        // Google's documentation: GOOGLE_API_KEY wins when both are set
        env_override("GOOGLE_API_KEY", None);
        env_override("GEMINI_API_KEY", Some("g-env"));
        let mut g = Chat::new("gemini", "m").unwrap();
        g.history = hist(&[(User, "hi")]);
        assert!(has_header(&g.request(false).unwrap().headers, "x-goog-api-key: g-env"));
        env_override("GOOGLE_API_KEY", Some("google-env"));
        assert!(has_header(&g.request(false).unwrap().headers, "x-goog-api-key: google-env"));
        assert!(g.set("key", "bad\r\nX-Evil: 1").is_err());

        let e = preset("nope").map(|p| p.name).unwrap_err();
        assert!(e.starts_with("unknown chat service \"nope\"; known: anthropic, openai, gemini"), "{e}");
        assert_eq!(preset("OpenAI").unwrap().api, Api::OpenAi);
        assert!(Chat::new("openai", "").err().unwrap().contains("model is required for openai"));
        let e = c.set("colour", "red").unwrap_err();
        assert!(e.contains("colour") && e.contains("max_tokens") && e.contains("temperature"), "{e}");
        assert!(c.set("temperature", "hot").is_err());
        assert!(c.set("max_tokens", "-1").is_err());
        c.set("timeout", "2.5").unwrap();
        assert_eq!(c.timeout_ms, 2500);
    }

    fn json_reply(body: String) -> (u16, String, Vec<Vec<u8>>, bool) {
        (200, "application/json".into(), vec![body.into_bytes()], false)
    }

    #[test]
    fn ask_round_trip_against_a_local_server() {
        for (svc, model, path, header) in [
            ("anthropic", "", "/messages", ("x-api-key", "k-1")),
            ("openai", "gpt-x", "/chat/completions", ("authorization", "Bearer k-1")),
            ("gemini", "gem-1", "/models/gem-1:generateContent", ("x-goog-api-key", "k-1")),
        ] {
            let mut c = chat(svc, model);
            let (base, seen) = start_scripted(vec![json_reply(testserver::reply_body(c.preset.api, "hello there"))]);
            c.set("base_url", &base).unwrap();
            let r = c.ask("hi").unwrap();
            assert_eq!(r.text, "hello there", "{svc}");
            assert_eq!((r.input_tokens, r.output_tokens), (5, 7), "{svc}");
            assert_eq!(c.history, hist(&[(User, "hi"), (Assistant, "hello there")]), "{svc}");
            assert_eq!(c.last.text, "hello there");
            let s = seen.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!((s.method.as_str(), s.path.as_str()), ("POST", path), "{svc}");
            assert_eq!(s.header(header.0), Some(header.1), "{svc}");
            if svc == "anthropic" {
                assert_eq!(s.header("anthropic-version"), Some("2026-10-21"));
            }
        }
    }

    #[test]
    fn failed_ask_leaves_history_unchanged() {
        let mut c = chat("openai", "gpt-x");
        c.history = hist(&[(User, "a"), (Assistant, "b")]);
        let (base, _seen) = start_scripted(vec![
            (500, "application/json".into(), vec![br#"{"error":{"message":"overloaded"}}"#.to_vec()], false),
            (429, "application/json\r\nRetry-After: 7".into(), vec![br#"{"error":{"message":"slow down"}}"#.to_vec()], false),
        ]);
        c.set("base_url", &base).unwrap();
        let e = c.ask("hi").unwrap_err();
        assert!(e.contains("500") && e.contains("overloaded"), "{e}");
        assert_eq!(c.history, hist(&[(User, "a"), (Assistant, "b")]));
        let e = c.ask("hi").unwrap_err();
        assert!(e.ends_with("slow down (retry after 7 s)"), "{e}");
        assert_eq!(c.history.len(), 2);
    }

    /// A question asked instead of a tool's result, which then does not get through:
    /// the call still waits, with the results given so far.
    #[test]
    fn failed_question_keeps_the_waiting_tool_calls() {
        let mut c = chat("openai", "gpt-x");
        let calls = ["weather", "clock"].map(|n| ToolCall { id: n.into(), name: n.into(), args: "{}".into(), raw: None });
        c.record(Reply { calls: calls.to_vec(), ..Reply::default() });
        c.tool_result("rain").unwrap();
        let before = c.history.clone();
        let fail = || (500, "application/json".to_string(), vec![br#"{"error":{"message":"overloaded"}}"#.to_vec()], false);
        let (base, _seen) = start_scripted(vec![fail(), fail()]);
        c.set("base_url", &base).unwrap();
        c.ask("never mind").unwrap_err();
        assert_eq!(c.history, before);
        assert_eq!(c.tool_waiting().map(|t| t.name.clone()), Some("clock".into()));
        // the same for an answer that streams
        let s = c.start("never mind").unwrap();
        while !s.shared.lock().finished {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(c.tool_waiting().map(|t| t.name.clone()), Some("clock".into()));
        assert_eq!(c.history, before);
        assert!(c.results.is_empty());
        c.tool_result("noon").unwrap();
        assert_eq!(c.answers, ["rain", "noon"]);
    }

    #[test]
    fn errors_never_contain_the_key() {
        let mut c = chat("anthropic", "");
        c.set("key", "sk-secret-123").unwrap();
        let (base, _seen) = start_scripted(vec![(401, "application/json".into(), vec![br#"{"error":{"message":"bad key sk-secret-123"}}"#.to_vec()], false)]);
        c.set("base_url", &base).unwrap();
        let e = c.ask("hi").unwrap_err();
        assert!(!e.contains("sk-secret-123") && e.contains("bad key ***"), "{e}");
    }

    #[test]
    fn a_long_error_page_shows_no_part_of_the_key() {
        let page = format!("{}sk-secret-123 is wrong", "x".repeat(190)).into_bytes();
        let answer = || (401, "text/html".to_string(), vec![page.clone()], false);
        let (base, _seen) = start_scripted(vec![answer(), answer()]);
        let mut c = chat("anthropic", "");
        c.set("key", "sk-secret-123").unwrap();
        c.set("base_url", &base).unwrap();
        let e = c.ask("hi").unwrap_err();
        assert!(e.contains("anthropic 401: xxx") && !e.contains("sk-"), "{e}");
        let s = c.start("hi").unwrap();
        while !s.shared.lock().finished {
            std::thread::sleep(Duration::from_millis(5));
        }
        let e = s.shared.lock().error.clone().unwrap();
        assert!(e.contains("anthropic 401: xxx") && !e.contains("sk-"), "{e}");
    }

    #[test]
    fn a_line_added_while_a_tool_waits_goes_after_its_result() {
        for svc in ["anthropic", "openai", "gemini"] {
            let mut c = chat(svc, "m");
            c.history.push((User, "weather?".into()));
            c.record(Reply { calls: vec![ToolCall { id: "1".into(), name: "weather".into(), args: "{}".into(), raw: None }], ..Reply::default() });
            c.add(User, "be brief");
            assert_eq!(c.history.iter().map(|(r, _)| *r).collect::<Vec<_>>(), [User, Assistant, Role::Tool, User], "{svc}");
            assert_eq!(c.results.last().unwrap().1[0].text, NO_RESULT, "{svc}");
            assert!(c.tool_waiting().is_none(), "{svc}");
        }
    }

    #[test]
    fn an_empty_answer_is_not_sent_to_anthropic() {
        let mut c = chat("anthropic", "");
        c.history = hist(&[(User, "a"), (Assistant, ""), (User, "b"), (Assistant, "c")]);
        let messages = body(&c.request(false).unwrap())["messages"].clone();
        assert_eq!(messages, json!([{"role": "user", "content": "a"}, {"role": "user", "content": "b"}, {"role": "assistant", "content": "c"}]));
    }

    fn closed_port() -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn refused_connection_names_the_service() {
        for (svc, model) in [("anthropic", ""), ("openai", "m"), ("gemini", "m")] {
            let mut c = chat(svc, model);
            c.set("base_url", &closed_port()).unwrap();
            let e = c.ask("hi").unwrap_err();
            assert!(e.starts_with(&format!("{svc}: ")), "{e}");
            assert!(c.history.is_empty());
            let s = c.start("hi").unwrap();
            while s.wait() {
                s.next();
            }
            assert!(s.error().unwrap().starts_with(&format!("{svc}: ")));
        }
    }

    const ANTHROPIC_SSE: &str = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[],\"model\":\"claude-opus-5-5\",\"stop_reason\":null,\"usage\":{\"input_tokens\":25,\"output_tokens\":1}}}\n\n\
event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
event: ping\ndata: {\"type\": \"ping\"}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\" สวัสดี\"}}\n\n\
event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n\
event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":15}}\n\n\
event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";

    #[test]
    fn sse_parser_handles_split_chunks() {
        let whole = SseParser::default().feed(ANTHROPIC_SSE.as_bytes());
        assert_eq!(whole.len(), 8);
        assert_eq!(whole[0].0, "message_start");
        let mut p = SseParser::default();
        let mut split = Vec::new();
        for c in ANTHROPIC_SSE.as_bytes().chunks(7) {
            split.extend(p.feed(c));
        }
        assert_eq!(split, whole);
        let mut p = SseParser::default();
        let by_byte: Vec<_> = ANTHROPIC_SSE.as_bytes().chunks(1).flat_map(|c| p.feed(c)).collect();
        assert_eq!(by_byte, whole);
        // a long line in many reads: what was searched is not searched again
        let mut p = SseParser::default();
        assert!(p.feed(b"data: ").is_empty());
        for _ in 0..100 {
            assert!(p.feed(&[b'x'; 1000]).is_empty());
        }
        assert_eq!(p.scanned, 100_006);
        assert_eq!(p.feed(b"\n\nda"), vec![("message".to_string(), "x".repeat(100_000))]);
        assert_eq!(p.scanned, 2);
        // CR LF line ends, data over several lines, comments, no event name
        let mut p = SseParser::default();
        let ev = p.feed(b": comment\r\ndata: a\r\ndata:b\r\n\r\ndata: [DONE]\r\n\r\ndata: partial");
        assert_eq!(ev, vec![("message".to_string(), "a\nb".to_string()), ("message".to_string(), "[DONE]".to_string())]);
        // what the events mean
        let steps: Vec<StreamStep> = whole.iter().flat_map(|(e, d)| stream_piece(Api::Anthropic, e, d).unwrap()).collect();
        assert_eq!(
            steps,
            vec![
                StreamStep::Usage { input: Some(25), output: Some(1) },
                StreamStep::Text("Hello".into()),
                StreamStep::Text(" สวัสดี".into()),
                StreamStep::Stop("end_turn".into()),
                StreamStep::Usage { input: None, output: Some(15) },
                StreamStep::Done,
            ]
        );
        assert!(stream_piece(Api::Anthropic, "error", r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#).unwrap_err().contains("Overloaded"));
        assert_eq!(stream_piece(Api::OpenAi, "message", "[DONE]").unwrap(), vec![StreamStep::Done]);
        assert_eq!(stream_piece(Api::OpenAi, "message", r#"{"choices":[{"index":0,"delta":{"role":"assistant","content":""}}]}"#).unwrap(), vec![]);
    }

    fn collect(s: &Stream) -> String {
        let mut out = String::new();
        loop {
            if let Some(p) = s.next() {
                out.push_str(&p);
            } else if s.done() {
                return out;
            } else {
                s.wait();
            }
        }
    }

    #[test]
    fn stream_each_api_against_a_local_server() {
        for (svc, model) in [("anthropic", ""), ("openai", "gpt-x"), ("gemini", "gem-1")] {
            let mut c = chat(svc, model);
            let base = testserver::start(c.preset.api, "one two three", Duration::from_millis(20), 4);
            c.set("base_url", &base).unwrap();
            let s = c.start("hi").unwrap();
            assert_eq!(collect(&s), "one two three", "{svc}");
            assert_eq!(s.error(), None, "{svc}");
            c.settle();
            assert_eq!(c.history, hist(&[(User, "hi"), (Assistant, "one two three")]), "{svc}");
            assert_eq!((c.last.input_tokens, c.last.output_tokens), (5, 7), "{svc}");
            // the next question carries the streamed answer
            assert_eq!(c.ask("again").unwrap().text, "one two three");
            assert_eq!(c.history.len(), 4);
        }
    }

    #[test]
    fn stream_cut_short_ends_with_an_error() {
        let first = b"event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hel\"}}\n\n".to_vec();
        let (base, _seen) = start_scripted(vec![(200, "text/event-stream".into(), vec![first, b"never sent".to_vec()], true)]);
        let mut c = chat("anthropic", "");
        c.set("base_url", &base).unwrap();
        let t = Instant::now();
        let s = c.start("hi").unwrap();
        let text = collect(&s);
        assert!(t.elapsed() < Duration::from_secs(5));
        assert_eq!(text, "Hel");
        assert!(s.error().unwrap().contains("ended before"), "{:?}", s.error());
        c.settle();
        assert!(c.history.is_empty());
    }
}
