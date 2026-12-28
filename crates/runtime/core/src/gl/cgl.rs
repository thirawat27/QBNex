//! The OpenGL context of `SUB _GL` on macOS, made with CGL directly.
//!
//! It has the legacy profile (OpenGL 2.1). glutin asks for a 4.1 core profile
//! first and takes no wish for another: there `glBegin`, `glMatrixMode`,
//! `glDrawPixels` and the rest of OpenGL 1 are errors, so `glClear` was all
//! that `SUB _GL` could show, over a black picture.
//!
//! It has no window either. A window needs the main thread, which a hidden one
//! cannot have, so every frame is drawn into a framebuffer and its pixels go
//! to the window layer ([`super::offscreen`]).

use std::ffi::{c_int, c_void, CStr};

type Attribute = u32;
const ALPHA_SIZE: Attribute = 11;
const COLOR_SIZE: Attribute = 8;
const DEPTH_SIZE: Attribute = 12;
const STENCIL_SIZE: Attribute = 13;
const ACCELERATED: Attribute = 73;
const ALLOW_OFFLINE_RENDERERS: Attribute = 96;
const OPENGL_PROFILE: Attribute = 99;
const PROFILE_LEGACY: Attribute = 0x1000;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attributes: *const Attribute, format: *mut *mut c_void, screens: *mut i32) -> c_int;
    fn CGLDestroyPixelFormat(format: *mut c_void) -> c_int;
    fn CGLCreateContext(format: *mut c_void, share: *mut c_void, context: *mut *mut c_void) -> c_int;
    fn CGLDestroyContext(context: *mut c_void) -> c_int;
    fn CGLSetCurrentContext(context: *mut c_void) -> c_int;
}

/// A context current on the thread that made it, until it is dropped there.
pub(super) struct Context(*mut c_void);

impl Context {
    pub(super) fn new() -> Result<Context, String> {
        // a graphics card's renderer before the software one
        Context::with(&[ACCELERATED]).or_else(|_| Context::with(&[]))
    }

    fn with(first: &[Attribute]) -> Result<Context, String> {
        let mut attributes = first.to_vec();
        attributes.extend([ALLOW_OFFLINE_RENDERERS, OPENGL_PROFILE, PROFILE_LEGACY]);
        attributes.extend([COLOR_SIZE, 24, ALPHA_SIZE, 8, DEPTH_SIZE, 24, STENCIL_SIZE, 8, 0]);
        let (mut format, mut screens, mut context) = (std::ptr::null_mut(), 0, std::ptr::null_mut());
        // SAFETY: the list ends with 0, the results go to locals, and the format is
        // released once the context holds it.
        unsafe {
            let e = CGLChoosePixelFormat(attributes.as_ptr(), &mut format, &mut screens);
            if e != 0 || format.is_null() {
                return Err(format!("no OpenGL configuration (CGL error {e})"));
            }
            let e = CGLCreateContext(format, std::ptr::null_mut(), &mut context);
            CGLDestroyPixelFormat(format);
            if e != 0 || context.is_null() {
                return Err(format!("cannot create an OpenGL context (CGL error {e})"));
            }
            let context = Context(context);
            match CGLSetCurrentContext(context.0) {
                0 => Ok(context),
                e => Err(format!("cannot use the OpenGL context (CGL error {e})")),
            }
        }
    }

    /// Frames always go to a framebuffer: the functions for a visible window
    /// have nothing to do.
    pub(super) fn offscreen(&self) -> bool {
        true
    }

    pub(super) fn window_size(&self) -> (u32, u32) {
        (1, 1)
    }

    pub(super) fn resize(&self, _: u32, _: u32) {}

    pub(super) fn swap_buffers(&self) {}

    pub(super) fn proc_address(&self, name: &CStr) -> *const c_void {
        // SAFETY: dlsym on the default namespace (the OpenGL framework is linked).
        unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) }
    }

    pub(super) fn close(self) {}
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: the context is this one's own and current on no other thread.
        unsafe {
            CGLSetCurrentContext(std::ptr::null_mut());
            CGLDestroyContext(self.0);
        }
    }
}
