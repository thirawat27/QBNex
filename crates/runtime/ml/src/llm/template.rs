//! Chat templates: the Jinja programs Hugging Face models ship in
//! `tokenizer_config.json` (and GGUF files carry) that turn a list of
//! `{role, content}` messages into the exact prompt text the model was trained on.
//!
//! Rendering follows `transformers`' `apply_chat_template`: blocks trim the
//! newline after them and strip the indentation before them, `{% break %}` and
//! `{% continue %}` work, Python string and dict methods are available, and the
//! template can call `raise_exception(msg)` and `strftime_now(fmt)`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use minijinja::syntax::SyntaxConfig;
use minijinja::value::{Kwargs, Serde};
use minijinja::{Environment, Error, ErrorKind, Value};
use serde_json::Map;

use crate::{MlError, Result};

/// How many distinct templates one thread keeps compiled. A program normally
/// talks to one or two models; past this the cache starts over.
const CACHE_LIMIT: usize = 8;

/// Compiled templates of this thread, keyed by their source text.
struct Cache {
    env: Environment<'static>,
    /// template text -> the short name it is stored under (error messages show the name)
    names: HashMap<String, String>,
}

impl Cache {
    fn new() -> Cache {
        let mut env = Environment::new();
        // the whitespace rules transformers sets on its Jinja environment
        let syntax = SyntaxConfig::builder().trim_blocks(true).lstrip_blocks(true).build();
        env.set_syntax(syntax.expect("default delimiters are valid"));
        env.set_unknown_method_callback(minijinja_contrib::pycompat::unknown_method_callback);
        env.add_function("raise_exception", raise_exception);
        env.add_function("strftime_now", strftime_now);
        env.add_filter("tojson", tojson);
        Cache { env, names: HashMap::new() }
    }

    /// The name `template` is compiled under, compiling it on first use.
    fn name_of(&mut self, template: &str) -> std::result::Result<String, Error> {
        if let Some(name) = self.names.get(template) {
            return Ok(name.clone());
        }
        if self.names.len() >= CACHE_LIMIT {
            self.env.clear_templates();
            self.names.clear();
        }
        let name = format!("chat_template_{}", self.names.len());
        self.env.add_template_owned(name.clone(), template.to_string())?;
        self.names.insert(template.to_string(), name.clone());
        Ok(name)
    }
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::new());
}

/// Renders a chat template the way `transformers`' `apply_chat_template(tokenize=False)`
/// does. The template sees `messages`, `bos_token`, `eos_token`,
/// `add_generation_prompt` and every entry of `extra` (such as `date_string` or `tools`).
/// A template is compiled once per thread and reused for every later render.
/// Errors, including the template's own `raise_exception`, start with `"chat template: "`.
pub fn render_chat(
    template: &str,
    messages: &serde_json::Value,
    bos: &str,
    eos: &str,
    add_generation_prompt: bool,
    extra: &Map<String, serde_json::Value>,
) -> Result<String> {
    let mut ctx: BTreeMap<String, Value> = extra.iter().map(|(k, v)| (k.clone(), Value::from(Serde(v)))).collect();
    ctx.insert("messages".into(), Value::from(Serde(messages)));
    ctx.insert("bos_token".into(), Value::from(bos));
    ctx.insert("eos_token".into(), Value::from(eos));
    ctx.insert("add_generation_prompt".into(), Value::from(add_generation_prompt));
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let name = cache.name_of(template).map_err(template_error)?;
        let tmpl = cache.env.get_template(&name).map_err(template_error)?;
        tmpl.render(Value::from(ctx)).map_err(template_error)
    })
}

/// A plain prompt for a model without a chat template: the system text, a blank
/// line, then one `User: ...` / `Assistant: ...` line per turn, ending with
/// `Assistant:` for the model to continue.
pub fn fallback_prompt(messages: &serde_json::Value) -> String {
    let mut system = String::new();
    let mut turns = String::new();
    for m in messages.as_array().map(Vec::as_slice).unwrap_or_default() {
        let text = content_text(&m["content"]);
        match m["role"].as_str().unwrap_or_default() {
            "system" => {
                if !system.is_empty() {
                    system.push_str("\n\n");
                }
                system.push_str(&text);
            }
            "user" => turns.push_str(&format!("User: {text}\n")),
            "assistant" => turns.push_str(&format!("Assistant: {text}\n")),
            _ => {}
        }
    }
    if !system.is_empty() {
        system.push_str("\n\n");
    }
    system + &turns + "Assistant:"
}

/// The text of a message's content: a string, or the text parts of a list of
/// `{type: "text", text}` parts.
fn content_text(content: &serde_json::Value) -> String {
    match content {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect(),
        _ => String::new(),
    }
}

fn template_error(e: Error) -> MlError {
    let what = match (e.kind(), e.detail()) {
        // raise_exception: the template's own words
        (ErrorKind::InvalidOperation, Some(d)) => d.to_string(),
        (kind, Some(d)) => format!("{kind}: {d}"),
        (kind, None) => kind.to_string(),
    };
    match e.line() {
        Some(line) => MlError(format!("chat template: {what} (line {line})")),
        None => MlError(format!("chat template: {what}")),
    }
}

fn raise_exception(msg: String) -> std::result::Result<Value, Error> {
    Err(Error::new(ErrorKind::InvalidOperation, msg))
}

/// `tojson` as transformers defines it: Python's `json.dumps` with
/// `ensure_ascii=False` and its separators (`", "` and `": "`, or `","` with `indent`).
fn tojson(value: Value, kwargs: Kwargs) -> std::result::Result<Value, Error> {
    let indent: Option<usize> = kwargs.get("indent")?;
    let ensure_ascii: Option<bool> = kwargs.get("ensure_ascii")?;
    // keys always come out sorted (serde_json's map order), so sort_keys changes nothing
    let _sort_keys: Option<bool> = kwargs.get("sort_keys")?;
    kwargs.assert_all_used()?;
    let json = serde_json::to_value(&value)
        .map_err(|e| Error::new(ErrorKind::BadSerialization, format!("tojson: {e}")))?;
    let mut out = String::new();
    write_json(&mut out, &json, indent, ensure_ascii.unwrap_or(false), 0);
    Ok(Value::from_safe_string(out))
}

fn write_json(out: &mut String, v: &serde_json::Value, indent: Option<usize>, ascii: bool, depth: usize) {
    use serde_json::Value as J;
    let newline = |out: &mut String, depth: usize| {
        if let Some(n) = indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', n * depth));
        }
    };
    let sep = if indent.is_some() { "," } else { ", " };
    match v {
        J::Array(items) if !items.is_empty() => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(sep);
                }
                newline(out, depth + 1);
                write_json(out, item, indent, ascii, depth + 1);
            }
            newline(out, depth);
            out.push(']');
        }
        J::Object(map) if !map.is_empty() => {
            out.push('{');
            for (i, (k, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(sep);
                }
                newline(out, depth + 1);
                write_json_str(out, k, ascii);
                out.push_str(": ");
                write_json(out, item, indent, ascii, depth + 1);
            }
            newline(out, depth);
            out.push('}');
        }
        J::String(s) => write_json_str(out, s, ascii),
        J::Null => out.push_str("null"),
        // numbers, booleans and empty containers print the same as in Python
        other => out.push_str(&other.to_string()),
    }
}

fn write_json_str(out: &mut String, s: &str, ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\0'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ascii && !c.is_ascii() => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Seconds since 1970 now (UTC). The browser build has no clock in std, so it
/// reports the epoch rather than failing the whole template.
fn unix_now() -> i64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
    #[cfg(target_arch = "wasm32")]
    {
        0
    }
}

fn strftime_now(fmt: String) -> String {
    strftime(unix_now(), &fmt)
}

/// Python's `strftime` for a UTC time, with the codes chat templates use.
fn strftime(secs: i64, fmt: &str) -> String {
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
        "December",
    ];
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let (hour, min, sec) = (tod / 3600, tod % 3600 / 60, tod % 60);
    let weekday = (days + 3).rem_euclid(7) as usize; // 1970-01-01 was a Thursday
    let yday = days - days_from_civil(y, 1, 1) + 1;
    let month = MONTHS[(m - 1) as usize];
    let mut out = String::with_capacity(fmt.len() + 16);
    let mut chars = fmt.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('d') => out.push_str(&format!("{d:02}")),
            Some('e') => out.push_str(&format!("{d:2}")),
            Some('m') => out.push_str(&format!("{m:02}")),
            Some('Y') => out.push_str(&y.to_string()),
            Some('y') => out.push_str(&format!("{:02}", y.rem_euclid(100))),
            Some('b' | 'h') => out.push_str(&month[..3]),
            Some('B') => out.push_str(month),
            Some('a') => out.push_str(&DAYS[weekday][..3]),
            Some('A') => out.push_str(DAYS[weekday]),
            Some('j') => out.push_str(&format!("{yday:03}")),
            Some('H') => out.push_str(&format!("{hour:02}")),
            Some('I') => out.push_str(&format!("{:02}", (hour + 11) % 12 + 1)),
            Some('p') => out.push_str(if hour < 12 { "AM" } else { "PM" }),
            Some('M') => out.push_str(&format!("{min:02}")),
            Some('S') => out.push_str(&format!("{sec:02}")),
            Some('Z') => out.push_str("UTC"),
            Some('z') => out.push_str("+0000"),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// Year, month, day of a day count since 1970-01-01 (proleptic Gregorian).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Day count since 1970-01-01 of a date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;
    use std::time::Instant;

    fn fixture(name: &str) -> serde_json::Value {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm/templates").join(format!("{name}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
    }

    fn no_extra() -> Map<String, serde_json::Value> {
        Map::new()
    }

    #[test]
    fn templates_match_transformers() {
        for name in ["qwen25", "llama31", "mistral_v03", "gemma", "phi3"] {
            let f = fixture(name);
            let template = f["template"].as_str().unwrap();
            let bos = f["bos_token"].as_str().unwrap_or("");
            let eos = f["eos_token"].as_str().unwrap();
            let extra = f["extra"].as_object().cloned().unwrap_or_default();
            for (i, case) in f["cases"].as_array().unwrap().iter().enumerate() {
                let prompt = case["add_generation_prompt"].as_bool().unwrap();
                let got = render_chat(template, &case["messages"], bos, eos, prompt, &extra);
                match case["want"].as_str() {
                    Some(want) => assert_eq!(got.as_deref(), Ok(want), "{name} case {i}"),
                    None => {
                        let err = got.expect_err(&format!("{name} case {i} should fail")).0;
                        let want = case["error"].as_str().unwrap();
                        assert!(err.starts_with("chat template: ") && err.contains(want), "{name} case {i}: {err}");
                    }
                }
            }
        }
    }

    #[test]
    fn template_errors_are_reported() {
        let msgs = json!([{"role": "user", "content": "hi"}]);
        let err = render_chat("{{ raise_exception('no system') }}", &msgs, "", "", false, &no_extra()).unwrap_err();
        assert!(err.0.starts_with("chat template: ") && err.0.contains("no system"), "{err}");
        let err = render_chat("{% for %}", &msgs, "", "", false, &no_extra()).unwrap_err();
        assert!(err.0.starts_with("chat template: "), "{err}");
        // an unknown method is an error, not silent empty output
        let err = render_chat("{{ messages.nope() }}", &msgs, "", "", false, &no_extra()).unwrap_err();
        assert!(err.0.starts_with("chat template: "), "{err}");
    }

    #[test]
    fn fallback_prompt_format() {
        let sys = json!([{"role": "system", "content": "Be brief."}, {"role": "user", "content": "hi"}]);
        assert_eq!(fallback_prompt(&sys), "Be brief.\n\nUser: hi\nAssistant:");
        assert_eq!(fallback_prompt(&json!([{"role": "user", "content": "hi"}])), "User: hi\nAssistant:");
        let turns = json!([
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": "b"},
            {"role": "user", "content": [{"type": "text", "text": "c"}]}
        ]);
        assert_eq!(fallback_prompt(&turns), "User: a\nAssistant: b\nUser: c\nAssistant:");
        assert_eq!(fallback_prompt(&json!([])), "Assistant:");
    }

    #[test]
    fn template_helpers() {
        let msgs = json!([{"role": "user", "content": "  hi  "}]);
        let mut extra = no_extra();
        extra.insert("tools".into(), json!([{"name": "f", "arguments": {"b": 1, "a": "é\n"}}]));
        let out = render_chat(
            "{{ messages[0].content.strip() }}|{{ tools | tojson }}|{% for x in [1,2,3] %}{% if x == 2 %}{% break %}{% endif %}{{ x }}{% endfor %}",
            &msgs,
            "",
            "",
            false,
            &extra,
        )
        .unwrap();
        assert_eq!(out, "hi|[{\"arguments\": {\"a\": \"é\\n\", \"b\": 1}, \"name\": \"f\"}]|1");
        let year = render_chat("{{ strftime_now('%Y') }}", &msgs, "", "", false, &no_extra()).unwrap();
        assert!(year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()), "{year}");
        // 2024-07-26 13:05:09 UTC, a Friday
        assert_eq!(strftime(1_721_999_109, "%d %b %Y %A %H:%M:%S %j %%"), "26 Jul 2024 Friday 13:05:09 208 %");
        assert_eq!(strftime(0, "%Y-%m-%d %a"), "1970-01-01 Thu");
    }

    #[test]
    fn template_render_timing() {
        let f = fixture("llama31");
        let template = f["template"].as_str().unwrap().to_string() + " ";
        let msgs = &f["cases"][5]["messages"];
        let extra = f["extra"].as_object().cloned().unwrap();
        let t = Instant::now();
        let first = render_chat(&template, msgs, "<|begin_of_text|>", "<|eot_id|>", true, &extra).unwrap();
        let first_time = t.elapsed();
        let n = 200;
        let t = Instant::now();
        for _ in 0..n {
            let again = render_chat(&template, msgs, "<|begin_of_text|>", "<|eot_id|>", true, &extra).unwrap();
            assert_eq!(again, first);
        }
        let cached = t.elapsed() / n;
        println!("chat template render: first {first_time:?}, cached {cached:?}");
        assert!(cached < first_time, "a cached render should skip compiling");
    }
}
