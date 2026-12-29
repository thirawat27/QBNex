//! End to end: `.bas` -> `qb.exe --ir` (BASIC compiler) -> QIR appended to the
//! prebuilt runner -> running program.
//!
//! Needs `qb.exe` at the repository root (built by `scripts/setup_win.cmd`,
//! `scripts/setup_lnx.sh` or `scripts/setup_osx.command`). Without it the tests
//! print a notice and pass, so `cargo test --workspace` still works before the
//! compiler is built.
//!
//! Each program's output is compared with a `.out` golden next to it. Some
//! goldens were recorded from the earlier back end before the switch to QIR;
//! the others were written by hand from QBasic semantics. `--ir` is passed for
//! old scripts' sake and changes nothing: QIR is the only back end.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

fn qb() -> Option<PathBuf> {
    let name = if cfg!(windows) { "qb.exe" } else { "qb" };
    let p = repo_root().join(name);
    if p.exists() {
        Some(p)
    } else {
        eprintln!("SKIP: {} not built", p.display());
        None
    }
}

/// Puts the freshly built runner where the compiler looks for it.
fn install_runner() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(install_runner_now);
}

fn install_runner_now() {
    let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let name = if cfg!(windows) { "qb-exec.exe" } else { "qb-exec" };
    let dir = repo_root().join("crates/engine/exec/bin").join(os);
    std::fs::create_dir_all(&dir).unwrap();
    // A debug test build must not replace the release runner that setup installed: every
    // program compiled afterwards (smoke tests, conformance, the self-host fixpoint) would
    // run many times slower.
    if cfg!(debug_assertions) && dir.join(name).exists() {
        return;
    }
    std::fs::copy(env!("CARGO_BIN_EXE_qb-exec"), dir.join(name)).unwrap();
}

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("qb_exec_e2e_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn normalize(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// Serializes compiler runs. Concurrent compilers pick their build folder
/// (`target/qb-temp[N]`) through a file lock on Windows and a pid table on
/// Unix; neither is race-free when the tests start at the same instant.
fn compiler_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Compiles `src` with `qb.exe` plus `extra` flags and runs the result.
fn compile_and_run(qb: &Path, src: &Path, exe: &Path, extra: &[&str]) -> String {
    let guard = compiler_lock();
    let out = Command::new(qb)
        .current_dir(repo_root())
        .arg(src)
        .args(extra)
        .arg("-o")
        .arg(exe)
        .arg("-q")
        .arg("-m")
        .output()
        .unwrap();
    assert!(
        out.status.success() && exe.exists(),
        "compile {} {:?} failed: {}{}",
        src.display(),
        extra,
        normalize(&out.stdout),
        normalize(&out.stderr)
    );
    drop(guard);
    let run = Command::new(exe).output().unwrap();
    assert!(run.status.success(), "{} exited {:?}: {}", exe.display(), run.status, normalize(&run.stderr));
    normalize(&run.stdout)
}

#[test]
fn basics_program_runs_and_matches_the_golden() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("basics");
    let src = fixture("basics.bas");
    let expected = normalize(&std::fs::read(fixture("basics.out")).unwrap());

    let ir_out = compile_and_run(&qb, &src, &dir.join("basics_ir.exe"), &["--ir"]);
    // the golden was recorded from the earlier back end before the switch to QIR
    assert_eq!(ir_out, expected, "QIR output");
}

#[test]
fn on_error_resume_next_works_in_main_module() {
    // The earlier back end could not compile this, so the expected
    // output is written by hand from QBasic semantics.
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("onerror");
    let expected = normalize(&std::fs::read(fixture("onerror.out")).unwrap());
    let out = compile_and_run(&qb, &fixture("onerror.bas"), &dir.join("onerror.exe"), &["--ir"]);
    assert_eq!(out, expected);
}

/// Programs the earlier back end could not run (ON ERROR in the main module,
/// RESTORE to a label); they run correctly on QIR. The `.out` files were checked by hand against QBasic semantics.
#[test]
fn legacy_defect_cases_run_correctly_under_qir() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("legacy");
    let fixtures = fixture("legacy_defects");
    let mut cases: Vec<_> = std::fs::read_dir(&fixtures)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bas"))
        .collect();
    cases.sort();
    assert!(cases.len() >= 4);
    for src in cases {
        let stem = src.file_stem().unwrap().to_string_lossy().to_string();
        let expected = normalize(&std::fs::read(src.with_extension("out")).unwrap());
        let out = compile_and_run(&qb, &src, &dir.join(format!("{stem}.exe")), &["--ir"]);
        assert_eq!(out, expected, "{stem}");
    }
}

#[test]
fn ir_flag_rejects_unsupported_statement_with_line() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("unsupported");
    let src = dir.join("bad.bas");
    // nearly everything is supported on QIR; _MEM of a variable-length STRING array is not
    // (its elements are not stored together), and the message points at the source line
    std::fs::write(&src, "PRINT 1\nCALL s\nSUB s\nDIM a(3) AS STRING, m AS _MEM\nm = _MEM(a())\nEND SUB\n").unwrap();
    let _guard = compiler_lock();
    let out = Command::new(&qb)
        .current_dir(repo_root())
        .arg(&src)
        .arg("--ir")
        .arg("-o")
        .arg(dir.join("bad.exe"))
        .output()
        .unwrap();
    let text = normalize(&out.stdout) + &normalize(&out.stderr);
    assert!(!out.status.success(), "should fail: {text}");
    assert!(text.contains("bad.bas(5)"), "message should name the line: {text}");
    assert!(text.contains("variable-length STRING array"), "message should name the construct: {text}");
}

/// Headers are never compiled: `DECLARE LIBRARY` naming a header file with no library
/// beside it fails at compile time, with the header in the message. On Linux and macOS a
/// missing static library is left to the run (system libraries resolve there).
#[cfg(windows)]
#[test]
fn declare_library_with_only_a_c_header_is_a_compile_error() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("hdronly");
    std::fs::write(dir.join("hdronly.h"), "static inline int add2(int a, int b) { return a + b; }\n").unwrap();
    let src = dir.join("hdronly.bas");
    std::fs::write(&src, "DECLARE LIBRARY \"hdronly\"\n    FUNCTION add2& (BYVAL a AS LONG, BYVAL b AS LONG)\nEND DECLARE\nPRINT add2(2, 3)\n").unwrap();
    let _guard = compiler_lock();
    let out = Command::new(&qb).current_dir(&dir).arg(&src).arg("-o").arg(dir.join("hdronly.exe")).output().unwrap();
    let text = normalize(&out.stdout) + &normalize(&out.stderr);
    assert!(!out.status.success(), "should fail: {text}");
    // where the header lies decides which message the search gives; both stop the build
    assert!(text.contains("header files are not supported") || text.contains("LIBRARY \"hdronly\" not found"), "message should say why: {text}");
}

/// `DECLARE DYNAMIC LIBRARY "./name"` is the library in the source folder, also when
/// the source file is named without a folder and the program runs from elsewhere (a
/// bare name is not looked for in the current directory).
#[test]
fn declare_library_dot_slash_is_the_source_folder() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("dotlib");
    let (src_dir, out_dir) = (dir.join("src"), dir.join("out"));
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();
    build_testlib("qbdotlib", &src_dir);
    std::fs::write(
        src_dir.join("dotlib.bas"),
        "$CONSOLE:ONLY\nDECLARE DYNAMIC LIBRARY \"./qbdotlib\"\n    FUNCTION qb_test_neg_i16% (BYVAL x AS INTEGER)\nEND DECLARE\nPRINT qb_test_neg_i16(5)\n",
    )
    .unwrap();
    let exe = out_dir.join(if cfg!(windows) { "dotlib.exe" } else { "dotlib" });
    let guard = compiler_lock();
    let out = Command::new(&qb).current_dir(&src_dir).arg("dotlib.bas").arg("-o").arg(&exe).arg("-q").output().unwrap();
    drop(guard);
    assert!(out.status.success() && exe.exists(), "compile failed: {}{}", normalize(&out.stdout), normalize(&out.stderr));
    let run = Command::new(&exe).current_dir(&dir).env("QBNEX_NO_ERROR_DIALOG", "1").output().unwrap();
    assert_eq!(normalize(&run.stdout), "-5 \n", "{}", normalize(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A thread that a library started may still run its code when the program ends: the
/// library stays loaded until the process is gone.
#[test]
fn a_program_ends_while_a_thread_of_its_library_runs() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("libthread");
    build_testlib("qbthreadlib", &dir);
    std::fs::write(dir.join("libthread.bas"), "$CONSOLE:ONLY\nDECLARE DYNAMIC LIBRARY \"./qbthreadlib\"\n    SUB qb_test_start_thread\nEND DECLARE\nqb_test_start_thread\nPRINT \"done\"\n").unwrap();
    let exe = dir.join(if cfg!(windows) { "libthread.exe" } else { "libthread" });
    let guard = compiler_lock();
    let out = Command::new(&qb).current_dir(&dir).arg("libthread.bas").arg("-o").arg(&exe).arg("-q").output().unwrap();
    drop(guard);
    assert!(out.status.success() && exe.exists(), "compile failed: {}{}", normalize(&out.stdout), normalize(&out.stderr));
    for _ in 0..5 {
        let run = Command::new(&exe).current_dir(&dir).env("QBNEX_NO_ERROR_DIALOG", "1").output().unwrap();
        assert_eq!((run.status.code(), normalize(&run.stdout).as_str()), (Some(0), "done\n"), "{}", normalize(&run.stderr));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Builds `ffi/tests/testlib.rs` as the shared library `name` into `out`.
fn build_testlib(name: &str, out: &Path) {
    let lib_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ffi/tests/testlib.rs");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let ok = Command::new(rustc)
        .args(["--crate-type", "cdylib", "--crate-name", name, "-O", "--edition", "2024"])
        .arg(&lib_src)
        .arg("--out-dir")
        .arg(out)
        .status()
        .unwrap();
    assert!(ok.success());
}

/// Windows: the compile-time check of `DECLARE DYNAMIC LIBRARY "name"`, and of
/// `DECLARE LIBRARY "name"` with no static library or header, looks where the runner's
/// loader looks: the program's folder (the folder of `-o`), the Windows folders and
/// PATH, not the compiler's current folder. A DLL found only next to the program or on
/// PATH compiles and runs; one found only in the compiler's folder, with the program
/// written elsewhere, is refused at compile time (the runner would not load it).
#[cfg(windows)]
#[test]
fn declare_library_check_follows_the_runtime_search() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("libsearch");
    let pid = std::process::id();
    let src_text = |kind: &str, lib: &str| format!("$CONSOLE:ONLY\nDECLARE {kind} \"{lib}\"\n    FUNCTION qb_test_neg_i16% (BYVAL x AS INTEGER)\nEND DECLARE\nPRINT qb_test_neg_i16(5)\n");
    let compile = |src: &Path, exe: &Path, path_env: Option<&std::ffi::OsStr>| {
        let guard = compiler_lock();
        let mut c = Command::new(&qb);
        c.current_dir(src.parent().unwrap()).arg(src).arg("-o").arg(exe).arg("-q");
        if let Some(p) = path_env {
            c.env("PATH", p);
        }
        let out = c.output().unwrap();
        drop(guard);
        (out.status.success(), normalize(&out.stdout) + &normalize(&out.stderr))
    };
    let (src_dir, out_dir, path_dir) = (dir.join("src"), dir.join("out"), dir.join("onpath"));
    for d in [&src_dir, &out_dir, &path_dir] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (pd_lib, path_lib, cwd_lib) = (format!("qbpdlib{pid}"), format!("qbpathlib{pid}"), format!("qbcwdlib{pid}"));
    build_testlib(&pd_lib, &out_dir);
    build_testlib(&path_lib, &path_dir);
    build_testlib(&cwd_lib, &dir);
    let path = {
        let mut v = vec![path_dir.clone()];
        v.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
        std::env::join_paths(v).unwrap()
    };
    struct Remove(PathBuf);
    impl Drop for Remove {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    for (tag, kind) in [("lib", "LIBRARY"), ("dyn", "DYNAMIC LIBRARY")] {
        // only next to the program
        let src = src_dir.join(format!("pd_{tag}.bas"));
        std::fs::write(&src, src_text(kind, &pd_lib)).unwrap();
        let exe = out_dir.join(format!("pd_{tag}.exe"));
        let (ok, text) = compile(&src, &exe, None);
        assert!(ok && exe.exists(), "{kind}: DLL beside the program should compile: {text}");
        let run = Command::new(&exe).current_dir(&dir).env("QBNEX_NO_ERROR_DIALOG", "1").output().unwrap();
        assert_eq!(normalize(&run.stdout), "-5 \n", "{kind}: {}", normalize(&run.stderr));

        // only on PATH
        let src = src_dir.join(format!("onpath_{tag}.bas"));
        std::fs::write(&src, src_text(kind, &path_lib)).unwrap();
        let exe = out_dir.join(format!("onpath_{tag}.exe"));
        let (ok, text) = compile(&src, &exe, Some(&path));
        assert!(ok && exe.exists(), "{kind}: DLL on PATH should compile: {text}");
        let run = Command::new(&exe).current_dir(&dir).env("PATH", &path).env("QBNEX_NO_ERROR_DIALOG", "1").output().unwrap();
        assert_eq!(normalize(&run.stdout), "-5 \n", "{kind}: {}", normalize(&run.stderr));

        // only in the compiler's folder (its current folder while compiling), program elsewhere
        let planted = Remove(repo_root().join(format!("{cwd_lib}.dll")));
        std::fs::copy(dir.join(format!("{cwd_lib}.dll")), &planted.0).unwrap();
        let src = src_dir.join(format!("cwd_{tag}.bas"));
        std::fs::write(&src, src_text(kind, &cwd_lib)).unwrap();
        let (ok, text) = compile(&src, &out_dir.join(format!("cwd_{tag}.exe")), None);
        drop(planted);
        assert!(!ok, "{kind}: DLL only in the compiler's folder should be refused: {text}");
        assert!(text.contains(&format!("{kind} \"{cwd_lib}\" not found")), "{kind}: message should say why: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Language programs (INCLUDE, CONST, DEFxxx, UDTs, arrays, SUB/FUNCTION,
/// STATIC, recursion, SELECT, loops, ON GOSUB, DATA, errors): the `.out`
/// golden is the earlier back end's output (recorded before the switch to QIR); QIR must
/// match it.
#[test]
fn language_programs_match_the_recorded_golden() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("lang");
    for n in 1..=3 {
        let src = fixture(&format!("qir/lang{n}.bas"));
        let expected = normalize(&std::fs::read(src.with_extension("out")).unwrap());
        let ir = compile_and_run(&qb, &src, &dir.join(format!("lang{n}_ir.exe")), &["--ir"]);
        assert_eq!(ir, expected, "lang{n} under QIR");
    }
}
/// DECLARE [DYNAMIC] LIBRARY "name" calls functions of that library (the name reaches
/// the runner through `meta extfn`). shlwapi is not one of the default system libraries,
/// so the first two calls only work when the named library is opened.
#[cfg(windows)]
#[test]
fn declare_library_calls_functions_of_the_named_dll() {
    let Some(qb) = qb() else { return };
    install_runner();
    let dir = tmpdir("declib");
    let src = dir.join("declib.bas");
    std::fs::write(
        &src,
        "$CONSOLE:ONLY\n\
         DECLARE DYNAMIC LIBRARY \"shlwapi\"\n    FUNCTION StrToIntA& (s AS STRING)\nEND DECLARE\n\
         DECLARE LIBRARY \"shlwapi\"\n    FUNCTION PathIsRelativeA& (s AS STRING)\nEND DECLARE\n\
         DECLARE LIBRARY \"kernel32\"\n    FUNCTION GetTickCount~& ()\nEND DECLARE\n\
         PRINT StrToIntA(\"1234\" + CHR$(0))\n\
         PRINT PathIsRelativeA(\"abc\" + CHR$(0)) <> 0\n\
         t~& = GetTickCount: PRINT t~& > 0\n",
    )
    .unwrap();
    let out = compile_and_run(&qb, &src, &dir.join("declib.exe"), &[]);
    assert_eq!(out, " 1234 \n-1 \n-1 \n");
}
