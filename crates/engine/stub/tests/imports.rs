//! What the launcher needs from the system it starts on.

/// A Windows without the Visual C++ redistributable has no `VCRUNTIME140.dll`: every program
/// QBNex builds starts with this file and must not need it. The C runtime is linked in
/// (`.cargo/config.toml`; a RUSTFLAGS variable replaces the flags given there).
#[cfg(all(windows, target_env = "msvc"))]
#[test]
fn the_launcher_needs_no_c_runtime_library() {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_qb-stub")).unwrap().to_ascii_lowercase();
    for dll in ["vcruntime140", "msvcp140", "api-ms-win-crt-", "ucrtbase"] {
        assert!(!exe.windows(dll.len()).any(|w| w == dll.as_bytes()), "qb-stub.exe is linked with {dll}");
    }
}
