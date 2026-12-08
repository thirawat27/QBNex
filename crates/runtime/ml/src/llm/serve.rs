//! A local model served with OpenAI's chat API, so other programs (and other
//! QBNex programs with `bot.Use "llamacpp"` and `bot.Server`) can use it.
//!
//! Everything runs in the program's own thread, where the model's graph
//! lives: [`Server::step`] waits a moment for one connection and answers it
//! before it returns, so the program can watch the keyboard in between.
//! Clients that come while a request is answered wait in the listen queue.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::bot::{LocalBot, Part, Served};
use crate::autograd::Graph;

/// The largest request body taken (a long conversation fits easily).
const MAX_BODY: usize = 32 << 20;
/// The largest header block taken.
const MAX_HEAD: usize = 64 << 10;

pub struct Server {
    listener: TcpListener,
    key: String,
    model: String,
    count: u64,
}

/// One HTTP request: method, path (without the query), headers in lower case, body.
struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

impl Server {
    /// Listens on `listen` ("" = 127.0.0.1, this computer only) at `port`
    /// (0 = any free port). With a `key`, requests need `Authorization: Bearer key`.
    pub fn open(port: u16, listen: &str, key: &str, model: &str) -> Result<Server, String> {
        let host = match listen.trim() {
            "" => "127.0.0.1",
            h => h,
        };
        let listener = TcpListener::bind((host, port)).map_err(|e| format!("cannot serve at {host}:{port}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| format!("cannot serve at {host}:{port}: {e}"))?;
        let model = match model.trim() {
            "" => "local",
            m => m,
        };
        Ok(Server { listener, key: key.to_string(), model: model.to_string(), count: 0 })
    }

    /// Where the server listens, as host:port.
    pub fn address(&self) -> String {
        self.listener.local_addr().map(|a| a.to_string()).unwrap_or_default()
    }

    /// Waits up to `wait` for a connection and answers its request. Returns a
    /// line about it for the log, or "" when nobody came.
    pub fn step(&mut self, bot: &mut LocalBot, g: &mut Graph, wait: Duration) -> String {
        let until = Instant::now() + wait;
        let (stream, peer) = loop {
            match self.listener.accept() {
                Ok(c) => break c,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => return String::new(),
            }
        };
        let started = Instant::now();
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let mut out = match stream.try_clone() {
            Ok(s) => s,
            Err(e) => return format!("{peer} connection failed: {e}"),
        };
        let req = match read_request(&mut BufReader::new(stream)) {
            Ok(r) => r,
            Err(e) => {
                let _ = respond(&mut out, 400, &error_body(&e, "invalid_request_error"));
                return format!("{peer} 400 {e}");
            }
        };
        let (status, note) = self.answer(&req, &mut out, bot, g);
        format!("{peer} {} {} {status}{note} {} ms", req.method, req.path, started.elapsed().as_millis())
    }

    /// Answers a request; the status sent and a note for the log.
    fn answer(&mut self, req: &Request, out: &mut TcpStream, bot: &mut LocalBot, g: &mut Graph) -> (u16, String) {
        if !self.key.is_empty() && req.header("authorization") != Some(format!("Bearer {}", self.key).as_str()) {
            let _ = respond(out, 401, &json!({"error": {"message": "this server needs its key: send the header Authorization: Bearer <key>", "type": "invalid_request_error", "code": "invalid_api_key"}}));
            return (401, String::new());
        }
        match (req.method.as_str(), req.path.trim_end_matches('/')) {
            ("GET", "/v1/models") => {
                let _ = respond(out, 200, &json!({"object": "list", "data": [{"id": self.model, "object": "model", "created": 0, "owned_by": "qbnex"}]}));
                (200, String::new())
            }
            ("POST", "/v1/chat/completions") => self.chat(req, out, bot, g),
            (_, "/v1/models" | "/v1/chat/completions") => {
                let _ = respond(out, 405, &error_body(&format!("{} is not allowed here", req.method), "invalid_request_error"));
                (405, String::new())
            }
            _ => {
                let _ = respond(out, 404, &error_body("this server answers GET /v1/models and POST /v1/chat/completions", "invalid_request_error"));
                (404, String::new())
            }
        }
    }

    fn chat(&mut self, req: &Request, out: &mut TcpStream, bot: &mut LocalBot, g: &mut Graph) -> (u16, String) {
        let body: Value = match serde_json::from_slice(&req.body) {
            Ok(v @ Value::Object(_)) => v,
            Ok(_) => return fail(out, "the body must be a JSON object"),
            Err(e) => return fail(out, &format!("the body is not JSON: {e}")),
        };
        self.count += 1;
        let id = format!("chatcmpl-qbnex-{}", self.count);
        let created = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if body["stream"].as_bool() != Some(true) {
            return match bot.serve(g, &body, &mut |_| true) {
                Ok(s) => {
                    let mut message = json!({"role": "assistant", "content": s.text});
                    if !s.reasoning.is_empty() {
                        // where llama.cpp and DeepSeek's API put it
                        message["reasoning_content"] = json!(s.reasoning);
                    }
                    if !s.calls.is_empty() {
                        message["tool_calls"] = tool_calls(&s, false);
                    }
                    let reply = json!({
                        "id": id, "object": "chat.completion", "created": created, "model": self.model,
                        "choices": [{"index": 0, "message": message, "finish_reason": s.finish}],
                        "usage": usage(&s),
                    });
                    let _ = respond(out, 200, &reply);
                    (200, format!(" {} tokens", s.tokens_out))
                }
                Err(e) => fail(out, &e),
            };
        }
        // streamed: the headers go out with the first text, so an early error is still a 400
        let chunk = |delta: Value, finish: Value| json!({"id": id, "object": "chat.completion.chunk", "created": created, "model": self.model, "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
        let started = std::cell::Cell::new(false);
        let mut gone = false;
        let start = |out: &mut TcpStream| -> bool {
            if !started.replace(true) {
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
                return out.write_all(head.as_bytes()).is_ok() && send_event(out, &chunk(json!({"role": "assistant", "content": ""}), Value::Null));
            }
            true
        };
        let r = {
            let mut emit = |part: Part| {
                let delta = match part {
                    Part::Reasoning(t) => json!({"reasoning_content": t}),
                    Part::Text(t) => json!({"content": t}),
                };
                let ok = start(out) && send_event(out, &chunk(delta, Value::Null));
                gone |= !ok;
                ok
            };
            bot.serve(g, &body, &mut emit)
        };
        match r {
            Err(e) if !started.get() => fail(out, &e),
            Err(e) => {
                send_event(out, &error_body(&e, "server_error"));
                (200, format!(" stopped: {e}"))
            }
            Ok(s) => {
                if gone {
                    return (200, " client left".into());
                }
                let mut ok = start(out);
                if ok && !s.calls.is_empty() {
                    ok = send_event(out, &chunk(json!({"tool_calls": tool_calls(&s, true)}), Value::Null));
                }
                if ok {
                    ok = send_event(out, &chunk(json!({}), json!(s.finish)));
                }
                if ok && body["stream_options"]["include_usage"].as_bool() == Some(true) {
                    let mut u = chunk(json!({}), Value::Null);
                    u["choices"] = json!([]);
                    u["usage"] = usage(&s);
                    ok = send_event(out, &u);
                }
                if ok {
                    let _ = out.write_all(b"data: [DONE]\n\n");
                    let _ = out.flush();
                }
                (200, format!(" {} tokens", s.tokens_out))
            }
        }
    }
}

/// A 400 with an OpenAI-style error.
fn fail(out: &mut TcpStream, message: &str) -> (u16, String) {
    let _ = respond(out, 400, &error_body(message, "invalid_request_error"));
    (400, format!(" {message}"))
}

fn error_body(message: &str, kind: &str) -> Value {
    json!({"error": {"message": message, "type": kind}})
}

fn usage(s: &Served) -> Value {
    json!({"prompt_tokens": s.tokens_in, "completion_tokens": s.tokens_out, "total_tokens": s.tokens_in + s.tokens_out})
}

/// The calls of an answer as OpenAI writes them (`index` in a stream's delta).
fn tool_calls(s: &Served, indexed: bool) -> Value {
    s.calls
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut v = json!({"id": format!("call_{}", i + 1), "type": "function", "function": {"name": c.name, "arguments": c.args}});
            if indexed {
                v["index"] = json!(i);
            }
            v
        })
        .collect()
}

fn send_event(out: &mut TcpStream, v: &Value) -> bool {
    out.write_all(format!("data: {v}\n\n").as_bytes()).and_then(|_| out.flush()).is_ok()
}

fn respond(out: &mut TcpStream, status: u16, body: &Value) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let body = body.to_string();
    write!(out, "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    out.flush()
}

fn read_request(r: &mut impl BufRead) -> Result<Request, String> {
    let mut head = 0usize;
    let mut line = String::new();
    let mut next_line = |r: &mut dyn BufRead, line: &mut String| -> Result<(), String> {
        line.clear();
        let n = r.read_line(line).map_err(|e| format!("the request could not be read: {e}"))?;
        head += n;
        if n == 0 {
            return Err("the connection closed before the request ended".into());
        }
        if head > MAX_HEAD {
            return Err("the request's headers are too long".into());
        }
        Ok(())
    };
    next_line(r, &mut line)?;
    let mut parts = line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else { return Err("the request line is not HTTP".into()) };
    let method = method.to_ascii_uppercase();
    let path = target.split('?').next().unwrap_or_default().to_string();
    let mut headers = Vec::new();
    loop {
        next_line(r, &mut line)?;
        let l = line.trim_end_matches(['\r', '\n']);
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let req = Request { method, path, headers, body: Vec::new() };
    if req.header("transfer-encoding").is_some_and(|t| t.to_ascii_lowercase().contains("chunked")) {
        return Err("send the body with a Content-Length header".into());
    }
    let len = match req.header("content-length") {
        Some(n) => n.parse::<usize>().map_err(|_| "Content-Length is not a number".to_string())?,
        None => 0,
    };
    if len > MAX_BODY {
        return Err(format!("the body is larger than {} MB", MAX_BODY >> 20));
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).map_err(|e| format!("the body could not be read: {e}"))?;
    Ok(Request { body, ..req })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::bot::tests::{bot, thinking_bot};
    use std::io::Read;
    use std::sync::mpsc;

    /// Sends one raw request from another thread while the server answers in this one.
    fn exchange(server: &mut Server, b: &mut LocalBot, g: &mut Graph, head: &str, body: &str) -> String {
        let addr = server.address();
        let req = format!("{head}\r\nHost: {addr}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        let (tx, rx) = mpsc::channel();
        let t = std::thread::spawn(move || {
            let mut s = TcpStream::connect(addr).unwrap();
            s.write_all(req.as_bytes()).unwrap();
            let mut got = String::new();
            s.read_to_string(&mut got).unwrap();
            tx.send(got).unwrap();
        });
        let mut log = String::new();
        for _ in 0..100 {
            log = server.step(b, g, Duration::from_millis(100));
            if !log.is_empty() {
                break;
            }
        }
        assert!(!log.is_empty(), "no request came");
        t.join().unwrap();
        rx.recv().unwrap()
    }

    fn body_of(reply: &str) -> &str {
        reply.split_once("\r\n\r\n").map(|x| x.1).unwrap_or_default()
    }

    #[test]
    fn served_model_answers_openai_requests() {
        let mut g = Graph::new();
        let mut want_bot = bot(&mut g);
        want_bot.set("max_tokens", "6").unwrap();
        let want = want_bot.ask(&mut g, "hi").unwrap();
        let mut b = bot(&mut g);
        b.system("kept");
        let before = b.history();
        let mut server = Server::open(0, "", "", "tiny").unwrap();
        assert!(server.address().starts_with("127.0.0.1:"));

        let models = exchange(&mut server, &mut b, &mut g, "GET /v1/models HTTP/1.1", "");
        assert!(models.starts_with("HTTP/1.1 200"), "{models}");
        let v: Value = serde_json::from_str(body_of(&models)).unwrap();
        assert_eq!(v["data"][0]["id"], "tiny");

        let ask = r#"{"model":"tiny","messages":[{"role":"user","content":"hi"}],"temperature":0,"max_tokens":6}"#;
        let r = exchange(&mut server, &mut b, &mut g, "POST /v1/chat/completions HTTP/1.1", ask);
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        let v: Value = serde_json::from_str(body_of(&r)).unwrap();
        assert_eq!(v["choices"][0]["message"]["content"], want.as_str());
        assert_eq!(v["object"], "chat.completion");
        assert!(v["usage"]["completion_tokens"].as_u64().unwrap() > 0);

        let streamed = ask.replace("\"max_tokens\":6", "\"max_completion_tokens\":6,\"stream\":true,\"stream_options\":{\"include_usage\":true}");
        let r = exchange(&mut server, &mut b, &mut g, "POST /v1/chat/completions HTTP/1.1", &streamed);
        assert!(r.contains("text/event-stream"), "{r}");
        let mut text = String::new();
        let mut finish = Value::Null;
        let mut saw_usage = false;
        for data in body_of(&r).lines().filter_map(|l| l.strip_prefix("data: ")) {
            if data == "[DONE]" {
                continue;
            }
            let c: Value = serde_json::from_str(data).unwrap();
            saw_usage |= c["usage"].is_object();
            if let Some(ch) = c["choices"].get(0) {
                text.push_str(ch["delta"]["content"].as_str().unwrap_or_default());
                if !ch["finish_reason"].is_null() {
                    finish = ch["finish_reason"].clone();
                }
            }
        }
        assert!(body_of(&r).ends_with("data: [DONE]\n\n"));
        assert_eq!(text, want);
        assert!(finish == "stop" || finish == "length", "{finish}");
        assert!(saw_usage);

        // the bot's own conversation and settings are untouched
        assert_eq!(b.history(), before);
        let bad = exchange(&mut server, &mut b, &mut g, "POST /v1/chat/completions HTTP/1.1", r#"{"messages":[]}"#);
        assert!(bad.starts_with("HTTP/1.1 400") && bad.contains("messages"), "{bad}");
        let missing = exchange(&mut server, &mut b, &mut g, "GET /nothing HTTP/1.1", "");
        assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");
    }

    #[test]
    fn served_reasoning_goes_apart_from_the_answer() {
        // what Qwen 3 and DeepSeek-R1 write in <think> tags is sent as
        // reasoning_content, as llama.cpp does, and never in content
        let mut g = Graph::new();
        let mut b = thinking_bot(&mut g);
        let mut server = Server::open(0, "", "", "").unwrap();
        let ask = r#"{"messages":[{"role":"user","content":"a"}],"temperature":0,"max_tokens":40}"#;
        let r = exchange(&mut server, &mut b, &mut g, "POST /v1/chat/completions HTTP/1.1", ask);
        let v: Value = serde_json::from_str(body_of(&r)).unwrap();
        let m = &v["choices"][0]["message"];
        assert_eq!(m["content"], "ok", "{r}");
        assert_eq!(m["reasoning_content"], "hm", "{r}");

        let streamed = ask.replace("\"max_tokens\":40", "\"max_tokens\":40,\"stream\":true");
        let r = exchange(&mut server, &mut b, &mut g, "POST /v1/chat/completions HTTP/1.1", &streamed);
        let (mut text, mut thought) = (String::new(), String::new());
        for data in body_of(&r).lines().filter_map(|l| l.strip_prefix("data: ")).filter(|d| *d != "[DONE]") {
            let c: Value = serde_json::from_str(data).unwrap();
            let d = &c["choices"][0]["delta"];
            text.push_str(d["content"].as_str().unwrap_or_default());
            thought.push_str(d["reasoning_content"].as_str().unwrap_or_default());
        }
        assert_eq!(text, "ok", "{r}");
        assert_eq!(thought, "hm", "{r}");
    }

    #[test]
    fn serve_refuses_without_the_key_when_set() {
        let mut g = Graph::new();
        let mut b = bot(&mut g);
        let mut server = Server::open(0, "127.0.0.1", "s3cret", "").unwrap();
        let r = exchange(&mut server, &mut b, &mut g, "GET /v1/models HTTP/1.1", "");
        assert!(r.starts_with("HTTP/1.1 401") && r.contains("invalid_api_key"), "{r}");
        let r = exchange(&mut server, &mut b, &mut g, "GET /v1/models HTTP/1.1\r\nAuthorization: Bearer wrong", "");
        assert!(r.starts_with("HTTP/1.1 401"), "{r}");
        let r = exchange(&mut server, &mut b, &mut g, "GET /v1/models HTTP/1.1\r\nAuthorization: Bearer s3cret", "");
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("\"local\""), "{r}");
        assert_eq!(server.step(&mut b, &mut g, Duration::from_millis(10)), "");
    }
}
