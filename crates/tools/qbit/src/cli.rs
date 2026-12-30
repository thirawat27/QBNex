//! The commands of `qbit`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qb_net::{Progress, confirm};
use qb_paint::{GOOD, LABEL, LINK, NOTE, WARN, c};
use semver::Version;

use crate::manifest::{Manifest, check_name, printable};
use crate::project::{self, LockEntry, Project};
use crate::range::{Range, parse_version, precedence};
use crate::registry::{self, FileEntry, Location, Registry, Source};
use crate::resolve::{self, Candidate, Env, Req};
use crate::store::{self, Record, Store, StoreLock};
use crate::http::Web;
use crate::{net, pack, platform, regbot, selfup};

const OWN_VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
usage: qbit <command> [options]

Use packages:
  qbit search <word>           find a package
  qbit info <name>             show its versions and details
  qbit install <name>          install a package, and the packages it needs
  qbit install <name>@<range>  install a version in a range, such as mlkit@^2
  qbit list                    show the installed packages
  qbit update                  update every installed package
  qbit update <name>           update one package
  qbit remove <name>           remove a package
  qbit where                   print the folder that holds the packages

Keep the versions of a project (run these in its folder):
  qbit init                    make its qbnex.toml
  qbit install <name>          install a package and write it in qbnex.toml
  qbit install                 install the versions its qbnex.lock lists

Make a package:
  qbit new <name>              start one, ready to publish
  qbit new <name> --native     start one with a Rust library
  qbit install <folder>        try it; write the folder as a path: ./mylib
  qbit pack <folder>           make its zip

Update qbit itself:
  qbit self check              see whether a newer qbit exists
  qb update                    update QBNex and the qbit that came with it
  qbit self update             update a qbit installed without QBNex

Options:
  --store <dir>                keep the packages in another folder (or set QBNEX_PACKAGES)
  --registry <url|dir>         use another registry (or set QBNEX_REGISTRY)
  --offline                    use only what is installed or saved here
  -q, --quiet                  print only errors
  -y, --yes                    do not ask before removing
  -V, --version                print the version of qbit
  -h, --help                   print this text

More about one command: qbit install --help
";

const HELP_INSTALL: &str = "\
usage: qbit install [package ...] [options]

  name                     the newest version that fits this QBNex
  name@range               a version range in npm's syntax: ^2.1, ~2.1.0, >=2 <3, 2.x, 2.1.0
  path.zip, folder         a package from this computer (it must hold package.toml)

What a package needs is installed with it. Each download is checked against the
SHA-256 and size the registry gives. In a project (a folder with qbnex.toml, here
or above), the package is added to [dependencies] and qbnex.lock is written.

With no package: in a project, install exactly what qbnex.lock lists (checking every
hash), or resolve qbnex.toml and write qbnex.lock when there is none.
";

const HELP_REMOVE: &str = "\
usage: qbit remove <name>[@version] ... [options]

  --force                  remove even when another installed package needs it
  -y, --yes                do not ask

Without @version every installed version goes. In a project the package is also
dropped from qbnex.toml and qbnex.lock.
";

const HELP_LIST: &str = "\
usage: qbit list

Installed packages and their versions; the current one (used by a project without
qbnex.lock) is marked. In a project, the versions qbnex.lock pins are shown too.
";

const HELP_UPDATE: &str = "\
usage: qbit update [name] [options]

In a project: the newest versions within qbnex.toml's ranges (all packages, or just
name), installed and written to qbnex.lock. Elsewhere: the newest version of each
installed package (or of name).
";

const HELP_SEARCH: &str = "\
usage: qbit search <word>

Packages of the registry whose name or description holds the word.
";

const HELP_INFO: &str = "\
usage: qbit info <name>

A package's description, versions (and which are installed), what its newest
version needs and the platforms it has downloads for.
";

const HELP_INIT: &str = "\
usage: qbit init

Makes qbnex.toml in this folder, named after the folder. qbit install then records
the packages the project uses, and qbnex.lock pins their versions.
";

const HELP_PACK: &str = "\
usage: qbit pack <folder> [options]

  -o, --output <file>      the zip to write (default: <name>-<version>-<platform>.zip here)
  --platform <os-arch>     the platform of a package with native libraries
                           (default: this computer's; any for a package without)
  --url-base <url>         where the zip will be downloaded from (default: a release
                           asset v<version> of the GitHub repository in package.toml)
  --index <dir>            add the entry to a local checkout of the registry
                           (index/<name>.json and packages.txt); nothing is pushed

The package is checked and zipped the same way every time (same files, same bytes),
and its SHA-256, size and registry entry are printed. Publishing is: attach the zips
to a release, then open a pull request with the registry entry.
";

const HELP_WHERE: &str = "\
usage: qbit where

Prints the folder of the package store.
";

const HELP_NEW: &str = "\
usage: qbit new <name> [options]

  --native                 also a native library in Rust (Cargo.toml, src/lib.rs) with
                           [libs] for Windows, Linux and macOS on x64 and arm64
  --dir <folder>           where to make it (default: a new folder called <name>)

Makes a package ready to publish: package.toml, bas/<name>.bas, examples/hello.bas,
README.md, .gitignore, LICENSE.txt and .github/workflows/release.yml, which makes
the release zips when a v<version> tag is pushed. README.md tells the rest.
";

const HELP_SELF: &str = "\
usage: qbit self check
       qbit self update [options]

  qbit self check          print this version and the newest; exit code 0 = up to
                           date, 10 = a newer qbit is available
  qbit self update         download the newest qbit, check its SHA-256 against the
                           release's checksum list, and put it in place of this one

A qbit that came with QBNex is updated with QBNex instead: qb update

Options of qbit self update:
  --version <x.y.z>        that version instead of the newest
  --pre                    also consider pre-releases
  -y, --yes                do not ask

Once a day, after a command, qbit says when a newer qbit exists (not in CI, not into
a pipe, not with --offline; QBIT_NO_UPDATE_CHECK=1 turns it off).
";

const HELP_REGISTRY: &str = "\
usage: qbit registry check <sources/name.txt> ... [--report <file>]
       qbit registry refresh [registry folder] [--name <name>] [--deep] [--report <file>]
       qbit registry verify [registry folder] [--deep] [--report <file>]

The registry's bot, run on a checkout of the registry repository.

  qbit registry check      check a source file a pull request adds: every release zip of
                           its repository is downloaded and opened. Exit code 0 = good,
                           1 = problems (the report says which)
  qbit registry refresh    add new release zips of every source to index/ and rewrite
                           packages.txt; prints the commit message. Exit code 0 = done,
                           3 = done but some zips were refused or have changed (tampering)
  qbit registry verify     check the whole registry without downloading (--deep: download
                           every zip too). Exit code 0 = good, 1 = problems
  --report <file>          also write the report as Markdown (for a pull request comment)
  --name <name>            refresh one package only

GITHUB_TOKEN, when set, is sent to api.github.com to raise its request limit.
";

fn command_help(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "install" | "i" | "add" => HELP_INSTALL,
        "remove" | "rm" | "uninstall" => HELP_REMOVE,
        "list" | "ls" => HELP_LIST,
        "update" | "upgrade" => HELP_UPDATE,
        "search" => HELP_SEARCH,
        "info" | "show" => HELP_INFO,
        "init" => HELP_INIT,
        "pack" => HELP_PACK,
        "where" => HELP_WHERE,
        "new" | "create" => HELP_NEW,
        "self" => HELP_SELF,
        "registry" => HELP_REGISTRY,
        _ => return None,
    })
}

#[derive(Default, Debug)]
pub struct Opts {
    pub store: Option<PathBuf>,
    pub registry: Option<String>,
    pub offline: bool,
    pub quiet: bool,
    pub yes: bool,
    pub force: bool,
    pub help: bool,
    pub version: bool,
    pub output: Option<PathBuf>,
    pub platform: Option<String>,
    pub index: Option<PathBuf>,
    pub url_base: Option<String>,
    pub native: bool,
    pub dir: Option<PathBuf>,
    pub name: Option<String>,
    pub deep: bool,
    pub report: Option<PathBuf>,
    pub pre: bool,
    pub refresh: bool,
    /// qbit self update --version <x>
    pub want_version: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Opts, String> {
    let mut o = Opts::default();
    let mut it = args.into_iter();
    let mut rest_positional = false;
    while let Some(s) = it.next() {
        if rest_positional || !s.starts_with('-') || s == "-" {
            if o.command.is_none() {
                o.command = Some(s);
            } else {
                o.args.push(s);
            }
            continue;
        }
        let (name, inline) = match s.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (s.clone(), None),
        };
        let mut need = |what: &str| inline.clone().or_else(|| it.next()).ok_or(format!("{name} needs {what}"));
        match name.as_str() {
            "--" => rest_positional = true,
            "--store" => o.store = Some(PathBuf::from(need("a folder")?)),
            "--registry" => o.registry = Some(need("an https:// address or a folder")?),
            "--offline" => o.offline = true,
            "-q" | "--quiet" => o.quiet = true,
            "-y" | "--yes" => o.yes = true,
            "-f" | "--force" => o.force = true,
            "-h" | "--help" | "-?" => o.help = true,
            // after self, --version names the version to install
            "--version" if o.command.as_deref() == Some("self") => o.want_version = Some(need("a version, for example 1.3.0")?),
            "-V" | "--version" => o.version = true,
            "--native" => o.native = true,
            "--dir" => o.dir = Some(PathBuf::from(need("a folder")?)),
            "--name" => o.name = Some(need("a package name")?),
            "--deep" => o.deep = true,
            "--report" => o.report = Some(PathBuf::from(need("a file")?)),
            "--pre" | "--prerelease" => o.pre = true,
            "--refresh" => o.refresh = true,
            "-o" | "--output" => o.output = Some(PathBuf::from(need("a file")?)),
            "--platform" => o.platform = Some(need("a platform such as windows-x64")?),
            "--index" => o.index = Some(PathBuf::from(need("a registry folder")?)),
            "--url-base" => o.url_base = Some(need("an https:// address")?),
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(o)
}

/// Runs qbit with the command line `args` (without the program name).
pub fn main(args: Result<Vec<String>, String>) -> ExitCode {
    if cfg!(windows)
        && let Ok(exe) = std::env::current_exe()
    {
        selfup::remove_leftovers(&exe);
    }
    let o = match args.and_then(parse) {
        Ok(o) => o,
        Err(e) => {
            qb_paint::errln!("{}\nRun qbit --help for the commands.", qb_paint::error_line("qbit", e));
            return ExitCode::from(2);
        }
    };
    if o.version {
        qb_paint::outln!("{}", qb_paint::title("qbit", OWN_VERSION));
        return ExitCode::SUCCESS;
    }
    let Some(cmd) = o.command.clone() else {
        qb_paint::out!("{}", qb_paint::help(USAGE));
        return if o.help { ExitCode::SUCCESS } else { ExitCode::from(2) };
    };
    if cmd == "help" {
        let text = o.args.first().and_then(|a| command_help(a)).unwrap_or(USAGE);
        qb_paint::out!("{}", qb_paint::help(text));
        return ExitCode::SUCCESS;
    }
    let Some(help) = command_help(&cmd) else {
        qb_paint::errln!("{}\nRun qbit --help for the commands.", qb_paint::error_line("qbit", format!("unknown command: {cmd}")));
        return ExitCode::from(2);
    };
    if o.help {
        qb_paint::out!("{}", qb_paint::help(help));
        return ExitCode::SUCCESS;
    }
    match cmd.as_str() {
        "registry" => return registry_cmd(&o, help),
        "new" | "create" => return finish(new_cmd(&o), help),
        "self" => return self_cmd(&o, help),
        _ => {}
    }
    let mut ctx = match Ctx::new(o) {
        Ok(c) => c,
        Err(e) => return finish(Err(e), help),
    };
    let code = finish(ctx.run(&cmd), help);
    if !ctx.o.quiet {
        selfup::after_command(&ctx.store.root, &ctx.qbnex, ctx.o.offline);
    }
    code
}

/// Prints a failure the way every command does: a one-line error (exit 1), or for a
/// wrong command line the error and the command's help (exit 2).
fn finish(result: Res<()>, help: &str) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(e)) => {
            qb_paint::errln!("{}\n\n{}", qb_paint::error_line("qbit", e), help.trim_end());
            ExitCode::from(2)
        }
        Err(Failure::Error(e)) => {
            qb_paint::errln!("{}", qb_paint::error_line("qbit", e));
            ExitCode::FAILURE
        }
    }
}

fn store_root(o: &Opts) -> Result<PathBuf, String> {
    let root = match &o.store {
        Some(s) => s.clone(),
        None => platform::default_store()?,
    };
    Ok(if root.is_absolute() { root } else { std::env::current_dir().map_err(|e| e.to_string())?.join(root) })
}

fn new_cmd(o: &Opts) -> Res<()> {
    let [name] = o.args.as_slice() else {
        return usage("name the new package (lower-case letters, digits and -)");
    };
    check_name(name).map_err(Failure::Usage)?;
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let dir = cwd.join(o.dir.clone().unwrap_or_else(|| PathBuf::from(name)));
    let own = parse_version(OWN_VERSION)?;
    // packages came with this minor version: an older QBNex of the same major has none
    let qbnex = format!(">={}.{}.0", own.major, own.minor);
    let files = crate::new::scaffold(&dir, name, o.native, &qbnex)?;
    if !o.quiet {
        qb_paint::outln!("{} {} in {}", c(GOOD, "Created the package"), c(LABEL, name), c(LINK, dir.display()));
        for f in &files {
            qb_paint::outln!("  {f}");
        }
        qb_paint::outln!("Next: edit package.toml and bas/{name}.bas; README.md tells how to try and publish it.");
    }
    Ok(())
}

/// Writes a report file for the bot when --report is given.
fn write_report(o: &Opts, markdown: &str) -> Result<(), String> {
    match &o.report {
        Some(p) => store::write_atomic(p, markdown.as_bytes()),
        None => Ok(()),
    }
}

/// `qbit registry check | refresh | verify`. Exit codes: 0 fine, 1 problems found (check,
/// verify) or the command failed, 2 wrong command line, 3 refresh done with problems.
fn registry_cmd(o: &Opts, help: &str) -> ExitCode {
    let sub = o.args.first().map(String::as_str).unwrap_or("");
    let cwd = match std::env::current_dir() {
        Ok(d) => d,
        Err(e) => return finish(Err(Failure::Error(e.to_string())), help),
    };
    let web = Web;
    let print = |r: &regbot::Report| {
        for (level, line) in &r.items {
            let paint = match level {
                regbot::Level::Ok => GOOD,
                regbot::Level::Warn => WARN,
                regbot::Level::Error => qb_paint::BAD,
            };
            qb_paint::errln!("{}", qb_paint::e(paint, line));
        }
    };
    match sub {
        "check" => {
            let files = &o.args[1..];
            if files.is_empty() {
                return finish(usage("name the sources/<name>.txt file(s) to check"), help);
            }
            let mut md = String::new();
            let mut bad = false;
            for f in files {
                let r = regbot::check(&cwd.join(f), &web);
                print(&r);
                bad |= r.has_errors();
                md += &r.markdown(&format!("qbit registry check {f}"));
                md.push('\n');
            }
            if let Err(e) = write_report(o, &md) {
                return finish(Err(Failure::Error(e)), help);
            }
            if bad { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        "refresh" => {
            let dir = cwd.join(o.args.get(1).map_or(".", String::as_str));
            match regbot::refresh(&dir, o.name.as_deref(), &web, o.deep) {
                Ok(out) => {
                    print(&out.report);
                    qb_paint::out!("{}", out.summary());
                    if let Err(e) = write_report(o, &out.report.markdown("qbit registry refresh")) {
                        return finish(Err(Failure::Error(e)), help);
                    }
                    if out.report.has_errors() { ExitCode::from(3) } else { ExitCode::SUCCESS }
                }
                Err(e) => finish(Err(Failure::Error(e)), help),
            }
        }
        "verify" => {
            let dir = cwd.join(o.args.get(1).map_or(".", String::as_str));
            let r = regbot::verify(&dir, if o.deep { Some(&web) } else { None });
            print(&r);
            if let Err(e) = write_report(o, &r.markdown("qbit registry verify")) {
                return finish(Err(Failure::Error(e)), help);
            }
            if r.has_errors() { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        "" => finish(usage("name what to do: check, refresh or verify"), help),
        other => finish(usage(format!("unknown registry command: {other}")), help),
    }
}

/// `qbit self update | check`. `check` exits 0 when qbit is up to date, 10 when a newer
/// one is available, 1 on an error.
fn self_cmd(o: &Opts, help: &str) -> ExitCode {
    let sub = o.args.first().map(String::as_str).unwrap_or("");
    let own = parse_version(OWN_VERSION).expect("the crate version is semver");
    let plat = platform::current();
    let web = Web;
    if sub == "check" && o.refresh {
        if let Ok(root) = store_root(o) {
            selfup::refresh(&web, &root, &own, &plat);
        }
        return ExitCode::SUCCESS;
    }
    let result: Result<u8, Failure> = (|| match sub {
        "check" | "update" => {
            if o.offline {
                return Err(Failure::Error(format!("qbit self {sub} asks GitHub for the newest release, which --offline does not allow")));
            }
            let repo = selfup::repo();
            let exe = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
            let redirect = selfup::updated_by(&qb_net::place::locate(&exe, None).kind);
            if sub == "update"
                && let Some(line) = &redirect
            {
                return Err(Failure::Error(format!("{line}. qbit was not changed.")));
            }
            let wanted = o.want_version.as_deref().map(parse_version).transpose()?;
            // one request unless a given version may be in any release
            let releases = match (&wanted, o.pre) {
                (Some(_), _) => crate::gh::releases(&web, &repo)?,
                (None, true) => crate::gh::recent(&web, &repo)?,
                (None, false) => crate::gh::latest(&web, &repo)?,
            };
            let found = selfup::pick(&releases, &plat, o.pre, wanted.as_ref());
            if let Ok(root) = store_root(o)
                && wanted.is_none()
                && !o.pre
            {
                let mut cache = selfup::Cache { checked: selfup::now().to_string(), ..selfup::Cache::default() };
                selfup::fill(&mut cache, &own, found.as_ref());
                let _ = selfup::write_cache(&root, &cache);
            }
            qb_paint::outln!("{}{}", c(LABEL, "Installed: "), c(GOOD, format!("qbit {own}")));
            let Some(found) = found else {
                return Err(Failure::Error(match &wanted {
                    Some(w) => format!("no release of {repo} has qbit {w} for {plat}"),
                    None => format!("no release of {repo} has a qbit for {plat}"),
                }));
            };
            let newer = precedence(&found.version, &own).is_gt();
            qb_paint::outln!("{}{}", c(LABEL, "Newest:    "), c(if newer { WARN } else { GOOD }, format!("qbit {}", found.version)));
            if !found.page.is_empty() {
                qb_paint::outln!("{}{}", c(LABEL, "Release:   "), c(LINK, &found.page));
            }
            if sub == "check" {
                if newer {
                    match &redirect {
                        Some(line) => qb_paint::outln!("{} {}", c(WARN, "A newer qbit is available."), line),
                        None => qb_paint::outln!("{} {}", c(WARN, "A newer qbit is available. Run:"), c(LABEL, "qbit self update")),
                    }
                    return Ok(selfup::UPDATE_AVAILABLE);
                }
                qb_paint::outln!("{}", c(GOOD, "qbit is up to date."));
                return Ok(0);
            }
            if wanted.is_none() && !newer {
                qb_paint::outln!("{}", c(GOOD, "qbit is up to date."));
                return Ok(0);
            }
            if wanted.is_some() && precedence(&found.version, &own).is_eq() {
                qb_paint::outln!("{}", c(GOOD, "That version is installed already."));
                return Ok(0);
            }
            let (expected, signed) = selfup::expected_sum(&web, &found)?;
            // This qbit comes from after signing began, so any newer qbit is signed too: an
            // unsigned one is taken only when asked for by --version (an old release on
            // purpose). Otherwise a release with an old tag could bring in any program.
            if !signed && wanted.is_none() {
                return Err(Failure::Error(format!(
                    "the checksum list of qbit {} ({}) is not signed; an update must be signed by the QBNex release key. Nothing was changed",
                    found.version, found.tag
                )));
            }
            if signed {
                qb_paint::outln!("{}", c(GOOD, "The checksum list is signed by the QBNex release key"));
            } else {
                let v = qb_net::version::parse_tag(found.tag.strip_prefix("qbit-").unwrap_or(&found.tag)).unwrap_or_else(|| found.version.clone());
                qb_paint::outln!("{}", c(WARN, format!("Note: {}", qb_net::sign::unsigned_note(&v))));
            }
            if !confirm(o.yes, &format!("Replace {} (qbit {own}) with qbit {}?", exe.display(), found.version), false)? {
                qb_paint::outln!("Nothing was changed.");
                return Ok(0);
            }
            let mut shown = Progress::new(&found.asset.name, Some(found.asset.size), o.quiet);
            let program = selfup::fetch_program(&web, &found, &expected, &mut |d| shown.update(d, None))?;
            shown.finish();
            qb_paint::outln!("{}", c(GOOD, "SHA-256 matches the release's checksum list"));
            selfup::replace_exe(&exe, &program)?;
            qb_paint::outln!("{}", c(GOOD, format!("qbit is now {}.", found.version)));
            Ok(0)
        }
        "" => usage("name what to do: update or check"),
        other => usage(format!("unknown self command: {other}")),
    })();
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => finish(Err(e), help),
    }
}

enum Failure {
    Usage(String),
    Error(String),
}

impl From<String> for Failure {
    fn from(e: String) -> Failure {
        Failure::Error(e)
    }
}

type Res<T> = Result<T, Failure>;

fn usage<T>(msg: impl Into<String>) -> Res<T> {
    Err(Failure::Usage(msg.into()))
}

struct Ctx {
    o: Opts,
    store: Store,
    registry: Registry,
    qbnex: Version,
    platform: String,
    cwd: PathBuf,
    /// Set when the registry could not be read and installed versions were used instead.
    registry_note: Option<String>,
    /// Where the project's lock says each package came from (`registry` or `local`).
    locked: BTreeMap<String, String>,
    /// The registry's packages in the project's lock, less those this command updates:
    /// the same version keeps the bytes the lock pins.
    pins: BTreeMap<String, LockEntry>,
    /// The names given to `qbit install`: the registry's packages, whatever is installed.
    asked: BTreeMap<String, Range>,
    /// What to say of a package at the end, by its name.
    notes: BTreeMap<String, String>,
}

/// Where a lock says each package came from.
fn sources(lock: Option<&BTreeMap<String, LockEntry>>) -> BTreeMap<String, String> {
    lock.into_iter().flatten().map(|(n, e)| (n.clone(), e.source.clone())).collect()
}

/// The entries of a lock that pin a zip of the registry.
fn pins(lock: Option<&BTreeMap<String, LockEntry>>) -> BTreeMap<String, LockEntry> {
    lock.into_iter().flatten().filter(|(_, e)| e.source == "registry").map(|(n, e)| (n.clone(), e.clone())).collect()
}

/// Said of a package of this computer whose name the registry has too.
fn from_here(name: &str, v: &Version) -> String {
    format!("{name} {v} came from this computer and stays as it is; the registry has a package of that name too (qbit install {name} takes that one)")
}

/// What an install run puts in place: each package and the record of its copy.
type Installed = BTreeMap<String, (Candidate, Record)>;

impl Ctx {
    fn new(o: Opts) -> Res<Ctx> {
        let store = Store::new(store_root(&o)?);
        let reg_text = o.registry.clone().or_else(|| std::env::var("QBNEX_REGISTRY").ok().filter(|v| !v.trim().is_empty())).unwrap_or_else(|| registry::DEFAULT_REGISTRY.to_string());
        let source = Source::parse(&reg_text)?;
        let registry = Registry::new(source, Box::new(Web), &store.root.join(".cache").join("registry"), o.offline);
        let own = parse_version(OWN_VERSION).map_err(|e| format!("the version of this qbit: {e}"))?;
        // the QBNex the packages are checked against: the install's own version, which a
        // qbit updated on its own may be ahead of
        let qbnex = match std::env::current_exe() {
            Ok(exe) => selfup::qbnex_version(&qb_net::place::locate(&exe, None).kind, &own),
            Err(_) => own,
        };
        let cwd = std::env::current_dir().map_err(|e| format!("cannot read the current folder: {e}"))?;
        Ok(Ctx { o, store, registry, qbnex, platform: platform::current(), cwd, registry_note: None, locked: BTreeMap::new(), pins: BTreeMap::new(), asked: BTreeMap::new(), notes: BTreeMap::new() })
    }

    fn say(&self, line: impl AsRef<str>) {
        if !self.o.quiet {
            qb_paint::outln!("{}", line.as_ref());
        }
    }

    fn run(&mut self, cmd: &str) -> Res<()> {
        let r = match cmd {
            "install" | "i" | "add" => self.install(),
            "remove" | "rm" | "uninstall" => self.remove(),
            "list" | "ls" => self.list(),
            "update" | "upgrade" => self.update(),
            "search" => self.search(),
            "info" | "show" => self.info(),
            "init" => self.init(),
            "pack" => self.pack(),
            "where" => {
                qb_paint::outln!("{}", self.store.root.display());
                Ok(())
            }
            _ => usage(format!("unknown command: {cmd}")),
        };
        if !self.o.quiet {
            for note in self.notes.values() {
                qb_paint::errln!("{}", qb_paint::e(WARN, format!("note: {note}")));
            }
        }
        if let Some(e) = self.registry.stale.borrow().as_ref()
            && !self.o.quiet
        {
            qb_paint::errln!("{}", qb_paint::e(WARN, format!("note: the registry could not be reached ({e}); a saved copy was used")));
        }
        r
    }

    fn lock_store(&self) -> Res<StoreLock> {
        let quiet = self.o.quiet;
        Ok(self.store.lock(&mut |pid| {
            if !quiet {
                let who = pid.map_or(String::new(), |p| format!(" (process {p})"));
                qb_paint::errln!("Waiting for another qbit{who} to finish ...");
            }
        })?)
    }

    fn project(&self) -> Res<Option<Project>> {
        match project::find(&self.cwd) {
            Some(dir) => Ok(Some(Project::open(&dir)?)),
            None => Ok(None),
        }
    }

    // ----- what can be installed -----

    fn is_local(&self, name: &str, v: &Version) -> bool {
        self.store.record(name, v).source == "local"
    }

    /// True when `name` came from a file or folder of this computer: by the project's
    /// lock, else by the installed version in use. The registry's package of that name is
    /// another package then.
    fn is_from_here(&self, name: &str, installed: &[Version]) -> bool {
        match self.locked.get(name) {
            Some(source) => source == "local",
            None => Store::current_of(installed).is_some_and(|v| self.is_local(name, v)),
        }
    }

    /// Versions of `name` from the store and the registry, as the resolver sees them.
    fn candidates(&mut self, name: &str) -> Result<Vec<Candidate>, String> {
        let installed = self.store.installed().remove(name).unwrap_or_default();
        let mut out: Vec<Candidate> = Vec::new();
        for v in &installed {
            // a copy that cannot be read counts as not installed, so it can be installed again
            let m = match self.store.manifest(name, v) {
                Ok(m) => m,
                Err(e) => {
                    self.notes.insert(name.to_string(), format!("{e}; that copy was not used"));
                    continue;
                }
            };
            let installed = self.store.built_for(&m, &self.platform);
            out.push(Candidate { version: v.clone(), dependencies: m.dependencies, qbnex: m.qbnex, abi: m.abi, yanked: false, installed, file: None });
        }
        let listed = self.registry.package(name);
        let asked = self.asked.get(name);
        // a name given to `qbit install` is the registry's package, when it has a zip for it
        let switch = !self.o.offline
            && asked.is_some_and(|range| {
                let fits = |r: &registry::Release| !r.yanked && range.matches(&r.version) && r.file_for(&self.platform).is_some();
                listed.as_ref().is_ok_and(|p| p.as_ref().is_some_and(|info| info.releases.iter().any(fits)))
            });
        if switch {
            out.retain(|c| !self.is_local(name, &c.version));
        } else if self.is_from_here(name, &installed) {
            let known = matches!(listed, Ok(Some(_)));
            if self.locked.contains_key(name) {
                // the registry's package may be in the store for another project
                out.retain(|c| self.is_local(name, &c.version));
            }
            let have: Vec<Version> = out.iter().map(|c| c.version.clone()).collect();
            let Some(v) = Store::current_of(&have) else {
                let or = if known { format!(", or take the registry's package with qbit install {name}") } else { String::new() };
                return Err(format!("{name} was installed from a file or folder of this computer and the store does not hold that copy; install it again with qbit install <path>{or}"));
            };
            if known && asked.is_none() {
                self.notes.insert(name.to_string(), from_here(name, v));
            }
            return Ok(out);
        } else if asked.is_none() && self.locked.contains_key(name) {
            // the lock says registry: a copy another project installed from a folder is another package
            out.retain(|c| !self.is_local(name, &c.version));
        }
        match listed {
            Ok(Some(info)) => {
                for r in info.releases {
                    // --offline downloads nothing: only what is installed can be chosen
                    let file = if self.o.offline { None } else { r.file_for(&self.platform).cloned() };
                    if let Some(c) = out.iter_mut().find(|c| precedence(&c.version, &r.version).is_eq()) {
                        c.file = file;
                        c.yanked = r.yanked;
                    } else {
                        out.push(Candidate { version: r.version, dependencies: r.dependencies, qbnex: r.qbnex, abi: r.abi, yanked: r.yanked, installed: false, file });
                    }
                }
            }
            Ok(None) => {}
            Err(e) if !installed.is_empty() => self.registry_note = Some(e),
            Err(e) => return Err(e),
        }
        Ok(out)
    }

    fn resolve(&mut self, roots: &[Req], prefer: &BTreeMap<String, Version>) -> Result<BTreeMap<String, Candidate>, String> {
        let qbnex = self.qbnex.clone();
        let platform = self.platform.clone();
        let env = Env { qbnex: &qbnex, platform: &platform, prefer, offline: self.o.offline };
        let mut result = resolve::resolve(roots, &env, &mut |n| self.candidates(n));
        // the registry copy saved in the last minutes may be older than a release just
        // published: read it again before saying no version fits
        if result.is_err() && self.registry.refresh() {
            self.registry_note = None;
            result = resolve::resolve(roots, &env, &mut |n| self.candidates(n));
        }
        if let Some(note) = self.registry_note.take() {
            match &result {
                Ok(_) => {
                    if !self.o.quiet {
                        qb_paint::errln!("{}", qb_paint::e(WARN, format!("note: {note}; installed versions were used")));
                    }
                }
                Err(e) => return Err(format!("{e} ({note})")),
            }
        }
        result
    }

    // ----- putting packages in the store -----

    /// Rewrites current.txt after the store changed, then gives back `result`: what was
    /// changed counts even when a later package failed.
    fn with_current<T>(&self, result: Result<T, String>) -> Result<T, String> {
        let written = self.store.write_current();
        let value = result?;
        written.map(|()| value)
    }

    /// Downloads one zip into `.tmp`, checks its size and SHA-256, and installs it.
    fn download_install(&self, name: &str, v: &Version, file: &FileEntry) -> Result<Record, String> {
        let tmp = self.store.new_tmp("dl")?;
        let result = (|| {
            let zip_path = tmp.join("package.zip");
            let mut out = std::fs::File::create(&zip_path).map_err(|e| format!("cannot create {}: {e}", zip_path.display()))?;
            let label = format!("{name} {v}");
            let mut shown = Progress::new(&label, Some(file.size), self.o.quiet);
            let (sha, size) = match &file.location {
                Location::Https(u) => net::download(u, &mut out, file.size, &mut |d| shown.update(d, None)),
                Location::Local(p) => {
                    let mut f = std::fs::File::open(p).map_err(|e| format!("cannot open {}: {e}", p.display()))?;
                    net::copy_hashed(&mut f, &mut out, file.size, &mut |d| shown.update(d, None))
                }
            }
            .map_err(|e| format!("cannot download {name} {v}: {e}"))?;
            shown.finish();
            out.sync_all().map_err(|e| format!("cannot write {}: {e}", zip_path.display()))?;
            drop(out);
            if size != file.size {
                return Err(format!("the download of {name} {v} is {size} bytes, but the registry says {}; nothing was installed", file.size));
            }
            if sha != file.sha256 {
                return Err(format!("the download of {name} {v} does not match the registry: SHA-256 {sha}, expected {}; nothing was installed", file.sha256));
            }
            let (_, rec) = self.install_zip(&zip_path, Some((name, v)), &sha, "registry")?;
            Ok(rec)
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        result
    }

    /// Unpacks a package zip, checks it and puts it in place.
    fn install_zip(&self, zip_path: &Path, expect: Option<(&str, &Version)>, sha: &str, source: &str) -> Result<(Manifest, Record), String> {
        let unz = self.store.new_tmp("unzip")?;
        let result = (|| {
            store::unzip(zip_path, &unz)?;
            let root = store::package_root(&unz).map_err(|e| format!("{}: {e}", zip_path.display()))?;
            let m = Manifest::read(&root).map_err(|e| e.replace(&root.display().to_string(), &zip_path.display().to_string()))?;
            if let Some((n, v)) = expect
                && (m.name != n || !precedence(&m.version, v).is_eq())
            {
                return Err(format!("the zip for {n} {v} holds {} {}; nothing was installed", m.name, m.version));
            }
            self.stage_and_commit(&root, &m, Some(sha), source).map(|rec| (m, rec))
        })();
        let _ = std::fs::remove_dir_all(&unz);
        result
    }

    fn stage_and_commit(&self, src: &Path, m: &Manifest, sha: Option<&str>, source: &str) -> Result<Record, String> {
        m.check_qbnex(&self.qbnex)?;
        let stage = self.store.new_tmp("stage")?;
        let result = pack::copy_package(src, &stage, m, &self.platform).and_then(|()| self.store.commit(&stage, m, &self.platform, sha, source));
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&stage);
        }
        result
    }

    /// Installs a package from a zip file or a folder of this computer.
    fn install_local(&self, path: &Path) -> Result<(Manifest, Record), String> {
        if path.is_dir() {
            let m = Manifest::read(path)?;
            let rec = self.stage_and_commit(path, &m, None, "local")?;
            return Ok((m, rec));
        }
        let mut f = std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        let (sha, _) = net::copy_hashed(&mut f, &mut std::io::sink(), u64::MAX, &mut |_| {})?;
        self.install_zip(path, None, &sha, "local")
    }

    /// Makes sure every pick is in the store and sound; downloads what is missing.
    /// `named` are the packages the user asked for (their "installed already" is said).
    fn ensure(&self, picks: &BTreeMap<String, Candidate>, named: &BTreeSet<String>) -> Result<Installed, String> {
        let mut out = BTreeMap::new();
        for (name, cand) in picks {
            let v = &cand.version;
            let want = self.pinned(name, v).map_or("", |e| e.sha_for(&self.platform));
            let wrong = if cand.installed {
                match self.store.verify(name, v) {
                    Ok(rec) if want.is_empty() || rec.sha256 == want => {
                        if named.contains(name) {
                            self.say(c(NOTE, format!("{name} {v} is installed already")));
                        }
                        out.insert(name.clone(), (cand.clone(), rec));
                        continue;
                    }
                    Ok(_) => Some(format!("the installed {name} {v} is not the one {} pins", project::LOCK)),
                    Err(e) => Some(e),
                }
            } else {
                None
            };
            let file = cand.file.as_ref().ok_or_else(|| match &wrong {
                Some(e) => format!("{e}; install it again from where it came from"),
                None => format!("{name} {v} has no download for {}", self.platform),
            })?;
            self.check_pin(name, v, file, want)?;
            if let Some(e) = wrong {
                self.say(c(WARN, format!("{e}; installing it again")));
            }
            let rec = self.download_install(name, v, file)?;
            self.say(format!("{} {}", c(GOOD, "Installed"), c(LABEL, format!("{name} {v}"))));
            out.insert(name.clone(), (cand.clone(), rec));
        }
        Ok(out)
    }

    /// The lock entry that pins this version of a package.
    fn pinned(&self, name: &str, v: &Version) -> Option<&LockEntry> {
        self.pins.get(name).filter(|e| precedence(&e.version, v).is_eq())
    }

    /// Refuses a zip of the registry other than the one the lock pins (`want`, "" when the
    /// lock does not know it).
    fn check_pin(&self, name: &str, v: &Version, file: &FileEntry, want: &str) -> Result<(), String> {
        if want.is_empty() || file.sha256 == want {
            return Ok(());
        }
        Err(format!(
            "the registry's {name} {v} for {} has SHA-256 {}, but {} pins {want}; it was changed after the lock was written (run qbit update {name} to accept it)",
            self.platform,
            file.sha256,
            project::LOCK
        ))
    }

    /// The lock entries of installed picks. Hashes of every platform's zip come from the
    /// registry, so one lock serves Windows, Linux and macOS. A package with one zip for
    /// every platform needs no per-platform hash: `sha256` pins it everywhere.
    fn lock_entries(&self, installed: &Installed, old: Option<&BTreeMap<String, LockEntry>>) -> BTreeMap<String, LockEntry> {
        let mut out = BTreeMap::new();
        for (name, (cand, rec)) in installed {
            let mut platforms = BTreeMap::new();
            if rec.source == "registry" {
                let listed = match self.registry.package(name) {
                    Ok(Some(info)) => info.release(&cand.version).map(|r| r.files.iter().map(|(k, f)| (k.clone(), f.sha256.clone())).collect::<BTreeMap<_, _>>()),
                    _ => None,
                };
                let previous = old.and_then(|o| o.get(name)).filter(|p| precedence(&p.version, &cand.version).is_eq());
                // nothing tells whether the package has a zip per platform: the copy here is
                // pinned under this platform's name only, so another platform's zip is never
                // compared with it
                let unknown = listed.is_none() && previous.is_none();
                match (listed, previous) {
                    // the `any` zip stays listed too: platforms without their own zip use it
                    (Some(files), _) if files.keys().any(|k| k != "any") => platforms = files,
                    (None, Some(prev)) => platforms = prev.platforms.clone(),
                    _ => {}
                }
                // another platform's zip that changed is not taken for the pinned one either
                if !platforms.is_empty()
                    && let Some(pin) = self.pinned(name, &cand.version)
                {
                    platforms.extend(pin.platforms.clone());
                }
                if unknown || !platforms.is_empty() {
                    platforms.insert(self.platform.clone(), rec.sha256.clone());
                }
            } else {
                // a folder or zip of this computer: its copy holds this platform's libraries
                // only, so another platform's copy is never held to its hash
                platforms.insert(self.platform.clone(), rec.sha256.clone());
            }
            out.insert(
                name.clone(),
                LockEntry {
                    name: name.clone(),
                    version: cand.version.clone(),
                    sha256: rec.sha256.clone(),
                    source: if rec.source.is_empty() { "registry".into() } else { rec.source.clone() },
                    platforms,
                    dependencies: cand.dependencies.keys().cloned().collect(),
                },
            );
        }
        out
    }

    /// Refuses a set of packages in which two give a module of the same name: the compiler
    /// would take whichever it reads first.
    fn check_modules(&self, installed: &Installed) -> Result<(), String> {
        let mut owner: BTreeMap<String, String> = BTreeMap::new();
        for (name, (cand, _)) in installed {
            let m = self.store.manifest(name, &cand.version)?;
            let here = format!("{name} {}", cand.version);
            for module in m.modules.keys() {
                if let Some(first) = owner.insert(module.clone(), here.clone()) {
                    return Err(format!("{first} and {here} both give the module {module}; a project can use only one of them (nothing was written to {})", project::LOCK));
                }
            }
        }
        Ok(())
    }

    fn write_project_lock(&self, p: &Project, installed: &Installed, old: Option<&BTreeMap<String, LockEntry>>) -> Result<(), String> {
        self.check_modules(installed)?;
        let entries = self.lock_entries(installed, old);
        project::write_lock(&p.lock_path(), &entries)?;
        self.say(format!("Wrote {} ({} package{})", c(LINK, p.lock_path().display()), entries.len(), if entries.len() == 1 { "" } else { "s" }));
        Ok(())
    }

    // ----- install -----

    fn install(&mut self) -> Res<()> {
        if self.o.args.is_empty() {
            if project::find(&self.cwd).is_none() {
                return usage("name a package to install, or run qbit install in a project folder (one with qbnex.toml; qbit init makes one)");
            }
            // the project is read under the store lock: another qbit may be writing it
            let _lock = self.lock_store()?;
            let mut proj = self.project()?;
            let Some(p) = proj.as_mut() else {
                return usage("run qbit install in a project folder (one with qbnex.toml)");
            };
            return self.install_project(p);
        }
        let mut locals = Vec::new();
        let mut specs: Vec<(String, Option<Range>)> = Vec::new();
        for a in &self.o.args {
            let p = Path::new(a);
            // a bare name is a registry package even when a folder of that name is here
            // (qbit new makes one): ./name installs the folder
            let looks_like_path = a.ends_with(".zip") || a.contains('/') || a.contains('\\') || a.starts_with('.');
            if !looks_like_path && p.join(crate::manifest::FILE).is_file() {
                self.say(c(NOTE, format!("installing {a} from the registry; ./{a} installs the folder here")));
            }
            if looks_like_path {
                if !p.exists() {
                    return Err(Failure::Error(format!("there is no file or folder {a}")));
                }
                locals.push(self.cwd.join(p));
                continue;
            }
            let (name, range) = match a.split_once('@') {
                Some((n, r)) => (n.to_string(), Some(Range::parse(r).map_err(|e| format!("{a}: {e}"))?)),
                None => (a.clone(), None),
            };
            check_name(&name).map_err(Failure::Usage)?;
            specs.push((name, range));
        }

        let _lock = self.lock_store()?;
        let mut proj = self.project()?;
        let mut named = BTreeSet::new();
        let mut just_installed = BTreeSet::new();
        let mut roots = Vec::new();
        let made = locals.iter().map(|path| {
            let (m, _) = self.install_local(path)?;
            self.say(format!("{} {} from {}", c(GOOD, "Installed"), c(LABEL, format!("{} {}", m.name, m.version)), c(LINK, path.display())));
            Ok(m)
        });
        let made: Result<Vec<Manifest>, String> = made.collect();
        let made = if locals.is_empty() { made? } else { self.with_current(made)? };
        for (path, m) in locals.iter().zip(&made) {
            roots.push(Req { name: m.name.clone(), range: Range::exact(&m.version), by: path.display().to_string() });
            named.insert(m.name.clone());
            just_installed.insert(m.name.clone());
        }
        for (name, range) in &specs {
            roots.push(Req { name: name.clone(), range: range.clone().unwrap_or_else(Range::any), by: "the command line".into() });
            named.insert(name.clone());
        }
        let old_lock = match &proj {
            Some(p) => project::read_lock(&p.lock_path())?,
            None => None,
        };
        self.locked = sources(old_lock.as_ref());
        self.pins = pins(old_lock.as_ref());
        for (name, range) in &specs {
            self.asked.insert(name.clone(), range.clone().unwrap_or_else(Range::any));
        }
        for name in &just_installed {
            self.asked.remove(name);
            self.pins.remove(name);
            self.locked.insert(name.clone(), "local".into());
        }
        let mut prefer = BTreeMap::new();
        if let Some(p) = &proj {
            for (n, r) in p.dependencies()? {
                if !named.contains(&n) {
                    roots.push(Req { name: n, range: r, by: project::TOML.to_string() });
                }
            }
            if let Some(l) = &old_lock {
                prefer = l.iter().filter(|(n, _)| !named.contains(*n)).map(|(n, e)| (n.clone(), e.version.clone())).collect();
            }
        }
        let picks = self.resolve(&roots, &prefer)?;
        // a package installed from a path just now was reported already
        self.notes.retain(|name, _| !just_installed.contains(name));
        let mention: BTreeSet<String> = named.difference(&just_installed).cloned().collect();
        let installed = self.with_current(self.ensure(&picks, &mention))?;
        if let Some(p) = proj.as_mut() {
            // before qbnex.toml changes, so a refused set leaves the project as it was
            self.check_modules(&installed)?;
            for root in roots.iter().filter(|r| named.contains(&r.name)) {
                let v = &picks[&root.name].version;
                let written = match specs.iter().find(|(n, _)| *n == root.name) {
                    Some((_, Some(r))) => r.clone(),
                    _ => Range::caret(v),
                };
                p.set_dependency(&root.name, &written)?;
            }
            p.save()?;
            self.write_project_lock(p, &installed, old_lock.as_ref())?;
        } else {
            for (n, cur) in self.store.current() {
                if self.asked.contains_key(&n) && precedence(&cur, &picks[&n].version).is_gt() && self.is_local(&n, &cur) {
                    let note = format!("{n} {cur} from this computer is still the one in use: qbit remove {n}@{cur} makes it {}", picks[&n].version);
                    self.notes.insert(n, note);
                }
            }
        }
        Ok(())
    }

    /// `qbit install` in a project: what qbnex.lock lists, or qbnex.toml resolved.
    fn install_project(&mut self, p: &mut Project) -> Res<()> {
        let deps = p.dependencies()?;
        let lock = project::read_lock(&p.lock_path())?;
        self.locked = sources(lock.as_ref());
        self.pins = pins(lock.as_ref());
        if let Some(lock) = &lock {
            let fits = deps.iter().all(|(n, r)| lock.get(n).is_some_and(|e| r.matches(&e.version)))
                && lock.values().all(|e| e.dependencies.iter().all(|d| lock.contains_key(d)));
            if fits {
                let used = project::reachable(lock, deps.keys().cloned());
                self.with_current(used.values().try_for_each(|e| self.install_locked(e)))?;
                self.say(c(GOOD, format!("{} package{} match{} {}", used.len(), if used.len() == 1 { "" } else { "s" }, if used.len() == 1 { "es" } else { "" }, project::LOCK)));
                if used.len() != lock.len() {
                    project::write_lock(&p.lock_path(), &used)?;
                }
                return Ok(());
            }
            self.say(c(WARN, format!("{} changed since {} was written; choosing versions again", project::TOML, project::LOCK)));
        }
        let roots: Vec<Req> = deps.iter().map(|(n, r)| Req { name: n.clone(), range: r.clone(), by: project::TOML.into() }).collect();
        let prefer: BTreeMap<String, Version> = lock.iter().flatten().map(|(n, e)| (n.clone(), e.version.clone())).collect();
        let picks = self.resolve(&roots, &prefer)?;
        let installed = self.with_current(self.ensure(&picks, &BTreeSet::new()))?;
        self.write_project_lock(p, &installed, lock.as_ref())?;
        Ok(())
    }

    /// Puts the exact copy a lock entry pins in the store (checking its hash).
    fn install_locked(&self, e: &LockEntry) -> Result<(), String> {
        let want = e.sha_for(&self.platform).to_string();
        let (name, v) = (&e.name, &e.version);
        if self.store.is_installed(name, v)
            && self.store.manifest(name, v).is_ok_and(|m| self.store.built_for(&m, &self.platform))
            && let Ok(rec) = self.store.verify(name, v)
            && (want.is_empty() || rec.sha256 == want)
        {
            return Ok(());
        }
        if e.source == "local" {
            return Err(format!(
                "{name} {v} in {} was installed from a file or folder of this computer and the store does not hold that copy; install it again with qbit install <path>",
                project::LOCK
            ));
        }
        if self.o.offline {
            return Err(resolve::not_downloaded(name, v));
        }
        let info = self.registry.package(name)?.ok_or(format!("{name} (in {}) is not in the registry", project::LOCK))?;
        let r = info.release(v).ok_or(format!("the registry has no {name} {v} (pinned in {})", project::LOCK))?;
        let file = r.file_for(&self.platform).ok_or(format!("{name} {v} has no download for {}", self.platform))?;
        self.check_pin(name, v, file, &want)?;
        let rec = self.download_install(name, v, file)?;
        self.say(format!("{} {}", c(GOOD, "Installed"), c(LABEL, format!("{name} {v}"))));
        if !want.is_empty() && rec.sha256 != want {
            return Err(format!("{name} {v} does not match {}", project::LOCK));
        }
        Ok(())
    }

    // ----- remove -----

    fn remove(&mut self) -> Res<()> {
        if self.o.args.is_empty() {
            return usage("name the package to remove");
        }
        let mut targets: Vec<(String, Option<Version>)> = Vec::new();
        for a in &self.o.args {
            let (n, v) = match a.split_once('@') {
                Some((n, v)) => (n.to_string(), Some(parse_version(v).map_err(|e| format!("{a}: {e}"))?)),
                None => (a.clone(), None),
            };
            check_name(&n).map_err(Failure::Usage)?;
            targets.push((n, v));
        }
        let _lock = self.lock_store()?;
        let mut proj = self.project()?;
        let installed = self.store.installed();

        // which versions go
        let mut gone: BTreeMap<String, Vec<Version>> = BTreeMap::new();
        for (n, v) in &targets {
            let have = installed.get(n).cloned().unwrap_or_default();
            let list: Vec<Version> = match v {
                Some(v) => have.iter().filter(|h| precedence(h, v).is_eq()).cloned().collect(),
                None => have,
            };
            let in_project = proj.as_ref().is_some_and(|p| p.dependencies().is_ok_and(|d| d.contains_key(n)));
            if list.is_empty() && !in_project {
                return Err(Failure::Error(match v {
                    Some(v) => format!("{n} {v} is not installed"),
                    None => format!("{n} is not installed"),
                }));
            }
            gone.entry(n.clone()).or_default().extend(list);
        }

        // who still needs them: the current version of every other package
        let mut needed = Vec::new();
        for (other, versions) in &installed {
            let remaining: Vec<Version> = versions.iter().filter(|v| !gone.get(other).is_some_and(|g| g.contains(v))).cloned().collect();
            let Some(cur) = Store::current_of(&remaining) else { continue };
            let Ok(m) = self.store.manifest(other, cur) else { continue };
            for (dep, range) in &m.dependencies {
                let Some(g) = gone.get(dep) else { continue };
                let left = installed.get(dep).map(|vs| vs.iter().filter(|v| !g.contains(v) && range.matches(v)).count()).unwrap_or(0);
                let had = installed.get(dep).is_some_and(|vs| vs.iter().any(|v| range.matches(v)));
                if had && left == 0 {
                    needed.push(format!("{other} {cur} needs {dep} {range}"));
                }
            }
        }
        if !needed.is_empty() && !self.o.force {
            return Err(Failure::Error(format!("not removed: {}; remove that package first, or add --force", needed.join("; "))));
        }

        let list: Vec<String> = gone.iter().flat_map(|(n, vs)| vs.iter().map(move |v| format!("{n} {v}"))).collect();
        if !list.is_empty() {
            if !confirm(self.o.yes, &format!("Remove {} from {}?", list.join(", "), self.store.root.display()), false)? {
                self.say("Nothing was removed.");
                return Ok(());
            }
            let removed = gone.iter().flat_map(|(n, vs)| vs.iter().map(move |v| (n, v))).try_for_each(|(n, v)| {
                self.store.remove(n, v)?;
                self.say(format!("{} {}", c(GOOD, "Removed"), c(LABEL, format!("{n} {v}"))));
                Ok(())
            });
            self.with_current(removed)?;
        }
        if let Some(p) = proj.as_mut() {
            let mut changed = false;
            for (n, v) in &targets {
                if v.is_none() && p.remove_dependency(n) {
                    changed = true;
                    self.say(format!("Dropped {n} from {}", project::TOML));
                }
            }
            if changed {
                p.save()?;
                if let Some(lock) = project::read_lock(&p.lock_path())? {
                    let kept = project::reachable(&lock, p.dependencies()?.into_keys());
                    project::write_lock(&p.lock_path(), &kept)?;
                }
            }
        }
        Ok(())
    }

    // ----- list, update, search, info -----

    fn list(&mut self) -> Res<()> {
        let installed = self.store.installed();
        let proj = self.project()?;
        let lock = match &proj {
            Some(p) => project::read_lock(&p.lock_path())?,
            None => None,
        };
        qb_paint::outln!("{} {}", c(LABEL, "Store:"), c(LINK, self.store.root.display()));
        if installed.is_empty() {
            qb_paint::outln!("No packages are installed. Find some with: {}", c(LABEL, "qbit search <word>"));
        }
        let width = installed.keys().map(String::len).max().unwrap_or(0).max(8);
        let current = self.store.current();
        for (name, versions) in &installed {
            let cur = current.get(name);
            let shown: Vec<String> = versions.iter().map(|v| if Some(v) == cur { c(GOOD, format!("{v} (current)")) } else { c(NOTE, v) }).collect();
            let pin = lock.as_ref().and_then(|l| l.get(name)).map(|e| format!("  {}", c(LABEL, format!("locked {}", e.version)))).unwrap_or_default();
            qb_paint::outln!("  {}{}{}{}", c(LABEL, name), " ".repeat(width - name.len() + 2), shown.join(", "), pin);
        }
        if let (Some(p), Some(l)) = (&proj, &lock) {
            for e in l.values().filter(|e| !installed.get(&e.name).is_some_and(|vs| vs.iter().any(|v| precedence(v, &e.version).is_eq()))) {
                qb_paint::outln!("  {}{}{}", c(WARN, &e.name), " ".repeat(width.saturating_sub(e.name.len()) + 2), c(WARN, format!("{} pinned by {} is not installed: run qbit install", e.version, p.lock_path().display())));
            }
        }
        Ok(())
    }

    fn update(&mut self) -> Res<()> {
        if self.o.args.len() > 1 {
            return usage("update takes one package name at most");
        }
        let only = self.o.args.first().cloned();
        if let Some(n) = &only {
            check_name(n).map_err(Failure::Usage)?;
        }
        let _lock = self.lock_store()?;
        let mut proj = self.project()?;
        if let Some(p) = proj.as_mut() {
            let deps = p.dependencies()?;
            let old = project::read_lock(&p.lock_path())?;
            self.locked = sources(old.as_ref());
            // a version that stays keeps the bytes of the lock; naming the package accepts others
            self.pins = pins(old.as_ref());
            if let Some(n) = &only {
                self.pins.remove(n);
            }
            if let Some(n) = &only
                && !deps.contains_key(n)
                && !old.as_ref().is_some_and(|l| l.contains_key(n))
            {
                return Err(Failure::Error(format!("{n} is not a dependency of this project; add it with qbit install {n}")));
            }
            let roots: Vec<Req> = deps.iter().map(|(n, r)| Req { name: n.clone(), range: r.clone(), by: project::TOML.into() }).collect();
            let prefer: BTreeMap<String, Version> = match &only {
                Some(n) => old.iter().flatten().filter(|(k, _)| *k != n).map(|(k, e)| (k.clone(), e.version.clone())).collect(),
                None => BTreeMap::new(),
            };
            let picks = self.resolve(&roots, &prefer)?;
            let installed = self.with_current(self.ensure(&picks, &BTreeSet::new()))?;
            self.report_changes(old.as_ref().map(|l| l.iter().map(|(n, e)| (n.clone(), e.version.clone())).collect()).unwrap_or_default(), &picks);
            self.write_project_lock(p, &installed, old.as_ref())?;
            return Ok(());
        }
        let current = self.store.current();
        let names: Vec<String> = match &only {
            Some(n) if current.contains_key(n) => vec![n.clone()],
            Some(n) => return Err(Failure::Error(format!("{n} is not installed; install it with qbit install {n}"))),
            None => current.keys().cloned().collect(),
        };
        if names.is_empty() {
            self.say("No packages are installed.");
            return Ok(());
        }
        let mut all = BTreeMap::new();
        // installed packages the registry cannot update: said after the changes
        let mut notes = Vec::new();
        for n in &names {
            match self.registry.package(n) {
                Ok(None) => {
                    notes.push(format!("{n} is not in the registry {} any more: it stays installed (qbit remove {n} takes it out)", self.registry.source));
                    continue;
                }
                Ok(Some(info)) => {
                    if let (Some(newest), Some(cur)) = (info.releases.first(), current.get(n))
                        && precedence(cur, &newest.version).is_gt()
                    {
                        notes.push(format!("{n} {cur} is newer than {}, the newest in the registry: it stays as it is", newest.version));
                        continue;
                    }
                    if let Some(cur) = current.get(n)
                        && self.is_local(n, cur)
                    {
                        notes.push(from_here(n, cur));
                        continue;
                    }
                }
                // the resolve below reports a registry that cannot be read
                Err(_) => {}
            }
            // a pre-release is tried on purpose: update does not move it to a release
            if current.get(n).is_some_and(|v| !v.pre.is_empty()) {
                notes.push(format!("{n} {} is a pre-release: qbit install {n}@<version> picks another", current[n]));
                continue;
            }
            let step = self
                .resolve(&[Req { name: n.clone(), range: Range::any(), by: "qbit update".into() }], &BTreeMap::new())
                .and_then(|picks| self.ensure(&picks, &BTreeSet::new()).map(|_| picks));
            match step {
                // the installed version was yanked: the highest installed one is what
                // programs use, so it has to go before the one to use instead counts
                Ok(picks) if current.get(n).is_some_and(|v| precedence(v, &picks[n].version).is_gt()) => {
                    let (cur, good) = (&current[n], &picks[n].version);
                    notes.push(format!("{n} {cur} was taken back (yanked); {good} is installed: qbit remove {n}@{cur} makes it the one in use"));
                }
                Ok(picks) => {
                    all.insert(n.clone(), picks[n].clone());
                }
                Err(e) => {
                    // what was updated before stays current
                    return self.with_current(Err(e)).map_err(Failure::Error);
                }
            }
        }
        self.store.write_current()?;
        if !all.is_empty() || notes.is_empty() {
            self.report_changes(current.into_iter().filter(|(n, _)| all.contains_key(n)).collect(), &all);
        }
        for note in notes {
            self.say(c(WARN, note));
        }
        Ok(())
    }

    fn report_changes(&self, before: BTreeMap<String, Version>, after: &BTreeMap<String, Candidate>) {
        let mut any = false;
        for (n, cand) in after {
            match before.get(n) {
                Some(old) if precedence(old, &cand.version).is_eq() => {}
                Some(old) => {
                    any = true;
                    self.say(format!("{} {} -> {}", c(LABEL, n), c(NOTE, old), c(GOOD, &cand.version)));
                }
                None => {
                    any = true;
                    self.say(format!("{} {}", c(LABEL, n), c(GOOD, format!("{} (new)", cand.version))));
                }
            }
        }
        if !any {
            self.say(c(GOOD, "Everything is up to date."));
        }
    }

    fn search(&mut self) -> Res<()> {
        let Some(word) = self.o.args.first().map(|w| w.to_lowercase()) else {
            return usage("give a word to search for");
        };
        let list = self.registry.list()?;
        if list.is_empty() {
            qb_paint::outln!("The registry {} lists no packages yet.", self.registry.source);
            return Ok(());
        }
        let hits: Vec<_> = list.iter().filter(|l| l.name.contains(&word) || l.description.to_lowercase().contains(&word)).collect();
        if hits.is_empty() {
            qb_paint::outln!("No package matches \"{word}\".");
            return Ok(());
        }
        // packages.txt is the registry's text: printed without its control characters
        let shown: Vec<(&str, String, String)> = hits.iter().map(|l| (l.name.as_str(), printable(&l.version), printable(&l.description))).collect();
        let width = shown.iter().map(|(n, _, _)| n.len()).max().unwrap_or(0);
        let vwidth = shown.iter().map(|(_, v, _)| v.chars().count()).max().unwrap_or(0);
        for (name, version, description) in &shown {
            qb_paint::outln!("  {}{}{}{}{}", c(LABEL, name), " ".repeat(width - name.len() + 2), c(GOOD, version), " ".repeat(vwidth - version.chars().count() + 2), description);
        }
        Ok(())
    }

    fn info(&mut self) -> Res<()> {
        let Some(name) = self.o.args.first().cloned() else {
            return usage("name the package");
        };
        check_name(&name).map_err(Failure::Usage)?;
        let info = self.registry.package(&name)?.ok_or(format!("there is no package {name} in the registry {}", self.registry.source))?;
        let installed = self.store.installed().remove(&name).unwrap_or_default();
        qb_paint::outln!("{}", c(qb_paint::TITLE, &info.name));
        if !info.description.is_empty() {
            qb_paint::outln!("{}", printable(&info.description));
        }
        let field = |k: &str, v: &str| {
            if !v.is_empty() {
                qb_paint::outln!("{}{}", c(LABEL, format!("{k:<12}")), v);
            }
        };
        // the registry's text, without its control characters; the colours below keep theirs
        field("License:", &printable(&info.license));
        field("Homepage:", &printable(&info.homepage));
        field("Repository:", &printable(&info.repository));
        let versions: Vec<String> = info
            .releases
            .iter()
            .map(|r| {
                let mut s = r.version.to_string();
                if r.yanked {
                    s += " (yanked)";
                }
                if installed.iter().any(|v| precedence(v, &r.version).is_eq()) {
                    c(GOOD, format!("{s} (installed)"))
                } else {
                    s
                }
            })
            .collect();
        field("Versions:", &versions.join(", "));
        if let Some(r) = info.latest() {
            field("Newest:", &r.version.to_string());
            field("QBNex:", &r.qbnex.as_ref().map(ToString::to_string).unwrap_or_else(|| "any".into()));
            let deps: Vec<String> = r.dependencies.iter().map(|(n, r)| format!("{n} {r}")).collect();
            field("Needs:", &if deps.is_empty() { "nothing else".to_string() } else { deps.join(", ") });
            let plats: Vec<&str> = r.files.keys().map(String::as_str).collect();
            let here = if r.file_for(&self.platform).is_some() { c(GOOD, format!("(has {})", self.platform)) } else { c(WARN, format!("(none for {})", self.platform)) };
            field("Platforms:", &format!("{} {here}", printable(&plats.join(", "))));
        }
        Ok(())
    }

    // ----- init, pack -----

    fn init(&mut self) -> Res<()> {
        let path = self.cwd.join(project::TOML);
        if path.exists() {
            return Err(Failure::Error(format!("{} exists already", path.display())));
        }
        let folder = self.cwd.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let name = project::name_from_folder(&folder);
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        f.write_all(project::init_text(&name).as_bytes()).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        self.say(format!("{} {} for the project {}", c(GOOD, "Created"), c(LINK, path.display()), c(LABEL, &name)));
        self.say(format!("Add packages with: {}", c(LABEL, "qbit install <name>")));
        Ok(())
    }

    fn pack(&mut self) -> Res<()> {
        let [folder] = self.o.args.as_slice() else {
            return usage("name the one package folder to pack");
        };
        let dir = self.cwd.join(folder);
        let packed = pack::pack(&dir, self.o.platform.as_deref())?;
        let out = match &self.o.output {
            Some(o) => self.cwd.join(o),
            None => self.cwd.join(&packed.file_name),
        };
        store::write_atomic(&out, &packed.bytes)?;
        let url = pack::download_url(&packed, self.o.url_base.as_deref());
        let size = packed.bytes.len() as u64;
        let m = &packed.manifest;
        self.say(format!("{} {} {}", c(GOOD, "Packed"), c(LABEL, format!("{} {}", m.name, m.version)), c(NOTE, format!("for {}", packed.platform))));
        self.say(format!("{}{}", c(LABEL, "File:    "), c(LINK, out.display())));
        self.say(format!("{}{size} bytes", c(LABEL, "Size:    ")));
        self.say(format!("{}{}", c(LABEL, "SHA-256: "), packed.sha256));
        self.say(format!("{}{}", c(LABEL, "URL:     "), url));
        if !url.starts_with("https://") && !self.o.quiet {
            qb_paint::errln!("{}", qb_paint::e(WARN, "note: no https URL (give --url-base, or a GitHub repository in package.toml); a relative URL works only in a registry folder"));
        }
        match &self.o.index {
            Some(reg) => {
                let path = registry::add_to_registry(&self.cwd.join(reg), m, &packed.platform, &url, &packed.sha256, size)?;
                self.say(format!("{} {}", c(GOOD, "Updated"), c(LINK, path.display())));
            }
            None => {
                let entry = registry::version_entry(m, &packed.platform, &url, &packed.sha256, size);
                self.say(format!("\nThe entry for {}/{}.json (\"versions\" list):", registry::INDEX_DIR, m.name));
                self.say(serde_json::to_string_pretty(&entry).unwrap_or_default());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Opts, String> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn options_and_positionals() {
        let o = args(&["--store", "s", "install", "ai@^2", "-y", "--registry=r", "dataframe", "--offline"]).unwrap();
        assert_eq!(o.command.as_deref(), Some("install"));
        assert_eq!(o.args, vec!["ai@^2", "dataframe"]);
        assert_eq!(o.store, Some(PathBuf::from("s")));
        assert_eq!(o.registry.as_deref(), Some("r"));
        assert!(o.yes && o.offline);
        assert!(args(&["--store"]).is_err());
        assert!(args(&["--bogus"]).is_err());
        let o = args(&["pack", "dir", "-o", "x.zip", "--platform", "linux-x64", "--index", "reg", "--url-base", "https://h/d"]).unwrap();
        assert_eq!(o.output, Some(PathBuf::from("x.zip")));
        assert_eq!(o.platform.as_deref(), Some("linux-x64"));
        let o = args(&["install", "--", "-odd-name"]).unwrap();
        assert_eq!(o.args, vec!["-odd-name"]);
    }

    #[test]
    fn every_command_has_help() {
        for cmd in ["install", "remove", "list", "update", "search", "info", "init", "pack", "where", "new", "self", "registry"] {
            assert!(command_help(cmd).is_some_and(|h| h.starts_with("usage: qbit")), "{cmd}");
            // the registry's bot is not for people who use packages
            assert_eq!(USAGE.contains(&format!("\n  qbit {cmd}")), cmd != "registry", "{cmd} in the main help");
        }
    }
}
