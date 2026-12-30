//! The page: `template.html` with its placeholders filled in, and the one-file form.

use crate::b64;

/// In every one-file page (written by `shim`): tells a page of this tool from another.
pub const PAGE_MARK: &str = "window.QBNEX_INLINE = ";

pub fn escape_html(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// Fills `{{TITLE}}` (escaped) and `{{BUNDLE}}` (the URL of the bundle) in.
pub fn render_template(template: &str, title: &str, bundle_url: &str) -> String {
    template.replace("{{TITLE}}", &escape_html(title)).replace("{{BUNDLE}}", bundle_url)
}

/// The bundle as a `data:` URL, for a page that has no other file next to it.
pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", b64::encode(bytes))
}

/// Text that is safe inside an inline `<script>`.
fn script_safe(js: &str) -> String {
    js.replace("</script", "<\\/script").replace("<!--", "<\\!--")
}

/// A JS string literal for `s`, safe inside an inline `<script>`.
fn js_string(s: &str) -> String {
    let lit = serde_json::to_string(s).expect("a string is JSON");
    // U+2028/2029 are legal in JSON strings and since ES2019 in JS, but be plain
    lit.replace("</", "<\\/").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

/// Replaces the quoted specifiers `./qbnex.js` and `qbnex.js` in module source.
fn rewrite_qbnex_import(src: &str, replacement: &str) -> String {
    let mut out = src.to_string();
    for q in ['"', '\'', '`'] {
        for name in ["./qbnex.js", "qbnex.js"] {
            out = out.replace(&format!("{q}{name}{q}"), &format!("{q}{replacement}{q}"));
        }
    }
    out
}

/// worker.js and the module it imports as one classic script. A page opened from a file
/// has no origin, and Chrome gives such a page neither module workers nor modules from
/// blob URLs in a worker.
fn classic_worker(worker_js: &str, qbnex_js: &str) -> String {
    let mut names = String::new();
    let mut worker = String::with_capacity(worker_js.len());
    for line in worker_js.lines() {
        match line.strip_prefix("import ").and_then(|l| l.split_once(" from ")) {
            Some((n, _)) => names = n.to_string(), // `{ A, B }`, also what the module returns
            None => {
                worker.push_str(line);
                worker.push('\n');
            }
        }
    }
    let mut module = String::with_capacity(qbnex_js.len());
    for line in qbnex_js.lines().filter(|l| !l.starts_with("export default ")) {
        module.push_str(line.strip_prefix("export ").unwrap_or(line));
        module.push('\n');
    }
    format!("const {names} = (() => {{\n{module}return {names};\n}})();\n{worker}")
}

/// The files that go inline into a one-file page.
pub struct Inline<'a> {
    pub wasm: &'a [u8],
    pub qbnex_js: &'a str,
    pub worker_js: &'a str,
    pub player_js: &'a str,
}

/// A `<script ...>...</script>` in the page.
struct Script {
    start: usize,
    end: usize,
    src: Option<String>,
}

fn find_scripts(html: &str) -> Vec<Script> {
    let lower = html.to_ascii_lowercase();
    let mut v = Vec::new();
    let mut at = 0;
    while let Some(p) = lower[at..].find("<script") {
        let start = at + p;
        let after = start + "<script".len();
        // "<script" must end the tag name
        if !lower[after..].starts_with(|c: char| c.is_whitespace() || c == '>') {
            at = after;
            continue;
        }
        let Some(gt) = lower[after..].find('>') else { break };
        let tag_end = after + gt + 1;
        let end = match lower[tag_end..].find("</script") {
            Some(c) => match lower[tag_end + c..].find('>') {
                Some(g) => tag_end + c + g + 1,
                None => lower.len(),
            },
            None => lower.len(),
        };
        v.push(Script { start, end, src: attr(&html[after..tag_end - 1], "src") });
        at = end;
    }
    v
}

/// Value of attribute `name` in the text of a start tag.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(p) = lower[from..].find(name) {
        let at = from + p;
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = tag[at + name.len()..].trim_start();
        if before_ok && rest.starts_with('=') {
            let v = rest[1..].trim_start();
            let (value, _) = match v.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let inner = &v[1..];
                    let e = inner.find(q).unwrap_or(inner.len());
                    (&inner[..e], ())
                }
                _ => {
                    let e = v.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(v.len());
                    (&v[..e], ())
                }
            };
            return Some(value.to_string());
        }
        from = at + name.len();
    }
    None
}

fn file_name_of(url: &str) -> &str {
    let u = url.split(['?', '#']).next().unwrap_or(url);
    u.rsplit('/').next().unwrap_or(u)
}

/// The script that makes the page find its files inside itself: `fetch` of the wasm and
/// `new Worker('worker.js')` are answered from the data the page holds. The worker is made
/// from a Blob URL, since a page opened from a file or a data URL cannot load a worker file.
fn shim(i: &Inline) -> String {
    let worker = classic_worker(i.worker_js, i.qbnex_js);
    format!(
        "<script>\n(function () {{\n\
  var wasmB64 = {wasm};\n\
  var bin = atob(wasmB64), n = bin.length, bytes = new Uint8Array(n);\n\
  for (var k = 0; k < n; k++) bytes[k] = bin.charCodeAt(k);\n\
  var wasmUrl = URL.createObjectURL(new Blob([bytes], {{ type: 'application/wasm' }}));\n\
  var workerSrc = {worker};\n\
  var prelude = '\"use strict\"; const __nativeFetch = self.fetch.bind(self); self.fetch = function (u, o) {{ return __nativeFetch(/qb_web\\\\.wasm([?#]|$)/.test(String(u)) ? ' + JSON.stringify(wasmUrl) + ' : u, o); }};\\n';\n\
  var workerUrl = URL.createObjectURL(new Blob([prelude + workerSrc], {{ type: 'text/javascript' }}));\n\
  var nativeFetch = window.fetch.bind(window);\n\
  window.fetch = function (u, o) {{\n\
    var s = (u && u.url) || String(u);\n\
    return nativeFetch(/qb_web\\.wasm([?#]|$)/.test(s) ? wasmUrl : u, o);\n\
  }};\n\
  var NativeWorker = window.Worker;\n\
  window.Worker = function (u, o) {{\n\
    return /(^|\\/)worker\\.js([?#]|$)/.test(String(u)) ? new NativeWorker(workerUrl) : new NativeWorker(u, o);\n\
  }};\n\
  window.Worker.prototype = NativeWorker.prototype;\n\
  window.QBNEX_INLINE = {{ wasmUrl: wasmUrl, workerUrl: workerUrl }};\n\
}})();\n</script>",
        wasm = js_string(&b64::encode(i.wasm)),
        worker = js_string(&worker),
    )
}

/// Turns the page into one file: the scripts the page names (`player.js`, `qbnex.js`) are
/// put in, and a small script before them serves the wasm and the worker from the page.
pub fn single_file(page: &str, i: &Inline) -> String {
    let qbnex_data = data_url("text/javascript", i.qbnex_js.as_bytes());
    let player = format!(
        "<script type=\"module\">\n{}\n</script>",
        script_safe(&rewrite_qbnex_import(i.player_js, &qbnex_data))
    );
    let qbnex = format!("<script type=\"module\">\n{}\n</script>", script_safe(i.qbnex_js));

    let mut out = String::with_capacity(page.len() + i.wasm.len() * 2);
    let mut last = 0;
    let mut player_in = false;
    let mut first_script: Option<usize> = None;
    for s in find_scripts(page) {
        let replacement = match s.src.as_deref().map(file_name_of) {
            Some("player.js") => {
                player_in = true;
                Some(&player)
            }
            Some("qbnex.js") => Some(&qbnex),
            _ => None,
        };
        if first_script.is_none() {
            first_script = Some(out.len() + (s.start - last));
        }
        if let Some(r) = replacement {
            out.push_str(&page[last..s.start]);
            out.push_str(r);
            last = s.end;
        }
    }
    out.push_str(&page[last..]);
    if !player_in {
        // the template loads the player some other way: add it at the end of the body
        let at = out.to_ascii_lowercase().rfind("</body>").unwrap_or(out.len());
        out.insert_str(at, &format!("{player}\n"));
        first_script = Some(first_script.map_or(at, |f| f.min(at)));
    }
    // the shim goes before the first script of the page, so before the player runs
    let at = first_script.unwrap_or_else(|| out.to_ascii_lowercase().rfind("</body>").unwrap_or(out.len()));
    out.insert_str(at.min(out.len()), &format!("{}\n", shim(i)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_placeholders() {
        let t = "<title>{{TITLE}}</title><qbnex-player src=\"{{BUNDLE}}\"></qbnex-player>{{TITLE}}";
        let r = render_template(t, "A <b> & \"c\"", "qbnex.json");
        assert_eq!(
            r,
            "<title>A &lt;b&gt; &amp; &quot;c&quot;</title><qbnex-player src=\"qbnex.json\"></qbnex-player>A &lt;b&gt; &amp; &quot;c&quot;"
        );
    }

    #[test]
    fn scripts_are_found() {
        let h = "<head><SCRIPT type=module src=\"./player.js\"></SCRIPT><script>var a=1;</script><scripty></scripty></head>";
        let s = find_scripts(h);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].src.as_deref(), Some("./player.js"));
        assert_eq!(s[1].src, None);
        assert_eq!(&h[s[1].start..s[1].end], "<script>var a=1;</script>");
    }

    #[test]
    fn import_rewrite() {
        let j = "import { QBNex } from './qbnex.js'; import x from \"qbnex.js\"; const u = `./qbnex.js`;";
        assert_eq!(rewrite_qbnex_import(j, "X"), "import { QBNex } from 'X'; import x from \"X\"; const u = `X`;");
    }

    fn inline() -> Inline<'static> {
        Inline {
            wasm: b"\0asm\x01\0\0\0",
            qbnex_js: "export const Q = 1; // </script>",
            worker_js: "import { Q } from './qbnex.js';\nfetch('qb_web.wasm');",
            player_js: "import { Q } from './qbnex.js';\ncustomElements.define('qbnex-player', class extends HTMLElement {});",
        }
    }

    #[test]
    fn single_file_inlines_player_and_shim_first() {
        let page = "<html><head><title>t</title></head><body><qbnex-player src=\"data:x\"></qbnex-player>\
<script type=\"module\" src=\"player.js\"></script></body></html>";
        let out = single_file(page, &inline());
        assert!(!out.contains("src=\"player.js\""));
        assert!(out.contains("customElements.define"));
        assert!(out.contains("data:text/javascript;base64,"));
        assert!(out.contains("AGFzbQEAAAA="), "wasm base64");
        assert!(out.contains("QBNEX_INLINE"));
        let shim_at = out.find("QBNEX_INLINE").unwrap();
        let player_at = out.find("customElements.define").unwrap();
        assert!(shim_at < player_at, "the shim runs before the player");
        // the script end tag inside the data never closes an inline script
        assert_eq!(out.matches("</script>").count(), out.matches("<script").count());
    }

    #[test]
    fn single_file_adds_player_when_template_has_none() {
        let page = "<html><body><qbnex-player></qbnex-player></body></html>";
        let out = single_file(page, &inline());
        assert!(out.contains("customElements.define"));
        assert!(out.find("QBNEX_INLINE").unwrap() < out.find("customElements.define").unwrap());
        assert!(out.ends_with("</body></html>"));
    }

    #[test]
    fn other_scripts_are_kept() {
        let page = "<body><script src=\"https://example.com/x.js\"></script><script src=\"player.js\"></script></body>";
        let out = single_file(page, &inline());
        assert!(out.contains("https://example.com/x.js"));
    }

    #[test]
    fn the_worker_is_one_classic_script() {
        let i = Inline { qbnex_js: "const a = 1;\nexport const Q = a;\nexport default Q;\n", ..inline() };
        assert_eq!(
            classic_worker(i.worker_js, i.qbnex_js),
            "const { Q } = (() => {\nconst a = 1;\nconst Q = a;\nreturn { Q };\n})();\nfetch('qb_web.wasm');\n"
        );
        // the real ones: nothing that only a module may have is left
        let web = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/www/");
        let read = |n: &str| std::fs::read_to_string(format!("{web}{n}")).unwrap();
        let js = classic_worker(&read("worker.js"), &read("qbnex.js"));
        assert!(js.starts_with("const { QBNex, "), "{}", &js[..80]);
        assert!(!js.lines().any(|l| l.starts_with("import ") || l.starts_with("export ")) && !js.contains("import.meta"));
    }
}
