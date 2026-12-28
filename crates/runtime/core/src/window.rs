//! The program window: winit event loop on the main thread, software frames
//! presented with softbuffer (or, with the `gpu` feature, through wgpu when an
//! adapter is available; see `gpu_present`).
//!
//! Thread model:
//! * main thread: [`qb_window_run`] owns the event loop and the window;
//! * any thread: `qb_window_*` setters queue a [`Cmd`] and wake the loop;
//!   getters read atomics updated by the loop;
//! * frames: the thread that builds a display frame calls
//!   [`qb_window_present`]; the loop scales the latest one into the window.
//!
//! OS input is translated (see `keymap`) and delivered through the
//! callbacks in [`Callbacks`].
//!
//! `QBNEX_HEADLESS=1` runs without a window (CI). `QBNEX_INPUT_SCRIPT=<file>`
//! replays scripted input (see `script`).

use std::ffi::c_void;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Fullscreen, Icon, Window, WindowId};

use crate::keymap::{self, Key, KeyAction, KeyInput};
use crate::gfx::canvas::{self, List};
use crate::raster::{self, Source, Target};
use crate::script;

/// Receivers of window events. Any entry may be `None`.
#[derive(Clone, Copy)]
pub struct Callbacks {
    /// action: 1 keydown, 2 keyup, 3 keydown_unicode, 4 keyup_unicode.
    pub key: Option<fn(i32, u32)>,
    /// GLUT button number (0 left, 1 middle, 2 right), 1 = down, window x/y.
    pub mouse_button: Option<fn(i32, i32, i32, i32)>,
    pub mouse_move: Option<fn(i32, i32)>,
    /// GLUT wheel direction (+1 forward/up, -1 back/down), window x/y.
    pub mouse_wheel: Option<fn(i32, i32, i32)>,
    pub mouse_relative: Option<fn(i32, i32)>,
    /// New client size after an OS or program resize.
    pub resize: Option<fn(i32, i32)>,
    pub close: Option<fn()>,
    pub focus: Option<fn(i32)>,
    /// UTF-8 path of a file dropped on the window.
    pub file_drop: Option<fn(&[u8])>,
    /// Native window handle (HWND on Windows, else null) once created.
    pub created: Option<fn(*mut c_void)>,
}

static CALLBACKS: OnceLock<Callbacks> = OnceLock::new();

fn cb() -> Callbacks {
    *CALLBACKS.get().unwrap_or(&Callbacks {
        key: None,
        mouse_button: None,
        mouse_move: None,
        mouse_wheel: None,
        mouse_relative: None,
        resize: None,
        close: None,
        focus: None,
        file_drop: None,
        created: None,
    })
}

/// Cursor shapes for [`qb_window_set_cursor`] (`_MOUSESHOW` styles).
pub mod cursor {
    pub const HIDDEN: i32 = 0;
    pub const DEFAULT: i32 = 1;
    pub const LINK: i32 = 2;
    pub const TEXT: i32 = 3;
    pub const CROSSHAIR: i32 = 4;
    pub const VERTICAL: i32 = 5;
    pub const HORIZONTAL: i32 = 6;
    pub const TOPLEFT_BOTTOMRIGHT: i32 = 7;
    pub const TOPRIGHT_BOTTOMLEFT: i32 = 8;
    pub const WAIT: i32 = 9;
    pub const HELP: i32 = 10;
    pub const MOVE: i32 = 11;
}

enum Cmd {
    Title(String),
    Size(i32, i32),
    Fullscreen(bool),
    Resizable(bool),
    Position(i32, i32),
    Visible(bool),
    Minimize,
    Cursor(i32),
    Warp(i32, i32),
    Icon(Vec<u32>, u32, u32),
}

struct Frame {
    px: Vec<u32>,
    /// A hardware image as the list of what is drawn on it (then `px` is not used).
    list: Option<Arc<List>>,
    w: usize,
    h: usize,
    full_screen: i32,
    fullscreen_smooth: bool,
    resize_auto: i32,
    serial: u64,
}

static FRAME: Mutex<Frame> = Mutex::new(Frame {
    px: Vec::new(),
    list: None,
    w: 0,
    h: 0,
    full_screen: 0,
    fullscreen_smooth: false,
    resize_auto: 0,
    serial: 0,
});
/// `serial` of the frame the window shows; `u64::MAX`: it has to be drawn again.
static SHOWN: AtomicU64 = AtomicU64::new(u64::MAX);
static CMDS: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());
static PROXY: Mutex<Option<EventLoopProxy<()>>> = Mutex::new(None);

static EXISTS: AtomicBool = AtomicBool::new(false);
/// Why the event loop could not start (no display). winit refuses a second try, and
/// its error then says only that ("EventLoop can't be recreated").
static NO_EVENT_LOOP: OnceLock<String> = OnceLock::new();
static HEADLESS: AtomicBool = AtomicBool::new(false);
static WIN_W: AtomicI32 = AtomicI32::new(640);
static WIN_H: AtomicI32 = AtomicI32::new(400);
static POS_X: AtomicI32 = AtomicI32::new(0);
static POS_Y: AtomicI32 = AtomicI32::new(0);
static DESK_W: AtomicI32 = AtomicI32::new(0);
static DESK_H: AtomicI32 = AtomicI32::new(0);
static MINIMIZED: AtomicBool = AtomicBool::new(false);
/// The user maximized the window (its maximize button, a double click on the title bar).
static MAXIMIZED: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn push(cmd: Cmd) {
    lock(&CMDS).push(cmd);
    wake();
}

/// A wake-up is on its way to the event loop. A drawing loop presents tens of
/// thousands of frames a second; one message wakes the loop for all of them, so
/// the window thread is not flooded and input stays responsive.
static WAKE_PENDING: AtomicBool = AtomicBool::new(false);

fn wake() {
    if WAKE_PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let sent = lock(&PROXY).as_ref().is_some_and(|p| p.send_event(()).is_ok());
    if !sent {
        // no event loop (yet, or any more): the next wake must try again
        WAKE_PENDING.store(false, Ordering::Release);
    }
}

/// Set by [`request_headless`].
static HEADLESS_WANTED: AtomicBool = AtomicBool::new(false);

/// The next [`qb_window_run`] runs without a window, as with `QBNEX_HEADLESS=1`
/// (a runner that only replays an input script asks this way instead of
/// changing the environment while other threads may read it).
pub fn request_headless() {
    HEADLESS_WANTED.store(true, Ordering::SeqCst);
}

fn headless_requested() -> bool {
    HEADLESS_WANTED.load(Ordering::SeqCst) || std::env::var("QBNEX_HEADLESS")
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false)
}

/// FNV-1a over the frame pixels (for `snapshot` in input scripts).
fn frame_hash(px: &[u32]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for p in px {
        for b in p.to_le_bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    h
}

// ---- key translation from winit ----------------------------------------------

fn named(k: &NamedKey) -> Option<Key> {
    Some(match k {
        NamedKey::F1 => Key::F(1),
        NamedKey::F2 => Key::F(2),
        NamedKey::F3 => Key::F(3),
        NamedKey::F4 => Key::F(4),
        NamedKey::F5 => Key::F(5),
        NamedKey::F6 => Key::F(6),
        NamedKey::F7 => Key::F(7),
        NamedKey::F8 => Key::F(8),
        NamedKey::F9 => Key::F(9),
        NamedKey::F10 => Key::F(10),
        NamedKey::F11 => Key::F(11),
        NamedKey::F12 => Key::F(12),
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowUp => Key::Up,
        NamedKey::ArrowRight => Key::Right,
        NamedKey::ArrowDown => Key::Down,
        NamedKey::Insert => Key::Insert,
        NamedKey::Delete => Key::Delete,
        NamedKey::Pause => Key::Pause,
        NamedKey::Cancel => Key::Cancel,
        NamedKey::Enter => Key::Enter,
        NamedKey::Escape => Key::Escape,
        NamedKey::Tab => Key::Tab,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Space => Key::Char(' '),
        NamedKey::CapsLock => Key::Other(0x14),
        NamedKey::NumLock => Key::Other(0x90),
        NamedKey::ScrollLock => Key::Other(0x91),
        NamedKey::Super => Key::Other(0x5B),
        NamedKey::ContextMenu => Key::Other(0x5D),
        NamedKey::PrintScreen => Key::Other(0x2C),
        _ => return None,
    })
}

fn to_key(ev: &KeyEvent) -> Option<Key> {
    // modifiers by physical key, so left/right are distinguished
    if let PhysicalKey::Code(code) = ev.physical_key {
        match code {
            KeyCode::ShiftLeft => return Some(Key::LShift),
            KeyCode::ShiftRight => return Some(Key::RShift),
            KeyCode::ControlLeft => return Some(Key::LCtrl),
            KeyCode::ControlRight => return Some(Key::RCtrl),
            KeyCode::AltLeft => return Some(Key::LAlt),
            KeyCode::AltRight => return Some(Key::RAlt),
            _ => {}
        }
    }
    match &ev.logical_key {
        WKey::Named(n) => named(n),
        WKey::Character(s) => s.chars().next().map(Key::Char),
        _ => None,
    }
}

fn deliver(actions: &[KeyAction]) {
    if let Some(f) = cb().key {
        for a in actions {
            match *a {
                KeyAction::Down(x) => f(1, x),
                KeyAction::Up(x) => f(2, x),
                KeyAction::DownUnicode(x) => f(3, x),
                KeyAction::UpUnicode(x) => f(4, x),
            }
        }
    }
}

// ---- event loop --------------------------------------------------------------

/// How frames reach the window.
enum Presenter {
    Soft(softbuffer::Surface<Arc<Window>, Arc<Window>>),
    #[cfg(feature = "gpu")]
    Gpu(Box<crate::gpu_present::Present>),
}

struct Win {
    window: Arc<Window>,
    presenter: Presenter,
    /// `presenter` has tried the GPU: it is not asked again.
    #[cfg(feature = "gpu")]
    gpu_tried: bool,
    /// Frames in a row that took the software presenter long to scale to the window.
    #[cfg(feature = "gpu")]
    slow_frames: u32,
}

impl Win {
    /// Presents through the GPU from now on, once the program has a use for it: it made a
    /// hardware image, or scaling its picture to the window keeps the processor busy.
    #[cfg(feature = "gpu")]
    fn want_gpu(self) -> Option<Win> {
        if self.gpu_tried || !(canvas::wanted() || self.slow_frames >= SLOW_FRAMES) {
            return Some(self);
        }
        // (the software presenter lets go of the window first)
        drop(self.presenter);
        let presenter = presenter(&self.window, true)?;
        SHOWN.store(u64::MAX, Ordering::SeqCst);
        self.window.request_redraw();
        Some(Win { window: self.window, presenter, gpu_tried: true, slow_frames: 0 })
    }
}

/// A frame scaled in software slower than this is a slow one; after [`SLOW_FRAMES`] of them
/// in a row the GPU takes over.
#[cfg(feature = "gpu")]
const SLOW_SCALE: std::time::Duration = std::time::Duration::from_millis(5);
#[cfg(feature = "gpu")]
const SLOW_FRAMES: u32 = 60;

/// The GPU presenter when it is wanted, the feature is on and an adapter/surface works, else
/// softbuffer.
fn presenter(window: &Arc<Window>, gpu: bool) -> Option<Presenter> {
    #[cfg(not(feature = "gpu"))]
    let _ = gpu;
    #[cfg(feature = "gpu")]
    if gpu {
        match crate::gpu_present::Present::new(window.clone()) {
            Ok(p) => {
                if std::env::var("QB_GPU").is_ok_and(|v| v == "verbose") {
                    eprintln!("qb-runtime: presenting through the GPU ({})", p.adapter_name());
                }
                canvas::set_ready(true);
                return Some(Presenter::Gpu(Box::new(p)));
            }
            Err(e) => {
                if std::env::var("QB_GPU").is_ok_and(|v| v == "verbose") {
                    eprintln!("qb-runtime: {e}; using the software presenter");
                }
            }
        }
    }
    soft_presenter(window)
}

/// The softbuffer presenter.
fn soft_presenter(window: &Arc<Window>) -> Option<Presenter> {
    canvas::set_ready(false);
    let context = match softbuffer::Context::new(window.clone()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("qb-runtime: softbuffer context: {e}");
            return None;
        }
    };
    match softbuffer::Surface::new(&context, window.clone()) {
        Ok(s) => Some(Presenter::Soft(s)),
        Err(e) => {
            eprintln!("qb-runtime: softbuffer surface: {e}");
            None
        }
    }
}

struct App {
    win: Option<Win>,
    title: String,
    init_w: u32,
    init_h: u32,
    resizable: bool,
    start_hidden: bool,
    hidden: bool,
    mods: ModifiersState,
    cursor: (i32, i32),
    wheel_accum: f64,
    focused: bool,
    fullscreen: bool,
    /// Commands given before the window exists (`$SCREENHIDE`, before the
    /// first frame), applied once it is made. Size, full screen and
    /// resizing are kept in the fields above and given at creation.
    pending: Vec<Cmd>,
}

impl App {
    fn create(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(PhysicalSize::new(self.init_w, self.init_h))
            .with_resizable(self.resizable)
            .with_fullscreen(self.fullscreen.then_some(Fullscreen::Borderless(None)))
            .with_visible(!self.hidden);
        let attrs = match self.pending.iter().find_map(|c| if let Cmd::Position(x, y) = c { Some((*x, *y)) } else { None }) {
            Some((x, y)) => attrs.with_position(PhysicalPosition::new(x, y)),
            None => attrs,
        };
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                eprintln!("qb-runtime: cannot create window: {e}");
                return;
            }
        };
        let gpu = canvas::wanted();
        let Some(presenter) = presenter(&window, gpu) else { return };
        let size = window.inner_size();
        WIN_W.store(size.width as i32, Ordering::SeqCst);
        WIN_H.store(size.height as i32, Ordering::SeqCst);
        if let Ok(p) = window.outer_position() {
            POS_X.store(p.x, Ordering::SeqCst);
            POS_Y.store(p.y, Ordering::SeqCst);
        }
        let handle = native_handle(&window);
        // (macOS: the context of SUB _GL has no window, see gl/cgl.rs)
        #[cfg(not(target_os = "macos"))]
        crate::gl::set_window(window.clone());
        self.win = Some(Win {
            window,
            presenter,
            #[cfg(feature = "gpu")]
            gpu_tried: gpu,
            #[cfg(feature = "gpu")]
            slow_frames: 0,
        });
        EXISTS.store(true, Ordering::SeqCst);
        for c in std::mem::take(&mut self.pending) {
            self.apply(c);
        }
        if let Some(f) = cb().created {
            f(handle);
        }
        if let Some(f) = cb().resize {
            f(size.width as i32, size.height as i32);
        }
        start_script();
    }

    /// Keeps a command given before the window exists for its creation.
    fn defer(&mut self, c: Cmd) {
        match c {
            Cmd::Size(x, y) if x > 0 && y > 0 => {
                self.init_w = x as u32;
                self.init_h = y as u32;
            }
            Cmd::Fullscreen(on) => self.fullscreen = on,
            Cmd::Resizable(on) => self.resizable = on,
            Cmd::Position(x, y) => {
                // (_SCREENX/_SCREENY read it back before the window exists)
                POS_X.store(x, Ordering::SeqCst);
                POS_Y.store(y, Ordering::SeqCst);
                self.pending.retain(|p| !matches!(p, Cmd::Position(..)));
                self.pending.push(c);
            }
            // (the pointer cannot be moved over a window that does not exist)
            Cmd::Warp(..) | Cmd::Size(..) => {}
            c => {
                // only the last of each kind matters
                let same = std::mem::discriminant(&c);
                self.pending.retain(|p| std::mem::discriminant(p) != same);
                self.pending.push(c);
            }
        }
    }

    fn run_cmds(&mut self, el: &ActiveEventLoop) {
        // cleared before reading the commands and the frame: anything handed over
        // after this point sends a new wake-up, so none is lost
        WAKE_PENDING.store(false, Ordering::Release);
        let cmds: Vec<Cmd> = std::mem::take(&mut *lock(&CMDS));
        for c in cmds {
            match c {
                Cmd::Title(t) => {
                    if let Some(w) = &self.win {
                        w.window.set_title(&t);
                    }
                    self.title = t;
                }
                Cmd::Visible(v) => {
                    self.hidden = !v;
                    if v && self.win.is_none() {
                        self.create(el);
                    }
                    if let Some(w) = &self.win {
                        w.window.set_visible(v);
                    }
                }
                c if self.win.is_none() => self.defer(c),
                c => self.apply(c),
            }
        }
        #[cfg(feature = "gpu")]
        {
            self.win = self.win.take().and_then(Win::want_gpu);
        }
        // new frame?
        if let Some(w) = &self.win
            && lock(&FRAME).serial != SHOWN.load(Ordering::SeqCst) {
                w.window.request_redraw();
            }
    }

    /// Carries out a window command (not Title or Visible) on the window.
    fn apply(&mut self, c: Cmd) {
        let Some(w) = &self.win else { return };
        let window = &w.window;
        match c {
            Cmd::Size(x, y) if x > 0 && y > 0 => {
                if let Some(s) =
                    window.request_inner_size(PhysicalSize::new(x as u32, y as u32))
                {
                    self.on_resize(s.width, s.height);
                }
            }
            Cmd::Fullscreen(on) => {
                self.fullscreen = on;
                window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
            }
            Cmd::Resizable(on) => {
                self.resizable = on;
                window.set_resizable(on);
            }
            Cmd::Position(x, y) => {
                window.set_outer_position(PhysicalPosition::new(x, y));
                POS_X.store(x, Ordering::SeqCst);
                POS_Y.store(y, Ordering::SeqCst);
            }
            Cmd::Minimize => {
                window.set_minimized(true);
                MINIMIZED.store(true, Ordering::SeqCst);
            }
            Cmd::Cursor(style) => {
                if style == cursor::HIDDEN {
                    window.set_cursor_visible(false);
                } else {
                    window.set_cursor_visible(true);
                    window.set_cursor(cursor_icon(style));
                }
            }
            Cmd::Warp(x, y) => {
                let _ = window.set_cursor_position(PhysicalPosition::new(x, y));
            }
            Cmd::Icon(px, iw, ih) => {
                let rgba: Vec<u8> = px
                    .iter()
                    .flat_map(|p| {
                        let [b, g, r, a] = p.to_le_bytes();
                        [r, g, b, a]
                    })
                    .collect();
                if let Ok(icon) = Icon::from_rgba(rgba, iw, ih) {
                    window.set_window_icon(Some(icon));
                }
            }
            _ => {}
        }
    }

    fn on_resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return; // minimised
        }
        // (before the callback: it decides whether the window snaps back to the page's size)
        if let Some(win) = &self.win {
            MAXIMIZED.store(win.window.is_maximized(), Ordering::SeqCst);
        }
        let changed = (WIN_W.swap(w as i32, Ordering::SeqCst) != w as i32)
            | (WIN_H.swap(h as i32, Ordering::SeqCst) != h as i32);
        if changed
            && let Some(f) = cb().resize {
                f(w as i32, h as i32);
            }
        if let Some(win) = &mut self.win {
            SHOWN.store(u64::MAX, Ordering::SeqCst);
            win.window.request_redraw();
        }
    }

    fn redraw(&mut self) {
        let resizable = self.resizable;
        let Some(win) = &mut self.win else { return };
        if crate::gl::presenting() {
            // SUB _GL: the program thread draws and swaps through OpenGL (crate::gl)
            return;
        }
        let size = win.window.inner_size();
        let (Some(nw), Some(nh)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        // one arm without the `gpu` feature, two with it
        #[allow(clippy::infallible_destructuring_match)]
        let surface = match &mut win.presenter {
            Presenter::Soft(s) => s,
            #[cfg(feature = "gpu")]
            Presenter::Gpu(p) => {
                // the program thread waits for FRAME to hand over its next
                // picture: it is held for the upload only, not while the
                // surface gives a frame or presents it
                // a lost device gives no frame at all, so the failure check below
                // must run whether or not there was one
                if let Some(target) = p.acquire(nw.get(), nh.get()) {
                    {
                        let frame = lock(&FRAME);
                        let l = raster::layout(
                            frame.w as i32,
                            frame.h as i32,
                            size.width as i32,
                            size.height as i32,
                            shown_full_screen(frame.full_screen, resizable),
                            frame.fullscreen_smooth,
                            frame.resize_auto,
                        );
                        SHOWN.store(frame.serial, Ordering::SeqCst);
                        let list = frame.list.clone();
                        if let Some(list) = list {
                            drop(frame);
                            p.draw_list(&target, &list, &l);
                        } else {
                            p.draw(&target, &frame.px, frame.w, frame.h, &l);
                        }
                    }
                    p.present(target);
                }
                // a device error (driver reset, out of memory, GPU removed): the
                // window goes on with softbuffer
                if p.failed() {
                    eprintln!("qb-runtime: GPU presenter failed; using the software presenter");
                    if let Some(s) = soft_presenter(&win.window) {
                        win.presenter = s;
                        SHOWN.store(u64::MAX, Ordering::SeqCst);
                        win.window.request_redraw();
                    }
                }
                return;
            }
        };
        if surface.resize(nw, nh).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        // The picture is taken out of FRAME for the scaling, which takes milliseconds
        // on a large window: the program thread hands over its next frame meanwhile
        // instead of waiting for the lock.
        let (px, fw, fh, serial, l) = {
            let mut frame = lock(&FRAME);
            // handed over while there still was a GPU
            if let Some(list) = frame.list.take() {
                frame.px = list.pixels();
            }
            let l = raster::layout(
                frame.w as i32,
                frame.h as i32,
                size.width as i32,
                size.height as i32,
                shown_full_screen(frame.full_screen, resizable),
                frame.fullscreen_smooth,
                frame.resize_auto,
            );
            (std::mem::take(&mut frame.px), frame.w, frame.h, frame.serial, l)
        };
        #[cfg(feature = "gpu")]
        let start = std::time::Instant::now();
        raster::scale_to_window(
            &mut Target {
                px: &mut buffer,
                w: size.width as usize,
                h: size.height as usize,
            },
            Source { px: &px, w: fw, h: fh },
            &l,
        );
        #[cfg(feature = "gpu")]
        {
            // (a picture of the window's size is only copied, which the GPU would not save)
            let slow = (fw as u32, fh as u32) != (size.width, size.height) && start.elapsed() > SLOW_SCALE;
            win.slow_frames = if slow { win.slow_frames + 1 } else { 0 };
        }
        {
            // back, unless a newer frame came while it was scaled (that one is drawn next)
            let mut frame = lock(&FRAME);
            if frame.serial == serial && frame.px.is_empty() {
                frame.px = px;
            }
        }
        SHOWN.store(serial, Ordering::SeqCst);
        let _ = buffer.present();
    }
}

fn cursor_icon(style: i32) -> CursorIcon {
    match style {
        cursor::LINK => CursorIcon::Pointer,
        cursor::TEXT => CursorIcon::Text,
        cursor::CROSSHAIR => CursorIcon::Crosshair,
        cursor::VERTICAL => CursorIcon::NsResize,
        cursor::HORIZONTAL => CursorIcon::EwResize,
        cursor::TOPLEFT_BOTTOMRIGHT => CursorIcon::NwseResize,
        cursor::TOPRIGHT_BOTTOMLEFT => CursorIcon::NeswResize,
        cursor::WAIT => CursorIcon::Wait,
        cursor::HELP => CursorIcon::Help,
        cursor::MOVE => CursorIcon::Move,
        _ => CursorIcon::Default,
    }
}

/// `_WINDOWHANDLE`: the system's handle of the program window, as other libraries
/// take it: the `HWND` on Windows, the `NSView` on macOS, the X window id under X11,
/// the `wl_surface` under Wayland.
fn native_handle(w: &Window) -> *mut c_void {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as *mut c_void,
        Ok(RawWindowHandle::AppKit(h)) => h.ns_view.as_ptr(),
        Ok(RawWindowHandle::Xlib(h)) => h.window as usize as *mut c_void,
        Ok(RawWindowHandle::Xcb(h)) => h.window.get() as usize as *mut c_void,
        Ok(RawWindowHandle::Wayland(h)) => h.surface.as_ptr(),
        _ => std::ptr::null_mut(),
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(m) = el
            .primary_monitor()
            .or_else(|| el.available_monitors().next())
        {
            let s = m.size();
            DESK_W.store(s.width as i32, Ordering::SeqCst);
            DESK_H.store(s.height as i32, Ordering::SeqCst);
        }
        if !self.start_hidden {
            self.create(el);
        }
        self.run_cmds(el);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) {
        self.run_cmds(el);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.run_cmds(el);
        if let Some(w) = &self.win {
            MINIMIZED.store(w.window.is_minimized().unwrap_or(false), Ordering::SeqCst);
        }
        el.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(16),
        ));
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event
            && self.focused
                && let Some(f) = cb().mouse_relative {
                    f(delta.0 as i32, delta.1 as i32);
                }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Some(f) = cb().close {
                    f();
                }
            }
            WindowEvent::Resized(s) => self.on_resize(s.width, s.height),
            WindowEvent::Moved(p) => {
                POS_X.store(p.x, Ordering::SeqCst);
                POS_Y.store(p.y, Ordering::SeqCst);
            }
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Focused(f) => {
                self.focused = f;
                if let Some(cbf) = cb().focus {
                    cbf(f as i32);
                }
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let pressed = event.state == ElementState::Pressed;
                if is_synthetic && pressed {
                    return;
                }
                if let Some(key) = to_key(&event) {
                    let input = KeyInput {
                        pressed,
                        repeat: event.repeat,
                        key,
                        shift: self.mods.shift_key(),
                        ctrl: self.mods.control_key(),
                        alt: self.mods.alt_key(),
                    };
                    deliver(&keymap::translate(&input));
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as i32, position.y as i32);
                if let Some(f) = cb().mouse_move {
                    f(self.cursor.0, self.cursor.1);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                    _ => return,
                };
                if let Some(f) = cb().mouse_button {
                    f(
                        b,
                        (state == ElementState::Pressed) as i32,
                        self.cursor.0,
                        self.cursor.1,
                    );
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // freeglut counted WHEEL_DELTA (120) units per notch
                self.wheel_accum += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64 * 120.0,
                    MouseScrollDelta::PixelDelta(p) => p.y,
                };
                while self.wheel_accum.abs() >= 120.0 {
                    let dir = if self.wheel_accum > 0.0 { 1 } else { -1 };
                    if let Some(f) = cb().mouse_wheel {
                        f(dir, self.cursor.0, self.cursor.1);
                    }
                    self.wheel_accum -= 120.0 * dir as f64;
                }
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(f) = cb().file_drop {
                    f(path.to_string_lossy().as_bytes());
                }
            }
            _ => {}
        }
        let _ = el;
    }
}

// ---- input script ------------------------------------------------------------

static SCRIPT_STARTED: AtomicBool = AtomicBool::new(false);

fn start_script() {
    let Ok(path) = std::env::var("QBNEX_INPUT_SCRIPT") else {
        return;
    };
    if path.is_empty() || SCRIPT_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let cmds = match std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| script::parse(&t))
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("qb-runtime: QBNEX_INPUT_SCRIPT {path}: {e}");
            return;
        }
    };
    std::thread::spawn(move || run_script(cmds));
}

fn run_script(cmds: Vec<script::Cmd>) {
    use script::Cmd as S;
    let (mut shift, mut ctrl, mut alt) = (false, false, false);
    let mut pos = (0, 0);
    for c in cmds {
        match c {
            S::Wait(ms) => std::thread::sleep(Duration::from_millis(ms)),
            S::WaitFile(path) => {
                let until = std::time::Instant::now() + Duration::from_secs(30);
                while !std::path::Path::new(&path).exists() && std::time::Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            S::KeyDown(k) | S::KeyUp(k) => {
                let pressed = matches!(c, S::KeyDown(_));
                match k {
                    Key::LShift | Key::RShift => shift = pressed,
                    Key::LCtrl | Key::RCtrl => ctrl = pressed,
                    Key::LAlt | Key::RAlt => alt = pressed,
                    _ => {}
                }
                let input = KeyInput {
                    pressed,
                    repeat: false,
                    key: k,
                    shift,
                    ctrl,
                    alt,
                };
                deliver(&keymap::translate(&input));
            }
            S::MouseMove(x, y) => {
                pos = (x, y);
                if let Some(f) = cb().mouse_move {
                    f(x, y);
                }
            }
            S::MouseDown(b) | S::MouseUp(b) => {
                let glut = match b {
                    1 => 0,
                    2 => 2,
                    3 => 1,
                    _ => continue,
                };
                if let Some(f) = cb().mouse_button {
                    f(glut, matches!(c, S::MouseDown(_)) as i32, pos.0, pos.1);
                }
            }
            S::Wheel(n) => {
                if let Some(f) = cb().mouse_wheel {
                    for _ in 0..n.unsigned_abs() {
                        f(if n < 0 { 1 } else { -1 }, pos.0, pos.1);
                    }
                }
            }
            S::Resize(w, h) => {
                if HEADLESS.load(Ordering::SeqCst) {
                    WIN_W.store(w, Ordering::SeqCst);
                    WIN_H.store(h, Ordering::SeqCst);
                    if let Some(f) = cb().resize {
                        f(w, h);
                    }
                } else {
                    push(Cmd::Size(w, h));
                }
            }
            S::Close => {
                if let Some(f) = cb().close {
                    f();
                }
            }
            S::Pad(pad, button, down) => crate::gamepad::script_button(pad, button, down),
            S::Focus(on) => {
                if let Some(f) = cb().focus {
                    f(on as i32);
                }
            }
            S::Drop(path) => {
                if let Some(f) = cb().file_drop {
                    f(path.as_bytes());
                }
            }
            S::Snapshot => {
                let f = lock(&FRAME);
                use std::io::Write;
                let mut out = std::io::stdout().lock();
                let _ = writeln!(
                    out,
                    "[frame {}x{} fnv1a={:08x}]",
                    f.w,
                    f.h,
                    frame_hash(&f.px)
                );
                let _ = out.flush();
            }
            S::Pixel(x, y) => {
                let f = lock(&FRAME);
                let p = (x >= 0 && y >= 0 && (x as usize) < f.w && (y as usize) < f.h)
                    .then(|| f.px.get(y as usize * f.w + x as usize).copied())
                    .flatten();
                use std::io::Write;
                let mut out = std::io::stdout().lock();
                let _ = match p {
                    Some(p) => writeln!(out, "[pixel {x},{y}={p:08X}]"),
                    None => writeln!(out, "[pixel {x},{y}=none]"),
                };
                let _ = out.flush();
            }
        }
    }
}

// ---- the runner's interface ---------------------------------------------------

/// Runs the window system on the calling (main) thread. Never returns in
/// windowed mode unless the event loop cannot start; the program ends with
/// `exit()` from another thread. Returns 1 when it fell back to headless.
pub fn qb_window_run(
    callbacks: &Callbacks,
    width: i32,
    height: i32,
    title: &str,
    resizable: bool,
    start_hidden: bool,
) -> i32 {
    let _ = CALLBACKS.set(*callbacks);
    let title = title.to_string();
    WIN_W.store(width, Ordering::SeqCst);
    WIN_H.store(height, Ordering::SeqCst);
    let event_loop = if headless_requested() {
        None
    } else if let Some(lib) = missing_window_library() {
        eprintln!("QBNex: no window: {lib} is not installed (package libxkbcommon-x11-0 or libxkbcommon-x11); the program runs without one");
        None
    } else {
        EventLoop::new().map_err(|e| NO_EVENT_LOOP.set(e.to_string())).ok()
    };
    let Some(event_loop) = event_loop else {
        return run_headless();
    };
    *lock(&PROXY) = Some(event_loop.create_proxy());
    let mut app = App {
        win: None,
        title,
        init_w: width.max(1) as u32,
        init_h: height.max(1) as u32,
        resizable,
        start_hidden,
        hidden: start_hidden,
        mods: ModifiersState::empty(),
        cursor: (0, 0),
        wheel_accum: 0.0,
        focused: false,
        fullscreen: false,
        pending: Vec::new(),
    };
    let _ = event_loop.run_app(&mut app);
    0
}

/// The keyboard library winit needs on Linux and the BSDs and loads only when
/// the event loop starts: without it winit aborts the program instead of
/// returning an error. Wayland needs libxkbcommon, X11 also libxkbcommon-x11.
pub fn missing_window_library() -> Option<&'static str> {
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    {
        let set = |v: &str| std::env::var_os(v).is_some_and(|s| !s.is_empty());
        if !set("WAYLAND_DISPLAY") && !set("DISPLAY") {
            return None; // no display at all: winit reports that as an error
        }
        if xkbcommon_dl::xkbcommon_option().is_none() {
            return Some("libxkbcommon.so.0");
        }
        if !set("WAYLAND_DISPLAY") && xkbcommon_dl::x11::xkbcommon_x11_option().is_none() {
            return Some("libxkbcommon-x11.so.0");
        }
    }
    None
}

/// Why no window can be made in this process, once that is known.
#[cfg(not(target_os = "macos"))]
pub(crate) fn no_event_loop() -> Option<&'static str> {
    NO_EVENT_LOOP.get().map(String::as_str)
}

fn run_headless() -> i32 {
    HEADLESS.store(true, Ordering::SeqCst);
    DESK_W.store(1920, Ordering::SeqCst);
    DESK_H.store(1080, Ordering::SeqCst);
    EXISTS.store(true, Ordering::SeqCst);
    if let Some(f) = cb().created {
        f(std::ptr::null_mut());
    }
    start_script();
    loop {
        // commands have no effect without a window, except sizes (taken out first:
        // a resize callback may queue a command itself)
        let cmds = std::mem::take(&mut *lock(&CMDS));
        for c in cmds {
            match c {
                Cmd::Size(w, h) if w > 0 && h > 0 => {
                    let changed = (WIN_W.swap(w, Ordering::SeqCst) != w)
                        | (WIN_H.swap(h, Ordering::SeqCst) != h);
                    if changed
                        && let Some(f) = cb().resize {
                            f(w, h);
                        }
                }
                Cmd::Position(x, y) => {
                    POS_X.store(x, Ordering::SeqCst);
                    POS_Y.store(y, Ordering::SeqCst);
                }
                Cmd::Minimize => MINIMIZED.store(true, Ordering::SeqCst),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}

/// 1 when running without a window (`QBNEX_HEADLESS` or no display).
pub fn qb_window_headless() -> i32 {
    (HEADLESS.load(Ordering::SeqCst) || headless_requested()) as i32
}

/// 1 once the window (or the headless stand-in) exists.
pub fn qb_window_exists() -> i32 {
    EXISTS.load(Ordering::SeqCst) as i32
}

/// Hands a composed frame (`0xAARRGGBB`, `w*h`) to the window. The data is copied.
pub fn qb_window_present(px: &[u32], w: i32, h: i32, full_screen: i32, fullscreen_smooth: i32, resize_auto: i32) {
    if w <= 0 || h <= 0 || px.len() < w as usize * h as usize {
        return;
    }
    let n = w as usize * h as usize;
    let resized;
    {
        let mut f = lock(&FRAME);
        // the picture the window has already: nothing to copy, scale or present
        if f.list.is_none()
            && (f.w, f.h) == (w as usize, h as usize)
            && (f.full_screen, f.fullscreen_smooth, f.resize_auto) == (full_screen, fullscreen_smooth != 0, resize_auto)
            && f.px[..] == px[..n]
        {
            let shown = SHOWN.load(Ordering::SeqCst) == f.serial;
            drop(f);
            if !shown && !HEADLESS.load(Ordering::SeqCst) {
                wake();
            }
            return;
        }
        resized = (f.w, f.h) != (w as usize, h as usize);
        f.px.clear();
        f.px.extend_from_slice(&px[..n]);
        f.list = None;
        f.w = w as usize;
        f.h = h as usize;
        f.full_screen = full_screen;
        f.fullscreen_smooth = fullscreen_smooth != 0;
        f.resize_auto = resize_auto;
        f.serial = f.serial.wrapping_add(1);
    }
    if HEADLESS.load(Ordering::SeqCst) {
        // the headless "window" takes the size of a frame of a new size (a size
        // set by a script's `resize` stays until then, as a user's would)
        if resized {
            let (ow, oh) = (
                WIN_W.swap(w, Ordering::SeqCst),
                WIN_H.swap(h, Ordering::SeqCst),
            );
            if (ow, oh) != (w, h)
                && let Some(f) = cb().resize {
                    f(w, h);
                }
        }
    } else {
        wake();
    }
}

/// Hands the list of a hardware image to the window, whose GPU draws it. Nothing is
/// done when it is what the window shows already.
pub fn qb_window_present_list(list: Arc<List>, full_screen: i32, fullscreen_smooth: i32, resize_auto: i32) {
    {
        let mut f = lock(&FRAME);
        let smooth = fullscreen_smooth != 0;
        if (f.full_screen, f.fullscreen_smooth, f.resize_auto) == (full_screen, smooth, resize_auto)
            && f.list.as_ref().is_some_and(|l| Arc::ptr_eq(l, &list) || *l == list)
        {
            let shown = SHOWN.load(Ordering::SeqCst) == f.serial;
            drop(f);
            if !shown {
                wake();
            }
            return;
        }
        (f.w, f.h) = (list.w as usize, list.h as usize);
        f.list = Some(list);
        f.full_screen = full_screen;
        f.fullscreen_smooth = smooth;
        f.resize_auto = resize_auto;
        f.serial = f.serial.wrapping_add(1);
    }
    wake();
}

/// Sets the title (bytes are taken as UTF-8, invalid text byte by byte as Latin-1).
pub fn qb_window_set_title(title: &[u8]) {
    let t = match std::str::from_utf8(title) {
        Ok(s) => s.to_string(),
        Err(_) => title.iter().map(|&b| b as char).collect(),
    };
    push(Cmd::Title(t));
}

pub fn qb_window_set_size(w: i32, h: i32) {
    push(Cmd::Size(w, h));
}

pub fn qb_window_set_fullscreen(on: i32) {
    push(Cmd::Fullscreen(on != 0));
}

/// Lets the user resize the window (`_RESIZE ON`) or not.
pub fn qb_window_set_resizable(on: i32) {
    push(Cmd::Resizable(on != 0));
}

pub fn qb_window_set_position(x: i32, y: i32) {
    push(Cmd::Position(x, y));
}

pub fn qb_window_show(visible: i32) {
    push(Cmd::Visible(visible != 0));
}

pub fn qb_window_minimize() {
    push(Cmd::Minimize);
}

pub fn qb_window_minimized() -> i32 {
    MINIMIZED.load(Ordering::SeqCst) as i32
}

/// 1 while the window is maximized.
pub fn qb_window_maximized() -> i32 {
    MAXIMIZED.load(Ordering::SeqCst) as i32
}

/// The full screen mode a frame is laid out with (see `raster::layout`): a
/// maximized window the program may not resize shows its page scaled with
/// square pixels, as a full screen would, instead of at its own size in a corner.
pub fn shown_full_screen(full_screen: i32, resizable: bool) -> i32 {
    if full_screen == 0 && !resizable && MAXIMIZED.load(Ordering::SeqCst) {
        2
    } else {
        full_screen
    }
}

pub fn qb_window_set_cursor(style: i32) {
    push(Cmd::Cursor(style));
}

pub fn qb_window_warp_mouse(x: i32, y: i32) {
    push(Cmd::Warp(x, y));
}

/// Sets the window icon from `w*h` pixels (`0xAARRGGBB`).
pub fn qb_window_set_icon(px: &[u32], w: i32, h: i32) {
    if w <= 0 || h <= 0 || px.len() < w as usize * h as usize {
        return;
    }
    push(Cmd::Icon(px[..w as usize * h as usize].to_vec(), w as u32, h as u32));
}

/// Client size of the window.
pub fn qb_window_size() -> (i32, i32) {
    (WIN_W.load(Ordering::SeqCst), WIN_H.load(Ordering::SeqCst))
}

/// Position of the window on the desktop.
pub fn qb_window_position() -> (i32, i32) {
    (POS_X.load(Ordering::SeqCst), POS_Y.load(Ordering::SeqCst))
}

/// Desktop size; waits up to 2 s for the event loop to report it.
pub fn qb_desktop_size() -> (i32, i32) {
    let start = Instant::now();
    while DESK_W.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(5));
    }
    (DESK_W.load(Ordering::SeqCst), DESK_H.load(Ordering::SeqCst))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_hash_is_fnv1a() {
        assert_eq!(frame_hash(&[]), 0x811C_9DC5);
        assert_ne!(frame_hash(&[1]), frame_hash(&[2]));
    }

    #[test]
    fn named_keys_map() {
        assert_eq!(named(&NamedKey::F11), Some(Key::F(11)));
        assert_eq!(named(&NamedKey::Space), Some(Key::Char(' ')));
        assert_eq!(named(&NamedKey::CapsLock), Some(Key::Other(0x14)));
        assert_eq!(named(&NamedKey::MediaPlay), None);
    }
}
