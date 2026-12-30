//! Models from the Hugging Face Hub (`hf:owner/repo/file` and `hf:owner/repo`),
//! downloaded once into a cache folder and used from there afterwards.
//!
//! A file is written to `<name>.part` and renamed only when it is complete, so a
//! file under its real name is always whole: finding it is all the check a
//! cached model needs (no network, a single metadata lookup). An interrupted
//! download is resumed with a `Range` request. The body goes to disk chunk by
//! chunk as it arrives; the file is never held in memory.

// a browser build has no network: only the cache lookups are used there
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::cell::RefCell;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use sha2::Digest;

/// What an `hf:` reference names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubRef {
    /// One file of a repository (`file` may contain `/`).
    File { repo: String, file: String, revision: String },
    /// The model files of a repository (configuration, tokenizer, safetensors).
    Repo { repo: String, revision: String },
}

/// The error for a model that needs the user's Hugging Face account.
pub const GATED: &str = "this model needs a Hugging Face account: accept its license on huggingface.co and set HF_TOKEN";

/// Short names for models worth starting with: (name, hf reference, description).
static ALIASES: [(&str, &str, &str); 4] = [
    (
        "qwen-0.5b",
        "hf:Qwen/Qwen2.5-0.5B-Instruct-GGUF/qwen2.5-0.5b-instruct-q4_k_m.gguf",
        "Qwen2.5 0.5B Instruct, ~0.5 GB, fast, OK Thai",
    ),
    (
        "qwen-1.5b",
        "hf:Qwen/Qwen2.5-1.5B-Instruct-GGUF/qwen2.5-1.5b-instruct-q4_k_m.gguf",
        "Qwen2.5 1.5B Instruct, ~1.1 GB, better answers, OK Thai",
    ),
    (
        "llama-1b",
        "hf:bartowski/Llama-3.2-1B-Instruct-GGUF/Llama-3.2-1B-Instruct-Q4_K_M.gguf",
        "Llama 3.2 1B Instruct, ~0.8 GB, fast, OK Thai",
    ),
    (
        "llama-3b",
        "hf:bartowski/Llama-3.2-3B-Instruct-GGUF/Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        "Llama 3.2 3B Instruct, ~2.0 GB, best of these, slower",
    ),
];

/// The hf reference of short name `name` (any letter case).
pub fn alias(name: &str) -> Option<&'static str> {
    let name = name.trim();
    ALIASES.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(name)).map(|(_, r, _)| *r)
}

/// Every short name: (name, hf reference, description).
pub fn aliases() -> &'static [(&'static str, &'static str, &'static str)] {
    &ALIASES
}

/// One part of a repository name or a revision: letters, digits, `-`, `_`, `.`,
/// and not `.` or `..` (it becomes a folder name).
fn plain_name(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Parses `hf:owner/repo/path/to/file` or `hf:owner/repo`; the repository may
/// carry `@revision` (`hf:owner/repo@v1/file`), otherwise the revision is `main`.
pub fn parse_ref(s: &str) -> Result<HubRef, String> {
    let s = s.trim();
    let bad = |why: &str| format!("bad Hugging Face reference \"{s}\": {why} (expected hf:owner/repo or hf:owner/repo/file)");
    let rest = s.get(..3).filter(|p| p.eq_ignore_ascii_case("hf:")).map(|_| &s[3..]).ok_or_else(|| bad("it must start with hf:"))?;
    let mut parts = rest.split('/');
    let owner = parts.next().unwrap_or("");
    let name = parts.next().ok_or_else(|| bad("the repository name is missing"))?;
    let (name, revision) = match name.split_once('@') {
        Some((n, r)) => (n, r),
        None => (name, "main"),
    };
    // (no "--" either: the cache folder of owner/repo is owner--repo, so a--b/c
    // and a/b--c would share one; the Hub does not allow "--" in these names)
    if !plain_name(owner) || !plain_name(name) || owner.contains("--") || name.contains("--") {
        return Err(bad("owner and repository are letters, digits, '-', '_' and '.', without \"--\""));
    }
    if !plain_name(revision) {
        return Err(bad("the revision after '@' is letters, digits, '-', '_' and '.'"));
    }
    let file: Vec<&str> = parts.collect();
    let repo = format!("{owner}/{name}");
    let revision = revision.to_string();
    if file.is_empty() || file == [""] {
        return Ok(HubRef::Repo { repo, revision });
    }
    let file = file.join("/");
    if !safe_file_path(&file) {
        return Err(bad("the file path has an empty, '.', '..' or ':' part"));
    }
    Ok(HubRef::File { repo, file, revision })
}

/// True for a file path inside a repository (parts separated by `/`) that stays
/// below the folder it is joined to on every system: no empty, `.` or `..` part,
/// no `\` (a separator on Windows), no `:` (a drive or stream on Windows), and
/// each part one plain name to the path parser too. The Hub's file list is
/// checked with it as well as the program's references: a server could name a
/// file `..\..\x.safetensors` or `C:\x.safetensors`.
fn safe_file_path(file: &str) -> bool {
    !file.is_empty()
        && file.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.contains(['\\', ':', '\0'])
                && matches!(Path::new(p).components().collect::<Vec<_>>()[..], [Component::Normal(_)])
        })
}

/// Where downloaded models are kept: `QBNEX_MODELS` when set; otherwise
/// `%LOCALAPPDATA%\QBNex\models` on Windows, `~/Library/Caches/QBNex/models` on
/// macOS and `$XDG_CACHE_HOME/qbnex/models` (or `~/.cache/qbnex/models`) elsewhere.
pub fn cache_dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(p) = var("QBNEX_MODELS") {
        return p;
    }
    let home = var("HOME").or_else(|| var("USERPROFILE"));
    if cfg!(windows) {
        if let Some(p) = var("LOCALAPPDATA") {
            return p.join("QBNex").join("models");
        }
        return home.map_or_else(std::env::temp_dir, |h| h.join("AppData").join("Local")).join("QBNex").join("models");
    }
    if cfg!(target_os = "macos") {
        if let Some(h) = home {
            return h.join("Library").join("Caches").join("QBNex").join("models");
        }
    } else if let Some(x) = var("XDG_CACHE_HOME").filter(|p| p.is_absolute()) {
        return x.join("qbnex").join("models");
    } else if let Some(h) = home {
        return h.join(".cache").join("qbnex").join("models");
    }
    PathBuf::from("qbnex-models")
}

/// The Hub address (`QBNEX_HF_ENDPOINT`, for tests and mirrors).
fn endpoint() -> String {
    std::env::var("QBNEX_HF_ENDPOINT").ok().filter(|e| !e.trim().is_empty()).map_or_else(
        || "https://huggingface.co".to_string(),
        |e| e.trim().trim_end_matches('/').to_string(),
    )
}

/// The local folder of a repository at a revision.
fn repo_dir(repo: &str, revision: &str) -> PathBuf {
    cache_dir().join(repo.replacen('/', "--", 1)).join(revision)
}

/// `file` (with `/`) under `dir`; checked again here because a path that leaves
/// `dir` must never be written, whoever built the reference.
fn under(dir: &Path, file: &str) -> Result<PathBuf, String> {
    if !safe_file_path(file) {
        return Err(format!("unsafe file name from Hugging Face: {file:?}"));
    }
    Ok(file.split('/').fold(dir.to_path_buf(), |p, s| p.join(s)))
}

/// Marks a repository whose model files are all downloaded.
const COMPLETE: &str = ".complete";

/// The local path of `r` when it is already complete in the cache (no network).
pub fn cached(r: &HubRef) -> Option<PathBuf> {
    match r {
        HubRef::File { repo, file, revision } => under(&repo_dir(repo, revision), file).ok().filter(|p| p.is_file()),
        HubRef::Repo { repo, revision } => {
            let dir = repo_dir(repo, revision);
            dir.join(COMPLETE).is_file().then_some(dir)
        }
    }
}

/// The local file or folder of `r`, downloaded first when the cache does not
/// have it complete. `progress` counts the bytes on disk so far and `total`
/// the bytes expected (0 while unknown); both may be read from another thread.
pub fn fetch(r: &HubRef, progress: &AtomicU64, total: &AtomicU64) -> Result<PathBuf, String> {
    if let Some(p) = cached(r) {
        if let Ok(m) = fs::metadata(&p)
            && m.is_file()
        {
            total.store(m.len(), Ordering::Relaxed);
            progress.store(m.len(), Ordering::Relaxed);
        }
        return Ok(p);
    }
    // a browser build answers as HTTP does there
    #[cfg(target_arch = "wasm32")]
    {
        crate::http::request("GET", &endpoint(), "", &[], 0).map(|_| PathBuf::new())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        download_ref(r, progress, total)
    }
}

fn download_ref(r: &HubRef, progress: &AtomicU64, total: &AtomicU64) -> Result<PathBuf, String> {
    progress.store(0, Ordering::Relaxed);
    total.store(0, Ordering::Relaxed);
    let ep = endpoint();
    match r {
        HubRef::File { repo, file, revision } => {
            let dest = under(&repo_dir(repo, revision), file)?;
            download(&file_url(&ep, repo, revision, file), &dest, repo, file, progress, total, None)?;
            Ok(dest)
        }
        HubRef::Repo { repo, revision } => fetch_repo(&ep, repo, revision, progress, total),
    }
}

/// Files of a repository that make up a model.
fn is_model_file(name: &str) -> bool {
    const NAMES: [&str; 7] = [
        "config.json",
        "generation_config.json",
        "tokenizer.json",
        "tokenizer_config.json",
        "vocab.json",
        "merges.txt",
        "model.safetensors.index.json",
    ];
    !name.contains('/') && safe_file_path(name) && (NAMES.contains(&name) || name.ends_with(".safetensors"))
}

/// A file in the list of a repository.
struct RepoFile {
    name: String,
    size: Option<u64>,
    /// The SHA-256 of a file in large file storage.
    sha256: Option<String>,
    /// The git object id of any other file.
    blob: Option<String>,
}

impl RepoFile {
    fn of(v: &serde_json::Value) -> Option<RepoFile> {
        let text = |v: &serde_json::Value| v.as_str().map(str::to_string);
        let large = v["lfs"].is_object();
        Some(RepoFile {
            name: text(&v["rfilename"])?,
            size: v["size"].as_u64(),
            sha256: text(&v["lfs"]["sha256"]),
            // of a large file, this is the id of the pointer git keeps in its place
            blob: text(&v["blobId"]).filter(|_| !large),
        })
    }

    /// Whether the file at `path`, of `len` bytes, is this one, as far as the list tells.
    fn is_at(&self, path: &Path, len: u64) -> bool {
        if self.size.is_some_and(|s| s != len) {
            return false;
        }
        match (&self.sha256, &self.blob) {
            (Some(want), _) => hash_file(sha2::Sha256::new(), path).is_ok_and(|h| h.eq_ignore_ascii_case(want)),
            (None, Some(want)) => {
                let start = sha1::Sha1::new_with_prefix(format!("blob {len}\0"));
                hash_file(start, path).is_ok_and(|h| h.eq_ignore_ascii_case(want))
            }
            (None, None) => true,
        }
    }
}

/// `hash` over the contents of a file (gigabytes), as lower-case hex.
fn hash_file(mut hash: impl Digest, path: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(path)?;
    let mut buf = vec![0; 1 << 20];
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(hex::encode(hash.finalize())),
            n => hash.update(&buf[..n]),
        }
    }
}

fn fetch_repo(ep: &str, repo: &str, revision: &str, progress: &AtomicU64, total: &AtomicU64) -> Result<PathBuf, String> {
    let url = format!("{ep}/api/models/{repo}/revision/{}?blobs=true", encode(revision));
    let resp = crate::http::request("GET", &url, &auth_headers(), &[], 30_000)?;
    if !(200..300).contains(&resp.status) {
        return Err(status_error(resp.status, &resp.headers, repo, None));
    }
    let info: serde_json::Value = serde_json::from_slice(&resp.body).map_err(|e| format!("bad file list from Hugging Face for {repo}: {e}"))?;
    let files: Vec<RepoFile> = info["siblings"].as_array().into_iter().flatten().filter_map(RepoFile::of).filter(|f| is_model_file(&f.name)).collect();
    if !files.iter().any(|f| f.name.ends_with(".safetensors")) {
        return Err(format!("{repo} has no .safetensors model files; give one file instead (hf:{repo}/<file>)"));
    }
    let dir = repo_dir(repo, revision);
    // a branch may move while its files are downloaded: they all come from the listed commit
    let commit = info["sha"].as_str().unwrap_or(revision);
    total.store(files.iter().filter_map(|f| f.size).sum(), Ordering::Relaxed);
    for f in &files {
        let dest = under(&dir, &f.name)?;
        if let Ok(m) = fs::metadata(&dest) {
            if f.is_at(&dest, m.len()) {
                if f.size.is_none() {
                    total.fetch_add(m.len(), Ordering::Relaxed);
                }
                progress.fetch_add(m.len(), Ordering::Relaxed);
                continue;
            }
            // left by an earlier download, of another commit
            fs::remove_file(&dest).map_err(|e| format!("cannot replace {}: {e}", dest.display()))?;
        }
        download(&file_url(ep, repo, commit, &f.name), &dest, repo, &f.name, progress, total, f.size)?;
    }
    remove_unlisted(&dir, &files)?;
    fs::write(dir.join(COMPLETE), b"").map_err(|e| format!("cannot write to {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Removes the model files an unfinished download of an earlier commit left in `dir` and
/// the listed commit does not have: a program that loads the folder would take them too.
fn remove_unlisted(dir: &Path, files: &[RepoFile]) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    for name in entries.flatten().filter_map(|e| e.file_name().into_string().ok()) {
        if is_model_file(&name) && !files.iter().any(|f| f.name == name) {
            let path = dir.join(&name);
            fs::remove_file(&path).map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn file_url(ep: &str, repo: &str, revision: &str, file: &str) -> String {
    let file: Vec<String> = file.split('/').map(encode).collect();
    format!("{ep}/{repo}/resolve/{}/{}", encode(revision), file.join("/"))
}

/// Percent-encodes everything but unreserved URL characters.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The token header when `HF_TOKEN` is set. Identity encoding keeps lengths and
/// resumed ranges in raw bytes.
fn auth_headers() -> String {
    let mut h = String::from("Accept-Encoding: identity\n");
    if let Some(t) = std::env::var("HF_TOKEN").ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        h.push_str(&format!("Authorization: Bearer {t}\n"));
    }
    h
}

/// The value of header `name` in "Name: value" lines.
fn header(head: &[u8], name: &str) -> Option<String> {
    String::from_utf8_lossy(head).split("\r\n").find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
    })
}

/// The error for an unsuccessful answer. The Hub says which kind in `X-Error-Code`;
/// it answers 401 for a repository that does not exist as well as for a gated one.
fn status_error(status: u16, head: &[u8], repo: &str, file: Option<&str>) -> String {
    match header(head, "x-error-code").as_deref() {
        Some("RepoNotFound") => return format!("model not found on Hugging Face: {repo} (a private model also needs HF_TOKEN)"),
        Some("RevisionNotFound") => return format!("revision not found on Hugging Face for {repo}"),
        Some("EntryNotFound") => return format!("file not found in {repo}: {}", file.unwrap_or("")),
        _ => {}
    }
    match (status, file) {
        (401 | 403, _) => GATED.to_string(),
        (404, Some(f)) => format!("file not found in {repo}: {f}"),
        (404, None) => format!("model not found on Hugging Face: {repo}"),
        _ => format!("Hugging Face answered HTTP {status} for {repo}{}", file.map(|f| format!("/{f}")).unwrap_or_default()),
    }
}

/// Paths being downloaded in this process; a second download of the same file
/// would write into the same `.part`.
static IN_FLIGHT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The right to download one file: `IN_FLIGHT` for this process, and a locked
/// `<file>.lock` for the others. The system frees the lock of a program that ends.
struct Claim(PathBuf, Option<fs::File>);

impl Claim {
    fn take(p: &Path) -> Result<Claim, String> {
        let busy = || format!("{} is already being downloaded", p.display());
        let mut v = IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if v.iter().any(|q| q == p) {
            return Err(busy());
        }
        let path = with_suffix(p, ".lock");
        let file = fs::File::create(&path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        let lock = match file.try_lock() {
            Ok(()) => Some(file),
            Err(fs::TryLockError::WouldBlock) => return Err(busy()),
            // a file system without locks: only this process is kept apart, as before
            Err(fs::TryLockError::Error(_)) => None,
        };
        v.push(p.to_path_buf());
        Ok(Claim(p.to_path_buf(), lock))
    }

    /// The file is whole under its name: the lock file goes. Whoever still holds it
    /// open finds the file and downloads nothing.
    fn done(mut self) {
        self.1 = None;
        let _ = fs::remove_file(with_suffix(&self.0, ".lock"));
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).retain(|q| *q != self.0);
    }
}

fn with_suffix(dest: &Path, suffix: &str) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn part_path(dest: &Path) -> PathBuf {
    with_suffix(dest, ".part")
}

/// Where the `ETag` of the version a `.part` holds a piece of is kept.
fn part_etag_path(part: &Path) -> PathBuf {
    with_suffix(part, ".etag")
}

/// Downloads `url` to `dest` through `dest.part`, resuming a `.part` left by an
/// earlier attempt when it is of the version the server has now. `known` is the size
/// when the caller has already counted it in `total`.
#[allow(clippy::too_many_arguments)]
fn download(
    url: &str,
    dest: &Path,
    repo: &str,
    file: &str,
    progress: &AtomicU64,
    total: &AtomicU64,
    known: Option<u64>,
) -> Result<(), String> {
    let part = part_path(dest);
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let claim = Claim::take(dest)?;
    let base = progress.load(Ordering::Relaxed);
    // another program finished it between the caller's look and the claim
    if let Ok(m) = fs::metadata(dest)
        && m.is_file()
    {
        if known.is_none() {
            total.fetch_add(m.len(), Ordering::Relaxed);
        }
        progress.store(base + m.len(), Ordering::Relaxed);
        claim.done();
        return Ok(());
    }
    // a server that cannot serve the rest of a .part gets one fresh attempt
    for fresh in [false, true] {
        if fresh {
            let _ = fs::remove_file(&part);
            progress.store(base, Ordering::Relaxed);
        }
        // without its version nothing says that a .part goes with what the server has now
        let version = fs::read_to_string(part_etag_path(&part)).unwrap_or_default();
        let have = if version.is_empty() { 0 } else { fs::metadata(&part).map_or(0, |m| m.len()) };
        let mut headers = auth_headers();
        if have > 0 {
            headers.push_str(&format!("Range: bytes={have}-\n"));
        }
        // both callbacks reach these, one after the other
        let out: RefCell<Option<fs::File>> = RefCell::new(None);
        let failure: RefCell<Option<String>> = RefCell::new(None);
        let mut expected: Option<u64> = None;
        let mut size = known;
        let mut at = 0u64;
        let mut written = 0u64;
        let mut retry = false;
        let result = crate::http::request_stream_head(
            "GET",
            url,
            &headers,
            &[],
            30_000,
            u64::MAX,
            &mut |status, head| match open_part(status, head, have, &version, &part, repo, file) {
                PartStart::Write { file: f, start, length, whole } => {
                    expected = length;
                    size = size.or(whole);
                    at = start;
                    if known.is_none()
                        && let Some(n) = length
                    {
                        total.fetch_add(start + n, Ordering::Relaxed);
                    }
                    progress.store(base + start, Ordering::Relaxed);
                    match f {
                        Ok(f) => {
                            *out.borrow_mut() = Some(f);
                            true
                        }
                        Err(e) => {
                            *failure.borrow_mut() = Some(e);
                            false
                        }
                    }
                }
                PartStart::Restart => {
                    retry = true;
                    false
                }
                PartStart::Fail(e) => {
                    *failure.borrow_mut() = Some(e);
                    false
                }
            },
            &mut |chunk| {
                let mut out = out.borrow_mut();
                let Some(f) = out.as_mut() else { return false };
                if let Err(e) = f.write_all(chunk) {
                    *failure.borrow_mut() = Some(format!("cannot write {}: {e}", part.display()));
                    return false;
                }
                written += chunk.len() as u64;
                progress.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                true
            },
        );
        if retry && !fresh {
            continue;
        }
        if let Some(e) = failure.into_inner() {
            return Err(e);
        }
        if let Err(e) = result {
            return Err(format!("download of {repo}/{file} was interrupted ({e}); try again to resume it"));
        }
        let Some(f) = out.into_inner() else {
            return Err(format!("download of {repo}/{file} failed"));
        };
        if expected.is_some_and(|n| written < n) {
            return Err(format!("download of {repo}/{file} was interrupted; try again to resume it"));
        }
        let got = at + written;
        if let Some(n) = size
            && got != n
        {
            if got < n {
                return Err(format!("download of {repo}/{file} was interrupted at {got} of {n} bytes; try again to resume it"));
            }
            let _ = fs::remove_file(&part);
            return Err(format!("{repo}/{file} came as {got} bytes, but has {n}"));
        }
        finish_part(f, &part, dest)?;
        claim.done();
        return Ok(());
    }
    Err(format!("download of {repo}/{file} failed"))
}

/// What the head of a download's response means for its `.part` file.
enum PartStart {
    /// Write the body to the file (opened, or why not), from byte `start`;
    /// `length` is the body's size and `whole` the file's when the server says.
    Write { file: Result<fs::File, String>, start: u64, length: Option<u64>, whole: Option<u64> },
    /// The server cannot serve the rest of the `.part`, or has another version
    /// of the file now: start it again.
    Restart,
    Fail(String),
}

/// Opens `part` for a response with `status`: appended to for the rest of
/// `have` bytes of `version` already there (206), written afresh for any other success.
fn open_part(status: u16, head: &[u8], have: u64, version: &str, part: &Path, repo: &str, file: &str) -> PartStart {
    let etag = header(head, "etag").unwrap_or_default();
    let length = header(head, "content-length").and_then(|v| v.parse::<u64>().ok());
    // "bytes <first>-<last>/<size of the file, or *>"
    let range = header(head, "content-range").unwrap_or_default();
    let (span, size) = range.trim_start_matches("bytes").trim().split_once('/').unwrap_or_default();
    let first = span.split_once('-').and_then(|(f, _)| f.trim().parse::<u64>().ok());
    let mut whole = None;
    let (opened, start) = match status {
        // other bytes than those asked for do not go on where the .part ends
        206 if have > 0 && first.is_some_and(|f| f != have) => return PartStart::Restart,
        // the Hub's CDN ignores If-Range, so the versions are compared here
        206 if have > 0 && etag != version => return PartStart::Restart,
        206 if have > 0 => {
            whole = size.trim().parse::<u64>().ok();
            (fs::OpenOptions::new().append(true).open(part), have)
        }
        200..=299 => {
            // the old version's name goes before its bytes do, the new one's comes after
            let _ = fs::remove_file(part_etag_path(part));
            let f = fs::File::create(part);
            if f.is_ok() && !etag.is_empty() {
                // unwritten, it only costs the resuming
                let _ = fs::write(part_etag_path(part), &etag);
            }
            (f, 0)
        }
        416 if have > 0 => return PartStart::Restart,
        _ => return PartStart::Fail(status_error(status, head, repo, Some(file))),
    };
    let file = opened.map_err(|e| format!("cannot write {}: {e}", part.display()));
    PartStart::Write { file, start, length, whole }
}

/// Flushes the downloaded `.part` to disk and gives it its final name.
fn finish_part(f: fs::File, part: &Path, dest: &Path) -> Result<(), String> {
    // the file closes at the end of this block: Windows cannot rename an open file
    {
        let mut f = f;
        f.flush().and_then(|()| f.sync_all()).map_err(|e| format!("cannot write {}: {e}", part.display()))?;
    }
    fs::rename(part, dest).map_err(|e| format!("cannot rename {} to {}: {e}", part.display(), dest.display()))?;
    let _ = fs::remove_file(part_etag_path(part));
    Ok(())
}

/// Serializes tests that change process-wide environment variables.
#[cfg(test)]
pub(crate) static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Test setup: points the Hub at `endpoint` and the cache at a fresh folder
/// named after `name`, and returns the folder.
#[cfg(test)]
pub(crate) fn test_env(endpoint: &str, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qbnex-hub-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    // SAFETY: every test that touches these variables holds ENV_LOCK.
    unsafe {
        std::env::set_var("QBNEX_HF_ENDPOINT", endpoint);
        std::env::set_var("QBNEX_MODELS", &dir);
    }
    dir
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::http::testserver::start_scripted;
    use std::sync::MutexGuard;

    fn env_lock() -> MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn counters() -> (AtomicU64, AtomicU64) {
        (AtomicU64::new(0), AtomicU64::new(0))
    }

    #[test]
    fn parse_refs() {
        assert_eq!(
            parse_ref("hf:Qwen/Qwen2.5-0.5B-Instruct-GGUF/sub/a.gguf"),
            Ok(HubRef::File { repo: "Qwen/Qwen2.5-0.5B-Instruct-GGUF".into(), file: "sub/a.gguf".into(), revision: "main".into() })
        );
        assert_eq!(parse_ref("hf:owner/repo"), Ok(HubRef::Repo { repo: "owner/repo".into(), revision: "main".into() }));
        assert_eq!(parse_ref("HF:owner/repo/"), Ok(HubRef::Repo { repo: "owner/repo".into(), revision: "main".into() }));
        assert_eq!(parse_ref("hf:owner/repo@v1.0"), Ok(HubRef::Repo { repo: "owner/repo".into(), revision: "v1.0".into() }));
        assert_eq!(
            parse_ref("hf:owner/repo@dev/m.gguf"),
            Ok(HubRef::File { repo: "owner/repo".into(), file: "m.gguf".into(), revision: "dev".into() })
        );
        for bad in ["hf:onlyowner", "hf:", "owner/repo", "hf:/repo", "hf:owner/repo/../x", "hf:owner/repo@/f", "hf:o/r//f", "hf:a--b/c", "hf:a/b--c"] {
            assert!(parse_ref(bad).is_err(), "{bad}");
        }
        // one "-" is fine, and repositories that differ get different folders
        assert!(parse_ref("hf:a-b/c-d").is_ok());
        assert_ne!(repo_dir("a-b/c", "main"), repo_dir("a/b-c", "main"));
    }

    #[test]
    fn cache_dir_per_os() {
        let _g = env_lock();
        let saved = std::env::var_os("QBNEX_MODELS");
        let mine = std::env::temp_dir().join("qbnex-models-test");
        // SAFETY: ENV_LOCK is held.
        unsafe { std::env::set_var("QBNEX_MODELS", &mine) };
        assert_eq!(cache_dir(), mine);
        unsafe { std::env::remove_var("QBNEX_MODELS") };
        let d = cache_dir();
        if cfg!(windows) {
            if let Some(l) = std::env::var_os("LOCALAPPDATA") {
                assert_eq!(d, PathBuf::from(l).join("QBNex").join("models"));
            }
        } else if cfg!(target_os = "macos") {
            assert!(d.ends_with("Library/Caches/QBNex/models"), "{}", d.display());
        } else {
            assert!(d.ends_with("qbnex/models"), "{}", d.display());
        }
        match saved {
            Some(v) => unsafe { std::env::set_var("QBNEX_MODELS", v) },
            None => unsafe { std::env::remove_var("QBNEX_MODELS") },
        }
    }

    #[test]
    fn file_is_downloaded_once() {
        let _g = env_lock();
        let (url, rx) = start_scripted(vec![(200, "application/octet-stream".into(), vec![b"GGUF".to_vec(), b"-data".to_vec()], false)]);
        let dir = test_env(&url, "once");
        let r = parse_ref("hf:o/r/models/m.gguf").unwrap();
        let (p, t) = counters();
        let path = fetch(&r, &p, &t).unwrap();
        assert_eq!(path, dir.join("o--r").join("main").join("models").join("m.gguf"));
        assert_eq!(fs::read(&path).unwrap(), b"GGUF-data");
        assert_eq!((p.load(Ordering::Relaxed), t.load(Ordering::Relaxed)), (9, 9));
        let seen = rx.recv().unwrap();
        assert_eq!(seen.path, "/o/r/resolve/main/models/m.gguf");
        // the second call finds the file and does not ask the server
        let start = std::time::Instant::now();
        let (p2, t2) = counters();
        assert_eq!(fetch(&r, &p2, &t2).unwrap(), path);
        assert!(start.elapsed() < std::time::Duration::from_millis(200));
        assert_eq!((p2.load(Ordering::Relaxed), t2.load(Ordering::Relaxed)), (9, 9));
        assert!(rx.try_recv().is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn interrupted_download_is_not_used() {
        let _g = env_lock();
        let (url, rx) = start_scripted(vec![
            (200, "application/octet-stream\r\nETag: \"v1\"".into(), vec![b"hello ".to_vec(), b"world".to_vec()], true),
            (206, "application/octet-stream\r\nETag: \"v1\"".into(), vec![b"world".to_vec()], false),
        ]);
        let dir = test_env(&url, "resume");
        let r = parse_ref("hf:o/r/m.gguf").unwrap();
        let dest = dir.join("o--r").join("main").join("m.gguf");
        let (p, t) = counters();
        assert!(fetch(&r, &p, &t).is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read(part_path(&dest)).unwrap(), b"hello ");
        assert!(rx.recv().unwrap().header("range").is_none());
        let (p, t) = counters();
        assert_eq!(fetch(&r, &p, &t).unwrap(), dest);
        assert_eq!(rx.recv().unwrap().header("range"), Some("bytes=6-"));
        assert_eq!(fs::read(&dest).unwrap(), b"hello world");
        assert!(!part_path(&dest).exists() && !part_etag_path(&part_path(&dest)).exists());
        assert_eq!((p.load(Ordering::Relaxed), t.load(Ordering::Relaxed)), (11, 11));
        let _ = fs::remove_dir_all(dir);
    }

    /// The file changed on the server after a download was interrupted: the start of
    /// the old version is not joined to the rest of the new one.
    #[test]
    fn another_version_is_not_joined() {
        let _g = env_lock();
        let kind = |etag: &str| format!("application/octet-stream{etag}");
        let (url, rx) = start_scripted(vec![
            (200, kind("\r\nETag: \"v1\""), vec![b"hello ".to_vec(), b"world".to_vec()], true),
            (206, kind("\r\nETag: \"v2\""), vec![b"THERE".to_vec()], false),
            (200, kind("\r\nETag: \"v2\""), vec![b"HELLO THERE".to_vec()], false),
            // a server that names no version: nothing to go on with either
            (200, kind(""), vec![b"hello ".to_vec(), b"world".to_vec()], true),
            (200, kind(""), vec![b"HELLO THERE".to_vec()], false),
        ]);
        let dir = test_env(&url, "version");
        let r = parse_ref("hf:o/r/m.gguf").unwrap();
        let dest = dir.join("o--r").join("main").join("m.gguf");
        let (p, t) = counters();
        assert!(fetch(&r, &p, &t).is_err());
        let (p, t) = counters();
        fetch(&r, &p, &t).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"HELLO THERE");
        assert_eq!((p.load(Ordering::Relaxed), t.load(Ordering::Relaxed)), (11, 11));
        let ranges: Vec<_> = (0..3).map(|_| rx.recv().unwrap().header("range").map(str::to_string)).collect();
        assert_eq!(ranges, [None, Some("bytes=6-".to_string()), None]);
        fs::remove_file(&dest).unwrap();
        assert!(fetch(&r, &p, &t).is_err());
        fetch(&r, &p, &t).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"HELLO THERE");
        assert!((0..2).all(|_| rx.recv().unwrap().header("range").is_none()));
        let _ = fs::remove_dir_all(dir);
    }

    /// A server that answers a resumed download with other bytes than those asked for:
    /// what is there already is not joined to them.
    #[test]
    fn a_wrong_range_is_not_joined() {
        let _g = env_lock();
        let ranged = |range: &str, b: &[u8]| (206, format!("application/octet-stream\r\nETag: \"v1\"\r\nContent-Range: bytes {range}"), vec![b.to_vec()], false);
        let (url, rx) = start_scripted(vec![
            ranged("0-10/11", b"hello world"),
            (200, "application/octet-stream".into(), vec![b"hello world".to_vec()], false),
            ranged("6-7/11", b"wo"),
            ranged("8-10/11", b"rld"),
        ]);
        let dir = test_env(&url, "range");
        let r = parse_ref("hf:o/r/m.gguf").unwrap();
        let dest = dir.join("o--r").join("main").join("m.gguf");
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let begun = || {
            fs::write(part_path(&dest), b"hello ").unwrap();
            fs::write(part_etag_path(&part_path(&dest)), "\"v1\"").unwrap();
        };
        begun();
        let (p, t) = counters();
        assert_eq!(fetch(&r, &p, &t).unwrap(), dest);
        assert_eq!(String::from_utf8(fs::read(&dest).unwrap()).unwrap(), "hello world");
        assert_eq!(rx.recv().unwrap().header("range"), Some("bytes=6-"));
        assert!(rx.recv().unwrap().header("range").is_none());
        assert_eq!((p.load(Ordering::Relaxed), t.load(Ordering::Relaxed)), (11, 11));
        // the right place, but not all that was asked for: the rest comes with the next attempt
        fs::remove_file(&dest).unwrap();
        begun();
        let e = fetch(&r, &p, &t).unwrap_err();
        assert!(e.contains("8 of 11 bytes"), "{e}");
        assert!(!dest.exists());
        fetch(&r, &p, &t).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"hello world");
        let _ = fs::remove_dir_all(dir);
    }

    /// The Hub's file list gives the size of a file: one of another size is not used.
    #[test]
    fn a_file_of_another_size_is_not_used() {
        let _g = env_lock();
        let list = br#"{"siblings":[{"rfilename":"model.safetensors","size":5}]}"#.to_vec();
        let file = |b: &[u8]| (200, "application/octet-stream".to_string(), vec![b.to_vec()], false);
        let (url, _rx) = start_scripted(vec![file(&list), file(b"abc"), file(&list), file(b"abcdefg"), file(&list), file(b"abcde")]);
        let dir = test_env(&url, "size");
        let r = parse_ref("hf:o/r").unwrap();
        let (p, t) = counters();
        for wrong in ["3 of 5 bytes", "7 bytes"] {
            let e = fetch(&r, &p, &t).unwrap_err();
            assert!(e.contains(wrong), "{e}");
            assert!(!dir.join("o--r").join("main").join("model.safetensors").exists());
        }
        // and the next attempt starts it again
        let (p, t) = counters();
        let got = fetch(&r, &p, &t).unwrap();
        assert_eq!(fs::read(got.join("model.safetensors")).unwrap(), b"abcde");
        let _ = fs::remove_dir_all(dir);
    }

    /// Another program (its lock is a handle of its own) is downloading the same file.
    #[test]
    fn a_file_another_program_downloads_is_left_alone() {
        let _g = env_lock();
        let (url, _rx) = start_scripted(vec![(200, "application/octet-stream".into(), vec![b"whole".to_vec()], false)]);
        let dir = test_env(&url, "locked");
        let r = parse_ref("hf:o/r/m.gguf").unwrap();
        let dest = dir.join("o--r").join("main").join("m.gguf");
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(part_path(&dest), b"wh").unwrap();
        let lock = with_suffix(&dest, ".lock");
        let other = fs::File::create(&lock).unwrap();
        other.lock().unwrap();
        let (p, t) = counters();
        let e = fetch(&r, &p, &t).unwrap_err();
        assert!(e.contains("already being downloaded"), "{e}");
        assert_eq!(fs::read(part_path(&dest)).unwrap(), b"wh");
        // that program ends: the next attempt downloads, and leaves no lock file
        drop(other);
        let (p, t) = counters();
        assert_eq!(fetch(&r, &p, &t).unwrap(), dest);
        assert_eq!(fs::read(&dest).unwrap(), b"whole");
        assert!(!lock.exists());
        // it finished the file after the caller looked for it
        let (p, t) = counters();
        download("http://127.0.0.1:1/none", &dest, "o/r", "m.gguf", &p, &t, None).unwrap();
        assert_eq!((p.load(Ordering::Relaxed), t.load(Ordering::Relaxed)), (5, 5));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn gated_model_explains_the_token() {
        let _g = env_lock();
        let (url, _rx) = start_scripted(vec![(401, "text/plain".into(), vec![b"no".to_vec()], false)]);
        let dir = test_env(&url, "gated");
        let r = parse_ref("hf:meta/gated/m.gguf").unwrap();
        let (p, t) = counters();
        let e = fetch(&r, &p, &t).unwrap_err();
        assert!(e.contains("HF_TOKEN"), "{e}");
        assert!(!dir.join("meta--gated").join("main").join("m.gguf").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn repo_download_takes_only_model_files() {
        let _g = env_lock();
        let list = br#"{"siblings":[{"rfilename":"README.md"},{"rfilename":"config.json","size":2},
            {"rfilename":"onnx/model.onnx"},{"rfilename":"model.safetensors","size":3}]}"#;
        let bin = "application/octet-stream".to_string();
        let (url, rx) = start_scripted(vec![
            (200, "application/json".into(), vec![list.to_vec()], false),
            (200, bin.clone(), vec![b"{}".to_vec()], false),
            (200, bin, vec![b"abc".to_vec()], false),
        ]);
        let dir = test_env(&url, "repo");
        let r = parse_ref("hf:o/r").unwrap();
        let (p, t) = counters();
        let got = fetch(&r, &p, &t).unwrap();
        assert_eq!(got, dir.join("o--r").join("main"));
        let paths: Vec<String> = rx.try_iter().map(|s| s.path).collect();
        assert_eq!(paths.len(), 3, "{paths:?}");
        assert!(paths[0].starts_with("/api/models/o/r/revision/main"), "{paths:?}");
        assert_eq!(&paths[1..], ["/o/r/resolve/main/config.json", "/o/r/resolve/main/model.safetensors"]);
        assert_eq!(fs::read(got.join("model.safetensors")).unwrap(), b"abc");
        assert!(!got.join("README.md").exists() && !got.join("onnx").exists());
        assert_eq!((p.load(Ordering::Relaxed), t.load(Ordering::Relaxed)), (5, 5));
        // complete now: no network the second time
        let (p, t) = counters();
        assert_eq!(fetch(&r, &p, &t).unwrap(), got);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn file_names_that_leave_the_folder_are_refused() {
        for bad in [
            "..\\..\\x.safetensors",
            "C:\\x.safetensors",
            "C:x.safetensors",
            "\\\\server\\share\\x.safetensors",
            "\\x.safetensors",
            "../x.safetensors",
            "/x.safetensors",
            "a/../../x.safetensors",
            "./x.safetensors",
            "a//x.safetensors",
            "x.safetensors:stream",
            "",
        ] {
            assert!(!safe_file_path(bad), "{bad}");
            assert!(!is_model_file(bad), "{bad}");
            assert!(under(Path::new("cache"), bad).is_err(), "{bad}");
        }
        for good in ["model.safetensors", "sub/model.safetensors", "a..b.safetensors", ".hidden"] {
            assert!(safe_file_path(good), "{good}");
        }
        assert!(parse_ref("hf:o/r/..\\x.gguf").is_err());
        assert!(parse_ref("hf:o/r/C:x.gguf").is_err());
    }

    /// A download that stopped between two files goes on after the repository changed:
    /// the files of the old commit are not mixed with those of the new one.
    #[test]
    fn repo_download_does_not_mix_two_commits() {
        let _g = env_lock();
        let json = || "application/json".to_string();
        let bin = || "application/octet-stream".to_string();
        let sha = |b: &[u8]| crate::hash::hex_digest(crate::hash::Algorithm::Sha256, b);
        let git_id = |s: &str| crate::hash::hex_digest(crate::hash::Algorithm::Sha1, format!("blob {}\0{s}", s.len()).as_bytes());
        let list = |commit: &str, config: &str, a: &[u8]| {
            format!(
                r#"{{"sha":"{commit}","siblings":[{{"rfilename":"config.json","size":{},"blobId":"{}"}},{{"rfilename":"a.safetensors","size":3,"lfs":{{"sha256":"{}","size":3}}}},{{"rfilename":"b.safetensors","size":3}}]}}"#,
                config.len(),
                git_id(config),
                sha(a)
            )
            .into_bytes()
        };
        let (url, rx) = start_scripted(vec![
            (200, json(), vec![list("c1", "v1", b"aaa")], false),
            (200, bin(), vec![b"v1".to_vec()], false),
            (200, bin(), vec![b"aaa".to_vec()], false),
            (500, bin(), vec![b"down".to_vec()], false),
            // the next run: another commit with a config of the same size, a.safetensors as it was
            (200, json(), vec![list("c2", "v2", b"aaa")], false),
            (200, bin(), vec![b"v2".to_vec()], false),
            (200, bin(), vec![b"bbb".to_vec()], false),
        ]);
        let dir = test_env(&url, "commits");
        let r = parse_ref("hf:o/r").unwrap();
        let (p, t) = counters();
        fetch(&r, &p, &t).unwrap_err();
        let got = fetch(&r, &p, &t).unwrap();
        assert_eq!(fs::read(got.join("config.json")).unwrap(), b"v2");
        assert_eq!(fs::read(got.join("a.safetensors")).unwrap(), b"aaa");
        assert_eq!(fs::read(got.join("b.safetensors")).unwrap(), b"bbb");
        assert_eq!((p.load(Ordering::Relaxed), t.load(Ordering::Relaxed)), (8, 8));
        assert_eq!(rx.try_iter().filter(|s| s.path.ends_with("a.safetensors")).count(), 1, "the file that did not change is kept");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_of_an_earlier_commit_does_not_stay() {
        let _g = env_lock();
        let json = || "application/json".to_string();
        let bin = || "application/octet-stream".to_string();
        let list = |names: &[&str]| {
            let files: Vec<String> = names.iter().map(|n| format!(r#"{{"rfilename":"{n}","size":3}}"#)).collect();
            format!(r#"{{"siblings":[{}]}}"#, files.join(",")).into_bytes()
        };
        let (url, _rx) = start_scripted(vec![
            (200, json(), vec![list(&["model-1.safetensors", "model-2.safetensors"])], false),
            (200, bin(), vec![b"old".to_vec()], false),
            (500, bin(), vec![b"down".to_vec()], false),
            (200, json(), vec![list(&["model.safetensors"])], false),
            (200, bin(), vec![b"new".to_vec()], false),
        ]);
        let dir = test_env(&url, "unlisted");
        let r = parse_ref("hf:o/r").unwrap();
        let (p, t) = counters();
        fetch(&r, &p, &t).unwrap_err();
        let got = fetch(&r, &p, &t).unwrap();
        assert_eq!(fs::read(got.join("model.safetensors")).unwrap(), b"new");
        assert!(!got.join("model-1.safetensors").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn repo_listing_cannot_write_outside_the_cache() {
        let _g = env_lock();
        let list = br#"{"siblings":[{"rfilename":"..\\..\\evil.safetensors","size":1},{"rfilename":"C:\\evil.safetensors","size":1},
            {"rfilename":"model.safetensors","size":3}]}"#;
        let (url, rx) = start_scripted(vec![
            (200, "application/json".into(), vec![list.to_vec()], false),
            (200, "application/octet-stream".into(), vec![b"abc".to_vec()], false),
        ]);
        let dir = test_env(&url, "evil");
        let (p, t) = counters();
        let got = fetch(&parse_ref("hf:o/r").unwrap(), &p, &t).unwrap();
        let paths: Vec<String> = rx.try_iter().map(|s| s.path).collect();
        assert_eq!(paths.len(), 2, "{paths:?}");
        assert_eq!(paths[1], "/o/r/resolve/main/model.safetensors");
        assert_eq!(fs::read(got.join("model.safetensors")).unwrap(), b"abc");
        assert!(!dir.join("evil.safetensors").exists() && !dir.join("o--r").join("evil.safetensors").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn aliases_resolve() {
        assert!(alias("Qwen-0.5B").is_some());
        assert_eq!(alias("Qwen-0.5B"), alias("qwen-0.5b"));
        assert_eq!(alias("no-such-model"), None);
        assert!(!aliases().is_empty());
        for (name, r, about) in aliases() {
            assert!(matches!(parse_ref(r), Ok(HubRef::File { .. })), "{name}: {r}");
            assert!(!about.is_empty() && !about.contains('\n'), "{name}");
        }
    }

    /// Needs the internet: every file of the table is there.
    #[test]
    #[ignore]
    fn aliases_exist_online() {
        for (name, r, _) in aliases() {
            let Ok(HubRef::File { repo, file, revision }) = parse_ref(r) else { panic!("{name}") };
            let url = file_url("https://huggingface.co", &repo, &revision, &file);
            let resp = crate::http::request("HEAD", &url, "", &[], 30_000).unwrap();
            assert_eq!(resp.status, 200, "{name}: {url}");
        }
    }
}
