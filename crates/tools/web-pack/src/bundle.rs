//! The data files of a program (`--data`) and the `qbnex.json` that describes the bundle.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};

use crate::b64;

/// A file that goes into the program's virtual file system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFile {
    /// Path inside the program, `/` separated, relative to its start folder.
    pub path: String,
    pub source: PathBuf,
    pub size: u64,
}

/// Percent-encodes a path for a URL; `/` stays.
pub fn url_path(path: &str) -> String {
    let mut s = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-' | b'/') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Adds the files under `dir`, but not those of `skip` (canonical paths) nor the hidden
/// ones (`.git`, `.env`): the page gives its files to everyone who opens it.
fn walk(dir: &Path, prefix: &str, skip: &[PathBuf], out: &mut Vec<DataFile>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        let p = e.path();
        if !skip.is_empty() && fs::canonicalize(&p).is_ok_and(|c| skip.contains(&c)) {
            continue;
        }
        // a symbolic link to a folder could loop; a link to a file is read as the file
        let link = fs::symlink_metadata(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        if link.is_dir() {
            walk(&p, &path, skip, out)?;
        } else if let Ok(meta) = fs::metadata(&p)
            && meta.is_file()
        {
            out.push(DataFile { path, source: p, size: meta.len() });
        }
    }
    Ok(())
}

/// Collects the files of every `--data` folder. A folder keeps its own name as a prefix,
/// except `.` (and a folder with no name) and the folder the program is in, which add
/// their files at the top. Later folders win over earlier ones; the returned warnings
/// say which files were replaced. `outputs` are what this run writes and what an earlier
/// one wrote: with `--data .` they would go into the bundle, which then grew with every run.
pub fn collect(dirs: &[PathBuf], program_dir: &Path, outputs: &[PathBuf]) -> Result<(Vec<DataFile>, Vec<String>), String> {
    // keyed by the lower-case path, so a later file replaces an earlier one in one lookup
    // instead of a scan of everything collected so far
    let mut all: std::collections::HashMap<String, DataFile> = std::collections::HashMap::new();
    let mut warnings = Vec::new();
    let prog_dir = fs::canonicalize(program_dir).ok();
    // one that is not there yet has no canonical path, and nothing to leave out
    let skip: Vec<PathBuf> = outputs.iter().filter_map(|p| fs::canonicalize(p).ok()).collect();
    for dir in dirs {
        if !dir.is_dir() {
            return Err(format!("--data {}: not a folder", dir.display()));
        }
        let canon = fs::canonicalize(dir).map_err(|e| format!("--data {}: {e}", dir.display()))?;
        let is_dot = dir.components().all(|c| matches!(c, Component::CurDir));
        let prefix = if is_dot || prog_dir.as_ref() == Some(&canon) {
            String::new()
        } else {
            canon.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        };
        let mut found = Vec::new();
        walk(dir, &prefix, &skip, &mut found)?;
        for f in found {
            let key = f.path.to_ascii_lowercase();
            let path = f.path.clone();
            if all.insert(key, f).is_some() {
                warnings.push(format!("{path} is in two --data folders; the later one is used"));
            }
        }
    }
    let mut all: Vec<DataFile> = all.into_values().collect();
    all.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((all, warnings))
}

/// Everything `qbnex.json` needs besides the files.
pub struct Manifest<'a> {
    pub title: &'a str,
    pub persist: Option<String>,
    pub files: &'a [DataFile],
}

/// `qbnex.json` of a folder bundle: files are fetched from `files/<path>`.
pub fn manifest_folder(m: &Manifest) -> Value {
    let files: Vec<Value> = m
        .files
        .iter()
        .map(|f| json!({ "path": f.path, "url": format!("files/{}", url_path(&f.path)), "size": f.size }))
        .collect();
    base(m, "prog.qir", files)
}

/// `qbnex.json` of a single-file bundle: the QIR and the files are inline.
pub fn manifest_inline(m: &Manifest, qir: &str) -> Result<Value, String> {
    let mut files = Vec::new();
    for f in m.files {
        let bytes = fs::read(&f.source).map_err(|e| format!("cannot read {}: {e}", f.source.display()))?;
        files.push(json!({ "path": f.path, "data": b64::encode(&bytes), "size": bytes.len() }));
    }
    let mut v = base(m, "prog.qir", files);
    v["qir"] = Value::String(qir.to_string());
    Ok(v)
}

fn base(m: &Manifest, program: &str, files: Vec<Value>) -> Value {
    json!({
        "format": 1,
        "qbnex": env!("CARGO_PKG_VERSION"),
        "title": m.title,
        "program": program,
        "files": files,
        "persist": m.persist,
        "screen": { "scale": "auto", "smooth": false },
        "input": { "stdin": "" },
    })
}

/// The key under which the browser keeps the program's saved files: the file name of the
/// program, lower case, letters and digits. A name with anything else in it gets a short
/// hash of the name as well, so `my game` and `my_game` on one site keep their own files.
pub fn persist_key(stem: &str) -> String {
    let name = stem.to_ascii_lowercase();
    let k: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let k = k.trim_matches('-');
    if k == name && !k.is_empty() {
        return name;
    }
    // FNV-1a
    let hash = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    format!("{}-{hash:08x}", if k.is_empty() { "prog" } else { k })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(root: &Path) {
        fs::create_dir_all(root.join("levels/sub")).unwrap();
        fs::write(root.join("levels/l1.dat"), b"abc").unwrap();
        fs::write(root.join("levels/sub/x y.txt"), b"hi").unwrap();
        fs::write(root.join("game.bas"), b"CLS").unwrap();
    }

    #[test]
    fn folder_name_is_kept() {
        let t = tempfile::tempdir().unwrap();
        tree(t.path());
        let (f, w) = collect(&[t.path().join("levels")], &t.path().join("elsewhere"), &[]).unwrap();
        assert!(w.is_empty());
        let paths: Vec<_> = f.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["levels/l1.dat", "levels/sub/x y.txt"]);
        assert_eq!(f[0].size, 3);
    }

    #[test]
    fn program_folder_adds_at_the_top() {
        let t = tempfile::tempdir().unwrap();
        tree(t.path());
        let (f, _) = collect(&[t.path().to_path_buf()], t.path(), &[]).unwrap();
        let paths: Vec<_> = f.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["game.bas", "levels/l1.dat", "levels/sub/x y.txt"]);
    }

    /// `-d .` in a project folder: `.git`, `.env` and the like are not for the visitors of
    /// the page.
    #[test]
    fn hidden_files_stay_out() {
        let t = tempfile::tempdir().unwrap();
        tree(t.path());
        fs::create_dir_all(t.path().join(".git")).unwrap();
        fs::write(t.path().join(".git/config"), b"x").unwrap();
        fs::write(t.path().join(".env"), b"KEY=1").unwrap();
        fs::write(t.path().join("levels/.DS_Store"), b"x").unwrap();
        let (f, _) = collect(&[t.path().to_path_buf()], t.path(), &[]).unwrap();
        let paths: Vec<_> = f.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["game.bas", "levels/l1.dat", "levels/sub/x y.txt"]);
        // a folder named on purpose is packed
        let (f, _) = collect(&[t.path().join(".git")], t.path(), &[]).unwrap();
        assert_eq!(f[0].path, ".git/config");
    }

    #[test]
    fn later_folder_wins() {
        let t = tempfile::tempdir().unwrap();
        for d in ["a", "b"] {
            fs::create_dir_all(t.path().join(d).join("same")).unwrap();
            fs::write(t.path().join(d).join("same/f.txt"), d).unwrap();
        }
        // same relative name under different folder names does not clash
        let (f, w) = collect(&[t.path().join("a/same"), t.path().join("b/same")], t.path(), &[]).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(w.len(), 1);
        assert_eq!(fs::read(&f[0].source).unwrap(), b"b");
    }

    #[test]
    fn not_a_folder() {
        let t = tempfile::tempdir().unwrap();
        assert!(collect(&[t.path().join("nope")], t.path(), &[]).is_err());
    }

    #[test]
    fn urls_are_encoded() {
        assert_eq!(url_path("a b/c#d.txt"), "a%20b/c%23d.txt");
        assert_eq!(url_path("DATA/LEVEL1.DAT"), "DATA/LEVEL1.DAT");
    }

    #[test]
    fn manifests() {
        let t = tempfile::tempdir().unwrap();
        tree(t.path());
        let (f, _) = collect(&[t.path().join("levels")], t.path(), &[]).unwrap();
        let m = Manifest { title: "T", persist: Some("g".into()), files: &f };
        let v = manifest_folder(&m);
        assert_eq!(v["format"], 1);
        assert_eq!(v["program"], "prog.qir");
        assert_eq!(v["persist"], "g");
        assert_eq!(v["files"][1]["url"], "files/levels/sub/x%20y.txt");
        assert!(v["files"][0].get("data").is_none());
        let v = manifest_inline(&m, "QIR TEXT").unwrap();
        assert_eq!(v["qir"], "QIR TEXT");
        assert_eq!(v["files"][0]["data"], "YWJj");
        assert!(v["files"][0].get("url").is_none());
        let none = Manifest { title: "T", persist: None, files: &[] };
        assert!(manifest_folder(&none)["persist"].is_null());
    }

    /// Pages of one site share the browser's store: two programs must not share a key.
    #[test]
    fn persist_keys() {
        for plain in ["game", "Game2", "my-game"] {
            assert_eq!(persist_key(plain), plain.to_ascii_lowercase());
        }
        let k = persist_key("My Game 2");
        assert!(k.starts_with("my-game-2-") && k.len() == "my-game-2-".len() + 8, "{k}");
        assert_eq!(k, persist_key("my game 2"));
        let names = ["my game 2", "my_game_2", "my.game.2", "my-game-2", "my-game-2-", "***", "???", "prog", "\u{e40}\u{e01}\u{e21}", "\u{e07}\u{e39}"];
        let keys: std::collections::HashSet<String> = names.iter().map(|n| persist_key(n)).collect();
        assert_eq!(keys.len(), names.len(), "{keys:?}");
        assert!(keys.iter().all(|k| k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')), "{keys:?}");
    }
}
