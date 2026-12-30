//! The steps of `qb web`: compile, collect, write.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::bundle::{self, DataFile, Manifest};
use crate::cli::Options;
use crate::html::{self, Inline};
use crate::runtime::{self, Runtime, Search};
use crate::scan;

/// What was written.
#[derive(Debug)]
pub struct Output {
    /// The folder, or the HTML file.
    pub path: PathBuf,
    /// The folder `-r` serves, and the page in it.
    pub serve_root: PathBuf,
    pub serve_index: String,
    pub serve_scope: crate::serve::Scope,
    pub data_files: usize,
    pub bytes: u64,
    pub warnings: Vec<String>,
}

/// The `qb` that compiles: `--qb`, next to this tool, in a checkout above it, on the PATH.
pub fn find_qb(explicit: Option<&Path>, exe_dir: Option<&Path>) -> Result<PathBuf, String> {
    let name = if cfg!(windows) { "qb.exe" } else { "qb" };
    if let Some(p) = explicit {
        return if p.is_file() { Ok(p.to_path_buf()) } else { Err(format!("--qb {}: no such file", p.display())) };
    }
    if let Some(dir) = exe_dir {
        // next to the tool (an install), then up the tree (target/release -> the checkout)
        for a in dir.ancestors().take(4) {
            let c = a.join(name);
            if c.is_file() {
                return Ok(c);
            }
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            let c = d.join(name);
            if c.is_file() {
                return Ok(c);
            }
        }
    }
    // not the current folder: a project being packed may ship its own qb, which would
    // then run with the user's rights (pass --qb to use one there on purpose)
    Err(format!("{name} was not found next to qb-web-pack or on the PATH (or give --qb)"))
}

/// Compiles `source` to QIR text with `qb --emit-ir`.
pub fn compile(qb: &Path, source: &Path) -> Result<String, String> {
    // A random name made with create-new semantics (owner-only on Unix): in a shared /tmp a
    // guessable name could be a folder or link another user put there first, and the
    // compiler output and the cleanup below would then land in it.
    let dir = tempfile::Builder::new()
        .prefix("qb-web-pack-")
        .tempdir()
        .map_err(|e| format!("cannot make a work folder: {e}"))?;
    let out = dir.path().join("prog.qir");
    let status = Command::new(qb)
        .arg(source)
        .arg("--emit-ir")
        .arg("-o")
        .arg(&out)
        .arg("--quiet")
        .env_remove("QBNEX_SUBCOMMAND")
        .stdin(Stdio::null())
        .status();
    let result = match status {
        Err(e) => Err(format!("cannot run {}: {e}", qb.display())),
        Ok(s) if !s.success() => Err(format!("the compiler did not accept {}", source.display())),
        Ok(_) => fs::read(&out)
            .map_err(|e| format!("the compiler wrote no QIR: {e}"))
            .and_then(|b| String::from_utf8(b).map_err(|_| "the QIR is not text".to_string())),
    };
    drop(dir); // removes the folder
    let qir = result?;
    if qir.trim().is_empty() {
        return Err("the compiler wrote an empty QIR".into());
    }
    Ok(qir)
}

fn read_text(p: &Path) -> Result<String, String> {
    fs::read_to_string(p).map_err(|e| format!("cannot read {}: {e}", p.display()))
}

fn write(p: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }
    fs::write(p, bytes).map_err(|e| format!("cannot write {}: {e}", p.display()))
}

fn has_html_ext(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

/// What goes into the output, compiled and read.
struct Page<'a> {
    rt: &'a Runtime,
    template: &'a str,
    title: &'a str,
    manifest: &'a Manifest<'a>,
    qir: &'a str,
}

impl Page<'_> {
    /// Everything in the one HTML file `file`.
    fn write_single(&self, file: PathBuf, warnings: Vec<String>) -> Result<Output, String> {
        let json = bundle::manifest_inline(self.manifest, self.qir)?;
        let url = html::data_url("application/json", json.to_string().as_bytes());
        let page = html::render_template(self.template, self.title, &url);
        let wasm = fs::read(&self.rt.wasm).map_err(|e| format!("cannot read {}: {e}", self.rt.wasm.display()))?;
        let (qbnex_js, worker_js, player_js) = (read_text(&self.rt.qbnex_js)?, read_text(&self.rt.worker_js)?, read_text(&self.rt.player_js)?);
        let page = html::single_file(&page, &Inline { wasm: &wasm, qbnex_js: &qbnex_js, worker_js: &worker_js, player_js: &player_js });
        write(&file, page.as_bytes())?;
        let serve_root = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let serve_index = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Output {
            bytes: page.len() as u64,
            path: file,
            serve_root,
            serve_index,
            serve_scope: crate::serve::Scope::PageOnly,
            data_files: self.manifest.files.len(),
            warnings,
        })
    }

    /// The folder `out`, to be put on a web server.
    fn write_folder(&self, out: PathBuf, warnings: Vec<String>) -> Result<Output, String> {
        prepare_folder(&out)?;
        let json = bundle::manifest_folder(self.manifest);
        let json = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())? + "\n";
        let page = html::render_template(self.template, self.title, "qbnex.json");
        let mut bytes = 0u64;
        let mut put = |name: &str, data: &[u8]| -> Result<(), String> {
            bytes += data.len() as u64;
            write(&out.join(name), data)
        };
        put("index.html", page.as_bytes())?;
        put("prog.qir", self.qir.as_bytes())?;
        put("qbnex.json", json.as_bytes())?;
        for (name, src) in [
            (runtime::WASM, &self.rt.wasm),
            (runtime::QBNEX_JS, &self.rt.qbnex_js),
            (runtime::WORKER_JS, &self.rt.worker_js),
            (runtime::PLAYER_JS, &self.rt.player_js),
        ] {
            put(name, &fs::read(src).map_err(|e| format!("cannot read {}: {e}", src.display()))?)?;
        }
        for f in self.manifest.files {
            copy_data(f, &out, &mut bytes)?;
        }
        Ok(Output {
            path: out.clone(),
            serve_root: out,
            serve_index: "index.html".into(),
            serve_scope: crate::serve::Scope::Folder,
            data_files: self.manifest.files.len(),
            bytes,
            warnings,
        })
    }
}

/// Does the packing. `search` says where the runtime and `qb` may be.
pub fn run(o: &Options, search: &Search) -> Result<Output, String> {
    let source = std::path::absolute(&o.program).map_err(|e| format!("{}: {e}", o.program.display()))?;
    if !source.is_file() {
        return Err(format!("{}: no such file", o.program.display()));
    }
    let src_dir = source.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "prog".into());

    let mut search = search.clone();
    if search.explicit.is_none() {
        search.explicit = o.runtime.clone();
    }
    let qb = find_qb(o.qb.as_deref(), search.exe_dir.as_deref())?;
    search.qb_dir = qb.parent().map(Path::to_path_buf);
    let rt: Runtime = runtime::locate(&search)?;

    let single = o.single_file || o.output.as_deref().is_some_and(has_html_ext);
    let title = o.title.clone().unwrap_or_else(|| stem.clone());
    let web_dir = src_dir.join(format!("{stem}_web"));
    let output = match &o.output {
        Some(p) if single && !has_html_ext(p) => p.join(format!("{stem}.html")),
        Some(p) => p.clone(),
        None if single => src_dir.join(format!("{stem}.html")),
        None => web_dir.clone(),
    };
    let output = std::path::absolute(&output).map_err(|e| format!("{}: {e}", output.display()))?;
    if single && o.output.is_none() {
        check_page(&output)?;
    }
    let mut outputs = vec![output.clone()];
    if web_dir.join("qbnex.json").is_file() {
        outputs.push(web_dir);
    }
    // the page an earlier `qb web -s` left next to the program
    let page = src_dir.join(format!("{stem}.html"));
    if is_page(&page) {
        outputs.push(page);
    }
    let (files, mut warnings) = bundle::collect(&o.data, &src_dir, &outputs)?;
    if !single {
        let reads = o.data.iter().chain(files.iter().map(|f| &f.source)).chain([&source]);
        check_reads(&output, reads)?;
    }

    let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
    if let Ok(text) = fs::read(&source) {
        for m in scan::missing_files(&String::from_utf8_lossy(&text), &paths) {
            warnings.push(format!(
                "{}:{}: OPEN \"{}\" - the file is not in the bundle (add its folder with --data)",
                o.program.display(),
                m.line,
                m.name
            ));
        }
    }

    let qir = compile(&qb, &source)?;
    let template = read_text(&rt.template)?;
    let manifest = Manifest {
        title: &title,
        persist: (!o.no_persist).then(|| bundle::persist_key(&stem)),
        files: &files,
    };

    let page = Page { rt: &rt, template: &template, title: &title, manifest: &manifest, qir: &qir };
    if single { page.write_single(output, warnings) } else { page.write_folder(output, warnings) }
}

fn copy_data(f: &DataFile, out: &Path, bytes: &mut u64) -> Result<(), String> {
    let to = out.join("files").join(&f.path);
    if let Some(d) = to.parent() {
        fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }
    *bytes += fs::copy(&f.source, &to).map_err(|e| format!("cannot copy {}: {e}", f.source.display()))?;
    Ok(())
}

/// Whether `file` is a page this tool made.
fn is_page(file: &Path) -> bool {
    fs::read(file).is_ok_and(|b| String::from_utf8_lossy(&b).contains(html::PAGE_MARK))
}

/// Refuses to replace `file` when it is there and is not a page this tool made: the name
/// came from the program, not from `-o`.
fn check_page(file: &Path) -> Result<(), String> {
    match fs::metadata(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ if is_page(file) => Ok(()),
        _ => Err(format!("{} is there already and is not an earlier qb web page; name the page with -o (the same name replaces it)", file.display())),
    }
}

/// Refuses an output folder whose `files/` holds something this run reads: `prepare_folder`
/// deletes it.
fn check_reads<'a>(out: &Path, mut reads: impl Iterator<Item = &'a PathBuf>) -> Result<(), String> {
    let Ok(files) = fs::canonicalize(out.join("files")) else { return Ok(()) };
    match reads.find(|p| fs::canonicalize(p).is_ok_and(|c| c.starts_with(&files))) {
        Some(p) => Err(format!("{} is in {}, which every run empties; keep it in another folder", p.display(), out.join("files").display())),
        None => Ok(()),
    }
}

/// Makes the output folder ready. An earlier output of this tool (it has qbnex.json) is
/// refreshed, with its `files/` removed so no stale data file stays; any other folder
/// that already holds something is left alone.
fn prepare_folder(out: &Path) -> Result<(), String> {
    if out.is_file() {
        return Err(format!("{} is a file; give a folder with -o", out.display()));
    }
    if out.is_dir() {
        let empty = fs::read_dir(out).map_err(|e| format!("cannot read {}: {e}", out.display()))?.next().is_none();
        if !empty {
            if !out.join("qbnex.json").is_file() {
                return Err(format!(
                    "{} is not empty and is not an earlier qb web output; use another folder with -o",
                    out.display()
                ));
            }
            let files = out.join("files");
            if files.is_dir() {
                fs::remove_dir_all(&files).map_err(|e| format!("cannot clear {}: {e}", files.display()))?;
            }
        }
    }
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_reuse_rules() {
        let t = tempfile::tempdir().unwrap();
        let out = t.path().join("o");
        prepare_folder(&out).unwrap();
        fs::write(out.join("qbnex.json"), "{}").unwrap();
        fs::create_dir_all(out.join("files")).unwrap();
        fs::write(out.join("files/old.dat"), "x").unwrap();
        prepare_folder(&out).unwrap();
        assert!(!out.join("files").exists());

        let other = t.path().join("docs");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("mine.txt"), "x").unwrap();
        assert!(prepare_folder(&other).unwrap_err().contains("not empty"));
        assert!(other.join("mine.txt").exists());

        let file = t.path().join("f");
        fs::write(&file, "x").unwrap();
        assert!(prepare_folder(&file).is_err());
    }

    #[test]
    fn qb_next_to_tool() {
        let t = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "qb.exe" } else { "qb" };
        fs::create_dir_all(t.path().join("target/release")).unwrap();
        fs::write(t.path().join(name), "").unwrap();
        let found = find_qb(None, Some(&t.path().join("target/release"))).unwrap();
        assert_eq!(found, t.path().join(name));
        assert!(find_qb(Some(&t.path().join("nope")), None).is_err());
    }
}
