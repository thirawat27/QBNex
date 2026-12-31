//! Language server for QBasic / QB64 / QBNex over stdio.
//!
//! Features: diagnostics (syntax errors, block mismatches, missing include
//! files), document symbols (SUB/FUNCTION/TYPE with fields/CLASS with its members/CONST/labels/
//! referenced line numbers), go-to-definition and references across a file
//! and its `$INCLUDE`s, hover for built-in keywords, user symbols and library
//! procedures, completion (members after `x.`: a variable of TYPE `List`
//! offers `Add`, which method syntax turns into `List_Add`), signature help,
//! rename, highlights of the name under the cursor, folding, symbols of the
//! whole workspace, and whole-document formatting through `qb-fmt`.

pub mod analysis;
mod folding;
mod rename;
mod signature;
mod uri;
mod workspace;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types as lt;
use qb_syntax::keywords::{self, KeywordKind};
use qb_syntax::{LineIndex, Parse, Severity, TokenKind, strip_suffix};

use crate::analysis::{Analysis, Symbol, SymbolKind, analyze, base_name, dotted_before, dotted_span, word_at};
pub use crate::uri::{path_to_uri, uri_key, uri_to_path};

type BoxError = Box<dyn Error + Send + Sync>;

/// One analysed source file.
pub struct Doc {
    pub uri: String,
    pub path: Option<PathBuf>,
    pub parse: Parse,
    pub index: LineIndex,
    pub analysis: Analysis,
    /// Whether the editor reads the file as this text: not a CP437 one from disk.
    pub utf8: bool,
}

impl Doc {
    pub fn new(uri: String, text: &str) -> Self {
        let parse = qb_syntax::parse(text);
        let index = LineIndex::new(&parse.text);
        let analysis = analyze(&parse);
        let path = uri_to_path(&uri);
        Doc { uri, path, parse, index, analysis, utf8: true }
    }

    fn position(&self, offset: usize) -> lt::Position {
        let (line, character) = self.index.position(&self.parse.text, offset);
        lt::Position { line, character }
    }

    fn range(&self, r: &Range<usize>) -> lt::Range {
        lt::Range { start: self.position(r.start), end: self.position(r.end) }
    }

    fn offset(&self, p: lt::Position) -> usize {
        self.index.offset(&self.parse.text, p.line, p.character)
    }

    fn location(&self, r: &Range<usize>) -> Option<lt::Location> {
        Some(lt::Location { uri: self.uri.parse().ok()?, range: self.range(r) })
    }
}

/// The procedure a method call `x.Name` reaches.
enum Method {
    /// A SUB or FUNCTION in the file set.
    User(Rc<Doc>, Symbol),
    /// A standard library procedure.
    Library(&'static qb_syntax::library::LibraryProc),
}

/// What a name stands for (see `Server::meaning`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    /// A definition: its file and the offset of its name.
    Def(String, usize),
    /// A standard library procedure.
    Library(String),
    /// A name nothing declares: the procedure it is local to (file and
    /// offset; none for the main module), and the name itself (upper case,
    /// no suffix; after a dot also its receiver, `.B.X`). Two such names
    /// share a key only when they are one variable.
    Free(Option<(String, usize)>, String),
}

/// A name in the source that means what was asked for (see `Server::occurrences`).
struct Occurrence {
    doc: Rc<Doc>,
    range: Range<usize>,
    /// it is the name in a definition
    declared: bool,
}

/// Modification time and length of a file on disk.
type Stamp = (SystemTime, u64);

/// Server state.
pub struct Server {
    docs: HashMap<String, Rc<Doc>>,
    /// Files read from disk (includes that are not open), reused while their
    /// modification time and length are unchanged.
    disk: RefCell<HashMap<String, (Stamp, Rc<Doc>)>>,
    /// Workspace folders: the last place an `$INCLUDE` is looked for.
    roots: Vec<PathBuf>,
    /// Recent include path checks ([`Server::probe`]); emptied when a document is
    /// opened, saved or closed, the moments a file is most likely to appear or move.
    probes: RefCell<HashMap<PathBuf, (Instant, Probe)>>,
    /// What the files of the workspace folders hold.
    workspace: RefCell<workspace::Cache>,
}

/// How long a disk check of an include path is trusted: long enough to cover a burst of
/// keystrokes and requests, short enough that a file made outside the editor shows up.
const PROBE_FRESH: Duration = Duration::from_secs(2);

#[derive(Clone)]
struct Probe {
    /// a file is at exactly this path
    exact: bool,
    /// it is the same file without the `..` in the path (not so behind a linked folder)
    short: bool,
    /// off Windows: the file under a name in another letter case
    other_case: Option<PathBuf>,
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

// The framing is read here, not by `Connection::stdio`, which reserved whatever
// `Content-Length` said and aborted the server on a wrong one.
pub use qb_syntax::framing::{MAX_MESSAGE, read_frame};
use qb_syntax::framing::write_frame;

/// Largest source file read from disk (an `$INCLUDE` the editor does not have open).
const MAX_SOURCE: u64 = 16 * 1024 * 1024;

/// Parses a message body. One that is not a request, notification or
/// response gives instead the JSON-RPC error response to send back: -32700
/// (parse error) for text that is not JSON, -32600 (invalid request) for JSON
/// that is not a message. Its id is the message's when a request was meant
/// (a `method` and a usable id), else null.
pub fn parse_body(body: &[u8]) -> Result<Message, serde_json::Value> {
    use serde_json::Value;
    let v: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return Err(error_response(Value::Null, -32700, &format!("parse error: {e}"))),
    };
    let id = match &v["id"] {
        id @ (Value::Number(_) | Value::String(_)) if !v["method"].is_null() => id.clone(),
        _ => Value::Null,
    };
    serde_json::from_value(v).map_err(|e| error_response(id, -32600, &format!("invalid request: {e}")))
}

fn error_response(id: serde_json::Value, code: i32, message: &str) -> serde_json::Value {
    serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// `exit` came without a `shutdown` before it: the LSP specification has the
/// server end with exit code 1 then.
#[derive(Debug)]
pub struct ExitWithoutShutdown;

impl std::fmt::Display for ExitWithoutShutdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("exit without shutdown")
    }
}

impl Error for ExitWithoutShutdown {}

/// Runs the server on stdio until the client exits.
pub fn run_stdio() -> Result<(), BoxError> {
    let (conn, client) = Connection::memory();
    let Connection { sender: to_server, receiver: from_server } = client;
    let reader = std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        loop {
            // Only broken header framing or the end of input ends the session:
            // a body that is not a message is answered and the next one read.
            match read_frame(&mut stdin) {
                Ok(Some(body)) => match parse_body(&body) {
                    Ok(msg) => {
                        let exit = matches!(&msg, Message::Notification(n) if n.method == "exit");
                        if to_server.send(msg).is_err() || exit {
                            break;
                        }
                    }
                    Err(reply) => {
                        // (the writer takes the lock for each whole message, so the
                        // two never interleave)
                        if write_frame(&mut std::io::stdout().lock(), reply.to_string().as_bytes()).is_err() {
                            break;
                        }
                    }
                },
                Ok(None) => break,
                Err(e) => {
                    eprintln!("qb-lsp: {e}");
                    break;
                }
            }
        }
    });
    let writer = std::thread::spawn(move || {
        let stdout = std::io::stdout();
        for msg in from_server {
            if msg.write(&mut stdout.lock()).is_err() {
                break;
            }
        }
    });
    let result = run(&conn);
    drop(conn);
    let _ = writer.join();
    // the reader may still wait for input the client never sends: not joined
    drop(reader);
    result
}

/// Folders of the workspace from the `initialize` parameters: the editor's
/// stand-in for the folder the compiler was started in.
fn workspace_roots(params: &serde_json::Value) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let uris = params["workspaceFolders"].as_array().into_iter().flatten().map(|f| &f["uri"]).chain([&params["rootUri"]]);
    for p in uris.filter_map(|u| uri_to_path(u.as_str()?)) {
        if !roots.contains(&p) {
            roots.push(p);
        }
    }
    if roots.is_empty()
        && let Some(p) = params["rootPath"].as_str().filter(|p| !p.is_empty())
    {
        roots.push(PathBuf::from(p));
    }
    roots
}

pub fn capabilities() -> lt::ServerCapabilities {
    lt::ServerCapabilities {
        text_document_sync: Some(lt::TextDocumentSyncCapability::Kind(lt::TextDocumentSyncKind::FULL)),
        document_symbol_provider: Some(lt::OneOf::Left(true)),
        definition_provider: Some(lt::OneOf::Left(true)),
        references_provider: Some(lt::OneOf::Left(true)),
        hover_provider: Some(lt::HoverProviderCapability::Simple(true)),
        completion_provider: Some(lt::CompletionOptions { trigger_characters: Some(vec![".".into()]), ..Default::default() }),
        document_formatting_provider: Some(lt::OneOf::Left(true)),
        signature_help_provider: Some(lt::SignatureHelpOptions { trigger_characters: Some(vec!["(".into(), ",".into()]), ..Default::default() }),
        rename_provider: Some(lt::OneOf::Right(lt::RenameOptions { prepare_provider: Some(true), work_done_progress_options: Default::default() })),
        document_highlight_provider: Some(lt::OneOf::Left(true)),
        folding_range_provider: Some(lt::FoldingRangeProviderCapability::Simple(true)),
        workspace_symbol_provider: Some(lt::OneOf::Left(true)),
        ..Default::default()
    }
}

/// Runs the protocol on a connection (initialize handshake included).
pub fn run(conn: &Connection) -> Result<(), BoxError> {
    let caps = serde_json::to_value(capabilities())?;
    let init = serde_json::json!({
        "capabilities": caps,
        "serverInfo": { "name": "qb-lsp", "version": env!("CARGO_PKG_VERSION") },
    });
    let (id, params) = conn.initialize_start()?;
    conn.sender.send(Message::Response(Response::new_ok(id, init)))?;
    let mut server = Server::new();
    server.set_roots(workspace_roots(&params));
    for msg in &conn.receiver {
        match msg {
            Message::Request(req) => {
                if conn.handle_shutdown(&req)? {
                    return Ok(());
                }
                let resp = server.request(req);
                conn.sender.send(Message::Response(resp))?;
            }
            Message::Notification(n) if n.method == "exit" => return Err(Box::new(ExitWithoutShutdown)),
            Message::Notification(n) => {
                for out in server.notification(n) {
                    conn.sender.send(Message::Notification(out))?;
                }
            }
            Message::Response(_) => {}
        }
    }
    Ok(())
}

fn params<P: serde::de::DeserializeOwned>(v: serde_json::Value) -> Result<P, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// A path starting with two slashes of either kind: UNC (`\\host\share`,
/// `//host/share`) or a device path (`\\?\...`, `\\.\...`).
fn is_unc_like(written: &str) -> bool {
    let b = written.trim_start().as_bytes();
    b.len() >= 2 && matches!(b[0], b'/' | b'\\') && matches!(b[1], b'/' | b'\\')
}

impl Server {
    pub fn new() -> Self {
        Server { docs: HashMap::new(), disk: RefCell::new(HashMap::new()), roots: Vec::new(), probes: RefCell::new(HashMap::new()), workspace: RefCell::default() }
    }

    /// Sets the workspace folders (searched for `$INCLUDE` files after the
    /// including file's folder and the main file's folder).
    pub fn set_roots(&mut self, roots: Vec<PathBuf>) {
        self.roots = roots;
    }

    /// Handles a request and builds its response.
    pub fn request(&mut self, req: Request) -> Response {
        let id: RequestId = req.id.clone();
        let result: Result<serde_json::Value, String> = (|| {
            match req.method.as_str() {
                "textDocument/documentSymbol" => {
                    let p: lt::DocumentSymbolParams = params(req.params)?;
                    serde_json::to_value(self.document_symbols(p.text_document.uri.as_str()))
                }
                "textDocument/definition" => {
                    let p: lt::GotoDefinitionParams = params(req.params)?;
                    let tp = p.text_document_position_params;
                    serde_json::to_value(self.definition(tp.text_document.uri.as_str(), tp.position))
                }
                "textDocument/references" => {
                    let p: lt::ReferenceParams = params(req.params)?;
                    let tp = p.text_document_position;
                    serde_json::to_value(self.references(tp.text_document.uri.as_str(), tp.position, p.context.include_declaration))
                }
                "textDocument/hover" => {
                    let p: lt::HoverParams = params(req.params)?;
                    let tp = p.text_document_position_params;
                    serde_json::to_value(self.hover(tp.text_document.uri.as_str(), tp.position))
                }
                "textDocument/completion" => {
                    let p: lt::CompletionParams = params(req.params)?;
                    let tp = p.text_document_position;
                    let dot_typed = p.context.and_then(|c| c.trigger_character).is_some_and(|c| c == ".");
                    serde_json::to_value(self.completion(tp.text_document.uri.as_str(), tp.position, dot_typed))
                }
                "textDocument/formatting" => {
                    let p: lt::DocumentFormattingParams = params(req.params)?;
                    serde_json::to_value(self.formatting(p.text_document.uri.as_str(), &p.options))
                }
                "textDocument/signatureHelp" => {
                    let p: lt::SignatureHelpParams = params(req.params)?;
                    let tp = p.text_document_position_params;
                    serde_json::to_value(self.signature_help(tp.text_document.uri.as_str(), tp.position))
                }
                "textDocument/documentHighlight" => {
                    let p: lt::DocumentHighlightParams = params(req.params)?;
                    let tp = p.text_document_position_params;
                    serde_json::to_value(self.highlights(tp.text_document.uri.as_str(), tp.position))
                }
                "textDocument/foldingRange" => {
                    let p: lt::FoldingRangeParams = params(req.params)?;
                    serde_json::to_value(self.folding(p.text_document.uri.as_str()))
                }
                "textDocument/prepareRename" => {
                    let p: lt::TextDocumentPositionParams = params(req.params)?;
                    serde_json::to_value(self.prepare_rename(p.text_document.uri.as_str(), p.position)?)
                }
                "textDocument/rename" => {
                    let p: lt::RenameParams = params(req.params)?;
                    let tp = p.text_document_position;
                    Ok(self.rename(tp.text_document.uri.as_str(), tp.position, &p.new_name)?)
                }
                "workspace/symbol" => {
                    let p: lt::WorkspaceSymbolParams = params(req.params)?;
                    serde_json::to_value(self.workspace_symbols(&p.query))
                }
                other => return Err(format!("unsupported method {other}")),
            }
            .map_err(|e| e.to_string())
        })();
        match result {
            Ok(v) => Response::new_ok(id, v),
            Err(e) if e.starts_with("unsupported method") => {
                Response::new_err(id, lsp_server::ErrorCode::MethodNotFound as i32, e)
            }
            Err(e) => Response::new_err(id, lsp_server::ErrorCode::InvalidParams as i32, e),
        }
    }

    /// Handles a notification; returns notifications to send (diagnostics).
    pub fn notification(&mut self, n: Notification) -> Vec<Notification> {
        if matches!(n.method.as_str(), "textDocument/didOpen" | "textDocument/didSave" | "textDocument/didClose") {
            self.probes.get_mut().clear();
        }
        match n.method.as_str() {
            "textDocument/didOpen" => {
                let Ok(p) = params::<lt::DidOpenTextDocumentParams>(n.params) else { return vec![] };
                let uri = p.text_document.uri.as_str().to_string();
                self.docs.insert(uri_key(&uri), Rc::new(Doc::new(uri.clone(), &p.text_document.text)));
                vec![self.publish(&uri, Some(p.text_document.version))]
            }
            "textDocument/didChange" => {
                let Ok(p) = params::<lt::DidChangeTextDocumentParams>(n.params) else { return vec![] };
                let uri = p.text_document.uri.as_str().to_string();
                if p.content_changes.is_empty() {
                    return vec![];
                }
                let key = uri_key(&uri);
                // Changes apply in order, each to the text the one before left.
                // FULL sync is advertised, but a client may still send ranges.
                let mut text = self.docs.get(&key).map(|d| d.parse.text.clone()).unwrap_or_default();
                for c in &p.content_changes {
                    apply_change(&mut text, c.range, &c.text);
                }
                self.docs.insert(key, Rc::new(Doc::new(uri.clone(), &text)));
                vec![self.publish(&uri, Some(p.text_document.version))]
            }
            "textDocument/didSave" => {
                let Ok(p) = params::<lt::DidSaveTextDocumentParams>(n.params) else { return vec![] };
                let uri = p.text_document.uri.as_str().to_string();
                if self.docs.contains_key(&uri_key(&uri)) { vec![self.publish(&uri, None)] } else { vec![] }
            }
            "textDocument/didClose" => {
                let Ok(p) = params::<lt::DidCloseTextDocumentParams>(n.params) else { return vec![] };
                let uri = p.text_document.uri;
                self.docs.remove(&uri_key(uri.as_str()));
                let clear = lt::PublishDiagnosticsParams { uri, diagnostics: vec![], version: None };
                vec![Notification::new("textDocument/publishDiagnostics".into(), clear)]
            }
            _ => vec![],
        }
    }

    /// An open document, or a file read from disk (cached by mtime + length).
    fn load(&self, uri: &str) -> Option<Rc<Doc>> {
        let key = uri_key(uri);
        if let Some(d) = self.docs.get(&key) {
            return Some(d.clone());
        }
        let path = uri_to_path(uri)?;
        let stamp: Option<Stamp> = std::fs::metadata(&path).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        let cached = self.disk.borrow().get(&key).filter(|(s, d)| stamp == Some(*s) && d.uri == uri).map(|(_, d)| d.clone());
        if cached.is_some() {
            return cached;
        }
        // an include can name any file; a huge one is not read into memory
        if std::fs::metadata(&path).ok()?.len() > MAX_SOURCE {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        let (text, encoding) = qb_syntax::encoding::decode(&bytes);
        let doc = Rc::new(Doc { utf8: encoding != qb_syntax::encoding::Encoding::Cp437, ..Doc::new(uri.to_string(), &text) });
        let mut disk = self.disk.borrow_mut();
        match stamp {
            Some(stamp) => {
                disk.insert(key, (stamp, doc.clone()));
            }
            None => {
                disk.remove(&key);
            }
        }
        Some(doc)
    }

    /// Resolves an include path written in `doc` as the compiler searches:
    /// the including file's folder, then the main source file's folder
    /// (`main`: the folder of the document the file set starts from), then
    /// the workspace folders (the editor's stand-in for the folder qb was
    /// started in). An open document is used even before it is saved.
    fn resolve_include(&self, doc: &Doc, main: Option<&Path>, written: &str) -> Option<String> {
        self.resolve_include_from(doc.path.as_deref(), main, written)
    }

    /// As [`Server::resolve_include`], with the path of the including file.
    fn resolve_include_from(&self, file: Option<&Path>, main: Option<&Path>, written: &str) -> Option<String> {
        // UNC and device paths (`\\host\share\x`, `//host/x`, `\\?\`, `\\.\`)
        // are never touched: probing one on Windows opens an SMB connection
        // (leaking the user's NTLM hash to the host named in the source).
        if is_unc_like(written) {
            return None;
        }
        if Path::new(written).is_absolute() {
            return self.find_include(Path::new(written));
        }
        let rel: PathBuf = written.split(['/', '\\']).collect();
        let dirs = file.and_then(Path::parent).into_iter().chain(main).chain(self.roots.iter().map(PathBuf::as_path));
        let mut tried: Vec<&Path> = Vec::new();
        for dir in dirs {
            if tried.contains(&dir) {
                continue;
            }
            tried.push(dir);
            if let Some(u) = self.find_include(&dir.join(&rel)) {
                return Some(u);
            }
        }
        None
    }

    /// URI of the include file at `p`: an open document or a file on disk.
    /// Where file names tell letter case apart, a name in another case is
    /// taken when the exact one is missing (as the compiler's ResolvePathCase$).
    fn find_include(&self, p: &Path) -> Option<String> {
        // `games/../lib/x.bi` is `lib/x.bi`: one file has one URI
        let short = without_parents(p);
        let uri = path_to_uri(&short);
        let key = uri_key(&uri);
        if self.docs.contains_key(&key) {
            return Some(uri);
        }
        let probe = self.probe(p);
        if probe.exact {
            return Some(if probe.short { uri } else { path_to_uri(p) });
        }
        if cfg!(not(windows)) {
            let lower = key.to_lowercase();
            if let Some(d) = self.docs.iter().find(|(k, _)| k.to_lowercase() == lower).map(|(_, d)| d.uri.clone()) {
                return Some(d);
            }
            if let Some(found) = probe.other_case {
                return Some(path_to_uri(&found));
            }
        }
        None
    }

    /// What the disk says about an include path, reused for a short while. Diagnostics are
    /// rebuilt on every keystroke and hover, definition and completion each walk the include
    /// set again; without this every one of them repeats the file checks, and a missing
    /// include off Windows lists every folder on its path each time.
    fn probe(&self, p: &Path) -> Probe {
        let now = Instant::now();
        if let Some((at, probe)) = self.probes.borrow().get(p)
            && now.duration_since(*at) < PROBE_FRESH
        {
            return probe.clone();
        }
        let exact = p.is_file();
        let other_case = if exact || cfg!(windows) { None } else { resolve_case(p) };
        let short = exact && {
            let short = without_parents(p);
            short == p || std::fs::canonicalize(&short).is_ok_and(|a| std::fs::canonicalize(p).is_ok_and(|b| a == b))
        };
        let probe = Probe { exact, short, other_case };
        let mut probes = self.probes.borrow_mut();
        // a long session with many include names cannot grow this without end
        if probes.len() >= 4096 {
            probes.retain(|_, (at, _)| now.duration_since(*at) < PROBE_FRESH);
        }
        probes.insert(p.to_path_buf(), (now, probe.clone()));
        probe
    }

    /// The document plus every file it includes, transitively (depth <= 100).
    fn file_set(&self, uri: &str) -> Vec<Rc<Doc>> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut stack = vec![(uri.to_string(), 0)];
        // the folder of the document the set starts from: the main source file's
        let mut main: Option<PathBuf> = None;
        while let Some((u, depth)) = stack.pop() {
            if depth > 100 || !seen.insert(uri_key(&u)) {
                continue;
            }
            let Some(doc) = self.load(&u) else { continue };
            if depth == 0 {
                main = doc.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
            }
            for (inc, _) in doc.analysis.includes.iter().rev() {
                if let Some(iu) = self.resolve_include(&doc, main.as_deref(), inc) {
                    stack.push((iu, depth + 1));
                }
            }
            out.push(doc);
        }
        out
    }

    fn publish(&self, uri: &str, version: Option<i32>) -> Notification {
        let mut diagnostics = Vec::new();
        if let Some(doc) = self.docs.get(&uri_key(uri)) {
            for d in &doc.parse.diagnostics {
                diagnostics.push(lt::Diagnostic {
                    range: doc.range(&d.range),
                    severity: Some(match d.severity {
                        Severity::Error => lt::DiagnosticSeverity::ERROR,
                        Severity::Warning => lt::DiagnosticSeverity::WARNING,
                    }),
                    source: Some("qb".into()),
                    message: d.message.clone(),
                    ..Default::default()
                });
            }
            // (this document is the main file of its own set)
            let main = doc.path.as_deref().and_then(Path::parent);
            for (inc, r) in &doc.analysis.includes {
                if doc.path.is_some() && self.resolve_include(doc, main, inc).is_none() {
                    diagnostics.push(lt::Diagnostic {
                        range: doc.range(r),
                        severity: Some(lt::DiagnosticSeverity::WARNING),
                        source: Some("qb".into()),
                        message: format!("include file not found: {inc}"),
                        ..Default::default()
                    });
                }
            }
        }
        let params = lt::PublishDiagnosticsParams {
            uri: uri.parse().unwrap_or_else(|_| "file:///".parse().unwrap()),
            diagnostics,
            version,
        };
        Notification::new("textDocument/publishDiagnostics".into(), params)
    }

    pub fn document_symbols(&self, uri: &str) -> Vec<lt::DocumentSymbol> {
        let Some(doc) = self.load(uri) else { return vec![] };
        let mut referenced = HashMap::new();
        for r in doc.analysis.refs.iter().filter(|r| r.is_line_number) {
            *referenced.entry(r.name.as_str()).or_insert(0) += 1;
        }
        doc.analysis
            .symbols
            .iter()
            .filter(|s| match s.kind {
                SymbolKind::Variable => false,
                // A line number counts once as its own definition.
                SymbolKind::LineNumber => referenced.get(s.name.as_str()).copied().unwrap_or(0) > 1,
                _ => true,
            })
            .map(|s| to_document_symbol(&doc, s))
            .collect()
    }

    /// Definitions of `name` seen at `at` (the file and offset of the use).
    /// A parameter or local is seen only inside its procedure, where it hides
    /// main-module names.
    fn definitions_of(&self, files: &[Rc<Doc>], name: &str, member: bool, line_number: bool, at: (&Doc, usize)) -> Vec<(Rc<Doc>, Symbol)> {
        let mut exact = Vec::new();
        let mut loose = Vec::new();
        let up = name.to_ascii_uppercase();
        let base = base_name(name);
        for d in files {
            let here = same_doc(d, at.0).then_some(at.1);
            for s in d.analysis.named(&base, here) {
                if line_number != (s.kind == SymbolKind::LineNumber) {
                    continue;
                }
                // After a dot only the members of a TYPE or CLASS match; elsewhere they never
                // do, but for a function's own name in it: what it gives back.
                if member != matches!(s.kind, SymbolKind::Field | SymbolKind::Method) {
                    if !member && s.is_function_method() && here.is_some_and(|o| s.range.contains(&o)) {
                        return vec![(d.clone(), s.clone())];
                    }
                    continue;
                }
                if s.name.to_ascii_uppercase() == up {
                    exact.push((d.clone(), s.clone()));
                } else if !line_number {
                    loose.push((d.clone(), s.clone()));
                }
            }
        }
        let found = if exact.is_empty() { loose } else { exact };
        if found.iter().any(|(_, s)| s.scope.is_some()) {
            found.into_iter().filter(|(_, s)| s.scope.is_some()).collect()
        } else {
            found
        }
    }

    /// Declared TYPE of a variable seen at `at` (the file and offset of the
    /// use): a parameter or local of the procedure there first, else the
    /// first main-module declaration with a type.
    fn var_type(files: &[Rc<Doc>], name: &str, at: (&Doc, usize)) -> Option<String> {
        let base = base_name(name);
        let (doc, off) = at;
        // in a method: the object it is called for
        if base == "ME"
            && let Some(class) = doc.analysis.class_at(off)
        {
            return Some(class.name.clone());
        }
        // `SUPER.` the class it extends
        if base == "SUPER"
            && let Some(class) = doc.analysis.class_at(off)
        {
            return class.type_name.clone();
        }
        let typed = |s: &&Symbol| s.kind == SymbolKind::Variable && s.type_name.is_some();
        doc.analysis
            .named(&base, Some(off))
            .into_iter()
            .filter(typed)
            .find(|s| s.scope.is_some())
            .or_else(|| files.iter().flat_map(|d| d.analysis.named(&base, None)).find(typed))
            .map(|s| s.type_name.clone())
            // `Dog.` the STATIC members of a class
            .unwrap_or_else(|| {
                let class = |s: &&Symbol| s.kind == SymbolKind::Class;
                files.iter().flat_map(|d| d.analysis.named(&base, None)).find(class).map(|s| s.name.clone())
            })
    }

    /// Members of a TYPE or CLASS defined in the file set, those of its base classes
    /// after its own; none for one that is not defined there (a standard library TYPE
    /// such as `List`).
    fn type_members<'a>(files: &'a [Rc<Doc>], ty: &str) -> Vec<(&'a Rc<Doc>, &'a Symbol)> {
        let mut out = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        let mut next = Some(ty);
        while let Some(ty) = next {
            let is_it = |s: &&Symbol| matches!(s.kind, SymbolKind::Type | SymbolKind::Class) && s.name.eq_ignore_ascii_case(ty);
            // (more than one when the branches of a `$IF` have it each)
            let all: Vec<_> = files.iter().flat_map(|d| d.analysis.named(&base_name(ty), None).into_iter().filter(is_it).map(move |s| (d, s))).collect();
            let Some((_, t)) = all.first() else { break };
            // (a class that extends itself, by mistake)
            if seen.contains(&t.name.as_str()) {
                break;
            }
            seen.push(&t.name);
            out.extend(all.iter().flat_map(|(d, t)| t.children.iter().map(move |c| (*d, c))));
            next = t.type_name.as_deref();
        }
        out
    }

    /// The field or method `name` of a TYPE or CLASS.
    fn type_member<'a>(files: &'a [Rc<Doc>], ty: &str, name: &str) -> Option<(&'a Rc<Doc>, &'a Symbol)> {
        let base = base_name(name);
        Self::type_members(files, ty).into_iter().find(|(_, m)| base_name(&m.name) == base)
    }

    /// The member a dotted name ends with, when the type of what is before it is known.
    fn member_at(files: &[Rc<Doc>], chain: &[&str], at: (&Doc, usize)) -> Option<(Rc<Doc>, Symbol)> {
        let (name, receiver) = chain.split_last()?;
        let (d, m) = Self::type_member(files, &Self::receiver_type(files, receiver, at)?, name)?;
        Some((d.clone(), m.clone()))
    }

    /// TYPE of a dotted receiver: `p` or `p.items` (through TYPE fields).
    fn receiver_type(files: &[Rc<Doc>], chain: &[&str], at: (&Doc, usize)) -> Option<String> {
        let (first, rest) = chain.split_first()?;
        let mut ty = Self::var_type(files, first, at)?;
        for seg in rest {
            ty = Self::type_member(files, &ty, seg)?.1.type_name.clone()?;
        }
        Some(ty)
    }

    /// What `x.Name` calls under method syntax: the procedure `T_Name` for the
    /// declared TYPE `T` of `x`, when `T` has no member `Name` (the compiler's
    /// rule). `chain` is the dotted name ending with the method.
    fn method_of(&self, files: &[Rc<Doc>], chain: &[&str], at: (&Doc, usize)) -> Option<Method> {
        let (method, recv) = chain.split_last()?;
        if recv.is_empty() || method.is_empty() {
            return None;
        }
        let ty = Self::receiver_type(files, recv, at)?;
        if Self::type_member(files, &ty, method).is_some() {
            return None;
        }
        let full = format!("{ty}_{method}");
        let user = self
            .definitions_of(files, &full, false, false, at)
            .into_iter()
            .find(|(_, s)| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function));
        match user {
            Some((d, s)) => Some(Method::User(d, s)),
            None => qb_syntax::library::lookup(&full).map(Method::Library),
        }
    }

    /// The dotted name under the cursor, up to the segment the cursor is on,
    /// and its source text (`boxes(i).Add`).
    fn chain_at(doc: &Doc, pos: lt::Position) -> (Vec<&str>, &str) {
        let off = doc.offset(pos);
        let text = &doc.parse.text;
        match word_at(&doc.parse, off) {
            Some((TokenKind::Ident, name, range, true)) => match dotted_span(text, range.start + strip_suffix(&name).len()) {
                Some((start, parts)) => (parts, &text[start..range.end]),
                None => (Vec::new(), ""),
            },
            _ => (Vec::new(), ""),
        }
    }

    /// What the cursor is on: (name, its range, is member after a dot, is line-number reference/definition, token kind).
    fn target(doc: &Doc, pos: lt::Position) -> Option<(String, Range<usize>, bool, bool, TokenKind)> {
        let off = doc.offset(pos);
        let (kind, word, range, member) = word_at(&doc.parse, off)?;
        let is_line = match kind {
            TokenKind::LineNumber => true,
            TokenKind::Number => doc.analysis.refs.iter().any(|r| r.is_line_number && r.range == range),
            TokenKind::Ident | TokenKind::Label | TokenKind::Keyword => false,
            _ => return None,
        };
        Some((word, range, member, is_line, kind))
    }

    pub fn definition(&self, uri: &str, pos: lt::Position) -> Vec<lt::Location> {
        let Some(doc) = self.load(uri) else { return vec![] };
        let Some((name, _, member, is_line, _)) = Self::target(&doc, pos) else { return vec![] };
        let files = self.file_set(uri);
        let at = (doc.as_ref(), doc.offset(pos));
        if member {
            let chain = Self::chain_at(&doc, pos).0;
            if let Some((d, s)) = Self::member_at(&files, &chain, at) {
                return d.location(&s.name_range).into_iter().collect();
            }
            if let Some(m) = self.method_of(&files, &chain, at) {
                return match m {
                    Method::User(d, s) => d.location(&s.name_range).into_iter().collect(),
                    Method::Library(_) => vec![],
                };
            }
        }
        self.definitions_of(&files, &name, member, is_line, at)
            .iter()
            .filter_map(|(d, s)| d.location(&s.name_range))
            .collect()
    }

    /// What the name at `range` of `doc` stands for, by the rules of
    /// go-to-definition: occurrences of one thing share a key. `procedure` is
    /// the one around it, `member` that it follows a dot.
    fn meaning(&self, files: &[Rc<Doc>], (doc, procedure): (&Doc, Option<usize>), seg: &str, range: &Range<usize>, member: bool, is_line: bool) -> Vec<Key> {
        let def = |d: &Doc, s: &Symbol| Key::Def(uri_key(&d.uri), s.name_range.start);
        // a member, in each branch of a `$IF` that has the TYPE or CLASS
        let same_member = |d: &Doc, m: &Symbol| {
            let is_type = |s: &&Symbol| matches!(s.kind, SymbolKind::Type | SymbolKind::Class);
            let Some(owner) = d.analysis.symbols.iter().find(|s| is_type(s) && s.children.iter().any(|c| c.name_range == m.name_range)) else { return vec![def(d, m)] };
            let types = files.iter().flat_map(|d| d.analysis.named(&base_name(&owner.name), None).into_iter().filter(is_type).map(move |t| (d, t)));
            types.flat_map(|(d, t)| t.children.iter().filter(|c| base_name(&c.name) == base_name(&m.name)).map(move |c| def(d, c))).collect()
        };
        // a member where it is declared
        if let Some(m) = doc.analysis.named(&base_name(seg), None).into_iter().find(|s| matches!(s.kind, SymbolKind::Field | SymbolKind::Method) && s.name_range == *range) {
            return same_member(doc, m);
        }
        let at = (doc, range.start);
        if member {
            // (without the type suffix: `c.Value&(1)`)
            let chain = dotted_span(&doc.parse.text, range.start + strip_suffix(seg).len()).map(|(_, parts)| parts).unwrap_or_default();
            match self.method_of(files, &chain, at) {
                Some(Method::User(d, s)) => return vec![def(&d, &s)],
                Some(Method::Library(p)) => return vec![Key::Library(base_name(p.name))],
                None => {}
            }
            if let Some((d, m)) = Self::member_at(files, &chain, at) {
                return same_member(&d, &m);
            }
            let receiver = &chain[..chain.len().saturating_sub(1)];
            // an unknown receiver: any field of the name, else a dotted variable name
            let fields: Vec<Key> = self.definitions_of(files, seg, true, false, at).iter().map(|(d, s)| def(d, s)).collect();
            return if fields.is_empty() { vec![Key::Free(None, format!(".{}.{}", receiver.join(".").to_ascii_uppercase(), base_name(seg)))] } else { fields };
        }
        let mut defs = self.definitions_of(files, seg, false, is_line, at);
        // `DIM list AS List`: the type, not the variable
        if doc.analysis.name_ref(range.start).is_some_and(|r| r.is_type) {
            defs.retain(|(_, s)| matches!(s.kind, SymbolKind::Type | SymbolKind::Class));
            if defs.is_empty() {
                return vec![Key::Free(None, format!("AS {}", base_name(seg)))];
            }
        } else if defs.iter().any(|(_, s)| !matches!(s.kind, SymbolKind::Type | SymbolKind::Class)) {
            defs.retain(|(_, s)| !matches!(s.kind, SymbolKind::Type | SymbolKind::Class));
        }
        // `SHARED x` in a procedure is the main module's x
        if defs.iter().any(|(_, s)| s.scope.is_some() && s.detail.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case("SHARED"))) {
            let base = base_name(seg);
            let module: Vec<Key> = files
                .iter()
                .flat_map(|d| d.analysis.named(&base, None).into_iter().filter(|s| s.kind == SymbolKind::Variable).map(|s| def(d, s)))
                .collect();
            return if module.is_empty() { vec![Key::Free(None, base)] } else { module };
        }
        // `DIM x(9)` in a procedure is the shared array x when there is one (error 10, or
        // its new size with REDIM); a variable that is no array is the procedure's own
        let declares = |s: &Symbol| s.detail.split_whitespace().next().is_some_and(|w| ["DIM", "REDIM", "STATIC"].iter().any(|d| w.eq_ignore_ascii_case(d)));
        let is_array = |d: &Doc, s: &Symbol| d.parse.text[s.name_range.end..].trim_start().starts_with('(');
        if !defs.is_empty() && defs.iter().all(|(d, s)| s.scope.is_some() && declares(s) && is_array(d, s)) {
            let base = base_name(seg);
            let shared: Vec<(Rc<Doc>, Symbol)> =
                files.iter().flat_map(|d| d.analysis.named(&base, None).into_iter().filter(|s| s.kind == SymbolKind::Variable && s.is_global() && is_array(d, s)).map(|s| (d.clone(), s.clone()))).collect();
            defs.extend(shared);
        }
        if defs.is_empty() {
            if let Some(p) = qb_syntax::library::lookup(seg) {
                return vec![Key::Library(base_name(p.name))];
            }
            // never declared: local to the procedure it is used in
            return vec![Key::Free(procedure.map(|start| (uri_key(&doc.uri), start)), base_name(seg))];
        }
        defs.iter().map(|(d, s)| def(d, s)).collect()
    }

    pub fn references(&self, uri: &str, pos: lt::Position, include_declaration: bool) -> Vec<lt::Location> {
        let Some(found) = self.everywhere(uri, pos) else { return vec![] };
        self.all_occurrences(&found)
            .iter()
            .filter(|o| include_declaration || !o.declared)
            .filter_map(|o| o.doc.location(&o.range))
            .collect()
    }

    /// The name under the cursor wherever this file has it. None for a word of the
    /// language, which leaves the editor to mark it as plain text.
    pub fn highlights(&self, uri: &str, pos: lt::Position) -> Option<Vec<lt::DocumentHighlight>> {
        let doc = self.load(uri)?;
        let (name, range, member, is_line, _) = Self::target(&doc, pos)?;
        let files = self.file_set(uri);
        let keys = self.meaning(&files, (&doc, doc.analysis.procedure_at(range.start, false)), &name, &range, member, is_line);
        let found = self.occurrences(&files, &keys, &name, is_line, Some(&doc));
        (!found.is_empty()).then(|| found.iter().map(|o| lt::DocumentHighlight { range: doc.range(&o.range), kind: None }).collect())
    }

    /// Where `files` have what the keys in `target` stand for; `name` is one name it goes
    /// by. With `only`, in that file alone.
    fn occurrences(&self, files: &[Rc<Doc>], target: &[Key], name: &str, is_line: bool, only: Option<&Doc>) -> Vec<Occurrence> {
        // The names it goes by: the one asked about; for a procedure also its
        // own (`Box_Add`) and what method syntax calls it (`b.Add`).
        let mut names = vec![name.to_ascii_uppercase()];
        for key in target {
            match key {
                Key::Def(file, at) => names.extend(
                    files
                        .iter()
                        .filter(|d| uri_key(&d.uri) == *file)
                        .flat_map(|d| d.analysis.symbols.iter())
                        .filter(|s| s.name_range.start == *at && matches!(s.kind, SymbolKind::Sub | SymbolKind::Function))
                        .map(|s| s.name.to_ascii_uppercase()),
                ),
                Key::Library(n) => names.push(n.clone()),
                Key::Free(..) => {}
            }
        }
        let methods: HashSet<String> = names.iter().flat_map(|n| n.match_indices('_').map(|(i, _)| base_name(&n[i + 1..]))).collect();
        let named = |seg: &str| {
            let su = seg.to_ascii_uppercase();
            let sb = base_name(seg);
            names.iter().any(|up| {
                let base = base_name(up);
                su == *up || (sb == base && !is_line && (base == *up || sb == su))
            })
        };
        let mut out = Vec::new();
        for d in files.iter().filter(|d| only.is_none_or(|o| same_doc(d, o))) {
            let declared: HashSet<usize> = d.analysis.symbols.iter().flat_map(|s| std::iter::once(s).chain(&s.children)).map(|s| s.name_range.start).collect();
            // One answer per name and block, as a name can occur thousands of
            // times; a `DEF FN` is a block of its own there for its parameters.
            let mut known: HashMap<(Option<usize>, bool, String), Vec<Key>> = HashMap::new();
            for r in &d.analysis.refs {
                if r.is_line_number != is_line {
                    continue;
                }
                // Match each dotted segment.
                for (i, (seg, seg_range)) in segments(&r.name, r.range.start).into_iter().enumerate() {
                    // after a dot, or after an index: `a(1).x`
                    let member = i > 0 || d.parse.text[..seg_range.start].ends_with(").");
                    if !(named(seg) || (member && methods.contains(&base_name(seg)))) {
                        continue;
                    }
                    let procedure = d.analysis.procedure_at(seg_range.start, false);
                    let meaning = || self.meaning(files, (d, procedure), seg, &seg_range, member, is_line);
                    let keys = if member || declared.contains(&seg_range.start) {
                        meaning()
                    } else {
                        known.entry((d.analysis.procedure_at(seg_range.start, true), r.is_type, seg.to_ascii_uppercase())).or_insert_with(meaning).clone()
                    };
                    if keys.iter().any(|k| target.contains(k)) {
                        out.push(Occurrence { doc: d.clone(), declared: declared.contains(&seg_range.start), range: seg_range });
                    }
                }
            }
            // Declarations whose name token is a keyword (rare) are not in refs.
        }
        out
    }

    pub fn hover(&self, uri: &str, pos: lt::Position) -> Option<lt::Hover> {
        let doc = self.load(uri)?;
        let (name, _, member, is_line, kind) = Self::target(&doc, pos)?;
        let files = self.file_set(uri);
        let at = (doc.as_ref(), doc.offset(pos));
        let (chain, call) = Self::chain_at(&doc, pos);
        let method = if member { self.method_of(&files, &chain, at) } else { None };
        let defs = match if member { Self::member_at(&files, &chain, at) } else { None } {
            Some(m) => vec![m],
            None if method.is_some() => vec![],
            None => self.definitions_of(&files, &name, member, is_line, at),
        };
        let value = if let Some(m) = method {
            match m {
                Method::User(d, s) => {
                    let file = d.path.as_deref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                    format!("```qbasic\n{}\n```\n`{call}` calls {} `{}` in {}", s.detail, kind_name(s.kind), s.name, file)
                }
                Method::Library(p) => {
                    let mut v = format!("```qbasic\n{}\n```\n`{call}` calls `{}` from **{}** (`$IMPORT:'{}'`)", p.syntax, p.name, p.module, p.module);
                    if !p.doc.is_empty() {
                        v.push_str(&format!("\n\n{}", p.doc));
                    }
                    v
                }
            }
        } else if let Some((d, s)) = defs.first() {
            let file = d.path.as_deref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            format!("```qbasic\n{}\n```\n{} `{}` in {}", s.detail, kind_name(s.kind), s.name, file)
        } else if kind == TokenKind::Keyword {
            let info = keywords::lookup(&name)?;
            let mut v = String::new();
            if !info.syntax.is_empty() {
                v.push_str(&format!("```qbasic\n{}\n```\n", info.syntax));
            }
            v.push_str(&format!("**{}** — {}", info.name, info.doc));
            v
        } else {
            let p = qb_syntax::library::lookup(&name)?;
            let mut v = format!("```qbasic\n{}\n```\n`{}` from **{}** (`$IMPORT:'{}'`)", p.syntax, p.name, p.module, p.module);
            if !p.doc.is_empty() {
                v.push_str(&format!("\n\n{}", p.doc));
            }
            v
        };
        Some(lt::Hover {
            contents: lt::HoverContents::Markup(lt::MarkupContent { kind: lt::MarkupKind::Markdown, value }),
            range: None,
        })
    }

    /// Members after `x.` when the TYPE or CLASS of `x` is known: its fields and
    /// methods, and the `T_Name` procedures that method syntax reaches. Elsewhere every symbol,
    /// keyword and library procedure; nothing when a typed `.` has no known
    /// receiver (a dotted variable name or a number).
    pub fn completion(&self, uri: &str, pos: lt::Position, dot_typed: bool) -> lt::CompletionResponse {
        let doc = self.load(uri);
        let at = doc.as_deref().map(|d| (d, d.offset(pos)));
        if let Some(at) = at {
            let chain = dotted_before(&at.0.parse.text, at.1);
            if let Some((_, recv)) = chain.split_last().filter(|(_, r)| !r.is_empty()) {
                let files = self.file_set(uri);
                if let Some(ty) = Self::receiver_type(&files, recv, at) {
                    return lt::CompletionResponse::Array(Self::members(&files, &ty));
                }
            }
        }
        if dot_typed { lt::CompletionResponse::Array(vec![]) } else { self.all_completions(uri, at) }
    }

    fn members(files: &[Rc<Doc>], ty: &str) -> Vec<lt::CompletionItem> {
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        for (_, m) in Self::type_members(files, ty) {
            // (a method its class has again hides the base class's)
            if seen.insert(base_name(&m.name)) {
                items.push(lt::CompletionItem {
                    label: m.name.clone(),
                    kind: Some(completion_kind(m.kind)),
                    detail: Some(m.detail.clone()),
                    ..Default::default()
                });
            }
        }
        let prefix = format!("{}_", ty.to_ascii_uppercase());
        // A call needs no type suffix, and the library docs write none.
        let method_label = |name: &str| strip_suffix(&name[prefix.len()..]).to_string();
        let is_method = |name: &str| name.len() > prefix.len() && name.to_ascii_uppercase().starts_with(&prefix);
        for d in files {
            for s in d.analysis.symbols.iter().filter(|s| matches!(s.kind, SymbolKind::Sub | SymbolKind::Function)) {
                if is_method(&s.name) && seen.insert(base_name(&method_label(&s.name))) {
                    items.push(lt::CompletionItem {
                        label: method_label(&s.name),
                        kind: Some(lt::CompletionItemKind::METHOD),
                        detail: Some(s.detail.clone()),
                        ..Default::default()
                    });
                }
            }
        }
        let mut libs: Vec<_> = qb_syntax::library::all().filter(|p| is_method(p.name)).collect();
        libs.sort_by(|a, b| a.name.cmp(b.name));
        for p in libs {
            if seen.insert(base_name(&method_label(p.name))) {
                items.push(lt::CompletionItem {
                    label: method_label(p.name),
                    kind: Some(lt::CompletionItemKind::METHOD),
                    detail: Some(format!("{} — {}", p.module, p.syntax)),
                    documentation: (!p.doc.is_empty()).then(|| lt::Documentation::String(p.doc.to_string())),
                    ..Default::default()
                });
            }
        }
        items
    }

    /// Every name seen at `at`: parameters and locals only inside their procedure.
    fn all_completions(&self, uri: &str, at: Option<(&Doc, usize)>) -> lt::CompletionResponse {
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        for d in self.file_set(uri) {
            let here = at.filter(|(ad, _)| same_doc(&d, ad)).map(|(_, off)| off);
            for s in &d.analysis.symbols {
                if s.kind == SymbolKind::LineNumber || (s.scope.is_some() && !here.is_some_and(|off| s.visible_at(off))) {
                    continue;
                }
                if seen.insert(s.name.to_ascii_uppercase()) {
                    items.push(lt::CompletionItem {
                        label: s.name.clone(),
                        kind: Some(completion_kind(s.kind)),
                        detail: Some(s.detail.clone()),
                        ..Default::default()
                    });
                }
            }
        }
        let mut kws: Vec<_> = keywords::all().collect();
        kws.sort_by(|a, b| a.name.cmp(&b.name));
        for k in kws {
            if !seen.insert(k.name.clone()) {
                continue;
            }
            items.push(lt::CompletionItem {
                label: k.name.clone(),
                kind: Some(match k.kind {
                    KeywordKind::BuiltinFunction => lt::CompletionItemKind::FUNCTION,
                    KeywordKind::BuiltinSub => lt::CompletionItemKind::METHOD,
                    KeywordKind::Type => lt::CompletionItemKind::TYPE_PARAMETER,
                    KeywordKind::Operator => lt::CompletionItemKind::OPERATOR,
                    KeywordKind::Statement => lt::CompletionItemKind::KEYWORD,
                }),
                detail: (!k.syntax.is_empty()).then(|| k.syntax.clone()),
                ..Default::default()
            });
        }
        let mut libs: Vec<_> = qb_syntax::library::all().collect();
        libs.sort_by(|a, b| a.name.cmp(b.name));
        for p in libs {
            let label = strip_suffix(p.name);
            if !seen.insert(label.to_ascii_uppercase()) {
                continue;
            }
            items.push(lt::CompletionItem {
                label: label.to_string(),
                kind: Some(if p.is_function { lt::CompletionItemKind::FUNCTION } else { lt::CompletionItemKind::METHOD }),
                detail: Some(format!("{} — {}", p.module, p.syntax)),
                documentation: (!p.doc.is_empty()).then(|| lt::Documentation::String(p.doc.to_string())),
                ..Default::default()
            });
        }
        lt::CompletionResponse::Array(items)
    }

    pub fn formatting(&self, uri: &str, opts: &lt::FormattingOptions) -> Option<Vec<lt::TextEdit>> {
        let doc = self.load(uri)?;
        let indent = if opts.insert_spaces { " ".repeat(opts.tab_size.clamp(1, 16) as usize) } else { "\t".into() };
        let fo = qb_fmt::Options { indent, ..qb_fmt::Options::default() };
        let out = qb_fmt::format(&doc.parse.text, &fo);
        if out == doc.parse.text {
            return Some(vec![]);
        }
        let end = doc.position(doc.parse.text.len());
        Some(vec![lt::TextEdit { range: lt::Range { start: lt::Position { line: 0, character: 0 }, end }, new_text: out }])
    }
}

/// Applies one change of a `didChange`: the text between two positions
/// (lines and UTF-16 columns, clamped to the text) replaced, or the whole
/// text when the change has no range.
pub fn apply_change(text: &mut String, range: Option<lt::Range>, new: &str) {
    let Some(r) = range else {
        *text = new.to_string();
        return;
    };
    let index = LineIndex::new(text);
    let start = index.offset(text, r.start.line, r.start.character);
    let end = index.offset(text, r.end.line, r.end.character).max(start);
    text.replace_range(start..end, new);
}

/// `p` with each part that does not exist matched in another letter case
/// (the compiler's ResolvePathCase$, for file systems that tell case apart);
/// `None` when a part has no match.
fn resolve_case(p: &Path) -> Option<PathBuf> {
    use std::path::Component;
    if p.is_file() {
        return Some(p.to_path_buf());
    }
    let parts: Vec<Component> = p.components().collect();
    let mut done = PathBuf::new();
    for (i, part) in parts.iter().enumerate() {
        let Component::Normal(name) = part else {
            done.push(part.as_os_str());
            continue;
        };
        let last = i + 1 == parts.len();
        let fits = |q: &Path| if last { q.is_file() } else { q.is_dir() };
        let exact = done.join(name);
        if fits(exact.as_path()) {
            done = exact;
            continue;
        }
        let want = name.to_str()?.to_lowercase();
        let dir = if done.as_os_str().is_empty() { Path::new(".") } else { done.as_path() };
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_str().is_some_and(|n| n.to_lowercase() == want))
            .map(|e| done.join(e.file_name()))
            .filter(|q| fits(q.as_path()))
            .collect();
        // (several names can differ only in case: the first in order, every time)
        found.sort();
        done = found.into_iter().next()?;
    }
    Some(done)
}

/// `p` with every `folder/..` taken out.
fn without_parents(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in p.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            part => out.push(part.as_os_str()),
        }
    }
    out
}

/// Splits a dotted name into segments with their byte ranges.
fn segments(name: &str, start: usize) -> Vec<(&str, Range<usize>)> {
    let mut v = Vec::new();
    let mut pos = 0;
    for seg in name.split('.') {
        v.push((seg, start + pos..start + pos + seg.len()));
        pos += seg.len() + 1;
    }
    v
}

/// Whether two loaded documents are the same file.
fn same_doc(a: &Doc, b: &Doc) -> bool {
    std::ptr::eq(a, b) || uri_key(&a.uri) == uri_key(&b.uri)
}

fn kind_name(k: SymbolKind) -> &'static str {
    match k {
        SymbolKind::Sub => "SUB",
        SymbolKind::Function => "FUNCTION",
        SymbolKind::Type => "TYPE",
        SymbolKind::Class => "CLASS",
        SymbolKind::Field => "field",
        SymbolKind::Method => "METHOD",
        SymbolKind::Const => "CONST",
        SymbolKind::Label => "label",
        SymbolKind::LineNumber => "line number",
        SymbolKind::Variable => "variable",
    }
}

fn completion_kind(k: SymbolKind) -> lt::CompletionItemKind {
    match k {
        SymbolKind::Sub | SymbolKind::Function => lt::CompletionItemKind::FUNCTION,
        SymbolKind::Type => lt::CompletionItemKind::STRUCT,
        SymbolKind::Class => lt::CompletionItemKind::CLASS,
        SymbolKind::Method => lt::CompletionItemKind::METHOD,
        SymbolKind::Field => lt::CompletionItemKind::FIELD,
        SymbolKind::Const => lt::CompletionItemKind::CONSTANT,
        SymbolKind::Label | SymbolKind::LineNumber => lt::CompletionItemKind::REFERENCE,
        SymbolKind::Variable => lt::CompletionItemKind::VARIABLE,
    }
}

fn symbol_kind(k: SymbolKind) -> lt::SymbolKind {
    match k {
        SymbolKind::Sub => lt::SymbolKind::METHOD,
        SymbolKind::Function => lt::SymbolKind::FUNCTION,
        SymbolKind::Type => lt::SymbolKind::STRUCT,
        SymbolKind::Class => lt::SymbolKind::CLASS,
        SymbolKind::Method => lt::SymbolKind::METHOD,
        SymbolKind::Field => lt::SymbolKind::FIELD,
        SymbolKind::Const => lt::SymbolKind::CONSTANT,
        SymbolKind::Label | SymbolKind::LineNumber => lt::SymbolKind::KEY,
        SymbolKind::Variable => lt::SymbolKind::VARIABLE,
    }
}

#[allow(deprecated)]
fn to_document_symbol(doc: &Doc, s: &Symbol) -> lt::DocumentSymbol {
    lt::DocumentSymbol {
        name: s.name.clone(),
        detail: Some(s.detail.clone()),
        kind: symbol_kind(s.kind),
        tags: None,
        deprecated: None,
        range: doc.range(&s.range),
        selection_range: doc.range(&s.name_range),
        children: (!s.children.is_empty()).then(|| s.children.iter().map(|c| to_document_symbol(doc, c)).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qb-lsp-unit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unc_includes_are_not_probed() {
        assert!(is_unc_like(r"\\host\share\x.bi"));
        assert!(is_unc_like("//host/share/x.bi"));
        assert!(is_unc_like(r"\\?\C:\x.bi"));
        assert!(is_unc_like(r"/\host\x.bi"));
        assert!(!is_unc_like("lib/x.bi"));
        assert!(!is_unc_like(r"C:\lib\x.bi"));
        assert!(!is_unc_like("/usr/lib/x.bi"));

        let dir = temp_dir("unc");
        let inc = dir.join("a.bi");
        std::fs::write(&inc, "CONST A = 1\n").unwrap();
        let main = Doc::new(path_to_uri(&dir.join("main.bas")), "");
        let server = Server::new();
        assert_eq!(server.resolve_include(&main, None, r"\\127.0.0.1\share\a.bi"), None);
        assert_eq!(server.resolve_include(&main, None, "//127.0.0.1/share/a.bi"), None);
        // Relative and plain absolute paths still resolve.
        assert!(server.resolve_include(&main, None, "a.bi").is_some());
        assert!(server.resolve_include(&main, None, inc.to_str().unwrap()).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The compiler's order: the including file's folder, the main file's
    /// folder, then the workspace folder.
    #[test]
    fn include_search_order() {
        let dir = temp_dir("order");
        let (lib, root) = (dir.join("lib"), dir.join("root"));
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(dir.join("both.bi"), "").unwrap();
        std::fs::write(lib.join("both.bi"), "").unwrap();
        std::fs::write(dir.join("main_only.bi"), "").unwrap();
        std::fs::write(root.join("root_only.bi"), "").unwrap();
        let inc = Doc::new(path_to_uri(&lib.join("inc.bi")), "");
        let mut server = Server::new();
        let key = |u: Option<String>| u.map(|u| uri_key(&u));
        // the including file's folder first
        assert_eq!(key(server.resolve_include(&inc, Some(dir.as_path()), "both.bi")), Some(uri_key(&path_to_uri(&lib.join("both.bi")))));
        // then the main file's folder
        assert_eq!(key(server.resolve_include(&inc, Some(dir.as_path()), "main_only.bi")), Some(uri_key(&path_to_uri(&dir.join("main_only.bi")))));
        // the workspace folder last, and only when the server knows it
        assert_eq!(server.resolve_include(&inc, Some(dir.as_path()), "root_only.bi"), None);
        server.set_roots(vec![root.clone()]);
        assert_eq!(key(server.resolve_include(&inc, Some(dir.as_path()), "root_only.bi")), Some(uri_key(&path_to_uri(&root.join("root_only.bi")))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An include that is open and not saved yet is used, also when the
    /// source names it in another letter case.
    #[test]
    fn open_unsaved_include_is_used() {
        let dir = temp_dir("open");
        let main_uri = path_to_uri(&dir.join("main.bas"));
        let inc_uri = path_to_uri(&dir.join("new.bi"));
        let mut server = Server::new();
        let open = |server: &mut Server, uri: &str, text: &str| {
            let n = Notification::new("textDocument/didOpen".into(), serde_json::json!({"textDocument": {"uri": uri, "languageId": "qbasic", "version": 1, "text": text}}));
            server.notification(n)
        };
        open(&mut server, &inc_uri, "SUB Fresh\nEND SUB\n");
        let out = open(&mut server, &main_uri, "'$INCLUDE: 'NEW.BI'\nFresh\n");
        let diags = &out[0].params["diagnostics"];
        assert!(diags.as_array().unwrap().is_empty(), "{diags}");
        let def = server.definition(&main_uri, lt::Position { line: 1, character: 1 });
        assert_eq!(def.len(), 1, "{def:?}");
        assert_eq!(uri_key(def[0].uri.as_str()), uri_key(&inc_uri));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An include named through `..` is the file that is open in the editor.
    #[test]
    fn include_through_a_parent_folder() {
        assert_eq!(without_parents(Path::new("a/b/../c/./x.bi")), Path::new("a/c/x.bi"));
        assert_eq!(without_parents(Path::new("../x.bi")), Path::new("../x.bi"));
        let dir = temp_dir("parent");
        std::fs::create_dir_all(dir.join("games")).unwrap();
        std::fs::write(dir.join("inc.bi"), "").unwrap();
        let mut server = Server::new();
        let inc_uri = path_to_uri(&dir.join("inc.bi"));
        let main_uri = path_to_uri(&dir.join("games").join("main.bas"));
        for (uri, text) in [(&inc_uri, "SUB Fresh\nEND SUB\n"), (&main_uri, "'$INCLUDE: '../inc.bi'\nFresh\n")] {
            server.notification(Notification::new("textDocument/didOpen".into(), serde_json::json!({"textDocument": {"uri": uri, "languageId": "qbasic", "version": 1, "text": text}})));
        }
        let def = server.definition(&main_uri, lt::Position { line: 1, character: 1 });
        assert_eq!(def.iter().map(|l| uri_key(l.uri.as_str())).collect::<Vec<_>>(), [uri_key(&inc_uri)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A disk check is reused between keystrokes and dropped when a document is saved.
    #[test]
    fn include_checks_are_reused_until_a_save() {
        let dir = temp_dir("probe");
        let main_uri = path_to_uri(&dir.join("main.bas"));
        let mut server = Server::new();
        let note = |m: &str, p: serde_json::Value| Notification::new(m.into(), p);
        let out = server.notification(note("textDocument/didOpen", serde_json::json!({"textDocument": {"uri": main_uri, "languageId": "qbasic", "version": 1, "text": "'$INCLUDE: 'late.bi'\n"}})));
        assert_eq!(out[0].params["diagnostics"].as_array().unwrap().len(), 1);
        assert_eq!(server.probes.borrow().len(), 1);
        std::fs::write(dir.join("late.bi"), "").unwrap();
        // a keystroke right after reuses the check (the file made meanwhile is not seen yet)
        let change = serde_json::json!({"textDocument": {"uri": main_uri, "version": 2}, "contentChanges": [{"text": "'$INCLUDE: 'late.bi'\n\n"}]});
        let out = server.notification(note("textDocument/didChange", change));
        assert_eq!(out[0].params["diagnostics"].as_array().unwrap().len(), 1);
        // a save looks again
        let out = server.notification(note("textDocument/didSave", serde_json::json!({"textDocument": {"uri": main_uri}})));
        assert!(out[0].params["diagnostics"].as_array().unwrap().is_empty(), "{:?}", out[0].params);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Off Windows a name in another letter case is found on disk.
    #[test]
    fn include_in_another_letter_case() {
        let dir = temp_dir("case");
        std::fs::create_dir_all(dir.join("Lib")).unwrap();
        std::fs::write(dir.join("Lib").join("Inc.BI"), "").unwrap();
        let found = resolve_case(&dir.join("lib").join("inc.bi")).expect("found in another case");
        assert!(found.is_file());
        if cfg!(target_os = "linux") {
            assert!(found.ends_with(Path::new("Lib").join("Inc.BI")), "{}", found.display());
        }
        assert_eq!(resolve_case(&dir.join("lib").join("missing.bi")), None);
        let main = Doc::new(path_to_uri(&dir.join("main.bas")), "");
        assert!(Server::new().resolve_include(&main, None, "LIB/inc.bi").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranged_changes_use_utf16_positions() {
        let pos = |line, character| lt::Position { line, character };
        let range = |a, b| Some(lt::Range { start: a, end: b });
        // "😀" is two UTF-16 units, "ก" one (three bytes in UTF-8)
        let mut t = "a😀b\r\nกข\nend".to_string();
        apply_change(&mut t, range(pos(0, 3), pos(0, 4)), "B");
        assert_eq!(t, "a😀B\r\nกข\nend");
        apply_change(&mut t, range(pos(1, 1), pos(1, 2)), "ค");
        assert_eq!(t, "a😀B\r\nกค\nend");
        // insertion, a range over a line break, and a column past the line end
        apply_change(&mut t, range(pos(2, 0), pos(2, 0)), ">");
        assert_eq!(t, "a😀B\r\nกค\n>end");
        apply_change(&mut t, range(pos(0, 99), pos(1, 0)), " ");
        assert_eq!(t, "a😀B กค\n>end");
        // past the last line: the end of the text
        apply_change(&mut t, range(pos(9, 0), pos(9, 0)), "!");
        assert_eq!(t, "a😀B กค\n>end!");
        apply_change(&mut t, None, "new");
        assert_eq!(t, "new");
    }

    #[test]
    fn incremental_did_change() {
        let mut server = Server::new();
        let uri = "untitled:inc";
        server.notification(Notification::new("textDocument/didOpen".into(), serde_json::json!({"textDocument": {"uri": uri, "languageId": "qbasic", "version": 1, "text": "PRINT 1\nEND IF\n"}})));
        let change = serde_json::json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [
            {"range": {"start": {"line": 1, "character": 0}, "end": {"line": 2, "character": 0}}, "text": ""},
            {"range": {"start": {"line": 0, "character": 6}, "end": {"line": 0, "character": 7}}, "text": "42"},
        ]});
        let out = server.notification(Notification::new("textDocument/didChange".into(), change));
        assert_eq!(server.docs[&uri_key(uri)].parse.text, "PRINT 42\n");
        assert!(out[0].params["diagnostics"].as_array().unwrap().is_empty(), "{:?}", out[0].params);
    }

    #[test]
    fn bodies_that_are_not_messages_get_an_error_reply() {
        let e = parse_body(b"{nope").unwrap_err();
        assert_eq!((e["id"].clone(), e["error"]["code"].clone()), (serde_json::Value::Null, serde_json::json!(-32700)));
        let e = parse_body(b"[1, 2]").unwrap_err();
        assert_eq!((e["id"].clone(), e["error"]["code"].clone()), (serde_json::Value::Null, serde_json::json!(-32600)));
        // a request with a usable id but a bad shape is answered under its id
        let e = parse_body(br#"{"jsonrpc": "2.0", "id": 7, "method": 5}"#).unwrap_err();
        assert_eq!((e["id"].clone(), e["error"]["code"].clone()), (serde_json::json!(7), serde_json::json!(-32600)));
        assert!(parse_body(br#"{"jsonrpc": "2.0", "id": 1, "method": "shutdown"}"#).is_ok());
        assert!(parse_body(br#"{"jsonrpc": "2.0", "method": "initialized", "params": {}}"#).is_ok());
    }

    #[test]
    fn workspace_folders_from_initialize() {
        let (a, b) = (path_to_uri(&std::env::temp_dir().join("ws-a")), path_to_uri(&std::env::temp_dir().join("ws-b")));
        let roots = workspace_roots(&serde_json::json!({"rootUri": a, "workspaceFolders": [{"uri": b, "name": "b"}, {"uri": a, "name": "a"}]}));
        assert_eq!(roots, vec![uri_to_path(&b).unwrap(), uri_to_path(&a).unwrap()]);
        assert!(workspace_roots(&serde_json::json!({"rootUri": null})).is_empty());
        assert_eq!(workspace_roots(&serde_json::json!({"rootPath": "/x"})), vec![PathBuf::from("/x")]);
    }

    /// References follow the rules of go-to-definition: a parameter or local is
    /// not the module's name, and a TYPE field is not a variable of its name.
    #[test]
    fn references_keep_to_scope_and_members() {
        let src = "TYPE P\n  x AS LONG\nEND TYPE\nTYPE Q\n  x AS LONG\nEND TYPE\nDIM SHARED n AS LONG\nDIM p AS P, q AS Q, x AS LONG\nx = 1: p.x = 2: q.x = 3: n = 4\nCALL s(x)\nSUB s (n AS LONG)\n  n = n + p.x\n  k = 1\nEND SUB\nSUB t\n  SHARED x\n  k = x + n\nEND SUB\nTYPE Box\n  w AS LONG\nEND TYPE\nSUB Box_Grow (b AS Box)\nEND SUB\nDIM b AS Box\nb.Grow\nCALL Box_Grow(b)\n";
        let mut server = Server::new();
        let uri = "untitled:refs";
        server.notification(Notification::new("textDocument/didOpen".into(), serde_json::json!({"textDocument": {"uri": uri, "languageId": "qbasic", "version": 1, "text": src}})));
        // (line, column) of each reference to what is at a position
        let refs = |line: u32, character: u32| -> Vec<(u32, u32)> {
            let mut v: Vec<(u32, u32)> = server.references(uri, lt::Position { line, character }, true).iter().map(|l| (l.range.start.line, l.range.start.character)).collect();
            v.sort_unstable();
            v
        };
        // the variable x: not P.x or Q.x; the SHARED x of t is it
        let variable = vec![(7, 20), (8, 0), (9, 7), (15, 9), (16, 6)];
        assert_eq!(refs(8, 0), variable);
        assert_eq!(refs(16, 6), variable);
        // the field P.x, from a use and from its declaration
        let field = vec![(1, 2), (8, 9), (11, 12)];
        assert_eq!(refs(8, 9), field);
        assert_eq!(refs(1, 2), field);
        assert_eq!(refs(4, 2), vec![(4, 2), (8, 18)]);
        // the module's n and the parameter n of s
        assert_eq!(refs(8, 25), vec![(6, 11), (8, 25), (16, 10)]);
        assert_eq!(refs(11, 2), vec![(10, 7), (11, 2), (11, 6)]);
        // an undeclared name is local to its procedure
        assert_eq!(refs(12, 2), vec![(12, 2)]);
        assert_eq!(refs(16, 2), vec![(16, 2)]);
        // a procedure and its method calls
        let grow = vec![(21, 4), (24, 2), (25, 5)];
        assert_eq!(refs(21, 4), grow);
        assert_eq!(refs(24, 2), grow);
    }

    /// (line, column) of each reference to what is at a position of `src`.
    fn refs_in(src: &str, line: u32, character: u32) -> Vec<(u32, u32)> {
        let mut server = Server::new();
        let uri = "untitled:refs";
        server.notification(Notification::new("textDocument/didOpen".into(), serde_json::json!({"textDocument": {"uri": uri, "languageId": "qbasic", "version": 1, "text": src}})));
        let mut v: Vec<(u32, u32)> = server.references(uri, lt::Position { line, character }, true).iter().map(|l| (l.range.start.line, l.range.start.character)).collect();
        v.sort_unstable();
        v
    }

    /// A parameter of a `DEF FN` block is not the module's variable of its
    /// name, though the block shares the module's other variables.
    #[test]
    fn references_keep_def_fn_parameters_apart() {
        let src = "DEF FNsq (x)\n  FNsq = x * x\nEND DEF\nx = 3\nPRINT FNsq(x)\n";
        let module = vec![(3, 0), (4, 11)];
        assert_eq!(refs_in(src, 3, 0), module);
        assert_eq!(refs_in(src, 4, 11), module);
        let parameter = vec![(0, 10), (1, 9), (1, 13)];
        assert_eq!(refs_in(src, 0, 10), parameter);
        assert_eq!(refs_in(src, 1, 13), parameter);
    }

    /// Members of a receiver nothing declares are told apart by name, also
    /// when one name ends like a method of the other (`my_x` and `x`).
    #[test]
    fn references_of_undeclared_members_keep_their_name() {
        let src = "b.my_x = 1\nb.x = 2\nPRINT b.my_x\n";
        assert_eq!(refs_in(src, 0, 2), vec![(0, 2), (2, 8)]);
        assert_eq!(refs_in(src, 1, 2), vec![(1, 2)]);
    }

    const CLASSES: &str = "'$IMPORT:'oop.class'
CLASS Shape
  AS LONG x, y
  METHOD Move (by AS LONG)
    DIM k AS LONG
    k = by: ME.x = ME.x + k
  END METHOD
END CLASS
CLASS Circle EXTENDS Shape
  r AS LONG
  CONSTRUCTOR (by AS LONG)
    ME.r = by
  END CONSTRUCTOR
  FUNCTION Area& (n AS LONG)
    Area& = ME.r * n
  END FUNCTION
END CLASS
DIM c AS Circle, s AS Shape
c.Move 3
PRINT c.Area&(2); c.r; c.x
by = 1
SUB Move
END SUB
";

    fn open(src: &str) -> Server {
        let mut server = Server::new();
        server.notification(Notification::new("textDocument/didOpen".into(), serde_json::json!({"textDocument": {"uri": "untitled:c", "languageId": "qbasic", "version": 1, "text": src}})));
        server
    }

    #[test]
    fn classes_are_symbols_with_members() {
        let server = open(CLASSES);
        assert!(server.docs[&uri_key("untitled:c")].parse.diagnostics.is_empty());
        let symbols = server.document_symbols("untitled:c");
        let tree: Vec<(String, Vec<String>)> = symbols.iter().map(|s| (s.name.clone(), s.children.iter().flatten().map(|c| c.name.clone()).collect())).collect();
        let own = |n: &str, c: &[&str]| (n.to_string(), c.iter().map(|c| c.to_string()).collect::<Vec<_>>());
        assert_eq!(tree, vec![own("Shape", &["x", "y", "Move"]), own("Circle", &["r", "CONSTRUCTOR", "Area&"]), own("Move", &[])]);
        assert_eq!(symbols[0].kind, lt::SymbolKind::CLASS);
        assert_eq!(symbols[0].children.as_ref().unwrap()[2].kind, lt::SymbolKind::METHOD);
    }

    #[test]
    fn properties_static_members_and_super_have_members() {
        let src = "CLASS Base
  n AS LONG
  STATIC count AS LONG = 1
  PROPERTY GET Size AS LONG
    Size = ME.n
  END PROPERTY
END CLASS
CLASS Part EXTENDS Base
  STATIC FUNCTION Make (n AS LONG) AS Part
    Make = NEW Part
  END FUNCTION
  METHOD Next () AS Base
    PRINT SUPER.Size
  END METHOD
END CLASS
DIM p AS NEW Part
PRINT p.Size; Part.count
";
        let server = open(src);
        assert!(server.docs[&uri_key("untitled:c")].parse.diagnostics.is_empty());
        let labels = |line, character| -> Vec<String> {
            match server.completion("untitled:c", lt::Position { line, character }, true) {
                lt::CompletionResponse::Array(a) => a.into_iter().map(|i| i.label).collect(),
                lt::CompletionResponse::List(l) => l.items.into_iter().map(|i| i.label).collect(),
            }
        };
        let base = ["n", "count", "Size"];
        assert_eq!(labels(12, 16), base, "SUPER.");
        assert_eq!(labels(16, 8), ["Make", "Next", "n", "count", "Size"], "a variable AS NEW Part");
        assert_eq!(labels(16, 19), ["Make", "Next", "n", "count", "Size"], "the class");
        let def = |line, character| -> Vec<(u32, u32)> {
            server.definition("untitled:c", lt::Position { line, character }).iter().map(|l| (l.range.start.line, l.range.start.character)).collect()
        };
        assert_eq!(def(16, 9), vec![(3, 15)]);
        assert_eq!(def(16, 20), vec![(2, 9)]);
    }

    #[test]
    fn class_members_are_completed_and_found() {
        let server = open(CLASSES);
        let labels = |line, character| -> Vec<String> {
            match server.completion("untitled:c", lt::Position { line, character }, true) {
                lt::CompletionResponse::Array(a) => a.into_iter().map(|i| i.label).collect(),
                lt::CompletionResponse::List(l) => l.items.into_iter().map(|i| i.label).collect(),
            }
        };
        // `c.`: its own members, then the base class's
        assert_eq!(labels(18, 2), vec!["r", "CONSTRUCTOR", "Area&", "x", "y", "Move"]);
        // `ME.` in a method: the class it is in
        assert_eq!(labels(5, 15), vec!["x", "y", "Move"]);
        assert_eq!(labels(14, 15), vec!["r", "CONSTRUCTOR", "Area&", "x", "y", "Move"]);
        let def = |line, character| -> Vec<(u32, u32)> {
            server.definition("untitled:c", lt::Position { line, character }).iter().map(|l| (l.range.start.line, l.range.start.character)).collect()
        };
        assert_eq!(def(18, 2), vec![(3, 9)], "c.Move, not SUB Move");
        assert_eq!(def(19, 9), vec![(13, 11)]);
        assert_eq!(def(19, 20), vec![(9, 2)]);
        assert_eq!(def(19, 25), vec![(2, 10)], "a field of the base class");
        assert_eq!(def(5, 15), vec![(2, 10)]);
        assert_eq!(def(17, 9), vec![(8, 6)], "the class");
        let hover = |line, character| match server.hover("untitled:c", lt::Position { line, character }).unwrap().contents {
            lt::HoverContents::Markup(m) => m.value,
            _ => unreachable!(),
        };
        assert!(hover(18, 3).contains("METHOD Move (by AS LONG)"), "{}", hover(18, 3));
        assert!(hover(19, 9).contains("FUNCTION Area& (n AS LONG)"), "{}", hover(19, 9));
    }

    /// Parameters and locals of a method are its own; a member is told from a
    /// procedure or a member of another class of its name.
    #[test]
    fn references_in_classes() {
        assert_eq!(refs_in(CLASSES, 3, 15), vec![(3, 15), (5, 8)], "by of Move");
        assert_eq!(refs_in(CLASSES, 11, 11), vec![(10, 15), (11, 11)], "by of the constructor");
        assert_eq!(refs_in(CLASSES, 20, 0), vec![(20, 0)], "by of the module");
        assert_eq!(refs_in(CLASSES, 5, 4), vec![(4, 8), (5, 4), (5, 26)], "k");
        assert_eq!(refs_in(CLASSES, 13, 11), vec![(13, 11), (14, 4), (19, 8)], "a function and its result");
        assert_eq!(refs_in(CLASSES, 3, 9), vec![(3, 9), (18, 2)]);
        assert_eq!(refs_in(CLASSES, 18, 2), vec![(3, 9), (18, 2)]);
        assert_eq!(refs_in(CLASSES, 21, 4), vec![(21, 4)]);
        assert_eq!(refs_in(CLASSES, 2, 10), vec![(2, 10), (5, 15), (5, 22), (19, 25)]);
    }

    /// `try` and `enum` are names where they open no block.
    #[test]
    fn names_that_are_block_words_elsewhere() {
        let src = "DIM try AS LONG\ntry = 1\nTRY\nPRINT try\nEND TRY\n";
        assert_eq!(refs_in(src, 1, 0), vec![(0, 4), (1, 0), (3, 6)]);
    }

    /// The time to find every use of a name grows with the program, not with its square:
    /// this took minutes.
    #[test]
    fn references_in_a_program_of_many_procedures() {
        let mut src = "TYPE P\n  x AS LONG\nEND TYPE\nDIM SHARED g AS P\n".to_string();
        for i in 0..20_000 {
            src.push_str(&format!("SUB s{i} (b AS P)\n  DIM a AS LONG\n  a = b.x + g.x\nEND SUB\n"));
        }
        let start = Instant::now();
        assert_eq!(refs_in(&src, 6, 2).len(), 2);
        assert_eq!(refs_in(&src, 1, 2).len(), 40_001);
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", start.elapsed());
    }

    /// Diagnostics of a long line with an error every few bytes.
    #[test]
    fn many_errors_on_one_line() {
        let mut server = Server::new();
        let text = "é = 1 : \x01 : ".repeat(20_000);
        let out = server.notification(Notification::new("textDocument/didOpen".into(), serde_json::json!({"textDocument": {"uri": "untitled:long", "languageId": "qbasic", "version": 1, "text": text}})));
        assert!(out[0].params["diagnostics"].as_array().unwrap().len() >= 20_000);
    }

    #[test]
    fn disk_files_cached_until_changed() {
        let dir = temp_dir("cache");
        let inc = dir.join("a.bi");
        std::fs::write(&inc, "CONST A = 1\n").unwrap();
        let uri = path_to_uri(&inc);
        let server = Server::new();
        let first = server.load(&uri).unwrap();
        let again = server.load(&uri).unwrap();
        assert!(Rc::ptr_eq(&first, &again), "unchanged file is re-parsed");
        std::fs::write(&inc, "CONST A = 1\nCONST BB = 2\n").unwrap();
        let changed = server.load(&uri).unwrap();
        assert!(!Rc::ptr_eq(&first, &changed), "changed file served from cache");
        assert!(changed.parse.text.contains("BB"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
