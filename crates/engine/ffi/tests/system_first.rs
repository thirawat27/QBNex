//! A DLL of Windows lying next to a program is not loaded in place of the system's
//! once [`qb_ffi::keep_system_libraries`] was called for its name.
#![cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Small, not one of the DLLs Windows always takes from System32, and not loaded by a
/// Rust program on its own.
const DLL: &str = "glu32.dll";
const CHILD: &str = "QB_FFI_TEST_SYSTEM_FIRST";

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
}

/// The file `LoadLibraryW` takes for `name`, as the graphics libraries call it.
fn loaded_from(name: &str) -> PathBuf {
    let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut file = [0u16; 1024];
    // SAFETY: a NUL-terminated name; the buffer holds the length given.
    let len = unsafe {
        let h = LoadLibraryW(w.as_ptr());
        assert!(!h.is_null(), "{name} does not load");
        GetModuleFileNameW(h, file.as_mut_ptr(), 1024)
    };
    String::from_utf16_lossy(&file[..len as usize]).into()
}

/// The program part of the test below, run from the folder with the planted DLL.
#[test]
fn child() {
    let Ok(mode) = std::env::var(CHILD) else { return };
    if mode == "kept" {
        qb_ffi::keep_system_libraries(&["qb_no_such_module.dll", DLL]);
    }
    println!("loaded: {}", loaded_from(DLL).display());
}

#[test]
fn a_planted_system_library_is_not_loaded() {
    let dir = std::env::temp_dir().join(format!("qb_ffi_planted_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let system = Path::new(&std::env::var("SYSTEMROOT").unwrap_or_else(|_| "C:\\Windows".into())).join("System32");
    let exe = dir.join("program.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    std::fs::copy(system.join(DLL), dir.join(DLL)).unwrap();
    let run = |mode: &str| {
        let out = Command::new(&exe).args(["child", "--exact", "--nocapture"]).env(CHILD, mode).output().unwrap();
        String::from_utf8_lossy(&out.stdout).to_lowercase()
    };
    let (planted, kept) = (run("planted"), run("kept"));
    std::fs::remove_dir_all(&dir).unwrap();
    // what the planted copy does without the call: the test would prove nothing otherwise
    assert!(planted.contains("qb_ffi_planted_"), "{planted}");
    assert!(kept.contains("system32\\glu32.dll"), "{kept}");
}
