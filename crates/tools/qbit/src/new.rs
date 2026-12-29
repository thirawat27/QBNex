//! `qbit new <name> [--native]`: a ready-to-publish package folder from the templates in
//! `templates/` (built into qbit).

use std::path::Path;

use crate::manifest::{check_name, is_device_name, is_stdlib_module};

const PACKAGE_TOML: &str = include_str!("../templates/package.toml");
const MODULE: &str = include_str!("../templates/module.bas");
const MODULE_NATIVE: &str = include_str!("../templates/module_native.bas");
const HELLO: &str = include_str!("../templates/hello.bas");
const HELLO_NATIVE: &str = include_str!("../templates/hello_native.bas");
const README: &str = include_str!("../templates/README.md");
const GITIGNORE: &str = include_str!("../templates/gitignore");
const LICENSE: &str = include_str!("../templates/LICENSE.txt");
const CARGO_TOML: &str = include_str!("../templates/Cargo.toml");
const LIB_RS: &str = include_str!("../templates/lib.rs");
const RELEASE: &str = include_str!("../templates/release.yml");
const RELEASE_NATIVE: &str = include_str!("../templates/release_native.yml");

/// `my-lib` -> `MyLib`: the prefix of the module's function names.
pub fn prefix_of(name: &str) -> String {
    name.split('-')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut ch = p.chars();
            ch.next().map(|f| f.to_ascii_uppercase().to_string() + ch.as_str()).unwrap_or_default()
        })
        .collect()
}

fn libs_section(lib: &str) -> String {
    let mut s = String::from("\n# the native library for each platform; qbit installs only the one of the computer\n[libs]\n");
    for (plat, file) in [
        // the systems QBNex itself is built for (and the release workflow builds)
        ("windows-x64", format!("qb_{lib}.dll")),
        ("linux-x64", format!("libqb_{lib}.so")),
        ("linux-arm64", format!("libqb_{lib}.so")),
        ("macos-arm64", format!("libqb_{lib}.dylib")),
        ("macos-x64", format!("libqb_{lib}.dylib")),
    ] {
        s += &format!("{plat} = [\"lib/{plat}/{file}\"]\n");
    }
    s
}

/// Writes a new package called `name` into `dir` (which must be missing or empty).
/// Returns the files written, `/`-separated.
pub fn scaffold(dir: &Path, name: &str, native: bool, qbnex: &str) -> Result<Vec<String>, String> {
    check_name(name)?;
    let module = name.replace('-', "_");
    // the package would be refused by its own package.toml, or by Windows
    if is_device_name(name) {
        return Err(format!("{name} is a device name on Windows, which cannot hold bas/{name}.bas; use another name"));
    }
    if is_stdlib_module(&module) {
        return Err(format!("{module} is a module of the standard library, which $IMPORT finds first; use another name"));
    }
    if dir.exists() && std::fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{} exists and is not empty", dir.display()));
    }
    let lib = module.clone();
    let prefix = prefix_of(name);
    let description = format!("What the {name} package does, in one line");
    let try_it = if native {
        format!(
            "Build the native library for this computer, put it where `package.toml` says, then install\nthe package from this folder and run the example:\n\n```\ncargo build --release\n# Windows: copy target\\release\\qb_{lib}.dll lib\\windows-x64\\\n# Linux:   cp target/release/libqb_{lib}.so lib/linux-x64/\n# macOS:   cp target/release/libqb_{lib}.dylib lib/macos-arm64/   (Intel: lib/macos-x64/)\nqbit install .\nqb run examples/hello.bas\n```"
        )
    } else {
        "Install the package from this folder and run the example:\n\n```\nqbit install .\nqb run examples/hello.bas\n```".to_string()
    };
    let fill = |t: &str| {
        t.replace("{{name}}", name)
            .replace("{{module}}", &module)
            .replace("{{prefix}}", &prefix)
            .replace("{{lib}}", &lib)
            .replace("{{qbnex}}", qbnex)
            .replace("{{description}}", &description)
            .replace("{{libs}}", &if native { libs_section(&lib) } else { String::new() })
            .replace("{{try_it}}", &try_it)
            .replace("{{libs_row}}", if native { "the native libraries, " } else { "" })
            .replace(
                "{{native_rows}}",
                &if native { format!("| `Cargo.toml`, `src/lib.rs` | the native library qb_{lib} (Rust) |\n| `lib/<os>-<arch>/` | the built library, per platform (not in git) |\n") } else { String::new() },
            )
            .replace("{{zips}}", &if native { format!("`{name}-<version>-<os>-<arch>.zip` for every platform") } else { format!("`{name}-<version>-any.zip`") })
    };
    let mut files: Vec<(String, String)> = vec![
        ("package.toml".into(), fill(PACKAGE_TOML)),
        (format!("bas/{name}.bas"), fill(if native { MODULE_NATIVE } else { MODULE })),
        ("examples/hello.bas".into(), fill(if native { HELLO_NATIVE } else { HELLO })),
        ("README.md".into(), fill(README)),
        (".gitignore".into(), fill(GITIGNORE)),
        ("LICENSE.txt".into(), fill(LICENSE)),
        (".github/workflows/release.yml".into(), fill(if native { RELEASE_NATIVE } else { RELEASE })),
    ];
    if native {
        files.push(("Cargo.toml".into(), fill(CARGO_TOML)));
        files.push(("src/lib.rs".into(), fill(LIB_RS)));
    }
    for (rel, text) in &files {
        let path = rel.split('/').fold(dir.to_path_buf(), |p, part| p.join(part));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        // templates keep LF line ends on every system (include_str! of a CRLF checkout too)
        std::fs::write(&path, text.replace("\r\n", "\n")).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(files.into_iter().map(|(r, _)| r).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;

    fn temp(what: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("qbit-new-{what}-{}", crate::store::unique()))
    }

    #[test]
    fn prefixes() {
        assert_eq!(prefix_of("geo"), "Geo");
        assert_eq!(prefix_of("my-cool-lib"), "MyCoolLib");
    }

    #[test]
    fn a_basic_package_parses_and_packs() {
        let d = temp("basic");
        let files = scaffold(&d, "my-geo", false, ">=2.0.0").unwrap();
        assert!(files.contains(&"bas/my-geo.bas".to_string()));
        let m = Manifest::read(&d).unwrap();
        assert_eq!(m.name, "my-geo");
        assert_eq!(m.modules["my_geo"], "bas/my-geo.bas");
        assert!(m.libs.is_empty());
        let bas = std::fs::read_to_string(d.join("bas").join("my-geo.bas")).unwrap();
        assert!(bas.contains("FUNCTION MyGeo_Greet$ (who AS STRING)"));
        assert!(!bas.contains("{{"), "every placeholder is filled");
        let hello = std::fs::read_to_string(d.join("examples").join("hello.bas")).unwrap();
        assert!(hello.contains("'$IMPORT:'my_geo'"));
        let wf = std::fs::read_to_string(d.join(".github").join("workflows").join("release.yml")).unwrap();
        assert!(wf.contains("my-geo-*-any.zip") && wf.contains("${{ github.token }}"));
        let packed = crate::pack::pack(&d, None).unwrap();
        assert_eq!(packed.file_name, "my-geo-0.1.0-any.zip");
        assert!(scaffold(&d, "my-geo", false, ">=2.0.0").unwrap_err().contains("not empty"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A name whose module file or module name a package.toml may not have makes nothing,
    /// rather than a package that never installs.
    #[test]
    fn names_a_package_cannot_use_are_refused() {
        for (name, why) in [("con", "Windows"), ("com1", "Windows"), ("json", "standard library"), ("core", "standard library")] {
            let d = temp(name);
            let made = scaffold(&d, name, false, ">=2.0.0");
            assert!(made.as_ref().is_err_and(|e| e.contains(why)), "{name}: {made:?}");
            assert!(!d.exists(), "{name}");
        }
    }

    /// qbit runs in these workflows with a release it checked by its signature, and the
    /// token that may write releases reaches only the steps that call gh.
    #[test]
    fn the_release_workflows_check_the_signature_and_keep_the_token_to_gh() {
        for text in [RELEASE, RELEASE_NATIVE] {
            let text = text.replace("\r\n", "\n");
            for part in [qb_net::sign::RELEASE_PUBLIC_KEY, "SHA256SUMS.txt.sig", "QBNex release checksums v1", "pkeyutl -verify"] {
                assert!(text.contains(part), "{part}");
            }
            assert!(text.find("pkeyutl -verify") < text.find("sha256sum -c"), "the list is checked before it is used");
            // a second zip, which the signed list does not name, came first in unzip's arguments
            assert!(!text.contains("unzip -o qbit-*"), "only the zip that was checked is unpacked");
            assert!(text.contains("\"${#zips[@]}\" -eq 1"), "a release with two zips is refused");
            let steps: Vec<&str> = text.split("\n      - ").collect();
            assert!(!steps[0].contains("GH_TOKEN"), "not for the whole job");
            for step in &steps[1..] {
                assert_eq!(step.contains("GH_TOKEN"), step.contains("gh release "), "{step}");
                assert!(!(step.contains("GH_TOKEN") && step.contains("./qbit")), "{step}");
            }
        }
    }

    #[test]
    fn a_native_package_lists_every_platform() {
        let d = temp("native");
        scaffold(&d, "fast-math", true, ">=2.0.0").unwrap();
        let m = Manifest::read(&d).unwrap();
        assert_eq!(m.libs.keys().collect::<Vec<_>>(), ["linux-arm64", "linux-x64", "macos-arm64", "macos-x64", "windows-x64"]);
        assert_eq!(m.libs["linux-x64"], vec!["lib/linux-x64/libqb_fast_math.so".to_string()]);
        let cargo = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"qb_fast_math\""));
        let lib = std::fs::read_to_string(d.join("src").join("lib.rs")).unwrap();
        assert!(lib.contains("pub extern \"C\" fn qb_fast_math_abi() -> i32"));
        let bas = std::fs::read_to_string(d.join("bas").join("fast-math.bas")).unwrap();
        assert!(bas.contains("DECLARE DYNAMIC LIBRARY \"qb_fast_math\""));
        // no library built yet: pack says what is missing
        assert!(crate::pack::pack(&d, Some("linux-x64")).unwrap_err().contains("missing"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
