//! Finds the files the page needs: the wasm VM and the scripts that load it.

use std::path::{Path, PathBuf};

pub const WASM: &str = "qb_web.wasm";
pub const QBNEX_JS: &str = "qbnex.js";
pub const WORKER_JS: &str = "worker.js";
pub const PLAYER_JS: &str = "player.js";
pub const TEMPLATE: &str = "template.html";
/// Every file the runtime is made of.
pub const FILES: [&str; 5] = [WASM, QBNEX_JS, WORKER_JS, PLAYER_JS, TEMPLATE];

/// Where the five runtime files are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    pub wasm: PathBuf,
    pub qbnex_js: PathBuf,
    pub worker_js: PathBuf,
    pub player_js: PathBuf,
    pub template: PathBuf,
    /// A word for messages: where they were found.
    pub origin: String,
}

/// Places the lookup starts from.
#[derive(Debug, Clone, Default)]
pub struct Search {
    /// The folder of this tool.
    pub exe_dir: Option<PathBuf>,
    /// The folder of the `qb` that compiles.
    pub qb_dir: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
    /// `CARGO_TARGET_DIR`
    pub cargo_target_dir: Option<PathBuf>,
    /// `--runtime`: a folder with the five files in it.
    pub explicit: Option<PathBuf>,
}

const WASM_TARGET: &str = "wasm32-unknown-unknown";
/// Profile folders of a wasm build, best first.
const WASM_PROFILES: [&str; 2] = ["wasm-release", "release"];

fn scripts_in(dir: &Path) -> Option<[PathBuf; 4]> {
    let all = [QBNEX_JS, WORKER_JS, PLAYER_JS, TEMPLATE].map(|n| dir.join(n));
    all.iter().all(|p| p.is_file()).then_some(all)
}

fn assemble(dir: &Path, wasm: PathBuf, origin: String) -> Option<Runtime> {
    let [qbnex_js, worker_js, player_js, template] = scripts_in(dir)?;
    Some(Runtime { wasm, qbnex_js, worker_js, player_js, template, origin })
}

/// Wasm files a checkout can hold, best first.
fn checkout_wasm_candidates(root: &Path, www: &Path, cargo_target_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for profile in WASM_PROFILES {
        v.push(root.join("target").join("wasm").join(WASM_TARGET).join(profile).join(WASM));
    }
    if let Some(t) = cargo_target_dir {
        for profile in WASM_PROFILES {
            v.push(t.join("wasm").join(WASM_TARGET).join(profile).join(WASM));
            v.push(t.join(WASM_TARGET).join(profile).join(WASM));
        }
    }
    for profile in WASM_PROFILES {
        v.push(root.join("target").join(WASM_TARGET).join(profile).join(WASM));
    }
    v.push(www.join(WASM));
    v
}

pub fn locate(s: &Search) -> Result<Runtime, String> {
    let mut tried: Vec<String> = Vec::new();

    if let Some(dir) = &s.explicit {
        let wasm = dir.join(WASM);
        if let Some(rt) = wasm.is_file().then(|| assemble(dir, wasm.clone(), format!("{}", dir.display()))).flatten() {
            return Ok(rt);
        }
        return Err(format!("{} does not hold all of: {}", dir.display(), FILES.join(", ")));
    }

    // 1. an install: <install>/web/ next to qb (and next to this tool)
    for base in [s.qb_dir.as_deref(), s.exe_dir.as_deref()].into_iter().flatten() {
        let dir = base.join("web");
        let wasm = dir.join(WASM);
        tried.push(dir.display().to_string());
        if wasm.is_file()
            && let Some(rt) = assemble(&dir, wasm, dir.display().to_string())
        {
            return Ok(rt);
        }
    }

    // 2. a checkout: crates/web/www, and the wasm a cargo build left in target/
    let mut roots: Vec<PathBuf> = Vec::new();
    for start in [s.exe_dir.as_deref(), s.qb_dir.as_deref(), s.cwd.as_deref()].into_iter().flatten() {
        for a in start.ancestors().take(6) {
            if !roots.iter().any(|r| r == a) {
                roots.push(a.to_path_buf());
            }
        }
    }
    let mut www_without_wasm: Option<PathBuf> = None;
    for root in &roots {
        let www = root.join("crates").join("web").join("www");
        if !www.is_dir() {
            continue;
        }
        tried.push(www.display().to_string());
        if scripts_in(&www).is_none() {
            continue;
        }
        for wasm in checkout_wasm_candidates(root, &www, s.cargo_target_dir.as_deref()) {
            if wasm.is_file()
                && let Some(rt) = assemble(&www, wasm, format!("checkout {}", root.display()))
            {
                return Ok(rt);
            }
        }
        www_without_wasm.get_or_insert(www);
    }

    if let Some(www) = www_without_wasm {
        return Err(format!(
            "the web runtime was found in {} but {WASM} is not built.\n\
             Build it with: cargo build -p qb-web --profile wasm-release --target wasm32-unknown-unknown --target-dir target/wasm\n\
             (rustup target add wasm32-unknown-unknown first; use --release if the wasm-release profile does not exist)",
            www.display()
        ));
    }
    let mut msg = format!(
        "the web runtime ({}) was not found.\n\
         An install has it in the web folder next to qb; a checkout has it in crates/web/www (scripts)\n\
         and target/wasm/{WASM_TARGET}/wasm-release/{WASM} (build it with cargo, see crates/web/README.md).",
        FILES.join(", ")
    );
    if !tried.is_empty() {
        msg.push_str("\nLooked in:");
        for t in tried {
            msg.push_str("\n  ");
            msg.push_str(&t);
        }
    }
    Err(msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn put(dir: &Path, names: &[&str]) {
        fs::create_dir_all(dir).unwrap();
        for n in names {
            fs::write(dir.join(n), n).unwrap();
        }
    }

    #[test]
    fn install_layout_wins() {
        let t = tempfile::tempdir().unwrap();
        put(&t.path().join("web"), &FILES);
        let rt = locate(&Search { exe_dir: Some(t.path().to_path_buf()), ..Default::default() }).unwrap();
        assert_eq!(rt.wasm, t.path().join("web").join(WASM));
        assert_eq!(rt.template, t.path().join("web").join(TEMPLATE));
    }

    #[test]
    fn checkout_prefers_wasm_release() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        put(&root.join("crates/web/www"), &[QBNEX_JS, WORKER_JS, PLAYER_JS, TEMPLATE]);
        put(&root.join("target/wasm").join(WASM_TARGET).join("release"), &[WASM]);
        put(&root.join("target/wasm").join(WASM_TARGET).join("wasm-release"), &[WASM]);
        put(&root.join("target/release"), &[]);
        let rt = locate(&Search { exe_dir: Some(root.join("target/release")), ..Default::default() }).unwrap();
        assert!(rt.wasm.to_string_lossy().contains("wasm-release"), "{:?}", rt.wasm);
        assert_eq!(rt.player_js, root.join("crates/web/www").join(PLAYER_JS));
    }

    #[test]
    fn checkout_falls_back_to_release() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        put(&root.join("crates/web/www"), &[QBNEX_JS, WORKER_JS, PLAYER_JS, TEMPLATE]);
        put(&root.join("target/wasm").join(WASM_TARGET).join("release"), &[WASM]);
        let rt = locate(&Search { cwd: Some(root.to_path_buf()), ..Default::default() }).unwrap();
        assert!(rt.wasm.ends_with(Path::new("release").join(WASM)));
    }

    #[test]
    fn missing_wasm_says_how_to_build() {
        let t = tempfile::tempdir().unwrap();
        put(&t.path().join("crates/web/www"), &[QBNEX_JS, WORKER_JS, PLAYER_JS, TEMPLATE]);
        let e = locate(&Search { cwd: Some(t.path().to_path_buf()), ..Default::default() }).unwrap_err();
        assert!(e.contains("cargo build -p qb-web"), "{e}");
    }

    #[test]
    fn missing_scripts_is_a_clear_error() {
        let t = tempfile::tempdir().unwrap();
        // player.js and template.html missing: not a usable runtime
        put(&t.path().join("crates/web/www"), &[QBNEX_JS, WORKER_JS]);
        let e = locate(&Search { cwd: Some(t.path().to_path_buf()), ..Default::default() }).unwrap_err();
        assert!(e.contains("was not found") && e.contains("player.js"), "{e}");
    }

    #[test]
    fn explicit_folder() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), &FILES);
        let rt = locate(&Search { explicit: Some(t.path().to_path_buf()), ..Default::default() }).unwrap();
        assert_eq!(rt.wasm, t.path().join(WASM));
        let e = tempfile::tempdir().unwrap();
        assert!(locate(&Search { explicit: Some(e.path().to_path_buf()), ..Default::default() }).is_err());
    }
}
