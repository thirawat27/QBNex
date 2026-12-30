//! End-to-end runs of the qbit program against a registry folder made under target/tmp
//! (no network): install, dependencies, hashes, zip safety, remove, projects, packing.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Env {
    root: PathBuf,
    store: PathBuf,
    reg: PathBuf,
    src: PathBuf,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Out {
    fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

fn env(name: &str) -> Env {
    // not the temp folder: on Windows it is inside the user's folder, and a qbnex.toml there
    // would make every test run part of that project, and write to it
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("qbit-flow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let e = Env { store: root.join("store"), reg: root.join("reg"), src: root.join("src"), root };
    for d in [&e.reg, &e.src] {
        std::fs::create_dir_all(d).unwrap();
    }
    e
}

impl Env {
    fn run_in(&self, cwd: &Path, args: &[&str]) -> Out {
        let out = Command::new(env!("CARGO_BIN_EXE_qbit"))
            .arg("--store")
            .arg(&self.store)
            .arg("--registry")
            .arg(&self.reg)
            .args(args)
            .current_dir(cwd)
            .env("NO_COLOR", "1")
            .env("QBIT_NO_UPDATE_CHECK", "1")
            .env_remove("QBNEX_PACKAGES")
            .env_remove("QBNEX_REGISTRY")
            .output()
            .unwrap();
        Out { code: out.status.code().unwrap_or(-1), stdout: String::from_utf8_lossy(&out.stdout).into(), stderr: String::from_utf8_lossy(&out.stderr).into() }
    }

    fn run(&self, args: &[&str]) -> Out {
        self.run_in(&self.root, args)
    }

    /// A package folder `src/<name>-<version>`.
    fn package(&self, name: &str, version: &str, extra: &str) -> PathBuf {
        let dir = self.src.join(format!("{name}-{version}"));
        std::fs::create_dir_all(dir.join("bas")).unwrap();
        std::fs::write(
            dir.join("package.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\ndescription = \"the {name} package\"\nabi = 1\n\n[modules]\n{name} = \"bas/{name}.bas\"\n{extra}"),
        )
        .unwrap();
        std::fs::write(dir.join("bas").join(format!("{name}.bas")), format!("' {name} {version}\n")).unwrap();
        dir
    }

    /// Packs a package folder into the registry folder.
    fn publish(&self, dir: &Path) {
        self.publish_for(dir, "any");
    }

    fn publish_for(&self, dir: &Path, platform: &str) {
        let m = std::fs::read_to_string(dir.join("package.toml")).unwrap();
        let get = |k: &str| m.lines().find_map(|l| l.strip_prefix(&format!("{k} = \""))).unwrap().trim_end_matches('"').to_string();
        let file = self.reg.join(format!("{}-{}-{platform}.zip", get("name"), get("version")));
        let out = self.run(&["pack", dir.to_str().unwrap(), "-o", file.to_str().unwrap(), "--index", self.reg.to_str().unwrap()]);
        assert_eq!(out.code, 0, "{}", out.all());
    }

    fn index_path(&self, name: &str) -> PathBuf {
        self.reg.join("index").join(format!("{name}.json"))
    }
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn install_writes_index_and_current_exactly() {
    let e = env("install");
    for v in ["1.0.0", "1.1.0", "2.0.0"] {
        e.publish(&e.package("geo", v, ""));
    }
    let out = e.run(&["install", "geo@^1"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("Installed geo 1.1.0"), "{}", out.all());
    assert_eq!(read(&e.store.join("geo").join("1.1.0").join("index.txt")), "module\tgeo\tbas/geo.bas\n");
    assert_eq!(read(&e.store.join("current.txt")), "geo\t1.1.0\n");
    assert_eq!(read(&e.store.join("geo").join("1.1.0").join("bas").join("geo.bas")), "' geo 1.1.0\n");

    let again = e.run(&["install", "geo@^1"]);
    assert_eq!(again.code, 0);
    assert!(again.stdout.contains("geo 1.1.0 is installed already"), "{}", again.all());

    let newest = e.run(&["install", "geo"]);
    assert_eq!(newest.code, 0, "{}", newest.all());
    assert_eq!(read(&e.store.join("current.txt")), "geo\t2.0.0\n", "the highest installed version is current");
    let list = e.run(&["list"]);
    assert!(list.stdout.contains("geo") && list.stdout.contains("1.1.0, 2.0.0 (current)"), "{}", list.stdout);
    let where_ = e.run(&["where"]);
    assert_eq!(PathBuf::from(where_.stdout.trim()), e.store);
    assert!(!e.store.join(".tmp").exists() || std::fs::read_dir(e.store.join(".tmp")).unwrap().next().is_none(), "nothing half-made stays");
}

#[test]
fn dependencies_come_along_and_conflicts_name_both_ranges() {
    let e = env("deps");
    e.publish(&e.package("base", "1.0.0", ""));
    e.publish(&e.package("base", "1.5.0", ""));
    e.publish(&e.package("base", "2.0.0", ""));
    e.publish(&e.package("left", "1.0.0", "[dependencies]\nbase = \"^1.2\"\n"));
    e.publish(&e.package("right", "1.0.0", "[dependencies]\nbase = \">=1.0 <1.9\"\n"));
    e.publish(&e.package("new", "1.0.0", "[dependencies]\nbase = \"^2\"\n"));
    let out = e.run(&["install", "left", "right"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(e.store.join("base").join("1.5.0").is_dir(), "the diamond picks 1.5.0: {}", out.all());
    assert!(!e.store.join("base").join("2.0.0").exists());

    let bad = e.run(&["install", "left", "new"]);
    assert_eq!(bad.code, 1);
    assert!(bad.stderr.contains("no version of base matches every requirement"), "{}", bad.stderr);
    assert!(bad.stderr.contains("^1.2 (needed by left 1.0.0)") && bad.stderr.contains("^2 (needed by new 1.0.0)"), "{}", bad.stderr);
    assert_eq!(bad.stderr.trim().lines().count(), 1, "one line: {}", bad.stderr);
}

#[test]
fn a_package_for_another_qbnex_is_refused() {
    let e = env("qbnex");
    e.publish(&e.package("future", "1.0.0", "").tap(|d| {
        let p = d.join("package.toml");
        let t = read(&p).replace("abi = 1", "abi = 1\nqbnex = \">=99.0.0\"");
        std::fs::write(p, t).unwrap();
    }));
    let out = e.run(&["install", "future"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("needs QBNex >=99.0.0"), "{}", out.stderr);
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl<T> Tap for T {}

fn edit_index(e: &Env, name: &str, f: impl Fn(&mut serde_json::Value)) {
    let mut v: serde_json::Value = serde_json::from_str(&read(&e.index_path(name))).unwrap();
    f(&mut v);
    std::fs::write(e.index_path(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

#[test]
fn a_wrong_hash_or_size_installs_nothing() {
    let e = env("hash");
    e.publish(&e.package("geo", "1.0.0", ""));
    edit_index(&e, "geo", |v| v["versions"][0]["files"]["any"]["sha256"] = "0".repeat(64).into());
    let out = e.run(&["install", "geo"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("does not match the registry"), "{}", out.stderr);
    assert!(!e.store.join("geo").exists());

    e.publish(&e.package("geo", "1.0.0", ""));
    edit_index(&e, "geo", |v| {
        let size = v["versions"][0]["files"]["any"]["size"].as_u64().unwrap();
        v["versions"][0]["files"]["any"]["size"] = (size - 1).into();
    });
    let out = e.run(&["install", "geo"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("larger than"), "{}", out.stderr);
    assert!(!e.store.join("geo").exists());
}

/// `geo@1.0.0` is the listed 1.0.0, whatever else the index says about a `1.0.0+2`.
#[test]
fn a_listed_version_is_not_replaced_by_one_with_build_metadata() {
    let e = env("build-metadata");
    e.publish(&e.package("geo", "1.0.0", ""));
    edit_index(&e, "geo", |v| {
        let mut other = v["versions"][0].clone();
        other["version"] = "1.0.0+2".into();
        other["files"]["any"]["sha256"] = "0".repeat(64).into();
        v["versions"].as_array_mut().unwrap().push(other);
    });
    let out = e.run(&["install", "geo@1.0.0"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(e.store.join("geo").join("1.0.0").is_dir());

    let dir = e.package("two", "1.0.0+2", "");
    let out = e.run(&["install", dir.to_str().unwrap()]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("build metadata"), "{}", out.stderr);
}

fn zip_file(path: &Path, files: &[(&str, &str)]) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (n, t) in files {
        w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(t.as_bytes()).unwrap();
    }
    w.finish().unwrap();
}

/// The registry's zip of a pinned version was swapped: `update` says so and takes it only
/// when the package is named.
#[test]
fn update_does_not_take_a_swapped_zip_silently() {
    let e = env("swapped");
    e.publish(&e.package("geo", "1.0.0", ""));
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    assert_eq!(e.run_in(&proj, &["install", "geo"]).code, 0);
    let zip = e.reg.join("geo-1.0.0-any.zip");
    let toml = read(&e.src.join("geo-1.0.0").join("package.toml"));
    zip_file(&zip, &[("package.toml", &toml), ("bas/geo.bas", "' other code\n")]);
    let bytes = std::fs::read(&zip).unwrap();
    let sha = qb_qbit::net::sha256_hex(&bytes);
    edit_index(&e, "geo", |v| {
        v["versions"][0]["files"]["any"]["sha256"] = sha.clone().into();
        v["versions"][0]["files"]["any"]["size"] = (bytes.len() as u64).into();
    });
    std::fs::remove_dir_all(e.store.join("geo")).unwrap();
    let out = e.run_in(&proj, &["update"]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("changed after the lock was written"), "{}", out.stderr);
    assert!(!read(&proj.join("qbnex.lock")).contains(&sha));
    let out = e.run_in(&proj, &["update", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(read(&proj.join("qbnex.lock")).contains(&sha));
}

#[test]
fn a_zip_that_escapes_its_folder_is_refused() {
    let e = env("slip");
    e.publish(&e.package("geo", "1.0.0", ""));
    let evil = e.reg.join("geo-1.0.0-any.zip");
    let toml = read(&e.src.join("geo-1.0.0").join("package.toml"));
    zip_file(&evil, &[("package.toml", &toml), ("bas/geo.bas", "x"), ("../../escaped.txt", "x")]);
    let bytes = std::fs::read(&evil).unwrap();
    let sha = qb_qbit::net::sha256_hex(&bytes);
    edit_index(&e, "geo", |v| {
        v["versions"][0]["files"]["any"]["sha256"] = sha.clone().into();
        v["versions"][0]["files"]["any"]["size"] = (bytes.len() as u64).into();
    });
    let out = e.run(&["install", "geo"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("leaves the package folder"), "{}", out.stderr);
    assert!(!e.store.join("geo").exists());
    assert!(!e.root.join("escaped.txt").exists() && !e.store.join("escaped.txt").exists());
}

#[test]
fn remove_refuses_while_needed_unless_forced() {
    let e = env("remove");
    e.publish(&e.package("base", "1.0.0", ""));
    e.publish(&e.package("app", "1.0.0", "[dependencies]\nbase = \"^1\"\n"));
    assert_eq!(e.run(&["install", "app"]).code, 0);
    let out = e.run(&["remove", "base", "--yes"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("app 1.0.0 needs base ^1"), "{}", out.stderr);
    assert!(e.store.join("base").join("1.0.0").is_dir());
    let no_answer = e.run(&["remove", "app"]);
    assert_eq!(no_answer.code, 1, "no terminal and no --yes: nothing is removed");
    assert!(no_answer.stderr.contains("--yes"));
    let forced = e.run(&["remove", "base", "--force", "--yes"]);
    assert_eq!(forced.code, 0, "{}", forced.all());
    assert!(!e.store.join("base").exists());
    assert_eq!(read(&e.store.join("current.txt")), "app\t1.0.0\n");
    assert_eq!(e.run(&["remove", "nothing", "--yes"]).code, 1);
}

/// Programs use app 1.0.0 (current.txt), not its newer pre-release, which needs nothing.
#[test]
fn remove_asks_the_version_in_use_not_a_pre_release() {
    let e = env("remove-pre");
    e.publish(&e.package("base", "1.0.0", ""));
    e.publish(&e.package("app", "1.0.0", "[dependencies]\nbase = \"^1\"\n"));
    e.publish(&e.package("app", "2.0.0-beta.1", ""));
    assert_eq!(e.run(&["install", "app@1.0.0"]).code, 0);
    let pre = e.run(&["install", "app@2.0.0-beta.1"]);
    assert_eq!(pre.code, 0, "{}", pre.all());
    assert!(read(&e.store.join("current.txt")).contains("app\t1.0.0\n"));
    let out = e.run(&["remove", "base", "--yes"]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("app 1.0.0 needs base ^1"), "{}", out.stderr);
}

#[test]
fn a_project_from_init_to_remove() {
    let e = env("project");
    e.publish(&e.package("geo", "1.0.0", ""));
    e.publish(&e.package("base", "1.0.0", ""));
    e.publish(&e.package("app", "1.2.0", "[dependencies]\nbase = \"^1\"\n"));
    let proj = e.root.join("My Game");
    let sub = proj.join("src");
    std::fs::create_dir_all(&sub).unwrap();

    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    assert_eq!(read(&proj.join("qbnex.toml")), "[project]\nname = \"my-game\"\nversion = \"0.1.0\"\n\n[dependencies]\n");
    assert_eq!(e.run_in(&proj, &["init"]).code, 1, "not twice");

    // from a sub-folder: the project is found above it
    let out = e.run_in(&sub, &["install", "app", "geo@1.0.0"]);
    assert_eq!(out.code, 0, "{}", out.all());
    let toml = read(&proj.join("qbnex.toml"));
    assert!(toml.contains("[dependencies]\napp = \"^1.2.0\"\ngeo = \"1.0.0\"\n"), "{toml}");
    let lock = read(&proj.join("qbnex.lock"));
    let zip_sha = |n: &str, v: &str| qb_qbit::net::sha256_hex(&std::fs::read(e.reg.join(format!("{n}-{v}-any.zip"))).unwrap());
    assert_eq!(
        lock,
        format!(
            "# qbnex.lock, written by qbit. Do not edit.\nversion = 1\n\n\
             [[package]]\nname = \"app\"\nversion = \"1.2.0\"\nsha256 = \"{}\"\nsource = \"registry\"\ndependencies = [\"base\"]\n\n\
             [[package]]\nname = \"base\"\nversion = \"1.0.0\"\nsha256 = \"{}\"\nsource = \"registry\"\ndependencies = []\n\n\
             [[package]]\nname = \"geo\"\nversion = \"1.0.0\"\nsha256 = \"{}\"\nsource = \"registry\"\ndependencies = []\n",
            zip_sha("app", "1.2.0"),
            zip_sha("base", "1.0.0"),
            zip_sha("geo", "1.0.0")
        )
    );

    // a new computer: an empty store, then `qbit install` puts back exactly the lock
    std::fs::remove_dir_all(&e.store).unwrap();
    e.publish(&e.package("app", "1.3.0", "[dependencies]\nbase = \"^1\"\n"));
    let out = e.run_in(&proj, &["install"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(e.store.join("app").join("1.2.0").is_dir() && !e.store.join("app").join("1.3.0").exists(), "the lock wins over newer");
    assert_eq!(read(&proj.join("qbnex.lock")), lock, "the lock is unchanged");

    // update moves to 1.3.0 within ^1.2.0
    let out = e.run_in(&proj, &["update"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("app 1.2.0 -> 1.3.0"), "{}", out.stdout);
    assert!(read(&proj.join("qbnex.lock")).contains("version = \"1.3.0\""));

    // remove drops it from the project and its no-longer-needed dependency from the lock
    let out = e.run_in(&proj, &["remove", "app", "--yes", "--force"]);
    assert_eq!(out.code, 0, "{}", out.all());
    let toml = read(&proj.join("qbnex.toml"));
    assert!(!toml.contains("app") && toml.contains("geo = \"1.0.0\""), "{toml}");
    let lock = read(&proj.join("qbnex.lock"));
    assert!(!lock.contains("\"app\"") && !lock.contains("\"base\"") && lock.contains("\"geo\""), "{lock}");
}

#[test]
fn local_folders_and_zips_install_and_lock() {
    let e = env("local");
    let dir = e.package("mine", "0.3.0", "");
    std::fs::write(dir.join("Cargo.toml"), "not part of the package").unwrap();
    std::fs::write(dir.join("README.md"), "docs").unwrap();
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    let out = e.run_in(&proj, &["install", dir.to_str().unwrap()]);
    assert_eq!(out.code, 0, "{}", out.all());
    let installed = e.store.join("mine").join("0.3.0");
    assert!(installed.join("README.md").is_file() && !installed.join("Cargo.toml").exists(), "only the package's files");
    let lock = read(&proj.join("qbnex.lock"));
    assert!(lock.contains("name = \"mine\"") && lock.contains("source = \"local\""), "{lock}");
    assert!(read(&proj.join("qbnex.toml")).contains("mine = \"^0.3.0\""));

    // from a zip of the folder (made by pack), outside any project
    let zip = e.root.join("mine.zip");
    assert_eq!(e.run(&["pack", dir.to_str().unwrap(), "-o", zip.to_str().unwrap()]).code, 0);
    std::fs::remove_dir_all(&e.store).unwrap();
    let out = e.run(&["install", zip.to_str().unwrap()]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert_eq!(read(&installed.join("index.txt")), "module\tmine\tbas/mine.bas\n");

    // a local install is not in the registry: the lock asks for the path again
    std::fs::remove_dir_all(&e.store).unwrap();
    let out = e.run_in(&proj, &["install"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("qbit install <path>"), "{}", out.stderr);

    // a changed file in the store is noticed
    assert_eq!(e.run(&["install", zip.to_str().unwrap()]).code, 0);
    std::fs::write(installed.join("bas").join("mine.bas"), "changed").unwrap();
    let out = e.run_in(&proj, &["install"]);
    assert_eq!(out.code, 1, "{}", out.all());
}

/// Two packages a project uses must not both give the same module: the compiler would take
/// whichever it reads first.
#[test]
fn two_packages_with_one_module_name_are_refused_in_a_project() {
    let e = env("clash");
    e.publish(&e.package("geo", "1.0.0", ""));
    let other = e.package("maps", "1.0.0", "");
    let toml = read(&other.join("package.toml")).replace("maps = \"bas/maps.bas\"", "GEO = \"bas/maps.bas\"");
    std::fs::write(other.join("package.toml"), toml).unwrap();
    e.publish(&other);
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    let out = e.run_in(&proj, &["install", "geo", "maps"]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("module geo") && out.stderr.contains("geo 1.0.0") && out.stderr.contains("maps 1.0.0"), "{}", out.stderr);
    assert!(!proj.join("qbnex.lock").exists(), "no lock that the compiler would read wrongly");
    assert!(!read(&proj.join("qbnex.toml")).contains("maps"), "qbnex.toml is left as it was");
}

/// With the registry out of reach, the lock pins this platform's zip under this platform's
/// name, so another platform's zip is not taken for a changed one.
#[test]
fn a_lock_written_without_the_registry_names_its_platform() {
    let e = env("nolookup");
    e.publish(&e.package("geo", "1.0.0", ""));
    assert_eq!(e.run(&["install", "geo"]).code, 0);
    std::fs::remove_dir_all(&e.reg).unwrap();
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    let out = e.run_in(&proj, &["install", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    let lock = read(&proj.join("qbnex.lock"));
    assert!(lock.contains(&format!("sha256-{} = ", qb_qbit::platform::current())), "{lock}");
}

/// The lock pins the bytes, not only the version: a zip that the registry changed under
/// a locked version is refused by every command but the update of that package.
#[test]
fn installing_another_package_does_not_replace_a_pinned_hash() {
    let e = env("pinned");
    e.publish(&e.package("a", "1.0.0", ""));
    e.publish(&e.package("b", "1.0.0", ""));
    let proj = e.root.join("app");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    assert_eq!(e.run_in(&proj, &["install", "a"]).code, 0);
    let lock = proj.join("qbnex.lock");
    let pinned = read(&lock);
    // the same version with other contents, and an empty store as on another computer
    let changed = e.package("a", "1.0.0", "");
    std::fs::write(changed.join("bas").join("a.bas"), "' changed\n").unwrap();
    std::fs::remove_file(e.reg.join("a-1.0.0-any.zip")).unwrap();
    std::fs::remove_file(e.index_path("a")).unwrap();
    e.publish(&changed);
    std::fs::remove_dir_all(&e.store).unwrap();
    for args in [&["install"][..], &["install", "b"], &["install", "a"], &["update", "b"]] {
        let out = e.run_in(&proj, args);
        assert_ne!(out.code, 0, "{args:?}: {}", out.all());
        assert!(args[0] == "update" || out.stderr.contains("changed after the lock was written"), "{args:?}: {}", out.all());
        assert_eq!(read(&lock), pinned, "{args:?}");
    }
    let out = e.run_in(&proj, &["update", "a"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert_ne!(read(&lock), pinned);
    assert_eq!(e.run_in(&proj, &["install", "b"]).code, 0);

    // a copy in the store that is not the pinned one is not taken for it either
    let now = read(&lock);
    e.publish(&e.package("c", "1.0.0", ""));
    std::fs::write(&lock, now.replace(&sha_of(&now, "a"), &"0".repeat(64))).unwrap();
    let out = e.run_in(&proj, &["install", "c"]);
    assert_ne!(out.code, 0, "{}", out.all());
}

/// The hash a lock file gives package `name`.
fn sha_of(lock: &str, name: &str) -> String {
    let entry = lock.split_once(&format!("name = \"{name}\"")).unwrap().1;
    entry.split_once("sha256 = \"").unwrap().1.split_once('"').unwrap().0.to_string()
}

#[test]
fn pack_is_the_same_bytes_every_time() {
    let e = env("pack");
    let dir = e.package("same", "1.0.0", "");
    let a = e.run(&["pack", dir.to_str().unwrap(), "-o", e.root.join("a.zip").to_str().unwrap()]);
    // a later file time must not change the zip
    std::fs::write(dir.join("bas").join("same.bas"), "' same 1.0.0\n").unwrap();
    let b = e.run(&["pack", dir.to_str().unwrap(), "-o", e.root.join("b.zip").to_str().unwrap()]);
    assert_eq!(a.code, 0, "{}", a.all());
    assert_eq!(std::fs::read(e.root.join("a.zip")).unwrap(), std::fs::read(e.root.join("b.zip")).unwrap());
    let sha = qb_qbit::net::sha256_hex(&std::fs::read(e.root.join("a.zip")).unwrap());
    assert!(a.stdout.contains(&sha) && b.stdout.contains(&sha));
    assert!(a.stdout.contains("\"version\": \"1.0.0\""), "the registry entry is printed: {}", a.stdout);

    let bad = e.package("broken", "1.0.0", "");
    std::fs::remove_file(bad.join("bas").join("broken.bas")).unwrap();
    let out = e.run(&["pack", bad.to_str().unwrap()]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("bas/broken.bas is missing"), "{}", out.stderr);

    // package.toml spells the file as Windows also finds it: both names got into the zip,
    // and `qbit install` refused it
    let two = e.package("cased", "1.0.0", "");
    std::fs::write(two.join("bas").join("CASED.bas"), "' cased 1.0.0\n").unwrap();
    std::fs::write(two.join("package.toml"), read(&two.join("package.toml")).replace("bas/cased.bas", "bas/CASED.bas")).unwrap();
    let out = e.run(&["pack", two.to_str().unwrap()]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("differ in letter case only"), "{}", out.stderr);
}

#[test]
fn search_info_and_help() {
    let e = env("search");
    e.publish(&e.package("geo", "1.0.0", ""));
    e.publish(&e.package("tables", "2.0.0", ""));
    let out = e.run(&["search", "TABLES"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("tables") && out.stdout.contains("2.0.0") && !out.stdout.contains("geo"), "{}", out.stdout);
    let info = e.run(&["info", "geo"]);
    assert!(info.stdout.contains("the geo package") && info.stdout.contains("1.0.0"), "{}", info.stdout);
    assert_eq!(e.run(&["info", "nothing"]).code, 1);

    let help = e.run(&["--help"]);
    assert_eq!(help.code, 0);
    assert!(help.stdout.contains("usage: qbit <command>") && help.stdout.contains("install"));
    let h = e.run(&["install", "--help"]);
    assert!(h.stdout.starts_with("usage: qbit install"));
    assert_eq!(e.run(&["bogus"]).code, 2);
    assert_eq!(e.run(&["install"]).code, 2, "outside a project install needs a name");
    assert!(e.run(&["--version"]).stdout.starts_with("qbit v"));
}

/// `qbit update` outside a project says which installed packages the registry cannot
/// update (gone from it, or newer than its newest) and leaves them installed.
#[test]
fn update_names_packages_the_registry_cannot_update() {
    let e = env("update-gone");
    e.publish(&e.package("geo", "1.0.0", ""));
    assert_eq!(e.run(&["install", "geo"]).code, 0);
    let newer = e.package("geo", "3.0.0", "");
    let local = e.package("solo", "1.0.0", "");
    for dir in [&newer, &local] {
        let out = e.run(&["install", dir.to_str().unwrap()]);
        assert_eq!(out.code, 0, "{}", out.all());
    }
    let out = e.run(&["update"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.all().contains("solo is not in the registry"), "{}", out.all());
    assert!(out.all().contains("geo 3.0.0 is newer than 1.0.0"), "{}", out.all());
    assert!(e.store.join("solo").join("1.0.0").is_dir() && e.store.join("geo").join("3.0.0").is_dir(), "both stay installed");
}

/// A bare name is the registry's package even with a folder of that name here (as
/// `qbit new geo` leaves); `./geo` is the folder.
#[test]
fn a_bare_name_is_the_registry_package_even_beside_its_folder() {
    let e = env("bare");
    e.publish(&e.package("geo", "1.0.0", ""));
    let here = e.root.join("work");
    std::fs::create_dir_all(&here).unwrap();
    let local = here.join("geo");
    std::fs::create_dir_all(local.join("bas")).unwrap();
    std::fs::write(local.join("package.toml"), "[package]\nname = \"geo\"\nversion = \"9.0.0\"\nabi = 1\n\n[modules]\ngeo = \"bas/geo.bas\"\n").unwrap();
    std::fs::write(local.join("bas").join("geo.bas"), "' local\n").unwrap();
    let out = e.run_in(&here, &["install", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.all().contains("./geo installs the folder"), "{}", out.all());
    assert!(e.store.join("geo").join("1.0.0").is_dir() && !e.store.join("geo").join("9.0.0").exists());
    let out = e.run_in(&here, &["install", "./geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(e.store.join("geo").join("9.0.0").is_dir());
}

/// Files a file manager leaves in a package folder (.DS_Store, Thumbs.db) do not make the
/// installed copy look changed.
#[test]
fn file_manager_litter_in_the_store_is_not_a_change() {
    let e = env("litter");
    e.publish(&e.package("geo", "1.0.0", ""));
    assert_eq!(e.run(&["install", "geo"]).code, 0);
    let dir = e.store.join("geo").join("1.0.0");
    std::fs::write(dir.join(".DS_Store"), "x").unwrap();
    std::fs::write(dir.join("bas").join("Thumbs.db"), "x").unwrap();
    let out = e.run(&["install", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("installed already") && !out.all().contains("changed"), "{}", out.all());
}

/// `--offline` chooses among installed versions only, even when the registry copy lists a
/// newer one.
#[test]
fn offline_uses_what_is_installed() {
    let e = env("offline");
    e.publish(&e.package("geo", "1.0.0", ""));
    assert_eq!(e.run(&["install", "geo"]).code, 0);
    e.publish(&e.package("geo", "1.1.0", ""));
    let out = e.run(&["--offline", "install", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("geo 1.0.0 is installed already"), "{}", out.all());
    assert!(!e.store.join("geo").join("1.1.0").exists());
}

/// `--offline` downloads nothing for a project's lock either, and says that it is why.
#[test]
fn offline_downloads_nothing_for_a_lock() {
    let e = env("offline-lock");
    e.publish(&e.package("geo", "1.0.0", ""));
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    assert_eq!(e.run_in(&proj, &["install", "geo"]).code, 0);
    std::fs::remove_dir_all(&e.store).unwrap();
    let out = e.run_in(&proj, &["--offline", "install"]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("geo 1.0.0 is not installed, and --offline downloads nothing"), "{}", out.stderr);
    assert!(!e.store.join("geo").exists());
    let out = e.run(&["--offline", "install", "geo"]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("geo 1.0.0 is not installed, and --offline downloads nothing"), "{}", out.stderr);
}

/// `qbit self check` and `update` have nothing but GitHub to ask.
#[test]
fn self_commands_do_not_go_online_with_offline() {
    let e = env("offline-self");
    for sub in ["check", "update"] {
        // a proxy nobody listens at: a run that did ask gets no further than this computer
        let out = Command::new(env!("CARGO_BIN_EXE_qbit"))
            .args(["--offline", "self", sub, "--store"])
            .arg(&e.store)
            .env("ALL_PROXY", "http://127.0.0.1:9")
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(text.contains(&format!("qbit self {sub} asks GitHub")) && text.contains("--offline"), "{text}");
    }
}

/// A package installed from a folder or zip of this computer keeps to its installed
/// versions: the registry's package of the same name is another package, taken only when
/// its name is given to `qbit install`.
#[test]
fn a_local_package_is_not_replaced_by_the_registrys() {
    let e = env("local-name");
    let dir = e.package("mine", "0.3.0", "");
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    assert_eq!(e.run_in(&proj, &["install", dir.to_str().unwrap()]).code, 0);
    e.publish(&e.package("mine", "0.3.5", ""));
    e.publish(&e.package("app", "1.0.0", "\n[dependencies]\nmine = \"^0.3\"\n"));
    let kept = |out: &Out| {
        assert_eq!(out.code, 0, "{}", out.all());
        assert!(out.all().contains("mine 0.3.0 came from this computer") && out.all().contains("qbit install mine"), "{}", out.all());
        assert!(!e.store.join("mine").join("0.3.5").exists(), "{}", out.all());
        let lock = read(&proj.join("qbnex.lock"));
        assert!(lock.contains("source = \"local\"") && !lock.contains("0.3.5"), "{lock}");
    };
    kept(&e.run_in(&proj, &["update"]));
    kept(&e.run(&["update"]));
    // needed by a package of the registry too
    kept(&e.run_in(&proj, &["install", "app"]));

    // nor by a copy of the registry's package another project brought into the store
    assert_eq!(e.run(&["install", "mine"]).code, 0);
    assert!(e.store.join("mine").join("0.3.5").is_dir());
    let out = e.run_in(&proj, &["update"]);
    assert_eq!(out.code, 0, "{}", out.all());
    let lock = read(&proj.join("qbnex.lock"));
    assert!(lock.contains("source = \"local\"") && !lock.contains("0.3.5"), "{lock}");

    // the lock says local, and the store has no copy: not a reason to take another package
    std::fs::remove_dir_all(&e.store).unwrap();
    let out = e.run_in(&proj, &["update"]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("qbit install <path>"), "{}", out.stderr);
    assert!(!e.store.join("mine").exists());

    let out = e.run_in(&proj, &["install", "mine"]);
    assert_eq!(out.code, 0, "{}", out.all());
    let lock = read(&proj.join("qbnex.lock"));
    assert!(lock.contains("0.3.5") && !lock.contains("source = \"local\""), "{lock}");
}

/// `qbit install geo` takes the registry's package even when a local copy has the same or
/// a higher number; a version only the local copy has is still that copy.
#[test]
fn a_name_given_to_install_takes_the_registrys_package() {
    let e = env("local-switch");
    let dir = e.package("geo", "1.0.0", "");
    e.publish(&dir);
    std::fs::write(dir.join("bas").join("geo.bas"), "' my own\n").unwrap();
    assert_eq!(e.run(&["install", dir.to_str().unwrap()]).code, 0);
    let bas = e.store.join("geo").join("1.0.0").join("bas").join("geo.bas");
    assert_eq!(read(&bas), "' my own\n");
    let out = e.run(&["install", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert_eq!(read(&bas), "' geo 1.0.0\n");

    let newer = e.package("geo", "2.0.0", "");
    assert_eq!(e.run(&["install", newer.to_str().unwrap()]).code, 0);
    let out = e.run(&["install", "geo@2.0.0"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("geo 2.0.0 is installed already"), "{}", out.all());
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    let out = e.run_in(&proj, &["install", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    let lock = read(&proj.join("qbnex.lock"));
    assert!(lock.contains("version = \"1.0.0\"") && lock.contains("source = \"registry\""), "{lock}");
}

/// The other way round: a project whose lock says registry does not get a copy that another
/// project installed from a folder, whatever its number.
#[test]
fn a_locked_registry_package_is_not_replaced_by_a_local_one() {
    let e = env("registry-name");
    e.publish(&e.package("geo", "1.0.0", ""));
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    assert_eq!(e.run_in(&proj, &["install", "geo"]).code, 0);
    for local in ["1.1.0", "1.2.0"] {
        let dir = e.package("geo", local, "");
        if local == "1.1.0" {
            e.publish(&dir);
        }
        std::fs::write(dir.join("bas").join("geo.bas"), "' my own\n").unwrap();
        assert_eq!(e.run(&["install", dir.to_str().unwrap()]).code, 0);
        let out = e.run_in(&proj, &["update"]);
        assert_eq!(out.code, 0, "{}", out.all());
        let lock = read(&proj.join("qbnex.lock"));
        assert!(lock.contains("version = \"1.1.0\"") && lock.contains("source = \"registry\""), "{local}: {lock}");
        assert_eq!(read(&e.store.join("geo").join("1.1.0").join("bas").join("geo.bas")), "' geo 1.1.0\n", "{local}");
    }
}

/// A package.toml in the store that cannot be read counts as not installed: the version
/// can be installed again, and the other packages still update.
#[test]
fn a_damaged_package_in_the_store_is_installed_again() {
    let e = env("damaged");
    for n in ["geo", "two"] {
        e.publish(&e.package(n, "1.0.0", ""));
    }
    assert_eq!(e.run(&["install", "geo", "two"]).code, 0);
    let toml = e.store.join("geo").join("1.0.0").join("package.toml");
    let good = read(&toml);
    e.publish(&e.package("two", "1.1.0", ""));
    std::fs::write(&toml, "").unwrap();
    let out = e.run(&["update"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(e.store.join("two").join("1.1.0").is_dir(), "{}", out.all());
    assert_eq!(read(&toml), good);
    std::fs::write(&toml, "[package").unwrap();
    let out = e.run(&["install", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("Installed geo 1.0.0"), "{}", out.all());
    assert_eq!(read(&toml), good);
}

/// The qbit that waits names the one it waits for only when it knows it (on Windows the
/// lock file cannot be read while it is held).
#[test]
fn a_waiting_qbit_names_no_process_zero() {
    use std::io::BufRead;
    let e = env("waiting");
    let dir = e.package("geo", "1.0.0", "");
    let held = qb_qbit::store::Store::new(e.store.clone()).lock(&mut |_| {}).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_qbit"))
        .arg("--store")
        .arg(&e.store)
        .arg("--registry")
        .arg(&e.reg)
        .arg("install")
        .arg(&dir)
        .current_dir(&e.root)
        .env("NO_COLOR", "1")
        .env("QBIT_NO_UPDATE_CHECK", "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufReader::new(child.stderr.take().unwrap()).read_line(&mut line).unwrap();
    drop(held);
    assert!(child.wait().unwrap().success());
    let known = format!("Waiting for another qbit (process {}) to finish ...", std::process::id());
    assert_eq!(line.trim_end(), if cfg!(windows) { "Waiting for another qbit to finish ..." } else { &known });
}

/// A file that packs so well that installing its zip would be refused is refused when the
/// zip is made, not first on the computer of someone who installs it.
#[test]
fn pack_refuses_what_install_would_refuse() {
    let e = env("filler");
    let dir = e.package("geo", "1.0.0", "");
    let data = dir.join("bas").join("table.dat");
    std::fs::write(&data, vec![0u8; 3 << 20]).unwrap();
    let zip = e.root.join("geo.zip");
    let out = e.run(&["pack", dir.to_str().unwrap(), "-o", zip.to_str().unwrap()]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert!(out.stderr.contains("bas/table.dat unpacks to more than 100 times its packed size"), "{}", out.stderr);
    assert!(!zip.exists());
    // up to 1 MiB is always fine
    std::fs::write(&data, vec![0u8; 1 << 20]).unwrap();
    assert_eq!(e.run(&["pack", dir.to_str().unwrap(), "-o", zip.to_str().unwrap()]).code, 0);
    let out = e.run(&["install", zip.to_str().unwrap()]);
    assert_eq!(out.code, 0, "{}", out.all());
}

/// Trying a pre-release does not make it what programs without a lock use, and update
/// leaves it as it is.
#[test]
fn a_pre_release_is_not_current_while_a_release_is_installed() {
    let e = env("pre");
    e.publish(&e.package("geo", "1.0.0", ""));
    assert_eq!(e.run(&["install", "geo"]).code, 0);
    let beta = e.package("geo", "2.0.0-beta.1", "");
    assert_eq!(e.run(&["install", beta.to_str().unwrap()]).code, 0);
    assert_eq!(read(&e.store.join("current.txt")), "geo\t1.0.0\n");
    let list = e.run(&["list"]).stdout;
    assert!(list.contains("1.0.0 (current)"), "{list}");
}

/// An installed version the registry took back: update installs the one to use instead and
/// says how to switch, rather than reporting a change programs would not see.
#[test]
fn update_says_when_the_installed_version_was_yanked() {
    let e = env("yanked");
    for v in ["1.0.0", "1.1.0"] {
        e.publish(&e.package("geo", v, ""));
    }
    assert_eq!(e.run(&["install", "geo"]).code, 0);
    edit_index(&e, "geo", |j| {
        for v in j["versions"].as_array_mut().unwrap() {
            if v["version"] == "1.1.0" {
                v["yanked"] = true.into();
            }
        }
    });
    let out = e.run(&["update"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.all().contains("qbit remove geo@1.1.0"), "{}", out.all());
    assert_eq!(e.run(&["remove", "geo@1.1.0", "--yes"]).code, 0);
    assert_eq!(read(&e.store.join("current.txt")), "geo\t1.0.0\n");
}

#[test]
fn search_in_an_empty_registry_says_so() {
    let e = env("search-empty");
    std::fs::write(e.reg.join("packages.txt"), "").unwrap();
    let out = e.run(&["search", "geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert!(out.stdout.contains("lists no packages yet"), "{}", out.stdout);
}

#[test]
fn new_makes_a_package_that_installs() {
    let e = env("new");
    let out = e.run(&["new", "hello-geo"]);
    assert_eq!(out.code, 0, "{}", out.all());
    let dir = e.root.join("hello-geo");
    let out = e.run(&["install", dir.to_str().unwrap()]);
    assert_eq!(out.code, 0, "{}", out.all());
    assert_eq!(read(&e.store.join("hello-geo").join("0.1.0").join("index.txt")), "module\thello_geo\tbas/hello-geo.bas\n");
}

/// Every line under a heading of the help is a whole command to type: it starts with `qbit`
/// (or `qb`), and what follows is a command qbit has, so nothing read there is refused as
/// unknown.
#[test]
fn the_help_lists_whole_commands() {
    let e = env("help-lines");
    let help = e.run(&["--help"]).stdout;
    let commands = help.split("\nOptions:\n").next().unwrap();
    let lines: Vec<&str> = commands.lines().filter(|l| l.starts_with("  ")).collect();
    assert!(lines.len() > 15, "{help}");
    for line in lines {
        let words: Vec<&str> = line.split("  ").find(|s| !s.is_empty()).unwrap().split(' ').collect();
        if words == ["qb", "update"] {
            continue;
        }
        assert_eq!(words[0], "qbit", "{line:?} is not a whole command");
        let h = e.run(&[words[1], "--help"]);
        assert_eq!(h.code, 0, "{line:?}: {}", h.all());
        assert!(h.stdout.contains(&format!("qbit {}", words[1])), "{line:?}");
    }
}

/// A store used from two systems: a copy with the other system's libraries is no use here,
/// and its hash must not go into this system's lock.
#[test]
fn a_native_package_of_another_platform_is_installed_again() {
    let e = env("platform");
    let here = qb_qbit::platform::current();
    let dir = e.package("nat", "1.0.0", &format!("[libs]\n{here} = [\"lib/nat.bin\"]\n"));
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(dir.join("lib").join("nat.bin"), "code").unwrap();
    e.publish_for(&dir, &here);
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    let first = e.run_in(&proj, &["install", "nat"]);
    assert_eq!(first.code, 0, "{}", first.all());
    let lock = read(&proj.join("qbnex.lock"));

    let copy = e.store.join("nat").join("1.0.0");
    let rec = std::fs::read_dir(&copy).unwrap().flatten().map(|f| f.path()).find(|p| p.is_file() && read(p).contains(&format!("platform\t{here}\n"))).expect("the record");
    let other = || {
        let text = read(&rec);
        let sha = text.lines().find_map(|l| l.strip_prefix("sha256\t")).unwrap().to_string();
        std::fs::write(&rec, text.replace(&format!("platform\t{here}\n"), "platform\tplan9-mips\n").replace(&sha, &"1".repeat(64))).unwrap();
    };
    for args in [&["install", "nat"][..], &["install"]] {
        other();
        let again = e.run_in(&proj, args);
        assert_eq!(again.code, 0, "{}", again.all());
        assert!(again.stdout.contains("Installed nat 1.0.0"), "{args:?}: {}", again.all());
        assert!(read(&rec).contains(&format!("platform\t{here}\n")));
        assert_eq!(read(&proj.join("qbnex.lock")), lock);
    }
    // the pinned hash the other system's copy happens to share does not make it usable
    std::fs::write(&rec, read(&rec).replace(&format!("platform\t{here}\n"), "platform\tplan9-mips\n")).unwrap();
    let pinned = e.run_in(&proj, &["install"]);
    assert!(pinned.stdout.contains("Installed nat 1.0.0"), "{}", pinned.all());
}

/// What a command did before it failed is what programs use: current.txt names it.
#[test]
fn a_command_that_fails_half_way_leaves_current_right() {
    let e = env("halfway");
    let good = e.package("geo", "1.0.0", "");
    let bad = e.src.join("bad");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("package.toml"), "not a manifest").unwrap();
    let out = e.run(&["install", good.to_str().unwrap(), bad.to_str().unwrap()]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert_eq!(read(&e.store.join("current.txt")), "geo\t1.0.0\n");

    // a project whose second locked package is gone from the registry
    for n in ["one", "two"] {
        e.publish(&e.package(n, "1.0.0", ""));
    }
    let proj = e.root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert_eq!(e.run_in(&proj, &["init"]).code, 0);
    let out = e.run_in(&proj, &["install", "one", "two"]);
    assert_eq!(out.code, 0, "{}", out.all());
    std::fs::remove_dir_all(&e.store).unwrap();
    std::fs::remove_file(e.reg.join("two-1.0.0-any.zip")).unwrap();
    let out = e.run_in(&proj, &["install"]);
    assert_eq!(out.code, 1, "{}", out.all());
    assert_eq!(read(&e.store.join("current.txt")), "one\t1.0.0\n");
}

/// `qbit list | head`: the reader closes the pipe while qbit still writes.
#[test]
fn a_closed_pipe_does_not_stop_a_command() {
    let e = env("pipe");
    let dir = e.package("geo", "1.0.0", "");
    let mut child = Command::new(env!("CARGO_BIN_EXE_qbit"))
        .arg("--store")
        .arg(&e.store)
        .arg("--registry")
        .arg(&e.reg)
        .arg("install")
        .arg(&dir)
        .current_dir(&e.root)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    drop(child.stderr.take());
    assert!(child.wait().unwrap().success());
    assert_eq!(read(&e.store.join("current.txt")), "geo\t1.0.0\n");
}

#[test]
fn an_argument_that_is_not_unicode_is_a_plain_error() {
    #[cfg(windows)]
    let bad: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x61, 0xd800]);
    #[cfg(unix)]
    let bad: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![b'a', 0xff]);
    let out = Command::new(env!("CARGO_BIN_EXE_qbit")).arg("info").arg(bad).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("is not valid Unicode"));
}
