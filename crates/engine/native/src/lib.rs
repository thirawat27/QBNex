//! `qb-native` — runtime library of native QBNex executables.
//!
//! `qb-exec build --native-link` compiles a program into an object file
//! (`qb_jit::aot::compile_native_object`): its functions `qb_func_<i>`, the
//! program text and the entry table `qb_native_entry`. A standard linker
//! (rust-lld) links that object with this static library into an ordinary
//! executable: the program's code is in the executable's code section,
//! nothing is loaded or compiled at start-up.
//!
//! This library provides
//! - the process entry (`qb_native_start` on Windows, `main` elsewhere),
//!   which runs the program with the VM + the linked native functions
//!   (`qb_exec::run_linked`);
//! - every runtime symbol native code imports (`qb_host_<i>`, `qb_vm_op`,
//!   `qb_jit_*`; feature `native-syms` of qb-exec / qb-jit);
//! - on Windows, the few runtime pieces Rust code expects (`crt.rs`), so
//!   the program links without a default runtime library (`/nodefaultlib`).

#[cfg(all(windows, target_env = "msvc"))]
mod crt;

unsafe extern "C" {
    /// Defined by the program's object file.
    static qb_native_entry: qb_jit::aot::NativeEntry;
}

/// Name of a native executable in messages.
const WHO: &str = "qbnex";

fn run() -> ! {
    qb_exec::process::prepare();
    // SAFETY: the linker resolved `qb_native_entry` to the program's table;
    // its pointers refer to data/code of this executable.
    let (src, fns, fingerprint): (&'static [u8], &'static [qb_jit::NativeFn], u64) = unsafe {
        let e = &qb_native_entry;
        (
            std::slice::from_raw_parts(e.program, e.program_len as usize),
            std::slice::from_raw_parts(e.funcs, e.nfuncs as usize),
            e.fingerprint,
        )
    };
    let src = String::from_utf8_lossy(src);
    if qb_exec::wants_window(&src) {
        let text = src.clone();
        qb_exec::process::run_window(WHO, &src, move |out| qb_exec::run_linked_window(&text, fns, fingerprint, out))
    }
    qb_exec::process::run_console(WHO, |out| qb_exec::run_linked(&src, fns, fingerprint, out))
}

/// Process entry point on Windows (`/entry:qb_native_start`): no runtime
/// start-up code runs before it.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "C" fn qb_native_start() -> ! {
    #[cfg(target_env = "msvc")]
    crt::run_initializers();
    run()
}

/// `main` (the system library's start-up code calls it). Rust's own start-up code, which
/// does not run here, ignores SIGPIPE: without that, writing to a pipe or a connection the
/// other side has closed would end the program instead of giving an error.
#[cfg(not(windows))]
#[unsafe(no_mangle)]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    // SAFETY: the program has one thread yet, and no handler is set.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    run()
}
