//! A compiled program whose carried program is damaged reports that and stops: its
//! arguments are never taken as runner commands (`build`, `resources`), which write
//! the file they name.

use std::path::PathBuf;
use std::process::Command;

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("qb_exec_damaged_{}_{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A copy of the runner with `trailer` after it, as a program file would end.
fn program_with(tag: &str, trailer: &[u8]) -> (PathBuf, PathBuf) {
    let d = tmpdir(tag);
    let exe = d.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    let mut bytes = std::fs::read(env!("CARGO_BIN_EXE_qb-exec")).unwrap();
    bytes.extend_from_slice(trailer);
    std::fs::write(&exe, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (d, exe)
}

fn assert_reported(tag: &str, trailer: &[u8]) {
    let (d, exe) = program_with(tag, trailer);
    std::fs::write(d.join("in.qir"), "QIR 1\nfunc main\nend\nendfunc\n").unwrap();
    let out = d.join("out.bin");
    let o = Command::new(&exe)
        .current_dir(&d)
        .args(["build", "in.qir", "-o"])
        .arg(&out)
        .env("QBNEX_NO_ERROR_DIALOG", "1")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(2), "{tag}: {err}");
    assert!(err.contains("damaged"), "{tag}: {err}");
    assert!(!out.exists(), "{tag}: the user's argument was taken as `build`");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_program_with_impossible_sizes_is_reported_damaged() {
    // an IR program longer than the file
    let mut t = u64::MAX.to_le_bytes().to_vec();
    t.extend_from_slice(qb_payload::MAGIC_IR);
    assert_reported("sizes", &t);
}

#[test]
fn a_program_that_does_not_unpack_is_reported_damaged() {
    // a compressed program whose stream is not zlib
    let mut t = vec![0x5Au8; 16];
    t.extend_from_slice(&16u64.to_le_bytes());
    t.extend_from_slice(&100u64.to_le_bytes());
    t.extend_from_slice(qb_payload::MAGIC_IR_ZLIB);
    assert_reported("zlib", &t);
}
