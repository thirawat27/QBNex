//! `package.toml`: what a package is called, which modules `$IMPORT` finds in it, its
//! native libraries per platform and the packages it needs.

use std::collections::BTreeMap;
use std::path::Path;

use semver::Version;
use toml_edit::{DocumentMut, Item};

use crate::platform;
use crate::range::{Range, parse_version};

/// The contract between a package and QBNex that this qbit knows.
pub const SUPPORTED_ABI: i64 = 1;

pub const FILE: &str = "package.toml";

#[derive(Clone, Debug)]
pub struct Manifest {
    pub name: String,
    pub version: Version,
    pub description: String,
    pub license: String,
    pub homepage: String,
    pub repository: String,
    pub qbnex: Option<Range>,
    pub abi: i64,
    /// module name (lower case) -> relative path with `/`
    pub modules: BTreeMap<String, String>,
    /// `<os>-<arch>` -> relative paths with `/`
    pub libs: BTreeMap<String, Vec<String>>,
    pub dependencies: BTreeMap<String, Range>,
}

/// A package name: lower-case letters, digits and `-`, starting with a letter, and no
/// device name, for a package has a folder of its name.
pub fn check_name(name: &str) -> Result<(), String> {
    let ok = name.len() <= 64
        && name.starts_with(|ch: char| ch.is_ascii_lowercase())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.ends_with('-');
    if !ok {
        return Err(format!("\"{name}\" is not a package name (lower-case letters, digits and -, starting with a letter)"));
    }
    if is_device_name(name) {
        return Err(format!("{name} is a device name on Windows, which cannot hold a folder of that name; use another name"));
    }
    Ok(())
}

/// A package's version: three numbers, maybe a pre-release. Build metadata (`+2`) is
/// refused: it does not count when versions are compared, so `1.0.0+2` would stand in for
/// a listed 1.0.0, which never changes.
pub fn package_version(s: &str) -> Result<Version, String> {
    let v = parse_version(s)?;
    if v.build.is_empty() { Ok(v) } else { Err(format!("the version \"{s}\" has build metadata (+{}); a package version has none", v.build)) }
}

/// Characters Windows does not allow in a file name (`\`, `/` and `:` are refused before).
const NOT_IN_NAMES: [char; 6] = ['<', '>', '"', '|', '?', '*'];

/// A name Windows takes for a device (`CON`, `NUL`, `COM1`, ...), with any extension:
/// such a file cannot be made there, and opening the name opens the device.
pub fn is_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ').to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        _ => stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "\u{b9}" | "\u{b2}" | "\u{b3}")),
    }
}

/// A path inside a package: relative, `/`-separated, no `..`, no drive, nothing odd, and
/// nothing Windows cannot hold (a device name, a part ending in `.` or a space, or a
/// character it refuses), so a package unpacks the same on every system.
pub fn check_rel_path(p: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("the path \"{p}\" {why}"));
    if p.is_empty() {
        return bad("is empty");
    }
    if p.contains('\\') {
        return bad("uses \\; write paths in a package with /");
    }
    if p.starts_with('/') || p.contains(':') {
        return bad("is not relative to the package folder");
    }
    if p.chars().any(|ch| ch.is_control()) {
        return bad("has a control character");
    }
    if let Some(ch) = p.chars().find(|ch| NOT_IN_NAMES.contains(ch)) {
        return bad(&format!("has {ch}, which Windows does not allow in a file name"));
    }
    for part in p.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return bad("leaves the package folder or has an empty part");
        }
        if part.ends_with('.') || part.ends_with(' ') {
            return bad("has a part ending in a dot or a space, which Windows drops");
        }
        if is_device_name(part) {
            return bad(&format!("has {part}, a device name on Windows"));
        }
    }
    Ok(())
}

/// The modules of compiler/stdlib. The compiler looks there before it looks in the
/// packages, so a package module of the same name would never be imported.
const STDLIB_MODULES: [&str; 19] = [
    "collections", "core", "csv", "datetime", "ext", "hash", "http", "json", "math", "path", "qbnex", "regex",
    "result", "strings", "sys", "url", "utf8", "ws", "zip",
];

pub fn is_stdlib_module(m: &str) -> bool {
    STDLIB_MODULES.iter().any(|s| s.eq_ignore_ascii_case(m))
}

fn module_name_ok(m: &str) -> bool {
    m.starts_with(|ch: char| ch.is_ascii_alphabetic()) && m.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && m.len() <= 64
}

/// `file is not valid TOML (line n): why`, on one line.
pub fn toml_error(file: &str, src: &str, e: &toml_edit::TomlError) -> String {
    let line = e.span().map(|s| src.get(..s.start).unwrap_or(src).matches('\n').count() + 1);
    match line {
        Some(n) => format!("{file} is not valid TOML (line {n}): {}", e.message().trim()),
        None => format!("{file} is not valid TOML: {}", e.message().trim()),
    }
}

/// A text value of one line. Control characters are refused: qbit prints these values,
/// and an escape sequence in a package's text could rewrite the user's terminal.
fn text(item: &Item, key: &str, what: &str) -> Result<String, String> {
    let s = item.as_str().ok_or_else(|| format!("{what}: {key} must be text in quotes"))?;
    if s.chars().any(char::is_control) {
        return Err(format!("{what}: {key} has a control character (a line end, a tab or an escape); write it on one line"));
    }
    Ok(s.to_string())
}

/// `s` without control characters, for printing text that came from a package or a
/// registry: an index built by another tool may still hold them.
pub fn printable(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

impl Manifest {
    /// Reads and checks the text of a package.toml. File checks are `check_files`'s.
    pub fn parse(src: &str) -> Result<Manifest, String> {
        let doc: DocumentMut = src.parse().map_err(|e| toml_error("package.toml", src, &e))?;
        let w = "package.toml";
        for (key, _) in doc.as_table().iter() {
            if !matches!(key, "package" | "modules" | "libs" | "dependencies") {
                return Err(format!("{w}: unknown section [{key}] (known: [package], [modules], [libs], [dependencies])"));
            }
        }
        let pkg = doc.get("package").and_then(Item::as_table_like).ok_or(format!("{w} has no [package] section"))?;
        for (key, _) in pkg.iter() {
            if !matches!(key, "name" | "version" | "description" | "license" | "qbnex" | "abi" | "authors" | "homepage" | "repository" | "keywords") {
                return Err(format!("{w}: unknown key {key} in [package]"));
            }
        }
        let name = text(pkg.get("name").ok_or(format!("{w}: [package] has no name"))?, "name", w)?;
        check_name(&name).map_err(|e| format!("{w}: {e}"))?;
        let vtext = text(pkg.get("version").ok_or(format!("{w}: [package] has no version"))?, "version", w)?;
        let version = package_version(&vtext).map_err(|e| format!("{w}: {e}"))?;
        let description = pkg.get("description").map(|i| text(i, "description", w)).transpose()?.unwrap_or_default();
        let license = pkg.get("license").map(|i| text(i, "license", w)).transpose()?.unwrap_or_default();
        let homepage = pkg.get("homepage").map(|i| text(i, "homepage", w)).transpose()?.unwrap_or_default();
        let repository = pkg.get("repository").map(|i| text(i, "repository", w)).transpose()?.unwrap_or_default();
        let qbnex = match pkg.get("qbnex") {
            Some(i) => Some(Range::parse(&text(i, "qbnex", w)?).map_err(|e| format!("{w}: qbnex: {e}"))?),
            None => None,
        };
        let abi = match pkg.get("abi") {
            Some(i) => i.as_integer().ok_or(format!("{w}: abi must be a whole number"))?,
            None => return Err(format!("{w}: [package] has no abi (this qbit knows abi {SUPPORTED_ABI})")),
        };
        if abi < 1 {
            return Err(format!("{w}: abi must be 1 or more"));
        }

        let mut modules = BTreeMap::new();
        if let Some(t) = doc.get("modules") {
            let t = t.as_table_like().ok_or(format!("{w}: [modules] must be a table"))?;
            for (m, path) in t.iter() {
                if !module_name_ok(m) {
                    return Err(format!("{w}: \"{m}\" is not a module name (letters, digits and _, starting with a letter)"));
                }
                if is_stdlib_module(m) {
                    return Err(format!("{w}: \"{m}\" is a module of the standard library, which $IMPORT finds first; give the module another name"));
                }
                let path = text(path, m, &format!("{w} [modules]"))?;
                check_rel_path(&path).map_err(|e| format!("{w}: module {m}: {e}"))?;
                if !path.to_ascii_lowercase().ends_with(".bas") {
                    return Err(format!("{w}: module {m} must be a .bas file, not {path}"));
                }
                if modules.insert(m.to_ascii_lowercase(), path).is_some() {
                    return Err(format!("{w}: module {m} is listed twice (module names ignore case)"));
                }
            }
        }
        if modules.is_empty() {
            return Err(format!("{w}: [modules] lists no module; a package needs at least one (name = \"bas/name.bas\")"));
        }

        let mut libs = BTreeMap::new();
        if let Some(t) = doc.get("libs") {
            let t = t.as_table_like().ok_or(format!("{w}: [libs] must be a table"))?;
            for (plat, list) in t.iter() {
                if !platform::is_known(plat) {
                    return Err(format!("{w}: [libs] key {plat} is not a platform (use windows-x64, linux-arm64, macos-arm64 and so on)"));
                }
                let arr = list.as_array().ok_or(format!("{w}: [libs] {plat} must be a list such as [\"lib/{plat}/qb_x.dll\"]"))?;
                let mut paths = Vec::new();
                for v in arr.iter() {
                    let p = v.as_str().ok_or(format!("{w}: [libs] {plat} must list paths in quotes"))?;
                    check_rel_path(p).map_err(|e| format!("{w}: [libs] {plat}: {e}"))?;
                    paths.push(p.to_string());
                }
                if paths.is_empty() {
                    return Err(format!("{w}: [libs] {plat} is an empty list; leave the platform out instead"));
                }
                libs.insert(plat.to_string(), paths);
            }
        }

        let mut dependencies = BTreeMap::new();
        if let Some(t) = doc.get("dependencies") {
            let t = t.as_table_like().ok_or(format!("{w}: [dependencies] must be a table"))?;
            for (dep, r) in t.iter() {
                check_name(dep).map_err(|e| format!("{w}: [dependencies]: {e}"))?;
                if dep == name {
                    return Err(format!("{w}: {name} cannot depend on itself"));
                }
                let r = text(r, dep, &format!("{w} [dependencies]"))?;
                dependencies.insert(dep.to_string(), Range::parse(&r).map_err(|e| format!("{w}: dependency {dep}: {e}"))?);
            }
        }
        Ok(Manifest { name, version, description, license, homepage, repository, qbnex, abi, modules, libs, dependencies })
    }

    pub fn read(dir: &Path) -> Result<Manifest, String> {
        let path = dir.join(FILE);
        let src = std::fs::read_to_string(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound { format!("{} has no package.toml", dir.display()) } else { format!("cannot read {}: {e}", path.display()) }
        })?;
        Manifest::parse(&src).map_err(|e| format!("{}: {e}", dir.display()))
    }

    /// The libraries this package has for `platform` (none when it has no native code).
    pub fn libs_for(&self, platform: &str) -> Result<&[String], String> {
        if self.libs.is_empty() {
            return Ok(&[]);
        }
        self.libs.get(platform).map(Vec::as_slice).ok_or_else(|| {
            let have: Vec<&str> = self.libs.keys().map(String::as_str).collect();
            format!("{} {} has no native library for {platform} (it has {})", self.name, self.version, have.join(", "))
        })
    }

    /// Every module file, and the libraries of `platform`, must be a file inside `dir`
    /// (not a link that leads elsewhere).
    pub fn check_files(&self, dir: &Path, platform: &str) -> Result<(), String> {
        let check = |rel: &str, what: &str| -> Result<(), String> {
            let p = dir.join(rel);
            let meta = std::fs::symlink_metadata(&p).map_err(|_| format!("{} {}: {what} {rel} is missing", self.name, self.version))?;
            if !meta.is_file() {
                return Err(format!("{} {}: {what} {rel} is not a plain file", self.name, self.version));
            }
            Ok(())
        };
        for (m, rel) in &self.modules {
            check(rel, &format!("module {m}:"))?;
        }
        for rel in self.libs_for(platform)? {
            check(rel, "library")?;
        }
        Ok(())
    }

    pub fn check_qbnex(&self, qbnex: &Version) -> Result<(), String> {
        check_compat(&self.name, &self.version, self.qbnex.as_ref(), self.abi, qbnex)
    }
}

/// A package version fits this QBNex when its `qbnex` range holds and its abi is known.
pub fn check_compat(name: &str, version: &Version, range: Option<&Range>, abi: i64, qbnex: &Version) -> Result<(), String> {
    if let Some(r) = range
        && !r.matches_including_pre(qbnex)
    {
        return Err(format!("{name} {version} needs QBNex {r}; this is QBNex {qbnex}"));
    }
    if abi != SUPPORTED_ABI {
        return Err(format!("{name} {version} is built for package abi {abi}; this qbit knows abi {SUPPORTED_ABI} (update QBNex with qb update)"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
[package]
name = "ai"
version = "2.1.0"
description = "Tensors"
license = "MIT"
qbnex = ">=2.0.0"
abi = 1

[modules]
Tensor = "bas/tensor.bas"
nn = "bas/nn.bas"

[libs]
windows-x64 = ["lib/windows-x64/qb_ai.dll"]

[dependencies]
dataframe = "^2.0"
"#;

    #[test]
    fn a_good_manifest() {
        let m = Manifest::parse(GOOD).unwrap();
        assert_eq!(m.name, "ai");
        assert_eq!(m.version, Version::new(2, 1, 0));
        assert_eq!(m.modules.get("tensor").map(String::as_str), Some("bas/tensor.bas"));
        assert_eq!(m.libs["windows-x64"], vec!["lib/windows-x64/qb_ai.dll".to_string()]);
        assert_eq!(m.dependencies["dataframe"].to_string(), "^2.0");
        assert!(m.libs_for("linux-x64").is_err());
        assert_eq!(m.libs_for("windows-x64").unwrap().len(), 1);
        assert!(m.check_qbnex(&Version::new(2, 0, 0)).is_ok());
        assert!(m.check_qbnex(&Version::new(1, 9, 0)).unwrap_err().contains("needs QBNex >=2.0.0"));
    }

    #[test]
    fn bad_manifests_are_refused() {
        let cases = [
            (GOOD.replace("name = \"ai\"", "name = \"Ai\""), "not a package name"),
            (GOOD.replace("name = \"ai\"", "name = \"1ai\""), "not a package name"),
            (GOOD.replace("2.1.0", "2.1"), "not a version"),
            (GOOD.replace("bas/tensor.bas", "../tensor.bas"), "leaves the package"),
            (GOOD.replace("bas/tensor.bas", "/etc/tensor.bas"), "not relative"),
            (GOOD.replace("bas/tensor.bas", "C:/x/tensor.bas"), "not relative"),
            (GOOD.replace("bas/tensor.bas", "bas\\\\tensor.bas"), "uses \\"),
            (GOOD.replace("bas/tensor.bas", "bas/tensor.txt"), ".bas file"),
            (GOOD.replace("windows-x64 =", "windows-x86 ="), "not a platform"),
            (GOOD.replace("lib/windows-x64/qb_ai.dll", "../qb_ai.dll"), "leaves the package"),
            (GOOD.replace("^2.0", "two"), "not a version range"),
            (GOOD.replace("dataframe =", "ai ="), "itself"),
            (GOOD.replace("abi = 1", "abi = \"1\""), "whole number"),
            (GOOD.replace("abi = 1\n", ""), "no abi"),
            (GOOD.replace("[modules]", "[module]"), "unknown section"),
            (GOOD.replace("license", "licence"), "unknown key"),
            (GOOD.replace("nn = \"bas/nn.bas\"", "TENSOR = \"bas/nn.bas\""), "twice"),
            ("[package]\nname = \"x\"\nversion = \"1.0.0\"\nabi = 1\n".to_string(), "no module"),
            ("not toml [".to_string(), "not valid TOML"),
            (GOOD.replace("Tensors", "Ten\\u001b[2Jsors"), "control character"),
            (GOOD.replace("Tensors", "two\\nlines"), "control character"),
            (GOOD.replace("license = \"MIT\"", "license = \"MIT\\u0007\""), "control character"),
        ];
        for (src, want) in cases {
            let e = Manifest::parse(&src).expect_err(want);
            assert!(e.contains(want), "{want}: got {e}");
        }
    }

    /// Paths Windows cannot create (or turns into a device) are refused on every system, so
    /// a package unpacks the same everywhere.
    #[test]
    fn paths_windows_cannot_hold_are_refused() {
        for p in ["con", "bas/CON.bas", "lib/aux", "nul.txt", "bas/Com1.bas", "lpt9", "bas/x.bas.", "bas/x.bas ", "dir./x.bas", "a|b.bas", "a?.bas", "a*.bas", "a<b", "a>b", "a\"b"] {
            assert!(check_rel_path(p).is_err(), "{p}");
        }
        for p in ["bas/console.bas", "bas/con_x.bas", "lib/auxiliary.dll", "bas/com10.bas", "bas/.hidden", "a.b.c/x.bas"] {
            assert!(check_rel_path(p).is_ok(), "{p}");
        }
    }

    #[test]
    fn printing_drops_control_characters() {
        assert_eq!(printable("a\u{1b}[31mb\r\nc\u{9b}d"), "a[31mbcd");
        assert_eq!(printable("ภาษาไทย ok"), "ภาษาไทย ok");
    }

    #[test]
    fn abi_and_qbnex_mismatch() {
        let m = Manifest::parse(&GOOD.replace("abi = 1", "abi = 2")).unwrap();
        assert!(m.check_qbnex(&Version::new(2, 2, 0)).unwrap_err().contains("abi 2"));
    }

    /// The list of standard library modules is the files in compiler/stdlib.
    #[test]
    fn stdlib_module_names_follow_compiler_stdlib() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../compiler/stdlib");
        let mut found: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| {
                let p = e.unwrap().path();
                (p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bas")))
                    .then(|| p.file_stem().unwrap().to_string_lossy().to_ascii_lowercase())
            })
            .collect();
        found.sort();
        assert_eq!(found, STDLIB_MODULES);
        let e = Manifest::parse(&GOOD.replace("nn = ", "json = ")).unwrap_err();
        assert!(e.contains("standard library"), "{e}");
    }
}
