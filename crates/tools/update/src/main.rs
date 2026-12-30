//! `qb-update`: the tool behind `qb update`.
//!
//! ```text
//! qb update                  check, then download, verify and install the newest release
//! qb update --check          print the installed and the newest version
//!                            exit 0 = up to date, 10 = update available, other = error
//! qb update --yes            do not ask
//! qb update --version 2.1.0  that release instead of the newest
//! qb update --pre            consider pre-releases too
//! qb update --native-kit     get the native kit of this version (for `qb --native`)
//! qb-update --refresh        (run by qb) update the once-a-day cache; silent, never fails loudly
//! ```
//!
//! The installer (`qbnex_v<ver>_<suffix>-setup`) is checked against the release's
//! `SHA256SUMS.txt` before it runs, and that list against its Ed25519 signature
//! (`SHA256SUMS.txt.sig`, see `qb_net::sign`): a release from 2.3.0 on without a valid
//! signature is refused. It runs with `--yes --dir <install folder>` after `qb` has
//! exited. See `apply.rs` for how that is arranged.
//!
//! A copy that Scoop or Homebrew installed is updated by running that package manager;
//! the copy an AppImage runs is updated by replacing the `.AppImage` file with the
//! release's (also checked against `SHA256SUMS.txt`).

mod apply;
mod cache;
mod kit;
mod net;
mod release;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use cache::Cache;
use net::NetError;
use qb_net::place::{self, Kind, Place};
use qb_net::version::{Version, parse_tag};
use release::{REPO_API, Release};

const UPDATE_AVAILABLE: u8 = 10;
const OWN_VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long the detached helper (and, for Scoop, the window that runs it) waits for qb
/// to exit before it goes on.
const FINISH_WAIT: Duration = Duration::from_secs(120);
/// The once-a-day check runs while qb builds, so it must not hold it up.
const REFRESH_TIMEOUT: Duration = Duration::from_secs(5);
/// Reading the release list when someone asked for it.
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
/// Reading SHA256SUMS.txt.
const SUMS_TIMEOUT: Duration = Duration::from_secs(60);
/// Download folders of earlier updates older than this are deleted.
const OLD_DOWNLOAD: Duration = Duration::from_secs(24 * 3600);

const USAGE: &str = "\
Usage: qb update [options]

  (no option)         check, then download, verify and install the newest release
                      (a copy from Scoop or Homebrew is updated by that package
                      manager; an AppImage is replaced by the new AppImage)
  --check            print the installed and the newest version;
                      exit code 0 = up to date, 10 = update available
  -y, --yes           install without asking
  --version <x.y.z>   install that release instead of the newest
  --pre               also consider pre-releases
  --native-kit        get what qb --native needs, for the installed version
  -h, --help          this text
";

#[derive(Default)]
struct Args {
    check: bool,
    yes: bool,
    pre: bool,
    refresh: bool,
    help: bool,
    native_kit: bool,
    version: Option<String>,
    root: Option<PathBuf>,
    stamp: Option<String>,
    /// Internal: `--finish <setup> <dir> <log> <workdir>`, the detached half of an install.
    finish: Option<apply::Job>,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.into_iter();
    while let Some(s) = it.next() {
        let (name, inline) = match s.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (s.clone(), None),
        };
        let need = |v: Option<String>, what: &str| v.ok_or(format!("{name} needs {what}"));
        match name.as_str() {
            "--check" => a.check = true,
            "-y" | "--yes" => a.yes = true,
            "--pre" | "--prerelease" => a.pre = true,
            "--refresh" => a.refresh = true,
            "--native-kit" => a.native_kit = true,
            "-h" | "--help" | "-?" => a.help = true,
            "--version" => a.version = Some(need(inline.or_else(|| it.next()), "a version, for example 2.1.0")?),
            "--root" => a.root = Some(PathBuf::from(need(inline.or_else(|| it.next()), "a folder")?)),
            "--stamp" => a.stamp = Some(need(inline.or_else(|| it.next()), "a value")?),
            "--finish" => {
                let mut next = || it.next().map(PathBuf::from).ok_or("--finish needs four paths".to_string());
                a.finish = Some(apply::Job { setup: next()?, dir: next()?, log: next()?, workdir: next()? });
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let args = match qb_paint::args().and_then(parse) {
        Ok(a) => a,
        Err(e) => {
            qb_paint::errln!("{}\n\n{USAGE}", qb_paint::error_line("qb update", e));
            return ExitCode::from(2);
        }
    };
    if args.help {
        qb_paint::out!("{}", qb_paint::help(USAGE));
        return ExitCode::SUCCESS;
    }
    if let Some(job) = &args.finish {
        let code = apply::finish(job, FINISH_WAIT);
        return ExitCode::from(code.clamp(0, 255) as u8);
    }
    let place = match std::env::current_exe() {
        Ok(exe) => place::locate(&exe, args.root.as_deref()),
        Err(e) if args.refresh => {
            let _ = e;
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            qb_paint::errln!("{}", qb_paint::error_line("qb update", format!("cannot find this program: {e}")));
            return ExitCode::FAILURE;
        }
    };
    if args.refresh {
        refresh(&args, &place);
        return ExitCode::SUCCESS;
    }
    let result = if args.native_kit { native_kit(&args, &place).map(|()| 0) } else { run(&args, &place) };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            qb_paint::errln!("{}", qb_paint::error_line("qb update", e));
            ExitCode::FAILURE
        }
    }
}

/// The version `qb` runs: the installer's record, or this tool's own (it is built with `qb`).
fn installed_text(place: &Place) -> String {
    match &place.kind {
        Kind::Installed(v) if !v.is_empty() => v.clone(),
        _ => OWN_VERSION.to_string(),
    }
}

/// A release with the version of its tag and its page.
struct Found {
    version: Version,
    page: String,
    release: Release,
}

impl std::ops::Deref for Found {
    type Target = Release;
    fn deref(&self) -> &Release {
        &self.release
    }
}

impl Found {
    fn new(release: Release) -> Result<Found, String> {
        let version = release.version().ok_or(format!("the release tag {} is not a version", release.tag))?;
        Ok(Found { version, page: release::page(&release), release })
    }
}

fn fetch(args: &Args, timeout: Duration) -> Result<Found, String> {
    let get = |path: &str| net::get_text(&format!("{REPO_API}{path}"), timeout);
    let fail = |e: NetError| format!("cannot read the release list from GitHub: {e}");
    if let Some(wanted) = &args.version {
        let v = parse_tag(wanted).ok_or(format!("{wanted} is not a version (use for example 2.1.0)"))?;
        let plain = v.to_string();
        let text = match get(&format!("/releases/tags/v{plain}")) {
            Ok(text) => text,
            Err(NetError::Status(404)) => match get(&format!("/releases/tags/{plain}")) {
                Ok(text) => text,
                Err(NetError::Status(404)) => return Err(format!("there is no release {plain}")),
                Err(e) => return Err(fail(e)),
            },
            Err(e) => return Err(fail(e)),
        };
        return Found::new(release::parse_release(&text)?);
    }
    if args.pre {
        let (list, _) = release::parse_page(&get("/releases?per_page=30").map_err(fail)?)?;
        let (_, rel) = release::newest(list, true).ok_or_else(|| "GitHub lists no release".to_string())?;
        return Found::new(rel);
    }
    Found::new(release::parse_release(&get("/releases/latest").map_err(fail)?)?)
}

/// What the daily check does: answers into the cache file and says nothing, whatever happens.
fn refresh(args: &Args, place: &Place) {
    let installed = installed_text(place);
    let old = cache::read(&place.root);
    let mut now = Cache { checked: args.stamp.clone().unwrap_or_else(|| "0".into()), installed: installed.clone(), ..Cache::default() };
    let plain = Args { pre: false, version: None, ..Args::default() };
    match fetch(&plain, REFRESH_TIMEOUT) {
        Ok(rel) => fill(&mut now, &installed, &rel),
        // no answer: keep what was known, and still move the time on so the next build
        // does not try again at once
        Err(_) => {
            if let Some(o) = old.filter(|o| o.installed == installed) {
                now.newest = o.newest;
                now.update = o.update;
                now.url = o.url;
            }
        }
    }
    let _ = cache::write(&place.root, &now);
}

fn fill(c: &mut Cache, installed: &str, rel: &Found) {
    c.installed = installed.to_string();
    c.newest = rel.version.to_string();
    c.url = rel.page.clone();
    c.update = parse_tag(installed).is_some_and(|i| rel.version > i);
}

fn run(args: &Args, place: &Place) -> Result<u8, String> {
    let installed_s = installed_text(place);
    let installed = parse_tag(&installed_s).ok_or(format!("the installed version \"{installed_s}\" is not a version"))?;
    let rel = fetch(args, FETCH_TIMEOUT)?;

    use qb_paint::{GOOD, LABEL, LINK, NOTE, WARN, c};
    let newer = rel.version > installed;
    qb_paint::outln!("{}{}", c(LABEL, "Installed: "), c(GOOD, format!("v{installed}")));
    qb_paint::outln!(
        "{}{}{}",
        c(LABEL, "Newest:    "),
        c(if newer { WARN } else { GOOD }, format!("v{}", rel.version)),
        if args.version.is_some() { c(NOTE, " (the one asked for)") } else { String::new() }
    );
    qb_paint::outln!("{}{}", c(LABEL, "Release:   "), c(LINK, &rel.page));

    // a plain check also feeds the daily notice
    if args.version.is_none() && !args.pre {
        let mut c = cache::read(&place.root).unwrap_or_default();
        if c.checked.is_empty() {
            c.checked = args.stamp.clone().unwrap_or_else(|| "0".into());
        }
        fill(&mut c, &installed_s, &rel);
        let _ = cache::write(&place.root, &c);
    }

    if args.check {
        if newer {
            qb_paint::outln!("{} {}", c(WARN, "A newer version is available. Run:"), c(LABEL, "qb update"));
        } else {
            qb_paint::outln!("{}", c(GOOD, "QBNex is up to date."));
        }
        return Ok(if newer { UPDATE_AVAILABLE } else { 0 });
    }
    if args.version.is_none() && !newer {
        qb_paint::outln!("{}", c(GOOD, "QBNex is up to date."));
        return Ok(0);
    }
    if args.version.is_some() && rel.version == installed {
        qb_paint::outln!("{}", c(GOOD, "That version is installed already."));
        return Ok(0);
    }
    match &place.kind {
        Kind::Package(cmd) => {
            qb_paint::outln!("\nThis copy of QBNex belongs to a package manager, which updates it with:\n\n    {}\n", c(LABEL, cmd));
            if !confirm(args, &format!("Run {cmd} now?"))? {
                qb_paint::outln!("Not updated.");
                return Ok(0);
            }
            package_update(cmd, place)
        }
        Kind::Checkout => {
            Err("this is a development checkout, not an installed copy: update it with git (git pull) and rebuild".into())
        }
        Kind::AppImage(image) => appimage_update(args, image, &installed, &rel).map(|()| 0),
        Kind::Portable => Err(format!(
            "this copy was not put here by the QBNex installer, so qb update does not replace it.\nDownload the installer from {} and run it.",
            rel.page
        )),
        Kind::Installed(_) => install(args, place, &installed, &rel).map(|()| 0),
    }
}

fn install(args: &Args, place: &Place, installed: &Version, rel: &Found) -> Result<(), String> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let suffix = release::platform_suffix(os, arch).ok_or(format!("there is no installer for {os} on {arch}; see {}", rel.page))?;
    let asset = release::setup_asset(rel, suffix, cfg!(windows)).ok_or(format!("release {} has no installer for {suffix}; see {}", rel.tag, rel.page))?;
    // an install this user cannot change fails in the installer, after the download: say
    // so before anything is fetched
    check_writable(&place.root)?;
    // the checksum list is needed before anything is downloaded: no entry, no install
    let expected = expected_sum(rel, &asset.name)?;

    let verb = if rel.version < *installed { "Replace" } else { "Update" };
    qb_paint::outln!();
    if !confirm(args, &format!("{verb} QBNex {installed} with {} in {} (download {})?", rel.version, place.root.display(), mib(asset.size)))? {
        qb_paint::outln!("Not installed.");
        return Ok(());
    }

    sweep_old_downloads();
    let workdir = new_workdir()?;
    let result = download_and_start(asset, &expected, place, &workdir);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&workdir);
    }
    let log = result?;
    use qb_paint::{GOOD, LABEL, LINK, c};
    qb_paint::outln!("{}", c(GOOD, format!("QBNex v{} is being installed in the background; this window can be closed.", rel.version)));
    qb_paint::outln!("What the installer says is written to {}", c(LINK, log.display()));
    qb_paint::outln!("Check the result with: {}", c(LABEL, "qb --version"));
    Ok(())
}

/// Downloads the native kit of the installed version and puts it next to the runner.
fn native_kit(args: &Args, place: &Place) -> Result<(), String> {
    use qb_paint::{GOOD, LABEL, c};
    if args.version.is_some() || args.pre || args.check {
        return Err("--native-kit gets the kit of the installed version: it goes with no other option but --yes".into());
    }
    let to = kit::folder(&place.root)?;
    let version = installed_text(place);
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let suffix = release::platform_suffix(os, arch).ok_or(format!("there is no native kit for {os} on {arch}"))?;
    let rel = fetch(&Args { version: Some(version.clone()), ..Args::default() }, FETCH_TIMEOUT)?;
    let asset = kit::asset(&rel, suffix).ok_or(format!("release {} has no native kit for {suffix}; see {}", rel.tag, rel.page))?;
    check_writable(&place.root)?;
    let expected = expected_sum(&rel, &asset.name)?;
    qb_paint::outln!();
    if !confirm(args, &format!("Get the native kit of QBNex {version} (download {})?", mib(asset.size)))? {
        qb_paint::outln!("Not installed.");
        return Ok(());
    }
    sweep_old_downloads();
    let workdir = new_workdir()?;
    let result = (|| {
        let zip = workdir.join(&asset.name);
        download_verified(asset, &expected, &zip)?;
        let names = kit::unpack(&zip, &to)?;
        kit::list_in_manifest(&place.root, &names)
    })();
    let _ = std::fs::remove_dir_all(&workdir);
    result?;
    qb_paint::outln!("{} {}", c(GOOD, "The native kit is installed. Use it with:"), c(LABEL, "qb program.bas --native"));
    Ok(())
}

/// Asks `question` [Y/n]: Enter alone is yes; true with --yes. An error when there is no
/// terminal to answer.
fn confirm(args: &Args, question: &str) -> Result<bool, String> {
    qb_net::confirm(args.yes, question, true)
}

/// The SHA-256 the release's `SHA256SUMS.txt` gives for `name`, once the list's signature
/// is checked: no entry (or a release from 2.3.0 on without a valid signature), no install.
fn expected_sum(rel: &Found, name: &str) -> Result<String, String> {
    let sums_name = release::SUMS_ASSET;
    let sums_asset = rel.asset(sums_name).ok_or(format!("release {} has no {sums_name}; not installing a file that cannot be verified", rel.tag))?;
    let sums = net::get_text(&sums_asset.url, SUMS_TIMEOUT).map_err(|e| format!("cannot read {sums_name}: {e}"))?;
    let sig_name = qb_net::sign::signature_name(sums_name);
    let signature = match rel.asset(&sig_name) {
        Some(a) => Some(net::get_text(&a.url, SUMS_TIMEOUT).map_err(|e| format!("cannot read {sig_name}: {e}"))?),
        None => None,
    };
    let (mut sums, signed) = qb_net::release::checked_sums(&rel.version, &rel.tag, sums_name, &sums, signature.as_deref())?;
    if signed {
        qb_paint::outln!("{}", qb_paint::c(qb_paint::GOOD, format!("{sums_name} is signed by the QBNex release key")));
    } else {
        qb_paint::outln!("{}", qb_paint::c(qb_paint::WARN, format!("Note: {}", qb_net::sign::unsigned_note(&rel.version))));
    }
    sums.remove(name).ok_or(format!("{sums_name} has no checksum for {name}; not installing a file that cannot be verified"))
}

/// Refuses an install folder this user cannot write to, with what to do instead: the
/// installer would fail there only after the download.
fn check_writable(dir: &std::path::Path) -> Result<(), String> {
    let probe = dir.join(format!(".qb-update-probe-{}", qb_net::file::unique()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => {
            let how = if cfg!(windows) {
                "open a terminal with \"Run as administrator\" and run qb update there"
            } else {
                "run sudo qb update, or update as the user who installed QBNex"
            };
            Err(format!("cannot write to the install folder {} ({e}); {how}. Nothing was downloaded.", dir.display()))
        }
    }
}

/// Runs the package manager's update. Homebrew replaces files a running program holds,
/// so it runs here. Scoop refuses while a program of the app runs (qb waits for this tool),
/// so on Windows it runs in a window of its own once qb.exe is free.
fn package_update(cmd: &str, place: &Place) -> Result<u8, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        let qb = place.root.join("qb.exe").display().to_string().replace('\'', "''");
        // the same wait as the installer helper's: FINISH_WAIT in steps of apply::POLL
        let tries = FINISH_WAIT.as_millis() / apply::POLL.as_millis();
        let pause = apply::POLL.as_millis();
        let script = format!(
            "$f = '{qb}'; for ($i = 0; $i -lt {tries}; $i++) {{ try {{ [IO.File]::Open($f, 'Open', 'ReadWrite', 'None').Close(); break }} catch {{ Start-Sleep -Milliseconds {pause} }} }}; \
             {cmd}; Write-Host; Read-Host 'Press Enter to close this window'"
        );
        std::process::Command::new(qb_net::file::windows_program(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map_err(|e| format!("cannot start {cmd}: {e}"))?;
        qb_paint::outln!("{cmd} runs in a new window once qb has exited.");
        Ok(0)
    }
    #[cfg(not(windows))]
    {
        let _ = place;
        let mut parts = cmd.split_whitespace();
        let program = parts.next().ok_or("no package manager command")?;
        let status = std::process::Command::new(program).args(parts).status().map_err(|e| format!("cannot run {cmd}: {e}"))?;
        if status.success() { Ok(0) } else { Err(format!("{cmd} stopped with {status}")) }
    }
}

/// Replaces the `.AppImage` file with the release's, checked against `SHA256SUMS.txt`.
/// The running image keeps working: the new file takes the old one's name by a rename.
fn appimage_update(args: &Args, image: &std::path::Path, installed: &Version, rel: &Found) -> Result<(), String> {
    let name = release::appimage_name(&rel.version);
    if image.as_os_str().is_empty() || !image.is_file() {
        qb_paint::outln!("\nThis copy of QBNex comes from an AppImage whose file is not known here. Download\n{name} from {}\nand use it in place of the old one.", rel.page);
        return Ok(());
    }
    if std::env::consts::ARCH != "x86_64" {
        return Err(format!("AppImages are built for x86_64 only; see {}", rel.page));
    }
    let asset = rel.asset(&name).ok_or(format!("release {} has no {name}; see {}", rel.tag, rel.page))?;
    let expected = expected_sum(rel, &name)?;
    let verb = if rel.version < *installed { "Replace" } else { "Update" };
    qb_paint::outln!();
    if !confirm(args, &format!("{verb} {} with {name} (download {})?", image.display(), mib(asset.size)))? {
        qb_paint::outln!("Not updated.");
        return Ok(());
    }
    let part = image.with_file_name(format!(".{name}.{}.part", qb_net::file::unique()));
    let result = (|| {
        let mut file = std::fs::File::create(&part).map_err(|e| format!("cannot create {}: {e}", part.display()))?;
        let mut shown = progress(&name, asset.size);
        let got = net::download(&asset.url, asset.size, &mut file, &mut |done, total| shown.update(done, total))
            .map_err(|e| format!("download failed: {e}"))?;
        shown.finish();
        // on the disk before it takes the old one's name: a power cut must not leave half
        file.sync_all().map_err(|e| format!("cannot write {}: {e}", part.display()))?;
        drop(file);
        if got != expected {
            return Err(format!("the download does not match {}: expected {expected}, got {got}. Nothing was changed.", release::SUMS_ASSET));
        }
        qb_paint::outln!("{}", qb_paint::c(qb_paint::GOOD, format!("SHA-256 matches {}", release::SUMS_ASSET)));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("cannot make {} executable: {e}", part.display()))?;
        }
        std::fs::rename(&part, image).map_err(|e| format!("cannot replace {}: {e}", image.display()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result?;
    qb_paint::outln!("{}", qb_paint::c(qb_paint::GOOD, format!("{} is now QBNex v{}; it is used from the next start.", image.display(), rel.version)));
    Ok(())
}

/// Downloads an asset to `to`; the file is there only when its SHA-256 is `expected`.
fn download_verified(asset: &release::Asset, expected: &str, to: &std::path::Path) -> Result<(), String> {
    let mut file = std::fs::File::create(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    let mut shown = progress(&asset.name, asset.size);
    let got = net::download(&asset.url, asset.size, &mut file, &mut |done, total| shown.update(done, total));
    shown.finish();
    drop(file);
    let got = got.map_err(|e| {
        // a download stopped half way (too large, cut off) is no use to anybody
        let _ = std::fs::remove_file(to);
        format!("download failed: {e}")
    })?;
    if got != expected {
        let _ = std::fs::remove_file(to);
        return Err(format!(
            "the download does not match {}: expected {expected}, got {got}. Nothing was installed.",
            release::SUMS_ASSET
        ));
    }
    qb_paint::outln!("{}", qb_paint::c(qb_paint::GOOD, format!("SHA-256 matches {}", release::SUMS_ASSET)));
    Ok(())
}

fn download_and_start(asset: &release::Asset, expected: &str, place: &Place, workdir: &std::path::Path) -> Result<PathBuf, String> {
    let setup = workdir.join(&asset.name);
    download_verified(asset, expected, &setup)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&setup, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("cannot make the installer executable: {e}"))?;
    }
    let log = workdir.parent().unwrap_or(workdir).join(format!("{}.log", workdir.file_name().and_then(|n| n.to_str()).unwrap_or("qbnex-update")));
    create_log(&log)?;
    let job = apply::Job { setup, dir: place.root.clone(), log: log.clone(), workdir: workdir.to_path_buf() };
    apply::launch(&job)?;
    Ok(log)
}

fn mib(bytes: u64) -> String {
    if bytes == 0 { "size unknown".to_string() } else { format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0)) }
}

/// Makes the helper's log as a new file of this user's. The log sits in the shared temp
/// folder, so a file or link someone else put under the name is never opened: `create_new`
/// fails on anything already there, a link included.
fn create_log(log: &std::path::Path) -> Result<(), String> {
    let _ = std::fs::remove_file(log);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(log).map(drop).map_err(|e| format!("cannot create {}: {e}", log.display()))
}

/// A new folder for the download, readable by this user only from the moment it exists.
fn new_workdir() -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let dir = base.join(format!("qbnex-update-{}-{nanos}", std::process::id()));
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Download folders and logs of earlier updates that are a day old (a helper copy cannot
/// delete itself on Windows, so its folder is cleared by the next update).
fn sweep_old_downloads() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("qbnex-update-") {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > OLD_DOWNLOAD);
        if old {
            let p = e.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
}

/// The progress line: rewritten in place on a terminal, a line per 10 % otherwise.
fn progress(name: &str, size: u64) -> qb_net::Progress {
    qb_net::Progress::new(name, Some(size), false).piped_lines(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Args, String> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn options() {
        let a = args(&["--check", "--pre", "-y", "--version", "2.1.0"]).unwrap();
        assert!(a.check && a.pre && a.yes);
        assert_eq!(a.version.as_deref(), Some("2.1.0"));
        assert_eq!(args(&["--version=2.0.1"]).unwrap().version.as_deref(), Some("2.0.1"));
        let a = args(&["--refresh", "--root", "C:\\q", "--stamp", "42"]).unwrap();
        assert!(a.refresh);
        assert!(args(&["--native-kit"]).unwrap().native_kit);
        assert_eq!(a.stamp.as_deref(), Some("42"));
        assert_eq!(a.root, Some(PathBuf::from("C:\\q")));
        assert!(args(&["--version"]).is_err());
        assert!(args(&["--bogus"]).is_err());
        let a = args(&["--finish", "s", "d", "l", "w"]).unwrap();
        assert_eq!(a.finish.unwrap().workdir, PathBuf::from("w"));
        assert!(args(&["--finish", "s", "d"]).is_err());
    }

    #[test]
    fn what_the_notice_cache_says() {
        let rel = Found::new(release::parse_release(r#"{"tag_name":"v2.1.0","html_url":"https://x/r","assets":[]}"#).unwrap()).unwrap();
        let mut c = Cache::default();
        fill(&mut c, "2.0.1", &rel);
        assert!(c.update);
        assert_eq!((c.newest.as_str(), c.url.as_str()), ("2.1.0", "https://x/r"));
        fill(&mut c, "2.1.0", &rel);
        assert!(!c.update);
        fill(&mut c, "2.2.0-preview", &rel);
        assert!(!c.update, "a newer pre-release is not an update to the older release");
        fill(&mut c, "2.1.0-preview", &rel);
        assert!(c.update, "the release is newer than its own pre-release");
    }

    #[test]
    fn the_installed_version_comes_from_the_manifest() {
        let p = Place { root: PathBuf::from("."), kind: Kind::Installed("2.0.1".into()) };
        assert_eq!(installed_text(&p), "2.0.1");
        let q = Place { root: PathBuf::from("."), kind: Kind::Installed(String::new()) };
        assert_eq!(installed_text(&q), OWN_VERSION);
    }

    #[test]
    fn an_install_folder_that_cannot_be_written_is_refused_before_the_download() {
        let d = std::env::temp_dir().join(format!("qb-update-writable-{}", qb_net::file::unique()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(check_writable(&d).is_ok());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "the probe is removed");
        let e = check_writable(&d.join("missing")).unwrap_err();
        assert!(e.contains("Nothing was downloaded"), "{e}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let ro = d.join("ro");
            std::fs::create_dir(&ro).unwrap();
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
            // root writes anywhere: the check is only meaningful for another user
            if std::fs::File::create(ro.join("x")).is_err() {
                assert!(check_writable(&ro).unwrap_err().contains("sudo"));
            }
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sizes() {
        assert_eq!(mib(0), "size unknown");
        assert_eq!(mib(3 * 1024 * 1024 / 2), "1.5 MiB");
    }

    #[test]
    fn enter_alone_means_yes() {
        // qb update asks [Y/n]
        assert!(qb_net::is_yes("\n", true));
        assert!(!qb_net::is_yes("n\n", true));
    }
}
