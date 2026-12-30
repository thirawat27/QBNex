//! Programs linked by rust-lld with the qb-native runtime library
//! into standard executables give the VM's output.
//!
//! Needs a native kit (`QBNEX_NATIVE_KIT`, built by `scripts/native-kit.ps1`);
//! without one the test only reports that it was skipped.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PROGRAMS: &[(&str, &str)] = &[
    ("hello", "native/hello.qir"),
    ("loops_math", "corpus/numeric_math_funcs.qir"),
    ("control_loops", "corpus/control_loops.qir"),
    ("strings", "corpus/strings_basic_funcs.qir"),
    ("file_io", "native/file_io.qir"),
    ("subs_functions", "corpus/control_subs_functions.qir"),
    ("native_calls", "jit/native_byref_and_function.qir"),
];

/// The program as a console program (`meta console only`): without it the
/// payload runner opens a window (GUI program) and stdout stays empty.
fn fixture(p: &str) -> String {
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(p)).unwrap();
    if src.lines().any(|l| l.starts_with("meta console")) {
        return src;
    }
    let (head, rest) = src.split_once('\n').unwrap();
    format!("{head}\nmeta console only\n{rest}")
}

/// `qb-exec` as a terminal starts it: cargo names the toolchain's libraries in these
/// variables, which hid that the kit's linker could not find its own.
fn qb_exec_command() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_qb-exec"));
    c.env_remove("LD_LIBRARY_PATH").env_remove("DYLD_FALLBACK_LIBRARY_PATH");
    c
}

fn run(exe: &Path, dir: &Path) -> (String, Option<i32>) {
    run_with(exe, dir, &[])
}

fn run_with(exe: &Path, dir: &Path, args: &[&str]) -> (String, Option<i32>) {
    let o = Command::new(exe)
        .args(args)
        .current_dir(dir)
        .env("QBNEX_NO_ERROR_DIALOG", "1")
        // never a window on the screen, whatever the program is
        .env("QBNEX_HEADLESS", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    // line ends compared as LF (the payload runner writes CR LF on Windows)
    (String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), o.status.code())
}

/// A program with a window is linked like a console program: it draws the same frame as
/// the runner with the program (the headless window layer; its input script takes a
/// snapshot), and on Windows it is a GUI program unless it asked for the console.
#[test]
fn window_programs_are_linked() {
    let Some(kit) = std::env::var_os("QBNEX_NATIVE_KIT").map(PathBuf::from) else {
        eprintln!("skipped: QBNEX_NATIVE_KIT not set");
        return;
    };
    assert!(kit.join("kit.txt").is_file(), "no kit.txt in {}", kit.display());
    let dir = std::env::temp_dir().join(format!("qb-native-gui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SLEEP shows the screen, then ready.txt tells the script to take the snapshot: a
    // program starts late on a busy machine
    let body = "func main\nconst.str %0 x68656C6C6F\nconst.i32 %1 0\nrt PRINTS %1 %0\nrt PRINTNL %1\n\
                const.i32 %10 1\nrt SLEEP %10\nconst.str %11 x72656164792E747874\nconst.i32 %12 2\n\
                const.i32 %13 1\nconst.i32 %14 0\nrt OPEN %11 %12 %13 %14\nrt CLOSE %13\nend\nendfunc\n";
    let plain = format!("QIR 1\n{body}");
    let with_console = format!("QIR 1\nmeta console\n{body}");
    std::fs::write(dir.join("keys.input"), "waitfile ready.txt\nsnapshot\nclose\n").unwrap();
    for (name, src, console) in [("gui", &plain, false), ("gui_console", &with_console, true)] {
        assert!(qb_exec::wants_window(src));
        let qir = dir.join(format!("{name}.qir"));
        std::fs::write(&qir, src).unwrap();
        let mut seen = Vec::new();
        for mode in ["--native-link", "--payload"] {
            let exe = dir.join(format!("{name}{mode}.exe"));
            let o = qb_exec_command().arg("build").arg(&qir).arg("-o").arg(&exe).arg(mode).output().unwrap();
            assert!(o.status.success(), "{name} {mode}: {}", String::from_utf8_lossy(&o.stderr));
            let bytes = std::fs::read(&exe).unwrap();
            assert_eq!(qb_payload::program(&bytes).is_none(), mode == "--native-link", "{name} {mode}");
            if cfg!(windows) {
                let want = if console { qb_payload::SUBSYSTEM_CONSOLE } else { qb_payload::SUBSYSTEM_GUI };
                assert_eq!(qb_payload::pe_subsystem(&bytes), Some(want), "{name} {mode}");
            }
            let _ = std::fs::remove_file(dir.join("ready.txt"));
            let o = Command::new(&exe)
                .current_dir(&dir)
                .env("QBNEX_NO_ERROR_DIALOG", "1")
                .env("QBNEX_HEADLESS", "1")
                .env("QBNEX_INPUT_SCRIPT", dir.join("keys.input"))
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(o.status.success(), "{name} {mode}: {}", String::from_utf8_lossy(&o.stderr));
            seen.push(String::from_utf8_lossy(&o.stdout).into_owned());
        }
        assert!(seen[0].starts_with("[frame 640x400 "), "{name}: no snapshot in {:?}", seen[0]);
        assert_eq!(seen[0], seen[1], "{name}: native and runner draw different frames");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// With a display the program has a real window (kept hidden) and an OpenGL context: the
/// window library needs what the start-up code of an ordinary executable does for it.
/// (Without a display the run is headless.)
#[test]
fn a_linked_program_opens_its_window() {
    let Some(_) = std::env::var_os("QBNEX_NATIVE_KIT") else {
        eprintln!("skipped: QBNEX_NATIVE_KIT not set");
        return;
    };
    let dir = std::env::temp_dir().join(format!("qb-native-window-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let qir = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/window/wglend.qir")).unwrap();
    std::fs::write(dir.join("w.qir"), qir.replacen("QIR 1\n", "QIR 1\nmeta screenhide\n", 1)).unwrap();
    let exe = dir.join("w.exe");
    let o = qb_exec_command().arg("build").arg(dir.join("w.qir")).arg("-o").arg(&exe).arg("--native-link").output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = Command::new(&exe)
        .current_dir(&dir)
        .env("QBNEX_NO_ERROR_DIALOG", "1")
        .env_remove("QBNEX_HEADLESS")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(7), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// An archive the program leaves open gets its central directory when the program ends,
/// at its last line and after an unhandled error.
#[test]
fn an_archive_left_open_is_complete() {
    let Some(kit) = std::env::var_os("QBNEX_NATIVE_KIT").map(PathBuf::from) else {
        eprintln!("skipped: QBNEX_NATIVE_KIT not set");
        return;
    };
    assert!(kit.join("kit.txt").is_file(), "no kit.txt in {}", kit.display());
    let dir = std::env::temp_dir().join(format!("qb-native-zip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let qir = dir.join("open_zip.qir");
    std::fs::write(&qir, fixture("native/open_zip.qir")).unwrap();
    for mode in ["--payload", "--native-link"] {
        let exe = dir.join(format!("open_zip{mode}.exe"));
        let o = qb_exec_command().arg("build").arg(&qir).arg("-o").arg(&exe).arg(mode).output().unwrap();
        assert!(o.status.success(), "{mode}: {}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(qb_payload::program(&std::fs::read(&exe).unwrap()).is_none(), mode == "--native-link", "{mode}");
        for (args, code) in [(&[][..], 0), (&["error"][..], 1)] {
            let zip = dir.join("open.zip");
            let _ = std::fs::remove_file(&zip);
            assert_eq!(run_with(&exe, &dir, args), (" 1  0 \n".to_string(), Some(code)), "{mode} {args:?}");
            assert_eq!(qb_ext::ziparc::read(&zip, "note.txt"), Ok(b"left open".to_vec()), "{mode} {args:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn linked_executables_match_the_vm() {
    let Some(kit) = std::env::var_os("QBNEX_NATIVE_KIT").map(PathBuf::from) else {
        eprintln!("skipped: QBNEX_NATIVE_KIT not set");
        return;
    };
    assert!(kit.join("kit.txt").is_file(), "no kit.txt in {}", kit.display());
    let dir = std::env::temp_dir().join(format!("qb-native-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, path) in PROGRAMS {
        let src = fixture(path);
        let qir = dir.join(format!("{name}.qir"));
        std::fs::write(&qir, &src).unwrap();
        let exe = dir.join(format!("{name}.exe"));
        let pay = dir.join(format!("{name}_payload.exe"));
        let b = |out: &Path, mode: &str| {
            let o = qb_exec_command().arg("build").arg(&qir).arg("-o").arg(out).arg(mode).output().unwrap();
            assert!(o.status.success(), "{name} {mode}: {}", String::from_utf8_lossy(&o.stderr));
        };
        b(&exe, "--native-link");
        b(&pay, "--payload");
        let bytes = std::fs::read(&exe).unwrap();
        assert!(qb_payload::program(&bytes).is_none(), "{name}: payload, not linked");
        let native = run(&exe, &dir);
        let payload = run(&pay, &dir);
        let mut vm = Vec::new();
        let _ = qb_exec::run_program(&src, None, &mut vm);
        assert_eq!(native.0, String::from_utf8_lossy(&vm), "{name}: native vs VM");
        assert_eq!(native, payload, "{name}: native vs payload runner");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
