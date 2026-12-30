//! A project: a folder with `qbnex.toml` (the ranges it wants) and `qbnex.lock` (the exact
//! versions qbit chose, written by qbit).
//!
//! qbnex.lock is read by the compiler (BASIC), which takes the `name = "..."` and
//! `version = "..."` lines inside each `[[package]]`, so its shape is fixed:
//!
//! ```text
//! # qbnex.lock, written by qbit. Do not edit.
//! version = 1
//!
//! [[package]]
//! name = "ai"
//! version = "2.1.0"
//! sha256 = "<the zip this computer installed, or the folder hash of a local install>"
//! source = "registry"
//! sha256-linux-x64 = "<zip of each platform the registry lists, when the package has native code>"
//! sha256-windows-x64 = "..."
//! dependencies = ["dataframe"]
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use semver::Version;
use toml_edit::{DocumentMut, Item};

use crate::manifest::{check_name, is_device_name, toml_error};
use crate::range::{Range, parse_version};
use crate::store::write_atomic;

pub const TOML: &str = "qbnex.toml";
pub const LOCK: &str = "qbnex.lock";

/// The folder with qbnex.toml: `start` or the nearest of its parents.
pub fn find(start: &Path) -> Option<PathBuf> {
    start.ancestors().find(|d| d.join(TOML).is_file()).map(Path::to_path_buf)
}

pub struct Project {
    pub dir: PathBuf,
    doc: DocumentMut,
    src: String,
}

impl Project {
    pub fn open(dir: &Path) -> Result<Project, String> {
        let path = dir.join(TOML);
        let src = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let doc: DocumentMut = src.parse().map_err(|e| toml_error(&path.display().to_string(), &src, &e))?;
        let p = Project { dir: dir.to_path_buf(), doc, src };
        p.dependencies()?;
        Ok(p)
    }

    /// `[dependencies]`: name -> range.
    pub fn dependencies(&self) -> Result<BTreeMap<String, Range>, String> {
        let mut out = BTreeMap::new();
        let Some(t) = self.doc.get("dependencies") else { return Ok(out) };
        let t = t.as_table_like().ok_or(format!("{TOML}: [dependencies] must be a table"))?;
        for (name, r) in t.iter() {
            check_name(name).map_err(|e| format!("{TOML}: {e}"))?;
            let text = r.as_str().ok_or(format!("{TOML}: the range of {name} must be text in quotes, such as \"^2.1\""))?;
            out.insert(name.to_string(), Range::parse(text).map_err(|e| format!("{TOML}: {name}: {e}"))?);
        }
        Ok(out)
    }

    pub fn set_dependency(&mut self, name: &str, range: &Range) -> Result<(), String> {
        let deps = self.doc.entry("dependencies").or_insert(toml_edit::table());
        let deps = deps.as_table_like_mut().ok_or(format!("{TOML}: [dependencies] must be a table"))?;
        deps.insert(name, toml_edit::value(range.to_string()));
        Ok(())
    }

    pub fn remove_dependency(&mut self, name: &str) -> bool {
        self.doc.get_mut("dependencies").and_then(Item::as_table_like_mut).is_some_and(|t| t.remove(name).is_some())
    }

    /// Writes qbnex.toml back when it changed; the rest of the file stays as it was.
    pub fn save(&mut self) -> Result<(), String> {
        let text = self.doc.to_string();
        if text != self.src {
            write_atomic(&self.dir.join(TOML), text.as_bytes())?;
            self.src = text;
        }
        Ok(())
    }

    pub fn lock_path(&self) -> PathBuf {
        self.dir.join(LOCK)
    }
}

/// The text of a new qbnex.toml for a project called `name`.
pub fn init_text(name: &str) -> String {
    format!("[project]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\n")
}

/// A project name made from a folder name: lower case, `-` for anything else.
pub fn name_from_folder(folder: &str) -> String {
    let mut s: String = folder.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch.to_ascii_lowercase() } else { '-' }).collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-').to_string();
    let s = if s.starts_with(|ch: char| ch.is_ascii_lowercase()) { s } else { format!("app-{s}").trim_end_matches('-').to_string() };
    let s = s.chars().take(64).collect::<String>().trim_end_matches('-').to_string();
    if is_device_name(&s) { format!("app-{s}") } else { s }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockEntry {
    pub name: String,
    pub version: Version,
    pub sha256: String,
    /// `registry` or `local`
    pub source: String,
    /// platform -> sha256 of its zip (only for packages with a zip per platform)
    pub platforms: BTreeMap<String, String>,
    pub dependencies: Vec<String>,
}

impl LockEntry {
    /// The hash this platform's copy must have, or "" when the lock does not know it.
    /// `sha256` is the copy of the computer that wrote the lock: it pins every platform
    /// only when the package has one zip for all of them (no per-platform hashes listed).
    /// With per-platform hashes, a platform without one falls back to the `any` zip, and
    /// else is not pinned, so another platform's zip is never taken for a changed one.
    pub fn sha_for(&self, platform: &str) -> &str {
        if let Some(h) = self.platforms.get(platform).or_else(|| self.platforms.get("any")) {
            return h;
        }
        if self.platforms.is_empty() { &self.sha256 } else { "" }
    }
}

/// What an entry may hold. The compiler (BASIC) reads the lock line by line without a
/// TOML parser, so every value is from a fixed alphabet: a name, a version, hex digits, a
/// known word. A value outside it is refused when written and when read; nothing has to
/// be escaped.
fn check_entry(e: &LockEntry) -> Result<(), String> {
    let n = &e.name;
    check_name(n)?;
    if !(e.sha256.is_empty() || qb_net::is_sha256(&e.sha256)) {
        return Err(format!("{n}: sha256 is not 64 hex digits"));
    }
    if !matches!(e.source.as_str(), "registry" | "local") {
        return Err(format!("{n}: source must be registry or local, not \"{}\"", crate::manifest::printable(&e.source)));
    }
    for (p, h) in &e.platforms {
        if p != "any" && !crate::platform::is_known(p) {
            return Err(format!("{n}: sha256-{} names no platform", crate::manifest::printable(p)));
        }
        if !qb_net::is_sha256(h) {
            return Err(format!("{n}: sha256-{p} is not 64 hex digits"));
        }
    }
    for d in &e.dependencies {
        check_name(d).map_err(|err| format!("{n}: dependency {err}"))?;
    }
    Ok(())
}

pub fn lock_text(entries: &BTreeMap<String, LockEntry>) -> Result<String, String> {
    let mut out = String::from("# qbnex.lock, written by qbit. Do not edit.\nversion = 1\n");
    for e in entries.values() {
        check_entry(e).map_err(|err| format!("not writing {LOCK}: {err}"))?;
        out += "\n[[package]]\n";
        out += &format!("name = \"{}\"\n", e.name);
        out += &format!("version = \"{}\"\n", e.version);
        out += &format!("sha256 = \"{}\"\n", e.sha256);
        out += &format!("source = \"{}\"\n", e.source);
        for (p, h) in &e.platforms {
            out += &format!("sha256-{p} = \"{h}\"\n");
        }
        let deps: Vec<String> = e.dependencies.iter().map(|d| format!("\"{d}\"")).collect();
        out += &format!("dependencies = [{}]\n", deps.join(", "));
    }
    Ok(out)
}

pub fn write_lock(path: &Path, entries: &BTreeMap<String, LockEntry>) -> Result<(), String> {
    write_atomic(path, lock_text(entries)?.as_bytes())
}

pub fn parse_lock(src: &str) -> Result<BTreeMap<String, LockEntry>, String> {
    let doc: DocumentMut = src.parse().map_err(|e| toml_error(LOCK, src, &e))?;
    if let Some(v) = doc.get("version").and_then(Item::as_integer)
        && v > 1
    {
        return Err(format!("{LOCK} is version {v}; this qbit reads version 1 (update QBNex with qb update)"));
    }
    let mut out = BTreeMap::new();
    let Some(list) = doc.get("package") else { return Ok(out) };
    let list = list.as_array_of_tables().ok_or(format!("{LOCK}: package must be [[package]] entries"))?;
    for t in list.iter() {
        let s = |k: &str| t.get(k).and_then(Item::as_str).map(str::to_string);
        let name = s("name").ok_or(format!("{LOCK}: a [[package]] has no name"))?;
        check_name(&name).map_err(|e| format!("{LOCK}: {e}"))?;
        let version = parse_version(&s("version").ok_or(format!("{LOCK}: {name} has no version"))?).map_err(|e| format!("{LOCK}: {name}: {e}"))?;
        let mut platforms = BTreeMap::new();
        for (k, v) in t.iter() {
            if let Some(p) = k.strip_prefix("sha256-") {
                let h = v.as_str().ok_or(format!("{LOCK}: {name}: {k} must be text in quotes"))?;
                platforms.insert(p.to_string(), h.to_ascii_lowercase());
            }
        }
        let dependencies = match t.get("dependencies") {
            None => Vec::new(),
            Some(d) => {
                let a = d.as_array().ok_or(format!("{LOCK}: {name}: dependencies must be a list of names"))?;
                a.iter().map(|v| v.as_str().map(str::to_string).ok_or(format!("{LOCK}: {name}: dependencies must be a list of names"))).collect::<Result<_, _>>()?
            }
        };
        let e = LockEntry {
            name: name.clone(),
            version,
            sha256: s("sha256").unwrap_or_default().to_ascii_lowercase(),
            source: s("source").unwrap_or_else(|| "registry".into()),
            platforms,
            dependencies,
        };
        check_entry(&e).map_err(|err| format!("{LOCK}: {err}"))?;
        if out.insert(name.clone(), e).is_some() {
            return Err(format!("{LOCK} lists {name} twice"));
        }
    }
    Ok(out)
}

pub fn read_lock(path: &Path) -> Result<Option<BTreeMap<String, LockEntry>>, String> {
    match std::fs::read_to_string(path) {
        Ok(src) => parse_lock(&src).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// The entries of `lock` that `roots` reach through their dependencies.
pub fn reachable(lock: &BTreeMap<String, LockEntry>, roots: impl IntoIterator<Item = String>) -> BTreeMap<String, LockEntry> {
    let mut out = BTreeMap::new();
    let mut todo: Vec<String> = roots.into_iter().collect();
    while let Some(n) = todo.pop() {
        if out.contains_key(&n) {
            continue;
        }
        if let Some(e) = lock.get(&n) {
            todo.extend(e.dependencies.iter().cloned());
            out.insert(n, e.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_round_trip_and_shape() {
        let mut m = BTreeMap::new();
        m.insert(
            "ai".to_string(),
            LockEntry {
                name: "ai".into(),
                version: Version::new(2, 1, 0),
                sha256: "a".repeat(64),
                source: "registry".into(),
                platforms: [("linux-x64".to_string(), "b".repeat(64))].into(),
                dependencies: vec!["dataframe".into()],
            },
        );
        let text = lock_text(&m).unwrap();
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        assert_eq!(
            text,
            format!("# qbnex.lock, written by qbit. Do not edit.\nversion = 1\n\n[[package]]\nname = \"ai\"\nversion = \"2.1.0\"\nsha256 = \"{a}\"\nsource = \"registry\"\nsha256-linux-x64 = \"{b}\"\ndependencies = [\"dataframe\"]\n")
        );
        let back = parse_lock(&text).unwrap();
        assert_eq!(back, m);
        assert_eq!(back["ai"].sha_for("linux-x64"), b);
        assert_eq!(back["ai"].sha_for("windows-x64"), "", "only linux-x64's hash is known");
    }

    /// A value the compiler's line reader would misread is refused both ways.
    #[test]
    fn odd_lock_values_are_refused() {
        let good = LockEntry { name: "ai".into(), version: Version::new(1, 0, 0), sha256: String::new(), source: "local".into(), platforms: BTreeMap::new(), dependencies: Vec::new() };
        let one = |e: LockEntry| [(e.name.clone(), e)].into_iter().collect::<BTreeMap<_, _>>();
        assert!(lock_text(&one(good.clone())).is_ok());
        let bad = [
            LockEntry { sha256: "x\"\nname = \"evil".into(), ..good.clone() },
            LockEntry { source: "registry\"\n[[package]]".into(), ..good.clone() },
            LockEntry { platforms: [("linux-x64\"".to_string(), "a".repeat(64))].into(), ..good.clone() },
            LockEntry { platforms: [("linux-x64".to_string(), "zz".into())].into(), ..good.clone() },
            LockEntry { dependencies: vec!["a\", \"b".into()], ..good.clone() },
        ];
        for e in bad {
            assert!(lock_text(&one(e.clone())).is_err(), "{e:?}");
        }
        let head = "version = 1\n[[package]]\nname = \"ai\"\nversion = \"1.0.0\"\n";
        for (extra, why) in [
            ("sha256 = \"nope\"\n", "sha256"),
            ("source = \"web\"\n", "source"),
            ("sha256-mars-x64 = \"{a}\"\n", "names no platform"),
            ("sha256-linux-x64 = 5\n", "text in quotes"),
            ("dependencies = [\"Bad Name\"]\n", "dependency"),
            ("dependencies = \"ai\"\n", "list of names"),
        ] {
            let text = format!("{head}{}", extra.replace("{a}", &"a".repeat(64)));
            let e = parse_lock(&text).unwrap_err();
            assert!(e.contains(why), "{extra}: {e}");
        }
    }

    /// A platform the lock has no hash for is not pinned to another platform's zip: its
    /// hash was not known when the lock was written.
    #[test]
    fn a_platform_without_a_hash_is_not_pinned_to_another() {
        let e = |platforms: &[(&str, &str)]| LockEntry {
            name: "ai".into(),
            version: Version::new(1, 0, 0),
            sha256: "win".into(),
            source: "registry".into(),
            platforms: platforms.iter().map(|(p, h)| (p.to_string(), h.to_string())).collect(),
            dependencies: Vec::new(),
        };
        let only_here = e(&[("windows-x64", "win")]);
        assert_eq!(only_here.sha_for("windows-x64"), "win");
        assert_eq!(only_here.sha_for("linux-x64"), "", "not known when the lock was written");
        let with_any = e(&[("windows-x64", "win"), ("any", "all")]);
        assert_eq!(with_any.sha_for("linux-x64"), "all", "the zip for every platform");
        assert_eq!(e(&[]).sha_for("macos-arm64"), "win", "one zip for every platform: one hash");
    }

    #[test]
    fn editing_keeps_the_rest_of_the_file() {
        let dir = std::env::temp_dir().join(format!("qbit-proj-{}", crate::store::unique()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = "# my project\n[project]\nname = \"demo\" # the name\n\n[dependencies]\nai = \"^2.0\"\n";
        std::fs::write(dir.join(TOML), src).unwrap();
        let mut p = Project::open(&dir).unwrap();
        p.set_dependency("dataframe", &Range::parse("^2.1").unwrap()).unwrap();
        p.save().unwrap();
        let text = std::fs::read_to_string(dir.join(TOML)).unwrap();
        assert!(text.starts_with("# my project\n[project]\nname = \"demo\" # the name\n"), "{text}");
        assert!(text.contains("ai = \"^2.0\"\ndataframe = \"^2.1\"\n"), "{text}");
        let mut p = Project::open(&dir).unwrap();
        assert!(p.remove_dependency("ai"));
        p.save().unwrap();
        assert_eq!(Project::open(&dir).unwrap().dependencies().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_from_folders() {
        assert_eq!(name_from_folder("My Game 2"), "my-game-2");
        assert_eq!(name_from_folder("2048"), "app-2048");
        assert_eq!(name_from_folder("___"), "app");
        assert!(check_name(&name_from_folder("Ünïcode Stuff")).is_ok());
        // a folder of this name can be made on Linux
        assert_eq!(name_from_folder("aux"), "app-aux");
        assert!(check_name("aux").is_err() && check_name("com1").is_err() && check_name("com10").is_ok());
    }
}
