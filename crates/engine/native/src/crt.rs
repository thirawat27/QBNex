//! The runtime pieces Rust code for `*-windows-msvc` refers to, so a native
//! program links without any default runtime library (`/nodefaultlib`).
//!
//! - Thread-local storage: Rust's `thread_local!` uses the PE TLS directory
//!   (`_tls_used`, `_tls_index`), normally supplied by the default runtime library.
//! - The initializers crates put into `.CRT$XC*` run before the program.
//! - `_fltused`, `atexit`, the `type_info` vtable and `__CxxFrameHandler3`
//!   (panics abort, so no Rust unwinding ever reaches it).
//! - `memcpy`, `memset`, `strlen`, `__chkstk`, ... come from `ntdll.dll`
//!   through the import libraries of the native kit.

/// Floating-point use marker the `*-windows-msvc` target expects.
#[unsafe(no_mangle)]
#[used]
pub static _fltused: i32 = 0x9875;

/// TLS slot of this module; set by the Windows loader.
#[unsafe(no_mangle)]
#[used]
pub static mut _tls_index: u32 = 0;

// The linker orders `.tls`, `.tls$` (Rust's thread locals), `.tls$ZZZ`: the
// TLS template is everything between these two markers. Non-zero values keep
// both in initialized writable data, like the variables between them.
#[unsafe(link_section = ".tls")]
#[used]
static mut TLS_START: u64 = 1;
#[unsafe(link_section = ".tls$ZZZ")]
#[used]
static mut TLS_END: u64 = 1;

// TLS callbacks: `.CRT$XLA` (this null), `.CRT$XLB` .. (std's), `.CRT$XLZ`
// (null terminator). The list starts after XLA.
#[unsafe(link_section = ".CRT$XLA")]
#[used]
static XLA: usize = 0;
#[unsafe(link_section = ".CRT$XLZ")]
#[used]
static XLZ: usize = 0;

/// `IMAGE_TLS_DIRECTORY64`
#[repr(C)]
pub struct TlsDirectory {
    start: *const u64,
    end: *const u64,
    index: *const u32,
    callbacks: *const usize,
    zero_fill: u32,
    characteristics: u32,
}

// SAFETY: read-only addresses.
unsafe impl Sync for TlsDirectory {}

/// The linker points the image's TLS directory at this symbol.
#[unsafe(no_mangle)]
#[used]
pub static _tls_used: TlsDirectory = TlsDirectory {
    start: &raw const TLS_START,
    end: &raw const TLS_END,
    index: &raw const _tls_index,
    // SAFETY: one past XLA = first entry of `.CRT$XLB`..`.CRT$XLZ`.
    callbacks: unsafe { (&raw const XLA).add(1) },
    zero_fill: 0,
    characteristics: 0,
};

// Initializers of the crates (`.CRT$XCU`; the window library keeps the id of the main
// thread this way), between these two markers.
#[unsafe(link_section = ".CRT$XCA")]
#[used]
static XCA: usize = 0;
#[unsafe(link_section = ".CRT$XCZ")]
#[used]
static XCZ: usize = 0;

/// Runs the initializers, as the default start-up code does before `main`.
pub(crate) fn run_initializers() {
    let end = &raw const XCZ;
    // SAFETY: the linker sorts `.CRT$XC*`: from XCA to XCZ there are only pointers to
    // `extern "C" fn()` and null padding.
    unsafe {
        let mut p = (&raw const XCA).add(1);
        while p < end {
            if let Some(f) = p.cast::<Option<extern "C" fn()>>().read_volatile() {
                f();
            }
            p = p.add(1);
        }
    }
}

/// `atexit`: accepted and not kept. A program always ends with `std::process::exit`
/// (ExitProcess), which runs no such function in the runner either.
#[unsafe(no_mangle)]
pub extern "C" fn atexit(_f: extern "C" fn()) -> i32 {
    0
}

/// vtable of `type_info`, referenced by the catch descriptors of Rust's
/// `*-windows-msvc` unwinding code; never used (panics abort).
#[unsafe(export_name = "??_7type_info@@6B@")]
#[used]
pub static TYPE_INFO_VTABLE: [usize; 2] = [0; 2];

/// The exception frame handler symbol the Windows target references in Rust's
/// unwind tables. Panics abort, so it only sees foreign exceptions: never
/// handled here.
#[unsafe(no_mangle)]
pub extern "C" fn __CxxFrameHandler3(
    _record: *mut core::ffi::c_void,
    _frame: *mut core::ffi::c_void,
    _context: *mut core::ffi::c_void,
    _dispatch: *mut core::ffi::c_void,
) -> i32 {
    1 // ExceptionContinueSearch
}
