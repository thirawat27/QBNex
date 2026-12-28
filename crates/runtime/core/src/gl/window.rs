//! The OpenGL context of `SUB _GL` on Windows and Linux: on the program window, or
//! on a hidden window of its own when there is none (`QBNEX_HEADLESS`).

use std::ffi::{c_void, CStr};
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use glutin::config::{ConfigTemplateBuilder, GlConfig};
use glutin::context::{ContextAttributesBuilder, GlProfile, NotCurrentGlContext, PossiblyCurrentContext, PossiblyCurrentGlContext};
use glutin::display::{Display, DisplayApiPreference, GlDisplay};
use glutin::surface::{GlSurface, Surface, SurfaceAttributesBuilder, WindowSurface};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use winit::window::Window;

/// A window and its raw handles, taken on the window's own thread (winit
/// refuses them elsewhere); the handles stay valid while `window` lives.
#[derive(Clone)]
struct Hidden {
    window: Arc<Window>,
    wh: RawWindowHandle,
    dh: RawDisplayHandle,
}
// SAFETY: the raw handles are plain identifiers of a window kept alive by `window`.
unsafe impl Send for Hidden {}

static WINDOW: Mutex<Option<Hidden>> = Mutex::new(None);

/// The program window (set by the window layer, on its thread, when it is created).
pub fn set_window(w: Arc<Window>) {
    let (Ok(wh), Ok(dh)) = (w.window_handle().map(|h| h.as_raw()), w.display_handle().map(|h| h.as_raw())) else { return };
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(Hidden { window: w, wh, dh });
}

/// A hidden window for a run without a visible one: its own event loop on a
/// thread of its own (winit allows that on Windows and X11/Wayland).
fn hidden_window() -> Result<Hidden, String> {
    use std::sync::mpsc;
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::WindowId;

    struct H(Option<mpsc::Sender<Result<Hidden, String>>>);
    impl ApplicationHandler for H {
        fn resumed(&mut self, el: &ActiveEventLoop) {
            if let Some(tx) = self.0.take() {
                let attrs = Window::default_attributes()
                    .with_title("QBNex _GL")
                    .with_inner_size(winit::dpi::PhysicalSize::new(640u32, 400u32))
                    .with_visible(false);
                let r = el.create_window(attrs).map_err(|e| e.to_string()).and_then(|w| {
                    // winit hands out the raw handles only on the window's own thread
                    let wh = w.window_handle().map_err(|e| e.to_string())?.as_raw();
                    let dh = w.display_handle().map_err(|e| e.to_string())?.as_raw();
                    Ok(Hidden { window: Arc::new(w), wh, dh })
                });
                let _ = tx.send(r);
            }
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    if let Some(lib) = crate::window::missing_window_library() {
        return Err(format!("{lib} is not installed"));
    }
    if let Some(e) = crate::window::no_event_loop() {
        return Err(e.into());
    }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("qb-gl-window".into())
        .spawn(move || {
            let mut b = EventLoop::builder();
            #[cfg(windows)]
            {
                use winit::platform::windows::EventLoopBuilderExtWindows;
                b.with_any_thread(true);
            }
            #[cfg(unix)]
            {
                use winit::platform::x11::EventLoopBuilderExtX11;
                b.with_any_thread(true);
            }
            match b.build() {
                Ok(el) => {
                    let _ = el.run_app(&mut H(Some(tx)));
                }
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                }
            }
        })
        .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

/// A window dimension as the non-zero size GL surfaces need (a minimised window
/// reports 0).
fn non_zero(v: u32) -> NonZeroU32 {
    NonZeroU32::new(v).unwrap_or(NonZeroU32::MIN)
}

pub(super) struct Context {
    display: Display,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Arc<Window>,
    /// the hidden window of a headless run (its event loop thread keeps it alive)
    own: bool,
}

impl Context {
    /// A context current on this thread.
    pub(super) fn new() -> Result<Context, String> {
        let shared = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (hw, own) = match shared {
            Some(w) => (w, false),
            None => (hidden_window()?, true),
        };
        let (window, rwh, rdh) = (hw.window, hw.wh, hw.dh);
        #[cfg(windows)]
        let pref = DisplayApiPreference::Wgl(Some(rwh));
        #[cfg(unix)]
        let pref = DisplayApiPreference::EglThenGlx(Box::new(winit::platform::x11::register_xlib_error_hook));
        // what glutin and the drivers load by name (the second line: AMD's)
        #[cfg(windows)]
        qb_ffi::keep_system_libraries(&[
            "opengl32.dll", "glu32.dll", "bcrypt.dll", "cryptsp.dll", "version.dll", "winmm.dll",
            "d3d11.dll", "devobj.dll", "dxgi.dll", "profapi.dll", "umpdc.dll",
        ]);
        // SAFETY: the handles belong to a live window (kept alive in `Context`).
        let display = unsafe { Display::new(rdh, pref) }.map_err(|e| e.to_string())?;
        let template = ConfigTemplateBuilder::new().compatible_with_native_window(rwh).with_depth_size(24).with_stencil_size(8).build();
        // SAFETY: as above.
        let config = unsafe { display.find_configs(template) }
            .map_err(|e| e.to_string())?
            // a driver's config before the generic (GL 1.1 software) one, then the deepest depth buffer
            .max_by_key(|c| (c.hardware_accelerated(), c.depth_size()))
            .ok_or("no OpenGL configuration")?;
        let attrs = ContextAttributesBuilder::new().with_profile(GlProfile::Compatibility).build(Some(rwh));
        // SAFETY: as above.
        let ctx = unsafe { display.create_context(&config, &attrs) }.map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let (w, h) = (non_zero(size.width), non_zero(size.height));
        let sattrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(rwh, w, h);
        // SAFETY: as above.
        let surface = unsafe { display.create_window_surface(&config, &sattrs) }.map_err(|e| e.to_string())?;
        let context = ctx.make_current(&surface).map_err(|e| e.to_string())?;
        Ok(Context { display, surface, context, window, own })
    }

    /// True when nothing drawn to the window is seen: frames go to a framebuffer.
    pub(super) fn offscreen(&self) -> bool {
        self.own
    }

    pub(super) fn window_size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width.max(1), size.height.max(1))
    }

    pub(super) fn resize(&self, w: u32, h: u32) {
        self.surface.resize(&self.context, non_zero(w), non_zero(h));
    }

    pub(super) fn swap_buffers(&self) {
        let _ = self.surface.swap_buffers(&self.context);
    }

    pub(super) fn proc_address(&self, name: &CStr) -> *const c_void {
        self.display.get_proc_address(name)
    }

    pub(super) fn close(self) {
        let _ = self.context.make_not_current();
    }
}
