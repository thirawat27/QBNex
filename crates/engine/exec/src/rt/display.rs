//! Screen pages, image handles and the graphics/console statements of the
//! v1 interpreter: the screen state (`qbg_screen`, `validatepage`,
//! `func__newimage`, `sub__dest`, the one-line graphics builtins, the capture
//! at END); the surfaces, drawing, text console and capture are qb-runtime
//! (`gfx`, `console`).

use qb_runtime::error::code;
use super::builtins::Host as VmIface;
use super::{Stop, R, V};
use qb_runtime::console::{self, Host};
use qb_runtime::gfx::{self, ImgStruct, IMG_FREEPAL, IMG_SCREEN};
use qb_runtime::gfx::registry as reg;
use std::sync::atomic::{AtomicBool, Ordering};

/// Byte offsets of the video memory mirrors in conventional memory.
const CMEM_A000: usize = 655_360;
const CMEM_B800: usize = 753_664;

/// `_BLINK`: attribute bit 7 of a text cell makes the character blink (on, the
/// default) or selects one of the eight bright background colours (off).
pub(crate) static BLINK: AtomicBool = AtomicBool::new(true);

pub(crate) struct Display {
    pub page: Vec<i32>,
    pub write_index: u32,
    pub read_index: u32,
    pub display_index: u32,
    pub console_image: i32,
    pub autodisplay: i32,
    pub width8050switch: bool,
    pub sub_screen_width: i32,
    pub sub_screen_height: i32,
    pub sub_screen_font: i32,
    pub sub_screen_keep_page0: bool,
    pub last_active_page: i32,
    /// font tables (`font`, `fontwidth`, `fontheight`, `fontflags`):
    /// 8/9/14/15/16/17 are builtin, 32.. are `_LOADFONT` handles (`font` = qb_runtime::font handle)
    pub font: Vec<i32>,
    pub fontwidth: Vec<i32>,
    pub fontheight: Vec<i32>,
    pub fontflags: Vec<i32>,
    /// error raised through the console Host
    pub pending: i32,
    pub started: bool,
    /// `$SCREENHIDE`
    pub screen_hide: bool,
    /// `_TITLE` (window_title)
    pub title: Vec<u8>,
    /// GUI program with a window (rt/window.rs): `_DISPLAY` and `_TITLE` reach it
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub window: bool,
    /// `SUB _GL` draws the frames of the window (rt/window.rs)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub gl: bool,
    /// with `SUB _GL`: the screen as the last `_DISPLAY` left it, which its frames have
    /// behind them while `_AUTODISPLAY` is off
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub shown: Option<(Vec<u32>, usize, usize)>,
    /// depth buffer of each image the 3D form of `_MAPTRIANGLE` drew on (image
    /// index -> (width, height, depths)), and its `_DEPTHBUFFER` mode
    pub depth: std::collections::HashMap<u32, (u16, u16, Vec<f32>)>,
    pub depth_mode: std::collections::HashMap<u32, i32>,
}

impl Default for Display {
    fn default() -> Self {
        let mut d = Display {
            page: vec![0],
            write_index: 0,
            read_index: 0,
            display_index: 0,
            console_image: -1,
            autodisplay: 1,
            width8050switch: true,
            sub_screen_width: -1,
            sub_screen_height: -1,
            sub_screen_font: -1,
            sub_screen_keep_page0: false,
            last_active_page: 0,
            font: vec![0; 49],
            fontwidth: vec![0; 49],
            fontheight: vec![0; 49],
            fontflags: vec![0; 49],
            pending: 0,
            started: false,
            title: Vec::new(),
            screen_hide: false,
            window: false,
            gl: false,
            shown: None,
            depth: std::collections::HashMap::new(),
            depth_mode: std::collections::HashMap::new(),
        };
        d.fontwidth[8] = 8;
        d.fontwidth[14] = 8;
        d.fontwidth[16] = 8;
        d.fontheight[8] = 8;
        d.fontheight[14] = 14;
        d.fontheight[16] = 16;
        // double-width variants (40-column SCREEN 0)
        for f in [8, 14, 16] {
            d.fontwidth[f + 1] = 16;
            d.fontheight[f + 1] = d.fontheight[f];
        }
        // builtin fonts are monospace
        for f in [8, 9, 14, 15, 16, 17] {
            d.fontflags[f] = 16;
        }
        d
    }
}

#[inline]
fn im(i: u32) -> *mut ImgStruct {
    // SAFETY: indexes come from the registry; `img` is its base.
    unsafe { reg::img.add(i as usize) }
}

fn nextimg() -> i32 {
    // SAFETY: registry global, program thread only.
    unsafe { reg::nextimg }
}

/// Highest video page number: page numbers index a table.
const MAX_PAGE: i32 = 65535;

impl Display {
    fn err(&mut self, n: i32) {
        if self.pending == 0 {
            self.pending = n;
        }
    }
    fn wp(&self) -> *mut ImgStruct {
        im(self.write_index)
    }
    fn rp(&self) -> *mut ImgStruct {
        im(self.read_index)
    }
    fn dp(&self) -> *mut ImgStruct {
        im(self.display_index)
    }
    /// The page the screen shows (`_DISPLAY`).
    pub(crate) fn display_page(&self) -> *mut ImgStruct {
        self.dp()
    }
    fn select_all(&mut self, i: u32) {
        self.write_index = i;
        self.read_index = i;
        self.display_index = i;
    }
    fn ensure_pages(&mut self, n: usize) {
        if self.page.len() < n {
            self.page.resize(n, 0);
        }
    }

    fn imgnew(&mut self, x: i32, y: i32, bpp: i32) -> i32 {
        let mut e = 0;
        // SAFETY: registry call.
        let i = unsafe { reg::qb_imgnew(x, y, bpp, &mut e) };
        if e != 0 {
            self.err(e);
        }
        if i != 0 {
            self.text_cells(i);
        }
        i
    }
    fn imgframe(&mut self, o: *mut u8, x: i32, y: i32, bpp: i32) -> i32 {
        let mut e = 0;
        // SAFETY: `o` addresses VM conventional memory large enough for the frame.
        let i = unsafe { reg::qb_imgframe(o, x, y, bpp, &mut e) };
        if e != 0 {
            self.err(e);
        }
        if i != 0 {
            self.text_cells(i);
        }
        i
    }
    fn text_cells(&mut self, i: i32) {
        let p = im(i as u32);
        // SAFETY: valid surface.
        unsafe {
            if (*p).text != 0 {
                console::cells::init(i, usize::from((*p).width) * usize::from((*p).height));
            } else {
                console::cells::release(i);
            }
        }
    }
    fn freeimg(&mut self, i: u32) {
        // SAFETY: registry call on a valid index.
        unsafe {
            if i as i32 >= reg::nimg || (*im(i)).valid == 0 {
                return;
            }
        }
        // (qb_img_free ends the image's _MEMIMAGE lock with its pixels)
        console::cells::release(i as i32);
        for p in self.page.iter_mut() {
            if *p == i as i32 {
                *p = 0;
            }
        }
        reg::qb_img_free(i);
    }
    fn selectfont(&self, f: i32, p: *mut ImgStruct) {
        // SAFETY: valid surface.
        unsafe {
            (*p).font = f as u32;
            (*p).cursor_x = 1;
            (*p).cursor_y = 1;
            (*p).top_row = 1;
            let fh = self.fontheight[f as usize].max(1);
            (*p).bottom_row = if (*p).compatible_mode != 0 { ((*p).height as i32 / fh) as i16 } else { (*p).height as i16 };
            (*p).bottom_row -= 1;
            if (*p).bottom_row <= 0 {
                (*p).bottom_row = 1;
            }
        }
    }

    pub(crate) fn validatepage(&mut self, n: i32) {
        if !(0..=MAX_PAGE).contains(&n) {
            return;
        }
        let n = n as usize;
        self.ensure_pages(n + 1);
        if self.page[n] == 0 {
            let i = self.page[0] as u32;
            let p0 = im(i);
            // SAFETY: page 0 is a valid surface.
            let (w, h, m, pal, font) = unsafe { ((*p0).width, (*p0).height, (*p0).compatible_mode, (*p0).pal, (*p0).font) };
            let i2 = self.imgnew(i32::from(w), i32::from(h), i32::from(m));
            let p2 = im(i2 as u32);
            // SAFETY: fresh surface.
            unsafe {
                if (*p2).bytes_per_pixel != 4 {
                    reg::qb_img_release_palette(i2);
                    (*p2).flags ^= IMG_FREEPAL;
                    reg::qb_img_set_external_palette(i2, pal);
                }
                (*p2).flags |= IMG_SCREEN;
            }
            self.selectfont(font as i32, p2);
            self.page[n] = i2;
        }
    }

    /// `resolve_page_or_image_index`
    pub(crate) fn resolve(&mut self, handle: i32) -> Option<u32> {
        if handle > MAX_PAGE {
            // a page number, not a size to allocate a table for
            self.err(code::INVALID_HANDLE);
            return None;
        }
        if handle >= 0 {
            self.validatepage(handle);
            return Some(self.page[handle as usize] as u32);
        }
        // i32::MIN has no negation: it is no handle
        let h = handle.checked_neg().unwrap_or(i32::MAX);
        // SAFETY: registry read.
        if h >= nextimg() || unsafe { (*im(h as u32)).valid } == 0 {
            self.err(code::INVALID_HANDLE);
            return None;
        }
        Some(h as u32)
    }

    /// Program start: SCREEN 0, the console image and the two icon images.
    pub(crate) fn start(&mut self, cmem: *mut u8, console_on: bool, console_only: bool) {
        if self.started {
            return;
        }
        self.started = true;
        reg::qb_img_init();
        // index 0 means "no image" (imgframe/imgnew return 0 on failure), so a
        // fresh registry hands it out once before the first page
        if nextimg() == 0 {
            let mut e = 0;
            // SAFETY: registry call; the slot stays reserved and invalid.
            unsafe {
                reg::qb_img_new(&mut e);
                (*im(0)).valid = 0;
            }
        }
        self.screen(cmem, 0, 0, 0, 0, 0, 1);
        self.width8050switch = true;
        if console_on {
            self.console_image = self.newimage(80, 25, 0, 0);
            let i = -self.console_image;
            // SAFETY: fresh surface.
            unsafe { (*im(i as u32)).console = 1 };
        }
        // icon images (16x16 and 32x32) come first, so program image handles keep their usual numbers
        self.newimage(16, 16, 32, 1);
        self.newimage(32, 32, 32, 1);
        if console_only && self.console_image < 0
            && let Some(x) = self.resolve(self.console_image) {
                self.write_index = x;
            }
    }

    /// Most columns or rows of a text page: the cursor is an `i16` and goes one past the
    /// last column and row, so on a larger page it would turn negative and PRINT would
    /// write in front of the page.
    const TEXT_SIDE_MAX: i32 = i16::MAX as i32 - 1;

    pub(crate) fn newimage(&mut self, x: i32, y: i32, mut bpp: i32, passed: i32) -> i32 {
        if x <= 0 || y <= 0 {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return 0;
        }
        let w = self.wp();
        if passed == 0 {
            // SAFETY: write page is valid.
            bpp = i32::from(unsafe { (*w).compatible_mode });
        } else if !((0..=2).contains(&bpp) || (7..=13).contains(&bpp) || bpp == 256 || bpp == 32 || bpp == 33) {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return 0;
        }
        if bpp == 0 && x.max(y) > Self::TEXT_SIDE_MAX {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return 0;
        }
        // 33: a 32-bit image that the GPU draws
        let i = self.imgnew(x, y, if bpp == 33 { 32 } else { bpp });
        if i == 0 {
            return -1;
        }
        if bpp == 33 {
            // SAFETY: the image just made.
            unsafe { gfx::canvas::mark(i as u32) };
        }
        if passed == 0 {
            let w = self.wp();
            let n = im(i as u32);
            // SAFETY: both surfaces valid.
            unsafe {
                if !(*w).pal.is_null() && !(*n).pal.is_null() {
                    core::ptr::copy_nonoverlapping((*w).pal, (*n).pal, 256);
                }
                let f = (*w).font as i32;
                self.font(f, -i, 1);
                (*n).color = (*w).color;
                (*n).background_color = (*w).background_color;
                (*n).transparent_color = (*w).transparent_color;
                (*n).alpha_disabled = (*w).alpha_disabled;
                (*n).print_mode = (*w).print_mode;
            }
        }
        -i
    }

    pub(crate) fn font(&mut self, f: i32, i: i32, passed: i32) {
        let idx = if passed & 1 != 0 {
            match self.resolve(i) {
                Some(x) => x,
                None => return,
            }
        } else {
            self.write_index
        };
        let ok = matches!(f, 8 | 9 | 14 | 15 | 16 | 17) || (f >= 32 && self.font.get(f as usize).is_some_and(|&h| h != 0));
        if !ok {
            self.err(code::INVALID_HANDLE);
            return;
        }
        let p = im(idx);
        // SAFETY: valid surface.
        unsafe {
            if (*p).text != 0 && self.fontflags[f as usize] & 16 == 0 {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            if (*p).text != 0 && (*p).flags & IMG_SCREEN != 0 {
                for &pg in &self.page {
                    if pg != 0 {
                        (*im(pg as u32)).font = f as u32;
                    }
                }
                return;
            }
        }
        self.selectfont(f, p);
    }

    /// `func__loadfont(file$, size, requirements$, passed)`
    pub(crate) fn loadfont(&mut self, file: &[u8], size: i32, req: &[u8], passed: i32) -> i32 {
        if size < 1 {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return 0;
        }
        if size > 2048 || file.is_empty() {
            return -1;
        }
        // as OPEN reads a name ("fonts\my.ttf" on Linux and macOS too)
        let path = qb_runtime::gfs::user_path(file);
        let content = match qb_runtime::hostfs::read(&path) {
            Ok(c) => c,
            Err(_) => {
                #[cfg(windows)]
                {
                    // the system's font folder, wherever Windows is installed (not always C:)
                    let windir = std::env::var_os("WINDIR").map_or_else(|| std::path::PathBuf::from("C:\\Windows"), std::path::PathBuf::from);
                    match std::fs::read(windir.join("Fonts").join(&path)) {
                        Ok(c) => c,
                        Err(_) => return -1,
                    }
                }
                #[cfg(not(windows))]
                return -1;
            }
        };
        let mut r = [0u8; 6];
        if passed != 0 && !req.is_empty() {
            let up = String::from_utf8_lossy(req).to_uppercase();
            for part in up.split(',') {
                let k = match part.trim() {
                    "BOLD" => 0,
                    "ITALIC" => 1,
                    "UNDERLINE" => 2,
                    "DONTBLEND" => 3,
                    "MONOSPACE" => 4,
                    "UNICODE" => 5,
                    _ => {
                        self.err(code::ILLEGAL_FUNCTION_CALL);
                        return 0;
                    }
                };
                r[k] = r[k].saturating_add(1);
            }
            if r.iter().any(|&c| c > 1) {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return 0;
            }
        }
        let options = r.iter().enumerate().map(|(k, &c)| i32::from(c) << k).sum::<i32>();
        let i = match (32..self.font.len()).find(|&k| self.font[k] == 0) {
            Some(k) => k,
            None => {
                for t in [&mut self.font, &mut self.fontwidth, &mut self.fontheight, &mut self.fontflags] {
                    t.push(0);
                }
                self.font.len() - 1
            }
        };
        let h = qb_runtime::font::load(&content, size, -1, options);
        if h == 0 {
            return -1;
        }
        self.font[i] = h;
        self.fontheight[i] = size;
        self.fontwidth[i] = qb_runtime::font::width(h);
        self.fontflags[i] = options;
        i as i32
    }

    /// `func__loadimage(file$, mode, passed)`: 32, 256 or 257 (no
    /// palette remap); 33 (hardware) loads a software 32bpp image here
    pub(crate) fn loadimage(&mut self, file: &[u8], mut bpp: i32, passed: i32) -> i32 {
        let mut keep_palette = false;
        if bpp == 33 {
            bpp = 32;
        } else if bpp == 257 {
            bpp = 256;
            keep_palette = true;
        }
        if passed != 0 {
            if bpp != 32 && bpp != 256 {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return 0;
            }
        } else {
            // SAFETY: valid write page.
            if unsafe { (*self.wp()).text } != 0 {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return 0;
            }
            bpp = -1;
        }
        if file.is_empty() {
            return -1;
        }
        // as OPEN reads a name ("assets\hero.png" on Linux and macOS too)
        let Ok(content) = qb_runtime::hostfs::read(&qb_runtime::gfs::user_path(file)) else { return -1 };
        let Some(img) = qb_runtime::image::decode(&content) else { return -1 };
        let (w, h) = (img.w as usize, img.h as usize);
        if bpp == 256 {
            // (0: refused with an error)
            let i = self.newimage(w as i32, h as i32, 256, 1);
            if i >= -1 {
                return -1;
            }
            let mut pal = [0u32; 256];
            let Some(mut px8) = qb_runtime::image::quant::to_8bpp(&img.px, w, h, &mut pal) else {
                self.freeimage(i, 1);
                return -1;
            };
            if !keep_palette {
                let default = &qb_runtime::gfx::data::palette_256;
                qb_runtime::image::quant::remap_palette(&mut px8, &pal, default);
                pal = *default;
            }
            // SAFETY: a fresh w x h 8bpp surface with a 256-entry palette.
            unsafe {
                let p = im((-i) as u32);
                core::ptr::copy_nonoverlapping(px8.as_ptr(), (*p).offset, w * h);
                core::ptr::copy_nonoverlapping(pal.as_ptr(), (*p).pal, 256);
            }
            return i;
        }
        let i = self.newimage(w as i32, h as i32, 32, 1);
        if i >= -1 {
            return -1;
        }
        // SAFETY: a fresh w x h 32bpp surface.
        unsafe { core::ptr::copy_nonoverlapping(img.px.as_ptr(), (*im((-i) as u32)).offset, w * h * 4) };
        i
    }

    /// `sub__freefont`
    pub(crate) fn freefont(&mut self, f: i32) {
        if f < 32 || self.font.get(f as usize).is_none_or(|&h| h == 0) {
            self.err(code::INVALID_HANDLE);
            return;
        }
        // SAFETY: registry reads.
        unsafe {
            for k in 1..nextimg() {
                let p = &*im(k as u32);
                if p.valid != 0 && p.font == f as u32 {
                    self.err(code::ILLEGAL_FUNCTION_CALL);
                    return;
                }
            }
        }
        qb_runtime::font::free(self.font[f as usize]);
        self.font[f as usize] = 0;
    }

    /// Glyph bitmap of a custom font (FontRenderTextASCII / UTF32); `mono`: 0/255 pixels.
    fn render(&self, f: u32, ch: u32, mono: bool) -> Option<qb_runtime::font::Rendered> {
        let cp = if self.fontflags[f as usize] & 32 != 0 { ch } else { console::utf8::cp437((ch & 255) as u8) };
        qb_runtime::font::render(self.font[f as usize], &[cp], i32::from(mono))
    }

    /// 8-bit, alpha-disabled 32-bit or DONTBLEND: monochrome rendering
    unsafe fn mono_target(&self, p: *const ImgStruct, f: u32) -> bool {
        // SAFETY: valid surface.
        unsafe { (*p).bytes_per_pixel == 1 || ((*p).bytes_per_pixel == 4 && (*p).alpha_disabled != 0) || self.fontflags[f as usize] & 8 != 0 }
    }

    /// `printchr_custom`: a custom-font glyph at the cursor of the write page.
    unsafe fn printchr_custom(&self, ch: u32) {
        let w = self.wp();
        // SAFETY: valid write page; pixels go through qb_gfx_pset like PSET.
        unsafe {
            let f = (*w).font;
            let fw = self.fontwidth[f as usize];
            let x = if fw != 0 { fw * (i32::from((*w).cursor_x) - 1) } else { i32::from((*w).cursor_x) - 1 };
            let y = (i32::from((*w).cursor_y) - 1) * self.fontheight[f as usize];
            let mono = self.mono_target(w, f);
            let Some(r) = self.render(f, ch, mono) else { return };
            // clipped: an image can be smaller than one character cell
            self.draw_rendered(w, &r, x, y, mono, true);
        }
    }

    /// Draws rendered text of the font of surface `w` with its top left corner at
    /// (`x`, `y`), in the surface's colours and `_PRINTMODE`. `mono`: the bitmap
    /// is 0/255 (see [`Self::mono_target`]); `clip`: pixels outside the surface are
    /// skipped (else the caller keeps the text inside it).
    unsafe fn draw_rendered(&self, w: *const ImgStruct, r: &qb_runtime::font::Rendered, x: i32, y: i32, mono: bool, clip: bool) {
        // SAFETY: valid surface; with `clip` every pixel is range checked.
        unsafe {
            let (color, bg, f) = ((*w).color, (*w).background_color, (*w).font);
            let h = self.fontheight[f as usize].min(r.h);
            let gw = r.w;
            let px = |x2: i32, y2: i32| r.data[(y2 * gw + x2) as usize];
            let pset = |xx: i32, yy: i32, c: u32| if clip { gfx::blend::pset_and_clip(&*w, xx, yy, c) } else { gfx::blend::qb_gfx_pset(w, xx, yy, c) };
            let mode = (*w).print_mode;
            if mono {
                for y2 in 0..h {
                    for x2 in 0..gw {
                        let on = px(x2, y2) != 0;
                        match mode {
                            3 => pset(x + x2, y + y2, if on { color } else { bg }),
                            1 if on => pset(x + x2, y + y2, color),
                            2 if !on => pset(x + x2, y + y2, bg),
                            _ => {}
                        }
                    }
                }
                return;
            }
            let (a, a2) = ((color >> 24) + 1, (bg >> 24) + 1);
            let (z, z2) = (color & 0xFF_FFFF, bg & 0xFF_FFFF);
            match mode {
                3 => {
                    let c1 = [(color >> 24) & 255, (color >> 16) & 255, (color >> 8) & 255, color & 255].map(|v| v as f32);
                    let c2 = [(bg >> 24) & 255, (bg >> 16) & 255, (bg >> 8) & 255, bg & 255].map(|v| v as f32);
                    let (alpha1, r1, g1, b1) = (c1[0], c1[1], c1[2], c1[3]);
                    let (da, dr, dg, db) = (c2[0] - alpha1, c2[1] - r1, c2[2] - g1, c2[3] - b1);
                    let cw = if alpha1 != 0.0 { c2[0] / alpha1 } else { 100000.0 };
                    let q = |v: f32| qb_runtime::round::qb_qbr_f64(f64::from(v)) as i32 as u32;
                    for y2 in 0..h {
                        for x2 in 0..gw {
                            let mut d = (255.0 - f32::from(px(x2, y2))) / 255.0;
                            let alpha3 = alpha1 + da * d;
                            d *= cw;
                            if d > 1.0 {
                                d = 1.0;
                            }
                            let (r3, g3, b3) = (r1 + dr * d, g1 + dg * d, b1 + db * d);
                            pset(x + x2, y + y2, q(b3).wrapping_add(q(g3) << 8).wrapping_add(q(r3) << 16).wrapping_add(q(alpha3) << 24));
                        }
                    }
                }
                1 => {
                    for y2 in 0..h {
                        for x2 in 0..gw {
                            let z3 = u32::from(px(x2, y2));
                            if z3 != 0 {
                                pset(x + x2, y + y2, (((z3 * a) >> 8) << 24) + z);
                            }
                        }
                    }
                }
                2 => {
                    for y2 in 0..h {
                        for x2 in 0..gw {
                            let z3 = u32::from(px(x2, y2));
                            if z3 != 255 {
                                pset(x + x2, y + y2, ((((255 - z3) * a2) >> 8) << 24) + z2);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// `_PRINTSTRING [STEP](x, y), text$[, image]`: text at a pixel position of a
    /// graphics surface (no scrolling, clipped at its edges), at a character cell
    /// of a text page. `passed` bit 0: STEP, bit 1: an image was given.
    pub(crate) fn printstring(&mut self, cmem: *mut u8, x: f32, y: f32, text: &[u8], handle: i32, passed: i32) {
        let old = self.write_index;
        if passed & 2 != 0 {
            match self.resolve(handle) {
                Some(i) => self.write_index = i,
                None => return,
            }
        }
        if !text.is_empty() {
            // SAFETY: the write page is a valid surface.
            unsafe { self.printstring_on_write_page(cmem, x, y, text, passed & 1 != 0) };
        }
        self.write_index = old;
    }

    unsafe fn printstring_on_write_page(&mut self, cmem: *mut u8, x: f32, y: f32, text: &[u8], step: bool) {
        let w = self.wp();
        // SAFETY: valid write page.
        unsafe {
            if (*w).text != 0 {
                // a text page: print at row y, column x and put the cursor back
                let mut h = VmHost { d: self, cmem };
                let (col, row) = (console::text::pos(&mut h), console::text::csrlin(&mut h));
                console::text::locate(&mut h, y as i32, x as i32, 0, 0, 0, 3);
                console::text::print(&mut h, text, false);
                console::text::locate(&mut h, row, col, 0, 0, 0, 3);
                return;
            }
            if step {
                (*w).x += x;
                (*w).y += y;
            } else {
                (*w).x = x;
                (*w).y = y;
            }
            let (x, y) = ((*w).x as i32, (*w).y as i32);
            let f = (*w).font;
            if f >= 32 {
                let mono = self.mono_target(w, f);
                let unicode = self.fontflags[f as usize] & 32 != 0;
                // (a Unicode font: UTF-32, as in `measure_printable`)
                let cps: Vec<u32> = if unicode {
                    text.as_chunks::<4>().0.iter().map(|&c| u32::from_le_bytes(c)).collect()
                } else {
                    text.iter().map(|&c| console::utf8::cp437(c)).collect()
                };
                if let Some(r) = qb_runtime::font::render(self.font[f as usize], &cps, i32::from(mono)) {
                    self.draw_rendered(w, &r, x, y, mono, true);
                }
                return;
            }
            gfx::text::printstring_builtin(&*w, x, y, text);
        }
    }

    /// `func__fontwidth` / `func__fontheight` with an explicit font: builtin 8/14/16 or a loaded one
    fn font_metric(&mut self, f: i32, height: bool) -> i32 {
        let ok = matches!(f, 8 | 14 | 16) || (f >= 32 && self.font.get(f as usize).is_some_and(|&h| h != 0));
        if !ok {
            self.err(code::INVALID_HANDLE);
            return 0;
        }
        if height { self.fontheight[f as usize] } else { self.fontwidth[f as usize] }
    }

    /// `func__printwidth(text$, handle, passed)`: a proportional font is measured by
    /// printing on a 65535-pixel wide temporary image, as QB64 does
    pub(crate) fn printwidth(&mut self, cmem: *mut u8, text: &[u8], handle: i32, passed: i32) -> i32 {
        let idx = if passed != 0 {
            match self.resolve(handle) {
                Some(x) => x,
                None => return 0,
            }
        } else {
            self.write_index
        };
        // SAFETY: valid surfaces throughout.
        unsafe {
            if (*im(idx)).text != 0 {
                return text.len() as i32;
            }
            if text.is_empty() {
                return 0;
            }
            let f = (*im(idx)).font as i32;
            let fw = self.font_metric(f, false);
            if fw != 0 {
                return fw * text.len() as i32;
            }
            let fh = self.font_metric(f, true);
            if let Some(w) = self.measure_printable(f as u32, fh, text) {
                return w;
            }
            let tmp = self.newimage(65535, fh, 32, 1);
            // no image (out of memory): -1 would name the SCREEN 0 page, which the
            // text would then be printed on and freed
            if tmp > -2 {
                return 0;
            }
            let Some(t) = self.resolve(tmp) else { return 0 };
            let (ow, or) = (self.write_index, self.read_index);
            self.write_index = t;
            self.read_index = t;
            self.font(f, 0, 0);
            {
                let mut h = VmHost { d: self, cmem };
                console::text::print(&mut h, text, false);
            }
            let mut xpos = 0;
            for i in (0..65535).rev() {
                if gfx::point::qb_gfx_point_raw(im(t), i, 0) != 0 {
                    xpos = i;
                    break;
                }
            }
            self.freeimage(tmp, 1);
            self.write_index = ow;
            self.read_index = or;
            if xpos == 0 { 0 } else { xpos + 1 }
        }
    }

    /// The width the image method of [`Self::printwidth`] finds for `text` in
    /// the proportional font `f`, from the glyph widths alone, when it is sure
    /// to be the same: no control characters, every glyph
    /// one with rows, and no wrap at the image's 65535 pixels. In such an
    /// image (32-bit, `_FILLBACKGROUND`, opaque black background) every pixel
    /// of a character cell is non-zero, so the method finds the end of the
    /// last cell. None: measure with the image. This spares makefit (every
    /// PRINT item) a 65535-pixel-wide image per call.
    fn measure_printable(&self, f: u32, fh: i32, text: &[u8]) -> Option<i32> {
        let flags = *self.fontflags.get(f as usize)?;
        // a Unicode font takes the text as UTF-32, four bytes a character (a cut
        // last one is not printed), as PRINT does with it
        let chars: Vec<u32> = if flags & 32 != 0 {
            text.as_chunks::<4>().0.iter().map(|&c| u32::from_le_bytes(c)).collect()
        } else {
            text.iter().map(|&c| u32::from(c)).collect()
        };
        if fh <= 0 || chars.iter().any(|&c| c < 32) {
            return None;
        }
        let mut x = 0i32;
        for c in chars {
            let r = self.render(f, c, flags & 8 != 0)?;
            if r.h <= 0 && r.w > 0 {
                return None;
            }
            // (the cursor at column x + 1 wraps when x + 1 + width > 65535)
            if x + 1 + r.w > 65535 {
                return None;
            }
            x += r.w;
        }
        Some(if x <= 1 { 0 } else { x })
    }

    /// `chrwidth_custom`
    unsafe fn chrwidth_custom(&self, ch: u32) -> i32 {
        let w = self.wp();
        // SAFETY: valid write page.
        unsafe {
            let f = (*w).font;
            let mono = self.mono_target(w, f);
            self.render(f, ch, mono).map_or(0, |r| r.w)
        }
    }

    pub(crate) fn freeimage(&mut self, i: i32, passed: i32) {
        let idx = if passed != 0 {
            if i >= 0 {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            match self.resolve(i) {
                Some(x) => x,
                None => return,
            }
        } else {
            self.write_index
        };
        // (a page of the screen and the console are not the program's to free)
        // SAFETY: valid surface.
        if (self.console_image < -1 && idx as i32 == -self.console_image) || unsafe { (*im(idx)).flags } & IMG_SCREEN != 0 {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return;
        }
        if self.write_index == idx {
            self.write_index = self.display_index;
        }
        if self.read_index == idx {
            self.read_index = self.display_index;
        }
        reg::qb_img_release_owned(idx as i32);
        // a new image may get this index
        self.depth.remove(&idx);
        self.depth_mode.remove(&idx);
        qb_runtime::maptri3d::forget(idx);
        self.freeimg(idx);
    }

    /// `_PRINTIMAGE`: the pixels (0x00RRGGBB) of a graphics image or page; error 5 for text.
    pub(crate) fn printimage_pixels(&mut self, i: i32) -> Option<(usize, usize, Vec<u32>)> {
        let ix = self.resolve(i)?;
        // SAFETY: valid surface; its buffer holds width * height pixels of bytes_per_pixel.
        unsafe {
            let s = &*im(ix);
            if s.text != 0 {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return None;
            }
            let n = usize::from(s.width) * usize::from(s.height);
            let px = if s.bytes_per_pixel == 4 {
                core::slice::from_raw_parts(s.offset.cast::<u32>(), n).to_vec()
            } else {
                let pal = gfx::palette::shown(s, gfx::palette::blink());
                core::slice::from_raw_parts(s.offset, n).iter().map(|&c| pal[usize::from(c)]).collect()
            };
            Some((usize::from(s.width), usize::from(s.height), px))
        }
    }

    pub(crate) fn copyimage(&mut self, i: i32, mode: i32, passed: i32) -> i32 {
        let Some(src) = self.resolve(i) else { return 0 };
        // SAFETY: valid source surface.
        let s = unsafe { *im(src) };
        // mode 33 (a hardware image) of a 32-bit image: a 32-bit image that the GPU draws
        let hardware = passed & 1 != 0 && mode == 33 && s.compatible_mode == 32;
        let mode = if passed & 1 != 0 && mode == 33 && s.compatible_mode == 32 { 32 } else { mode };
        if passed & 1 != 0 && mode != i32::from(s.compatible_mode) {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return -1;
        }
        let mut e = 0;
        // SAFETY: registry call.
        let i2 = unsafe { reg::qb_img_new(&mut e) };
        if e != 0 {
            self.err(e);
            return -1;
        }
        // SAFETY: fresh slot; the copy follows func__copyimage.
        unsafe {
            let s = &*im(src);
            let d = im(i2);
            *d = *s;
            (*d).lock_id = 0;
            (*d).lock_offset = core::ptr::null_mut();
            let bytes = (*d).width as isize * (*d).height as isize * (*d).bytes_per_pixel as isize;
            reg::qb_img_alloc_pixels(i2 as i32, bytes);
            if (*d).offset.is_null() {
                self.freeimg(i2);
                return -1;
            }
            // (the copy of a hardware image is one, and gets what is drawn on it)
            if !gfx::canvas::copy(src, i2) {
                core::ptr::copy_nonoverlapping((*im(src)).offset, (*d).offset, bytes as usize);
            }
            if hardware {
                gfx::canvas::mark(i2);
            }
            (*d).flags |= gfx::IMG_FREEMEM;
            if !(*d).pal.is_null() {
                reg::qb_img_alloc_palette(i2 as i32);
                core::ptr::copy_nonoverlapping((*im(src)).pal, (*d).pal, 256);
                (*d).flags |= IMG_FREEPAL;
            }
            if (*d).text != 0 {
                console::cells::copy(src as i32, i2 as i32);
            }
            if (*d).flags & IMG_SCREEN != 0 {
                (*d).flags ^= IMG_SCREEN;
            }
        }
        -(i2 as i32)
    }

    pub(crate) fn pcopy(&mut self, src: i32, dst: i32) {
        let Some(s) = self.resolve(src) else {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return;
        };
        let Some(d) = self.resolve(dst) else {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return;
        };
        // SAFETY: both surfaces valid.
        let r = unsafe { gfx::getput::qb_gfx_pcopy(im(s), im(d)) };
        if r != 0 {
            self.err(r);
        }
    }

    /// `qbg_screen`
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn screen(&mut self, cmem: *mut u8, mode: i32, _color_switch: i32, active_page: i32, mut visual_page: i32, _refresh: i32, mut passed: i32) {
        if self.width8050switch && (passed != 1 || mode != 0) {
            self.width8050switch = false;
        }
        let mut i = 0;
        let i2 = self.page[0];
        if passed & 1 != 0 {
            if mode < 0 {
                let i3 = mode.checked_neg().unwrap_or(i32::MAX);
                // SAFETY: registry read.
                if i3 >= nextimg() || unsafe { (*im(i3 as u32)).valid } == 0 {
                    self.err(code::INVALID_HANDLE);
                    return;
                }
                // another page of the current screen: the mode change below frees
                // every page but page 0, so the screen would become a freed slot
                if self.page.iter().skip(1).any(|&p| p == i3) {
                    self.err(code::ILLEGAL_FUNCTION_CALL);
                    return;
                }
                if i3 != i2 {
                    i = 1;
                }
            } else {
                if gfx::screen::qb_gfx_screen_mode_valid(mode) == 0 {
                    self.err(code::ILLEGAL_FUNCTION_CALL);
                    return;
                }
                if i2 != 0 {
                    // SAFETY: page 0 surface.
                    if i32::from(unsafe { (*im(i2 as u32)).compatible_mode }) != mode {
                        i = 1;
                    }
                } else {
                    i = 1;
                }
                if self.sub_screen_width != -1 || self.sub_screen_height != -1 || self.sub_screen_font != -1 {
                    i = 1;
                }
            }
        }
        if passed & 4 != 0 {
            if !(0..=MAX_PAGE).contains(&active_page) {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            if passed & 8 == 0 {
                passed |= 8;
                visual_page = active_page;
            }
            if i & 1 == 0 {
                self.validatepage(active_page);
                let i2 = self.page[active_page as usize] as u32;
                if i2 != self.read_index || i2 != self.write_index {
                    i |= 2;
                }
            }
        }
        if passed & 8 != 0 {
            if !(0..=MAX_PAGE).contains(&visual_page) {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            if i & 1 == 0 {
                self.validatepage(visual_page);
                if self.page[visual_page as usize] as u32 != self.display_index {
                    i |= 2;
                }
            }
        }
        if i == 0 {
            return;
        }
        if passed & 1 != 0 && i & 1 != 0 {
            self.set_mode(cmem, mode);
        }
        if passed & 4 != 0 {
            self.validatepage(active_page);
            let i = self.page[active_page as usize] as u32;
            if self.write_index != i || self.read_index != i {
                self.write_index = i;
                self.read_index = i;
                // SAFETY: valid surfaces.
                unsafe {
                    gfx::palette::qb_gfx_defaultcolors(self.wp());
                    self.reset_view_print();
                    if self.last_active_page != active_page {
                        let old = im(self.page[self.last_active_page as usize] as u32);
                        let w = self.wp();
                        if (*w).text == 0 {
                            let a = core::ptr::addr_of_mut!((*w).apm_p1);
                            let b = core::ptr::addr_of_mut!((*w).apm_p2);
                            let o = core::ptr::addr_of!((*old).apm_p1);
                            core::ptr::copy(o, a, b.offset_from(a) as usize);
                        }
                        self.last_active_page = active_page;
                    }
                }
            }
        }
        if passed & 8 != 0 {
            self.validatepage(visual_page);
            let i = self.page[visual_page as usize] as u32;
            if self.display_index != i {
                self.display_index = i;
                // SAFETY: valid surface.
                unsafe {
                    gfx::palette::qb_gfx_defaultcolors(self.wp());
                    self.reset_view_print();
                }
            }
        }
    }

    unsafe fn reset_view_print(&self) {
        let w = self.wp();
        // SAFETY: caller passes valid surfaces.
        unsafe {
            (*w).top_row = 1;
            // (rows of the font's height, as QB64: the font number is the height
            // only for the built-in 8, 14 and 16; _LOADFONT handles are 32 and up)
            (*w).bottom_row = if (*w).text == 0 {
                (i32::from((*w).height) / self.fontheight.get((*w).font as usize).copied().unwrap_or(0).max(1)) as i16
            } else {
                (*w).height as i16
            };
            if (*w).cursor_y > (*w).bottom_row {
                (*w).cursor_y = 1;
            }
            (*w).bottom_row -= 1;
            if (*w).bottom_row <= 0 {
                (*w).bottom_row = 1;
            }
        }
    }

    fn set_mode(&mut self, cmem: *mut u8, mode: i32) {
        let (mut prev_w, mut prev_h) = (0, 0);
        let p0 = self.page[0];
        if p0 != 0 {
            // SAFETY: page 0 surface.
            unsafe {
                let s = &*im(p0 as u32);
                if s.compatible_mode == 0 {
                    prev_w = i32::from(s.width);
                    prev_h = i32::from(s.height);
                } else {
                    let x = self.fontwidth[s.font as usize].max(1);
                    prev_w = i32::from(s.width) / x;
                    prev_h = i32::from(s.height) / self.fontheight[s.font as usize].max(1);
                }
            }
        }
        if p0 != 0 {
            for k in (1..self.page.len()).rev() {
                let i2 = self.page[k];
                if i2 != 0 {
                    reg::qb_img_release_owned(i2);
                    self.freeimg(i2 as u32);
                }
            }
            if self.sub_screen_keep_page0 {
                // SAFETY: page 0 surface.
                unsafe { (*im(p0 as u32)).flags ^= IMG_SCREEN };
            } else {
                reg::qb_img_release_owned(p0);
                self.freeimg(p0 as u32);
            }
        }
        self.sub_screen_keep_page0 = false;
        self.page = vec![0];
        if mode < 0 {
            let i = -mode as u32;
            self.page[0] = i as i32;
            // SAFETY: validated custom surface.
            unsafe { (*im(i)).flags |= IMG_SCREEN };
            self.select_all(i);
            self.sub_screen_keep_page0 = true;
        }
        if mode > 0 {
            let mut geo = [0i32; 3];
            // SAFETY: geo has 3 slots.
            if unsafe { gfx::screen::qb_gfx_screen_geometry(mode, prev_w, prev_h, geo.as_mut_ptr()) } != 0 {
                let i = if mode == 13 {
                    // SAFETY: the 64 KB VGA window lies inside conventional memory.
                    let o = unsafe { cmem.add(CMEM_A000) };
                    let i = self.imgframe(o, geo[0], geo[1], 13);
                    // SAFETY: as above.
                    unsafe { core::ptr::write_bytes(o, 0, 320 * 200) };
                    i
                } else {
                    let i = self.imgnew(geo[0], geo[1], mode);
                    if geo[2] != 0 {
                        self.selectfont(geo[2], im(i as u32));
                    }
                    i
                };
                self.page[0] = i;
                // SAFETY: fresh surface.
                unsafe { (*im(i as u32)).flags |= IMG_SCREEN };
                self.select_all(i as u32);
            }
        }
        if mode == 0 {
            let mut lay = [0i32; 5];
            let (mut w, mut h, mut f) = (self.sub_screen_width, self.sub_screen_height, self.sub_screen_font);
            // SAFETY: out-pointers.
            unsafe { gfx::screen::qb_gfx_screen0_layout(prev_w, prev_h, &mut w, &mut h, &mut f, lay.as_mut_ptr()) };
            self.sub_screen_width = w;
            self.sub_screen_height = h;
            self.sub_screen_font = f;
            let (x, y, fnt, gran, p) = (lay[0], lay[1], lay[2], lay[3], lay[4]);
            self.ensure_pages(8);
            for i3 in 0..8 {
                let i = if i3 < p {
                    // SAFETY: text pages lie inside conventional memory.
                    self.imgframe(unsafe { cmem.add(CMEM_B800 + (gran * i3) as usize) }, x, y, 0)
                } else {
                    self.imgnew(x, y, 0)
                };
                self.selectfont(fnt, im(i as u32));
                // SAFETY: fresh surface.
                unsafe { (*im(i as u32)).flags |= IMG_SCREEN };
                self.page[i3 as usize] = i;
            }
            for k in (0..65536).step_by(2) {
                // SAFETY: inside conventional memory.
                unsafe {
                    *cmem.add(CMEM_B800 + k) = 32;
                    *cmem.add(CMEM_B800 + k + 1) = 7;
                }
            }
            self.select_all(self.page[0] as u32);
        }
        // SAFETY: valid write page.
        unsafe {
            let w = self.wp();
            (*w).draw_ta = 0.0;
            (*w).draw_scale = 1.0;
        }
        self.last_active_page = 0;
    }

    /// Pages 1.. of the screen are freed (WIDTH keeps only the visible page 0).
    fn width_drop_pages(&mut self) {
        // SAFETY: valid write page.
        if unsafe { (*self.wp()).flags } & IMG_SCREEN == 0 {
            return;
        }
        for k in 1..self.page.len() {
            let i2 = self.page[k];
            if i2 != 0 {
                if self.display_index == i2 as u32 {
                    self.display_index = self.page[0] as u32;
                }
                if self.read_index == i2 as u32 {
                    self.read_index = self.display_index;
                }
                if self.write_index == i2 as u32 {
                    self.write_index = self.display_index;
                }
                reg::qb_img_release_owned(i2);
                self.freeimg(i2 as u32);
            }
        }
        self.last_active_page = 0;
    }

    /// Mode defaults again with the colours kept, font `f`; `window`: keep WINDOW scaling (modes 9-12).
    fn width_revert(&mut self, f: i32, window: bool) {
        self.width_drop_pages();
        let w = self.wp();
        // SAFETY: valid write page.
        unsafe {
            let (col, col2) = ((*w).color, (*w).background_color);
            let (x1, y1, x2, y2) = ((*w).window_x1, (*w).window_y1, (*w).window_x2, (*w).window_y2);
            reg::qb_imgrevert(self.write_index as i32);
            if window {
                gfx::view::qb_gfx_window(w, x1, y1, x2, y2, 1 + 2);
                (*w).clipping_or_scaling = 0;
            }
            (*w).color = col;
            (*w).background_color = col2;
        }
        self.selectfont(f, w);
    }

    /// SCREEN 0 again with a new text layout.
    fn width_screen0(&mut self, cmem: *mut u8, w: i32, h: i32, f: i32) {
        if w.max(h) > Self::TEXT_SIDE_MAX {
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return;
        }
        if w != -1 {
            self.sub_screen_width = w;
        }
        if h != -1 {
            self.sub_screen_height = h;
        }
        if f != -1 {
            self.sub_screen_font = f;
        }
        self.screen(cmem, 0, 0, 0, 0, 0, 1);
    }

    /// `qbsub_width` (WIDTH [w][, h]; option 0 only: files/LPRINT are not routed here).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn width(&mut self, cmem: *mut u8, option: i32, value1: i32, value2: i32, value3: i32, value4: i32, passed: i32) {
        if option != 0 {
            if option == 2 && passed == 1 && (1..=255).contains(&value1) {
                return;
            }
            self.err(code::ILLEGAL_FUNCTION_CALL);
            return;
        }
        self.width8050switch = false;
        let (mut width, mut height) = (value1, value2);
        let w = self.wp();
        // SAFETY: valid write page (all reads below).
        unsafe {
            if (*w).console != 0 {
                #[cfg(windows)]
                console::stdio::width(value1, value2, value3, value4);
                #[cfg(not(windows))]
                let _ = (value3, value4);
                return;
            }
            if passed & 3 == 0 {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            let mode = i32::from((*w).compatible_mode);
            let (pw, ph, font) = (i32::from((*w).width), i32::from((*w).height), (*w).font as i32);
            if mode == 32 || mode == 256 {
                if passed & 1 == 0 {
                    width = pw;
                } else {
                    if width <= 0 {
                        self.err(code::ILLEGAL_FUNCTION_CALL);
                        return;
                    }
                    width = width.saturating_mul(self.fontwidth[font as usize].max(1));
                }
                if passed & 2 == 0 {
                    height = ph;
                } else {
                    if height <= 0 {
                        self.err(code::ILLEGAL_FUNCTION_CALL);
                        return;
                    }
                    height = height.saturating_mul(self.fontheight[font as usize]);
                }
                // a surface side is 16 bits and its byte size fits an i32 (registry)
                let bpp = i64::from((*self.wp()).bytes_per_pixel);
                if !(1..=65535).contains(&width) || !(1..=65535).contains(&height) || i64::from(width) * i64::from(height) * bpp > i64::from(i32::MAX) {
                    self.err(code::ILLEGAL_FUNCTION_CALL);
                    return;
                }
                if width == pw && height == ph {
                    return;
                }
                let bytes = (i64::from(width) * i64::from(height) * bpp) as isize;
                let owned = (*self.wp()).flags & gfx::IMG_FREEMEM != 0;
                // the new buffer is reserved before anything changes: when memory
                // runs out the page keeps its size and pixels and the error is 7
                if owned && Vec::<u8>::new().try_reserve_exact(bytes as usize).is_err() {
                    self.err(code::OUT_OF_MEMORY);
                    return;
                }
                self.width_drop_pages();
                let w = self.wp();
                let (col, col2) = ((*w).color, (*w).background_color);
                (*w).width = width as _;
                (*w).height = height as _;
                if owned {
                    reg::qb_img_release_pixels(self.write_index as i32);
                    reg::qb_img_alloc_pixels(self.write_index as i32, bytes);
                    if (*w).offset.is_null() {
                        // the allocation failed after all: back to the old size, whose
                        // buffer this page had (its contents are cleared, as a WIDTH does)
                        (*w).width = pw as _;
                        (*w).height = ph as _;
                        reg::qb_img_alloc_pixels(self.write_index as i32, (i64::from(pw) * i64::from(ph) * bpp) as isize);
                        reg::qb_imgrevert(self.write_index as i32);
                        (*w).color = col;
                        (*w).background_color = col2;
                        self.selectfont(font, w);
                        self.err(code::OUT_OF_MEMORY);
                        return;
                    }
                } else {
                    core::ptr::write_bytes((*w).offset, 0, bytes as usize);
                }
                reg::qb_imgrevert(self.write_index as i32);
                (*w).color = col;
                (*w).background_color = col2;
                self.selectfont(font, w);
                return;
            }
            let f0 = |height: i32, width: i32| {
                let mut f = 8;
                if height <= 49 {
                    f = 14;
                }
                if height <= 42 {
                    f = 16;
                }
                if width <= 40 {
                    f += 1;
                }
                f
            };
            let low = (1..=8).contains(&mode) || mode == 13;
            let fh = self.fontheight[font as usize];
            if passed & 1 == 0 {
                // width omitted
                if height <= 0 {
                    self.err(code::ILLEGAL_FUNCTION_CALL);
                    return;
                }
                if mode == 0 {
                    let f = f0(height, pw);
                    if font == f && ph == height {
                        return;
                    }
                    self.width_screen0(cmem, pw, height, f);
                    return;
                }
                if low && ph == height * 8 {
                    if font != 8 {
                        self.width_revert(8, false);
                    }
                    return;
                }
                if mode == 9 || mode == 10 {
                    let mut f = 0;
                    if ph == height * 8 {
                        f = 8;
                    }
                    if ph == height * 14 {
                        f = 14;
                    }
                    if height == 43 && ph == 350 {
                        f = 8;
                    }
                    if f != 0 {
                        if font != f {
                            self.width_revert(f, true);
                        }
                        return;
                    }
                }
                if mode == 11 || mode == 12 {
                    let mut f = 0;
                    if ph == height * 8 {
                        f = 8;
                    }
                    if ph == height * 16 {
                        f = 16;
                    }
                    if f != 0 {
                        if font != f {
                            self.width_revert(f, true);
                        }
                        return;
                    }
                }
                if height == 25 || height == 50 || height == 43 {
                    self.width_screen0(cmem, -1, height, -1);
                    return;
                }
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            if passed & 2 == 0 {
                // height omitted
                if width <= 0 {
                    self.err(code::ILLEGAL_FUNCTION_CALL);
                    return;
                }
                if mode == 0 {
                    let f = f0(ph, width);
                    if font == f && pw == width {
                        return;
                    }
                    self.width_screen0(cmem, width, ph, f);
                    return;
                }
                if low && pw == width * 8 {
                    if font != 8 {
                        self.width_revert(8, false);
                    }
                    return;
                }
                if (mode == 9 || mode == 10 || mode == 11 || mode == 12) && pw == width * 8 {
                    let f = if fh > 8 { if mode <= 10 { 14 } else { 16 } } else { 8 };
                    if font != f {
                        self.width_revert(f, true);
                    }
                    return;
                }
                if width == 40 || width == 80 {
                    self.width_screen0(cmem, width, -1, -1);
                    return;
                }
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            // both passed
            if width <= 0 || height <= 0 {
                self.err(code::ILLEGAL_FUNCTION_CALL);
                return;
            }
            if mode == 0 {
                let f = f0(height, width);
                if font == f && pw == width && ph == height {
                    return;
                }
                self.width_screen0(cmem, width, height, f);
                return;
            }
            if low && pw == width * 8 && ph == height * 8 {
                if font != 8 {
                    self.width_revert(8, false);
                }
                return;
            }
            if (mode == 9 || mode == 10) && pw == width * 8 {
                let mut f = 0;
                if ph == height * 8 {
                    f = 8;
                }
                if ph == height * 14 {
                    f = 14;
                }
                if height == 43 && ph == 350 {
                    f = 8;
                }
                if f != 0 {
                    if font != f {
                        self.width_revert(f, true);
                    }
                    return;
                }
            }
            if (mode == 11 || mode == 12) && pw == width * 8 {
                let mut f = 0;
                if ph == height * 8 {
                    f = 8;
                }
                if ph == height * 16 {
                    f = 16;
                }
                if f != 0 {
                    if font != f {
                        self.width_revert(f, true);
                    }
                    return;
                }
            }
            if (width == 40 || width == 80) && (height == 25 || height == 50 || height == 43) {
                let mut f = 16;
                if height == 43 {
                    f = 14;
                }
                if height == 50 {
                    f = 8;
                }
                if width == 40 {
                    f += 1;
                }
                self.width_screen0(cmem, width, height, f);
                return;
            }
            self.err(code::ILLEGAL_FUNCTION_CALL);
        }
    }

    /// Pixel size of the display page (text pages in font cells).
    pub(crate) fn display_size(&self) -> (i32, i32) {
        if !self.started {
            return (640, 400);
        }
        // SAFETY: valid display page.
        unsafe {
            let p = &*self.dp();
            let (mut w, mut h) = (i32::from(p.width), i32::from(p.height));
            if p.text != 0 {
                w *= self.fontwidth[p.font as usize].max(1);
                h *= self.fontheight[p.font as usize].max(1);
            }
            (w, h)
        }
    }

    /// The display page for the INT 33h mouse driver: (text, mode, width, height,
    /// font width, font height); `None` before the screen started.
    pub(crate) fn mouse_page(&self) -> Option<(bool, u16, i32, i32, i32, i32)> {
        if !self.started {
            return None;
        }
        // SAFETY: the display page of a started screen is valid.
        let p = unsafe { &*self.dp() };
        let f = p.font as usize;
        let fw = self.fontwidth.get(f).copied().unwrap_or(8);
        let fh = self.fontheight.get(f).copied().unwrap_or(16);
        Some((p.text != 0, p.compatible_mode, i32::from(p.width), i32::from(p.height), fw, fh))
    }

    /// The destination is a surface (not the `$CONSOLE` stdout image).
    pub(crate) fn write_is_screen(&self) -> bool {
        // SAFETY: valid write page.
        unsafe { (*self.wp()).console == 0 }
    }

    /// Frame record at END/SYSTEM (`end()`), or at `_DISPLAY`.
    pub(crate) fn capture(&self, kind: i32) {
        if !self.started {
            return;
        }
        qb_runtime::maptri3d::flush();
        if gfx::canvas::pending() && gfx::capture::enabled() {
            gfx::canvas::settle_all();
        }
        // SAFETY: display page is valid.
        unsafe { gfx::capture::qb_fb_capture(self.dp(), kind) };
    }
}

/// The console module's view of the VM display.
pub(crate) struct VmHost<'a> {
    pub d: &'a mut Display,
    pub cmem: *mut u8,
}

impl Host for VmHost<'_> {
    fn write_page(&mut self) -> *mut ImgStruct {
        self.d.wp()
    }
    fn read_page(&mut self) -> *mut ImgStruct {
        self.d.rp()
    }
    fn image_index(&mut self, p: *const ImgStruct) -> i32 {
        // SAFETY: pointer arithmetic inside the registry.
        unsafe { p.offset_from(reg::img) as i32 }
    }
    fn new_error(&mut self) -> bool {
        self.d.pending != 0
    }
    fn error(&mut self, n: i32) {
        self.d.err(n);
    }
    fn font_width(&mut self, f: u32) -> i32 {
        self.d.fontwidth.get(f as usize).copied().unwrap_or(0)
    }
    fn font_height(&mut self, f: u32) -> i32 {
        self.d.fontheight.get(f as usize).copied().unwrap_or(0)
    }
    fn font_flags(&mut self, f: u32) -> i32 {
        self.d.fontflags.get(f as usize).copied().unwrap_or(0)
    }
    fn printchr_custom(&mut self, ch: u32) {
        // SAFETY: the console calls this for a custom font on the write page.
        unsafe { self.d.printchr_custom(ch) }
    }
    fn chrwidth_custom(&mut self, ch: u32) -> i32 {
        // SAFETY: as above.
        unsafe { self.d.chrwidth_custom(ch) }
    }
    fn printwidth(&mut self, text: &[u8]) -> i32 {
        let cmem = self.cmem;
        self.d.printwidth(cmem, text, 0, 0)
    }
    fn key_redraw(&mut self) {}
    fn take_width8050switch(&mut self) -> bool {
        std::mem::replace(&mut self.d.width8050switch, false)
    }
    fn width_80x50(&mut self) {
        let w = self.d.wp();
        // SAFETY: valid write page; conventional memory holds the 80x25 text page.
        unsafe {
            let (c, c2) = ((*w).color, (*w).background_color);
            let mut buf = vec![0u8; 80 * 25 * 2];
            core::ptr::copy_nonoverlapping(self.cmem.add(0xB8000), buf.as_mut_ptr(), buf.len());
            // WIDTH 80, 50 (qbsub_width(0, 80, 50, 0, 0, 3))
            self.d.width(self.cmem, 0, 80, 50, 0, 0, 3);
            core::ptr::copy_nonoverlapping(buf.as_ptr(), self.cmem.add(0xB8000), buf.len());
            let w = self.d.wp();
            (*w).color = c;
            (*w).background_color = c2;
        }
    }
    fn screen_pages(&mut self) -> Vec<*mut ImgStruct> {
        // the image of each allocated page (page[i] is its image index; 0 = no such page)
        self.d.page.iter().filter(|&&p| p != 0).map(|&p| im(p as u32)).collect()
    }
    fn dest(&mut self) -> i32 {
        -(self.d.write_index as i32)
    }
    fn set_dest(&mut self, h: i32) {
        if let Some(i) = self.d.resolve(h) {
            self.d.write_index = i;
        }
    }
    fn source(&mut self) -> i32 {
        -(self.d.read_index as i32)
    }
    fn set_source(&mut self, h: i32) {
        if let Some(i) = self.d.resolve(h) {
            self.d.read_index = i;
        }
    }
    fn copyimage(&mut self, h: i32) -> i32 {
        self.d.copyimage(h, 0, 0)
    }
    fn freeimage(&mut self, h: i32) {
        self.d.freeimage(h, 1);
    }
    fn pcopy(&mut self, src: i32, dst: i32) {
        self.d.pcopy(src, dst);
    }
    fn image(&mut self, h: i32) -> *mut ImgStruct {
        im((-h) as u32)
    }
    fn autodisplay_begin(&mut self) -> i32 {
        std::mem::replace(&mut self.d.autodisplay, 1)
    }
    fn autodisplay_end(&mut self, previous: i32) {
        if previous == 0 {
            self.d.autodisplay = 0;
        }
    }
    fn stop_program(&mut self) -> bool {
        false
    }
    fn bios(&mut self) -> *mut u8 {
        // SAFETY: inside conventional memory.
        unsafe { self.cmem.add(0x400) }
    }
    fn stdin_byte(&mut self) -> Option<u8> {
        console::stdio::getc()
    }
    fn events(&mut self) {}
    fn sleep(&mut self, ms: u32) {
        qb_runtime::systime::sleep_ms(u64::from(ms));
    }
    fn ticks(&mut self) -> i64 {
        qb_runtime::systime::ticks()
    }
}

/// `_MEMIMAGE[(image)]`: the pixels of an image or screen page as a `_MEM` block.
/// The block stays valid until the image is freed.
pub(crate) fn memimage(vm: &mut dyn VmIface<'_>, handle: i32, given: bool) -> R<qb_runtime::mem::MemBlock> {
    /// `mem_block.type` of image pixels: integer + unsigned + pixel.
    const PIXEL_TYPE: isize = 128 + 1024 + 2048;
    let rt = vm.rt();
    let cmem = rt.cmem.as_mut_ptr();
    let (console_on, console_only) = (rt.console_on, rt.console_only);
    let d = &mut rt.display;
    d.start(cmem, console_on, console_only);
    let idx = if given { d.resolve(handle) } else { Some(d.write_index) };
    chk(d)?;
    let Some(idx) = idx else { return Err(Stop::Err(code::INVALID_HANDLE)) };
    // its pixels can now be read without a builtin call: 3D _MAPTRIANGLE draws on it at once
    qb_runtime::maptri3d::expose(idx);
    // SAFETY: a valid registry entry.
    unsafe { gfx::canvas::expose(idx) };
    // SAFETY: a valid registry entry; the lock is created once per image and freed with it.
    unsafe {
        let s = im(idx);
        if (*s).lock_id == 0 {
            let lock = qb_runtime::mem::new_mem_lock();
            (*lock).type_ = qb_runtime::mem::LOCK_IMAGE;
            (*s).lock_offset = lock.cast();
            (*s).lock_id = (*lock).id as i64;
        }
        let bpp = (*s).bytes_per_pixel as isize;
        Ok(qb_runtime::mem::MemBlock {
            offset: (*s).offset as isize,
            size: bpp * (*s).width as isize * (*s).height as isize,
            lock_id: (*s).lock_id,
            lock_offset: (*s).lock_offset as isize,
            type_: bpp + PIXEL_TYPE,
            elementsize: bpp,
            image: -(idx as i32),
            sound: 0,
        })
    }
}

/// `_MAPTRIANGLE` (cull, sx1..sy3, si, dx1, dy1, dz1, .., di, smooth, passed).
/// Called before the name lists of [`call`]: a mesh drawn with it calls it
/// thousands of times a frame, and those lists cost more than its own work.
///
/// # Safety
/// The display is started; resolved images are valid registry entries.
unsafe fn maptriangle(d: &mut Display, a: &[V]) {
    gfx::canvas::settle_all();
    let i = |k: usize| a[k].i() as i32;
    let f32_ = |k: usize| a[k].f() as f32;
    // SAFETY: the caller's contract.
    unsafe {
        // (cull, sx1..sy3, si, dx1, dy1, dz1, .., di, smooth, passed); software surfaces only
        let po = i(19);
        let mut passed = 0;
        if po & 1 != 0 {
            passed += 1;
        }
        if po & 2 != 0 {
            passed += 2;
        }
        if po & 32 != 0 {
            passed += 4;
        }
        if po & 64 != 0 {
            passed += 8;
        }
        let s = if passed & 2 != 0 { d.resolve(i(7)) } else { Some(d.read_index) };
        let t = if passed & 4 != 0 { d.resolve(i(17)) } else { Some(d.write_index) };
        if let (Some(sx), Some(tx)) = (s, t)
            && po & (4 | 8 | 16) != 0
        {
            // TO (x, y, z)-...: a perspective triangle in eye space (camera at the
            // origin looking down -z), with the destination's depth buffer and the
            // culling of _CLOCKWISE / _ANTICLOCKWISE (it was drawn as a 2D
            // triangle at the x, y values). 32-bit images only, as in QB64.
            let (sp, tp) = (im(sx), im(tx));
            if (*sp).bytes_per_pixel != 4 || (*tp).bytes_per_pixel != 4 || (*sp).text != 0 || (*tp).text != 0 {
                gerr(d, 5);
            } else {
                let (tw, th) = ((*tp).width, (*tp).height);
                let (sw, sh) = (usize::from((*sp).width), usize::from((*sp).height));
                let mode = d.depth_mode.get(&tx).copied().unwrap_or(qb_runtime::raster::DEPTH_ON);
                let cull = match i(0) {
                    1 => qb_runtime::raster::CULL_CLOCKWISE_ONLY,
                    2 => qb_runtime::raster::CULL_ANTICLOCKWISE_ONLY,
                    _ => qb_runtime::raster::CULL_NONE,
                };
                let dz = |k: usize, bit: i32| if po & bit != 0 { f32_(k) } else { 0.0 };
                let tri = qb_runtime::maptri3d::Tri {
                    d: [[f32_(8), f32_(9), dz(10, 4)], [f32_(11), f32_(12), dz(13, 8)], [f32_(14), f32_(15), dz(16, 16)]],
                    s: [[f32_(1), f32_(2)], [f32_(3), f32_(4)], [f32_(5), f32_(6)]],
                    use_alpha: (*tp).alpha_disabled == 0,
                    smooth: po & 64 != 0 && i(18) != 0,
                    cull,
                    depth: mode,
                };
                let (twu, thu) = (usize::from(tw), usize::from(th));
                // On the GPU: queued, and drawn in a batch before anything can see this
                // image (the next builtin of another kind, a shown or captured frame).
                let src_px = core::slice::from_raw_parts((*sp).offset as *const u32, sw * sh);
                let dst3 = qb_runtime::maptri3d::Dst { key: tx, px: (*tp).offset as *mut u32, w: twu, h: thu };
                let src3 = qb_runtime::maptri3d::SrcImg { key: sx, px: src_px, w: sw, h: sh };
                if qb_runtime::maptri3d::queue(dst3, src3, tri) {
                    return;
                }
                let entry = d.depth.entry(tx).or_insert_with(|| (0, 0, Vec::new()));
                if entry.0 != tw || entry.1 != th {
                    *entry = (tw, th, vec![f32::INFINITY; usize::from(tw) * usize::from(th)]);
                }
                let n = usize::from(tw) * usize::from(th);
                // a source that is the destination itself is copied first; another
                // image is read in place (copying it for every triangle was most
                // of the time of a mesh drawn with small triangles)
                let copy: Vec<u32>;
                let src: &[u32] = if sx == tx {
                    copy = src_px.to_vec();
                    &copy
                } else {
                    src_px
                };
                let dst = core::slice::from_raw_parts_mut((*tp).offset as *mut u32, n);
                let mut target = qb_runtime::raster::Target { px: dst, w: usize::from(tw), h: usize::from(th) };
                let source = qb_runtime::raster::Source { px: src, w: sw, h: sh };
                let p = |v: [f32; 3]| (v[0], v[1], v[2]);
                qb_runtime::raster::tri3d(
                    &mut target,
                    &mut entry.2,
                    source,
                    [p(tri.d[0]), p(tri.d[1]), p(tri.d[2])],
                    [(tri.s[0][0], tri.s[0][1]), (tri.s[1][0], tri.s[1][1]), (tri.s[2][0], tri.s[2][1])],
                    tri.use_alpha,
                    tri.smooth,
                    tri.cull,
                    tri.depth,
                );
            }
        } else if let (Some(sx), Some(tx)) = (s, t) {
            let s6 = [f32_(1), f32_(2), f32_(3), f32_(4), f32_(5), f32_(6)];
            let d6 = [f32_(8), f32_(9), f32_(11), f32_(12), f32_(14), f32_(15)];
            gerr(d, gfx::maptri::qb_gfx_maptriangle(im(sx), im(tx), s6.as_ptr(), d6.as_ptr(), passed & 1));
        }
    }
}

pub(crate) fn chk(d: &mut Display) -> R<()> {
    let p = std::mem::take(&mut d.pending);
    if p != 0 {
        return Err(Stop::Err(p));
    }
    Ok(())
}

fn gerr(d: &mut Display, err: i32) {
    if err != 0 {
        d.err(err);
    }
}

/// The builtins a program calls for every pixel or point it draws: PSET, PRESET,
/// POINT, LINE and the 32-bit color functions. The VM calls them through
/// [`call_fast`] with the arguments on its stack, past the argument vector and the
/// module chain of the other builtins.
pub(crate) fn is_fast(id: super::ids::Id) -> bool {
    use super::ids::*;
    matches!(id, SUB_PSET | SUB_PRESET | FUNC_POINT | SUB_LINE | FUNC_RGB32 | FUNC_RGBA32 | FUNC_RED32 | FUNC_GREEN32 | FUNC_BLUE32 | FUNC_ALPHA32)
}

/// `_RGB32` of the first `n` of `a`, by the number of arguments: (i) (i, a) (r, g, b)
/// (r, g, b, a); components clamp to 0..255.
pub(crate) fn rgb32(a: [i32; 4], n: i32) -> u32 {
    let [c0, c1, c2, c3] = a.map(|v| v.clamp(0, 255) as u32);
    match n {
        1 => 0xFF00_0000 | (c0 << 16) | (c0 << 8) | c0,
        2 => (c1 << 24) | (c0 << 16) | (c0 << 8) | c0,
        3 => 0xFF00_0000 | (c0 << 16) | (c1 << 8) | c2,
        _ => (c3 << 24) | (c0 << 16) | (c1 << 8) | c2,
    }
}

/// `PSET` / `PRESET` for native code, as through [`call_fast`].
pub(crate) fn pset(rt: &mut super::builtins::RtState<'_>, preset: bool, x: f32, y: f32, col: u32, passed: i32) -> R<()> {
    qb_runtime::maptri3d::flush();
    let d = &mut rt.display;
    d.start(rt.cmem.as_mut_ptr(), rt.console_on, rt.console_only);
    let wp = d.wp();
    // SAFETY: the display is started, so the write page is a valid registry entry.
    let err = unsafe { if preset { gfx::point::qb_gfx_preset_stmt(wp, x, y, col, passed) } else { gfx::point::qb_gfx_pset_stmt(wp, x, y, col, passed) } };
    gerr(d, err);
    chk(d)
}

/// What native code leaves in an image after it draws a point.
pub(crate) const PLOT: qb_jit::mir::PlotLayout = qb_jit::mir::PlotLayout {
    x: core::mem::offset_of!(qb_runtime::gfx::ImgStruct, x) as u32,
    y: core::mem::offset_of!(qb_runtime::gfx::ImgStruct, y) as u32,
    color: core::mem::offset_of!(qb_runtime::gfx::ImgStruct, draw_color) as u32,
};

/// Lets native code draw the opaque points of `PSET` itself while the write page is a
/// 32-bit software image without VIEW or WINDOW. Called after a point was drawn.
pub(crate) fn plot_target(rt: &super::builtins::RtState<'_>, ctx: &mut qb_jit::Ctx) {
    let p = rt.display.wp();
    // SAFETY: the display is started (a point was drawn), so the write page is a valid registry entry.
    let im = unsafe { &*p };
    if im.bytes_per_pixel == 4 && im.clipping_or_scaling == 0 && im.flags & gfx::IMG_HARDWARE == 0 && !im.offset.is_null() {
        (ctx.plot, ctx.plot_px) = (p.cast(), im.offset.cast());
        (ctx.plot_w, ctx.plot_h) = (im.width.into(), im.height.into());
        ctx.plot_force = if im.alpha_disabled != 0 { 0xFF00_0000 } else { 0 };
    }
}

/// `POINT` for native code, as through [`call_fast`].
pub(crate) fn point(rt: &mut super::builtins::RtState<'_>, x: f32, y: f32, passed: i32) -> R<f64> {
    qb_runtime::maptri3d::flush();
    // SAFETY: the read page is a valid registry entry (no list before the display starts).
    unsafe { gfx::canvas::settle(rt.display.read_index) };
    let d = &mut rt.display;
    d.start(rt.cmem.as_mut_ptr(), rt.console_on, rt.console_only);
    let mut err = 0;
    // SAFETY: the display is started, so both pages are valid registry entries.
    let v = unsafe { gfx::point::qb_gfx_point(d.wp(), d.rp(), x, y, passed, &mut err) };
    gerr(d, err);
    chk(d).map(|()| v)
}

/// A builtin of [`is_fast`], with the same result as through [`call_id`] (which
/// comes here for them too).
pub(crate) fn call_fast(rt: &mut super::builtins::RtState<'_>, id: super::ids::Id, a: &[V]) -> R<Option<V>> {
    use super::ids;
    let i = |k: usize| a[k].i() as i32;
    let u = |k: usize| a[k].i() as u32;
    let f32_ = |k: usize| a[k].f() as f32;
    if matches!(id, ids::SUB_PSET | ids::SUB_PRESET | ids::FUNC_POINT | ids::SUB_LINE) {
        // triangles queued for the GPU are drawn before the image is drawn on or read
        qb_runtime::maptri3d::flush();
        if id == ids::FUNC_POINT {
            // SAFETY: the read page is a valid registry entry (no list before the display starts).
            unsafe { gfx::canvas::settle(rt.display.read_index) };
        }
    }
    let cmem = rt.cmem.as_mut_ptr();
    let (console_on, console_only) = (rt.console_on, rt.console_only);
    let d = &mut rt.display;
    d.start(cmem, console_on, console_only);
    let wp = d.wp();
    let c = |k: usize| i(k).clamp(0, 255) as u32;
    let mut out = None;
    // SAFETY: the display is started, so the write and read pages are valid registry entries.
    unsafe {
        match id {
            ids::SUB_PSET => gerr(d, gfx::point::qb_gfx_pset_stmt(wp, f32_(0), f32_(1), u(2), i(3))),
            ids::SUB_PRESET => gerr(d, gfx::point::qb_gfx_preset_stmt(wp, f32_(0), f32_(1), u(2), i(3))),
            ids::SUB_LINE => gerr(d, gfx::line::qb_gfx_line(wp, f32_(0), f32_(1), f32_(2), f32_(3), u(4), i(5), u(6), i(7))),
            ids::FUNC_POINT => {
                let mut err = 0;
                let v = gfx::point::qb_gfx_point(wp, d.rp(), f32_(0), f32_(1), i(2), &mut err);
                gerr(d, err);
                out = Some(V::F(v));
            }
            // overloads by argument count: (i) (i,a) (r,g,b) (r,g,b,a); components clamp to 0..255
            ids::FUNC_RGB32 => out = Some(V::I(i64::from(rgb32([i(0), i(1), i(2), i(3)], i(4))))),
            ids::FUNC_RGBA32 => out = Some(V::I(i64::from((c(3) << 24) | (c(0) << 16) | (c(1) << 8) | c(2)))),
            ids::FUNC_RED32 => out = Some(V::I(i64::from((u(0) >> 16) & 255))),
            ids::FUNC_GREEN32 => out = Some(V::I(i64::from((u(0) >> 8) & 255))),
            ids::FUNC_BLUE32 => out = Some(V::I(i64::from(u(0) & 255))),
            ids::FUNC_ALPHA32 => out = Some(V::I(i64::from(u(0) >> 24))),
            _ => {}
        }
    }
    chk(d).map(|_| out)
}

/// Draws what is written down for hardware images (`gfx::canvas`) into their pixels
/// before builtin `id` reads or changes them.
fn settle_for(d: &mut Display, id: super::ids::Id, a: &[V]) {
    use super::ids;
    if !gfx::canvas::pending() {
        return;
    }
    let only = match id {
        // no pixels of an image that exists already, or ones that are looked after in their own case
        ids::SUB_DEST | ids::SUB_SOURCE | ids::FUNC_DEST | ids::FUNC_SOURCE | ids::FUNC_DISPLAY | ids::FUNC_CONSOLE | ids::FUNC_NEWIMAGE
        | ids::SUB_FREEIMAGE | ids::FUNC_COPYIMAGE | ids::SUB_PUTIMAGE | ids::SUB_DISPLAY | ids::FUNC_WIDTH | ids::FUNC_HEIGHT | ids::FUNC_PIXELSIZE
        | ids::FUNC_RGB | ids::FUNC_RGBA | ids::FUNC_RED | ids::FUNC_GREEN | ids::FUNC_BLUE | ids::FUNC_ALPHA | ids::FUNC_PMAP
        | ids::SUB_FONT | ids::FUNC_FONT | ids::FUNC_FONTWIDTH | ids::FUNC_FONTHEIGHT | ids::FUNC_LOADFONT | ids::SUB_FREEFONT | ids::FUNC_PRINTWIDTH
        | ids::FUNC_LOADIMAGE | ids::SUB_AUTODISPLAY | ids::FUNC_AUTODISPLAY | ids::SUB_DELAY | ids::SUB_TITLE | ids::FUNC_TITLE
        | ids::SUB_BLEND | ids::SUB_DONTBLEND | ids::FUNC_BLEND | ids::FUNC_DEFAULTCOLOR | ids::FUNC_BACKGROUNDCOLOR | ids::FUNC_PRINTMODE
        | ids::SUB_PRINTMODE | ids::SUB_CONTROLCHR | ids::FUNC_CONTROLCHR | ids::QBG_SUB_COLOR | ids::FUNC_CLIPBOARDIMAGE | ids::SUB_MOUSEMOVE
        | ids::FUNC_CLEARCOLOR | ids::SUB_CIRCLE => return,
        // (x, y, text, image, passed)
        ids::SUB_PRINTSTRING if a[4].i() & 2 != 0 => d.resolve(a[3].i() as i32),
        ids::SUB_PRINTSTRING | ids::SUB_CLS | ids::SCREENPRINT | ids::SCREENNL | ids::SCREENZONE | ids::SCREENTAB | ids::SCREENSPC => Some(d.write_index),
        // (a, c, c2, image, passed)
        ids::SUB_SETALPHA if a[4].i() & 2 != 0 => d.resolve(a[3].i() as i32),
        ids::SUB_SETALPHA => Some(d.write_index),
        _ => {
            gfx::canvas::settle_all();
            return;
        }
    };
    if let Some(x) = only {
        // SAFETY: a valid registry entry.
        unsafe { gfx::canvas::settle(x) };
    }
}

/// Handles graphics/console builtins (registry callnames); `None` otherwise.
pub(crate) fn call(vm: &mut dyn VmIface<'_>, name: &str, a: &[V]) -> Option<R<Option<V>>> {
    call_id(vm, name, super::ids::of(name), a)
}

/// [`call`] with the name's number already known (`super::ids`): the VM keeps it per
/// builtin, so the hot drawing statements skip the name lookups.
pub(crate) fn call_id(vm: &mut dyn VmIface<'_>, name: &str, id: super::ids::Id, a: &[V]) -> Option<R<Option<V>>> {
    use super::ids;
    if name == "sub__maptriangle" {
        let rt = vm.rt();
        let cmem = rt.cmem.as_mut_ptr();
        let (console_on, console_only) = (rt.console_on, rt.console_only);
        let d = &mut rt.display;
        d.start(cmem, console_on, console_only);
        // SAFETY: the display is started (as for every drawing statement below).
        unsafe { maptriangle(d, a) };
        return Some(chk(d).map(|_| None));
    }
    if is_fast(id) {
        return Some(call_fast(vm.rt(), id, a));
    }
    let i = |k: usize| a[k].i() as i32;
    let u = |k: usize| a[k].i() as u32;
    let f32_ = |k: usize| a[k].f() as f32;
    let f = |k: usize| a[k].f();
    let known = matches!(
        id,
        ids::QBG_SCREEN | ids::SUB_PSET | ids::SUB_PRESET | ids::SUB_LINE | ids::SUB_CIRCLE | ids::SUB_PAINT | ids::SUB_PAINT_S | ids::QBG_PALETTE | ids::QBG_SUB_COLOR
            | ids::QBG_SUB_VIEW | ids::QBG_SUB_VIEW_PRINT | ids::QBG_SUB_WINDOW | ids::FUNC_PMAP | ids::FUNC_POINT | ids::SUB_PCOPY | ids::SUB_DRAW
            | ids::SUB_CLS | ids::QBG_SUB_LOCATE | ids::SUB_DEST | ids::SUB_SOURCE | ids::FUNC_DEST | ids::FUNC_SOURCE | ids::FUNC_DISPLAY
            | ids::FUNC_CONSOLE | ids::FUNC_NEWIMAGE | ids::SUB_FREEIMAGE | ids::SUB_PRINTIMAGE | ids::FUNC_COPYIMAGE | ids::SUB_DISPLAY | ids::FUNC_WIDTH
            | ids::FUNC_HEIGHT | ids::FUNC_PIXELSIZE | ids::FUNC_RGB | ids::FUNC_RGBA | ids::FUNC_RED | ids::FUNC_GREEN | ids::FUNC_BLUE
            | ids::FUNC_ALPHA | ids::FUNC_RGB32 | ids::FUNC_RGBA32 | ids::FUNC_RED32 | ids::FUNC_GREEN32 | ids::FUNC_BLUE32
            | ids::FUNC_ALPHA32 | ids::FUNC_PALETTECOLOR | ids::SUB_PALETTECOLOR | ids::SUB_GRAPHICS_GET | ids::SUB_GRAPHICS_PUT | ids::SUB_PALETTEUSING
            | ids::SUB_FONT | ids::FUNC_FONT | ids::FUNC_FONTWIDTH | ids::FUNC_FONTHEIGHT | ids::SUB_AUTODISPLAY | ids::FUNC_AUTODISPLAY
            | ids::SCREENPRINT | ids::SCREENNL | ids::SCREENZONE | ids::SCREENTAB | ids::SCREENSPC | ids::FUNC_SCREEN 
            | ids::SUB_DELAY | ids::SUB_TITLE | ids::FUNC_CSRLIN | ids::FUNC_POS | ids::QBSUB_WIDTH | ids::SUB_SETALPHA | ids::SUB_CLEARCOLOR
            | ids::FUNC_CLEARCOLOR | ids::SUB_PUTIMAGE | ids::SUB_MAPTRIANGLE | ids::FUNC_LOADFONT | ids::SUB_FREEFONT
            | ids::FUNC_PRINTWIDTH | ids::FUNC_LOADIMAGE | ids::FUNC_TITLE | ids::SUB_BLEND | ids::SUB_DONTBLEND | ids::SUB_GLRENDER | ids::SUB_DISPLAYORDER | ids::SUB_DEPTHBUFFER
            | ids::FUNC_BLEND | ids::FUNC_DEFAULTCOLOR | ids::FUNC_BACKGROUNDCOLOR | ids::FUNC_PRINTMODE | ids::SUB_PRINTMODE | ids::SUB_COPYPALETTE
            | ids::SUB_BLINK | ids::FUNC_BLINK | ids::SUB_CONTROLCHR | ids::FUNC_CONTROLCHR | ids::FUNC_CLIPBOARDIMAGE | ids::SUB_CLIPBOARDIMAGE
            | ids::SUB_PRINTSTRING | ids::SUB_ICON | ids::FUNC_SCREENIMAGE | ids::SUB_MOUSEMOVE
    );
    if !known {
        return None;
    }
    let ext = if name == "sub_graphics_get" || name == "sub_graphics_put" || name == "sub_paletteusing" {
        let ap = match name {
            "sub_graphics_get" => 5,
            "sub_graphics_put" => 3,
            _ => 1,
        };
        vm.array_extent(a[ap].p()).ok()
    } else {
        None
    };
    let rt = vm.rt();
    if matches!(name, "qbg_sub_color" | "sub_cls" | "qbg_sub_locate" | "func_csrlin" | "func_pos" | "func_screen" | "qbsub_width") {
        // PRINT to stdout is buffered, while these act on the console at once:
        // the text printed before them has to reach the console first
        rt.flush();
    }
    let cmem = rt.cmem.as_mut_ptr();
    let console_on = rt.console_on;
    let console_only = rt.console_only;
    let d = &mut rt.display;
    d.start(cmem, console_on, console_only);
    settle_for(d, id, a);
    let wp = d.wp();
    let mut out: Option<V> = None;
    // SAFETY (all gfx calls): `wp`/`rp` and resolved surfaces are valid registry entries.
    unsafe {
        match id {
            ids::QBG_SCREEN => d.screen(cmem, i(0), i(1), i(2), i(3), i(4), i(5)),
            ids::SUB_CIRCLE => gerr(d, gfx::circle::qb_gfx_circle(wp, f(0), f(1), f(2), u(3), f(4), f(5), f(6), i(7))),
            ids::SUB_PAINT => gerr(d, gfx::paint::qb_gfx_paint(wp, f32_(0), f32_(1), u(2), u(3), i(5))),
            ids::SUB_PAINT_S => {
                if (*wp).text != 0 {
                    gerr(d, 5);
                } else {
                    let s = a[2].s();
                    gerr(d, gfx::paint::qb_gfx_paint_tile(wp, f32_(0), f32_(1), s.as_ptr(), s.len() as i32, u(3), i(5)));
                }
            }
            ids::QBG_PALETTE => gerr(d, gfx::palette::qb_gfx_palette(wp, u(0), u(1), i(2))),
            ids::QBG_SUB_COLOR => {
                let passed = i(3);
                if passed != 0 {
                    let r = if (*wp).console != 0 {
                        console::stdio::color(u(0), u(1), passed)
                    } else {
                        gfx::palette::qb_gfx_color(wp, u(0), u(1), passed)
                    };
                    gerr(d, r);
                }
            }
            ids::QBG_SUB_VIEW => gerr(d, gfx::view::qb_gfx_view(wp, i(0), i(1), i(2), i(3), i(4), i(5), i(6))),
            ids::QBG_SUB_VIEW_PRINT => {
                let mut h = VmHost { d, cmem };
                console::text::view_print(&mut h, i(0), i(1), i(2));
            }
            ids::QBG_SUB_WINDOW => gerr(d, gfx::view::qb_gfx_window(wp, f32_(0), f32_(1), f32_(2), f32_(3), i(4))),
            ids::FUNC_PMAP => {
                let mut err = 0;
                let v = gfx::view::qb_gfx_pmap(wp, f32_(0), i(1), &mut err);
                gerr(d, err);
                out = Some(V::F(f64::from(v)));
            }
            ids::SUB_PCOPY => d.pcopy(i(0), i(1)),
            ids::SUB_DRAW => {
                let s = a[0].s();
                // DRAW reads VARPTR$ offsets at cmem + 1280 (where QB64 keeps DBLOCK); the VM's DBLOCK is elsewhere
                let base = cmem.wrapping_add(super::builtins::DBLOCK - 1280);
                gerr(d, gfx::draw::qb_gfx_draw(wp, s.as_ptr(), s.len() as i32, base));
            }
            ids::SUB_CLS => {
                let mut h = VmHost { d, cmem };
                console::text::cls(&mut h, i(0), u(1), i(2));
            }
            ids::QBG_SUB_LOCATE => {
                let mut h = VmHost { d, cmem };
                console::text::locate(&mut h, i(0), i(1), i(2), i(3), i(4), i(5));
            }
            ids::FUNC_CSRLIN => {
                let mut h = VmHost { d, cmem };
                out = Some(V::I(console::text::csrlin(&mut h).into()));
            }
            ids::FUNC_POS => {
                let mut h = VmHost { d, cmem };
                out = Some(V::I(console::text::pos(&mut h).into()));
            }
            ids::FUNC_SCREEN => {
                let mut h = VmHost { d, cmem };
                out = Some(V::I(console::text::screen(&mut h, i(0), i(1), i(2), i(3)).into()));
            }
            ids::SUB_DEST => {
                if let Some(x) = d.resolve(i(0)) {
                    d.write_index = x;
                }
            }
            ids::SUB_SOURCE => {
                if let Some(x) = d.resolve(i(0)) {
                    d.read_index = x;
                }
            }
            ids::FUNC_DEST => out = Some(V::I(-(d.write_index as i64))),
            ids::FUNC_SOURCE => out = Some(V::I(-(d.read_index as i64))),
            ids::FUNC_DISPLAY => out = Some(V::I(-(d.display_index as i64))),
            ids::FUNC_CONSOLE => out = Some(V::I(d.console_image.into())),
            ids::FUNC_NEWIMAGE => out = Some(V::I(d.newimage(i(0), i(1), i(2), i(3)).into())),
            ids::SUB_FREEIMAGE => d.freeimage(i(0), i(1)),
            ids::SUB_PRINTSTRING => d.printstring(cmem, f32_(0), f32_(1), a[2].s(), i(3), i(4)),
            // _ICON [image[, small image]]: the window's icon; without an image the default stays
            ids::SUB_ICON => {
                if i(2) & 1 != 0
                    && let Some((w, h, px)) = d.printimage_pixels(i(0))
                {
                    // (a palette image has no alpha of its own: opaque)
                    let px: Vec<u32> = if (*im(d.resolve(i(0)).unwrap_or(0))).bytes_per_pixel == 4 { px } else { px.iter().map(|p| p | 0xFF00_0000).collect() };
                    #[cfg(not(target_arch = "wasm32"))]
                    if d.window && !d.screen_hide {
                        qb_runtime::window::qb_window_set_icon(&px, w as i32, h as i32);
                    }
                    let _ = (w, h, px);
                }
            }
            // _SCREENIMAGE[(x1, y1, x2, y2)]: a 32-bit image of the desktop (blank where the
            // system gives no access to it)
            ids::FUNC_SCREENIMAGE => {
                let (w, h, px) = qb_runtime::screen::qb_screenimage(i(0), i(1), i(2), i(3), i(4));
                let handle = if px.is_none() && w > 0 && h > 0 {
                    let (dw, dh) = qb_runtime::screen::desktop();
                    d.newimage(dw.max(1), dh.max(1), 32, 1)
                } else {
                    d.newimage(w, h, 32, 1)
                };
                if let Some(px) = px {
                    let n = (w as usize * h as usize).min(px.len());
                    if handle < -1 {
                        core::ptr::copy_nonoverlapping(px.as_ptr(), (*im((-handle) as u32)).offset.cast::<u32>(), n);
                    }
                }
                out = Some(V::I(handle.into()));
            }
            // _MOUSEMOVE x, y: puts the pointer on a pixel of the screen (a cell of a text screen)
            ids::SUB_MOUSEMOVE => {
                let p = &*d.dp();
                let (x, y) = (f32_(0), f32_(1));
                let q = |v: f32| qb_runtime::round::qb_qbr_f64(f64::from(v)) as i32;
                let (pw, ph) = d.display_size();
                let at = if p.text != 0 {
                    let (fw, fh) = (d.fontwidth[p.font as usize] as f32, d.fontheight[p.font as usize] as f32);
                    let inside = x >= 0.5 && y >= 0.5 && x <= f32::from(p.width) + 0.5 && y <= f32::from(p.height) + 0.5;
                    inside.then(|| (q((x - 0.5) * fw).clamp(0, pw - 1), q((y - 0.5) * fh).clamp(0, ph - 1)))
                } else {
                    let (x, y) = (q(x), q(y));
                    (x >= 0 && y >= 0 && x < pw && y < ph).then_some((x, y))
                };
                match at {
                    None => gerr(d, 5),
                    Some((x, y)) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        if d.window {
                            super::window::warp_mouse(x, y);
                        }
                        let _ = (x, y);
                    }
                }
            }
            ids::FUNC_COPYIMAGE => out = Some(V::I(d.copyimage(i(0), i(1), i(2)).into())),
            ids::SUB_PRINTIMAGE => {
                if let Some((w, h, px)) = d.printimage_pixels(i(0)) {
                    super::lprint::print_image(w, h, &px);
                }
            }
            ids::SUB_DISPLAY => {
                d.capture(gfx::capture::KIND_DISPLAY);
                #[cfg(not(target_arch = "wasm32"))]
                if d.window {
                    if d.gl {
                        d.shown = super::window::pixels(d);
                    }
                    // (a frame with SUB _GL shows it, once there is a window to draw in)
                    if !d.gl || qb_runtime::window::qb_window_exists() == 0 {
                        super::window::present(d);
                    }
                }
                // with a window, _DISPLAY switches _AUTODISPLAY off (sub__display)
                if !d.screen_hide {
                    d.autodisplay = 0;
                }
            }
            ids::SUB_AUTODISPLAY => d.autodisplay = 1,
            ids::FUNC_AUTODISPLAY => out = Some(V::I(if d.autodisplay != 0 { -1 } else { 0 })),
            ids::FUNC_WIDTH | ids::FUNC_HEIGHT | ids::FUNC_PIXELSIZE => {
                let passed = i(1);
                let idx = if passed != 0 { d.resolve(i(0)) } else { Some(d.write_index) };
                let v = match idx {
                    None => 0,
                    Some(x) => {
                        let s = &*super::display::im(x);
                        match name {
                            "func__width" => i64::from(s.width),
                            "func__height" => i64::from(s.height),
                            _ => match s.compatible_mode {
                                32 => 4,
                                0 => 0,
                                _ => 1,
                            },
                        }
                    }
                };
                out = Some(V::I(v));
            }
            ids::FUNC_RGB | ids::FUNC_RGBA => {
                let (n, passed) = if name == "func__rgb" { (3, i(4)) } else { (4, i(5)) };
                let target = if passed != 0 { d.resolve(i(n)).map(im) } else { Some(wp) };
                out = Some(V::I(match target {
                    None => 0,
                    Some(t) if name == "func__rgb" => i64::from(gfx::imgops::qb_gfx_rgb(t, i(0), i(1), i(2))),
                    Some(t) => i64::from(gfx::imgops::qb_gfx_rgba(t, i(0), i(1), i(2), i(3))),
                }));
            }
            ids::FUNC_RED | ids::FUNC_GREEN | ids::FUNC_BLUE | ids::FUNC_ALPHA => {
                let comp = match name {
                    "func__red" => 0,
                    "func__green" => 1,
                    "func__blue" => 2,
                    _ => 3,
                };
                let target = if i(2) != 0 { d.resolve(i(1)).map(im) } else { Some(wp) };
                let v = match target {
                    None => 0,
                    Some(t) => {
                        let mut err = 0;
                        let v = gfx::imgops::qb_gfx_component(t, u(0), comp, &mut err);
                        gerr(d, err);
                        v
                    }
                };
                out = Some(V::I(v.into()));
            }
            ids::FUNC_PALETTECOLOR => {
                let idx = if i(2) != 0 { d.resolve(i(1)) } else { Some(d.write_index) };
                let v = match idx {
                    None => 0,
                    Some(x) => {
                        let mut err = 0;
                        let v = gfx::imgops::qb_gfx_palettecolor_get(im(x), i(0), &mut err);
                        gerr(d, err);
                        v
                    }
                };
                out = Some(V::I(i64::from(v)));
            }
            ids::SUB_GLRENDER => {
                #[cfg(not(target_arch = "wasm32"))]
                qb_runtime::gl::set_render(i(0));
            }
            // the layer order of software, hardware images and GL: one software screen and
            // the _GLRENDER mode here, so the order is accepted and has no further effect
            ids::SUB_DISPLAYORDER => {}
            ids::SUB_BLEND | ids::SUB_DONTBLEND => {
                // _BLEND / _DONTBLEND [image]: alpha blending of a 32-bit image
                let idx = if i(1) != 0 { d.resolve(i(0)) } else { Some(d.write_index) };
                if let Some(x) = idx {
                    if (*im(x)).bytes_per_pixel == 1 {
                        gerr(d, 5);
                    } else {
                        (*im(x)).alpha_disabled = u8::from(name == "sub__dontblend");
                    }
                }
            }
            // _BLEND, _DEFAULTCOLOR, _BACKGROUNDCOLOR, _PRINTMODE [(image)]: state of an
            // image or page, the write page without an argument
            ids::FUNC_BLEND | ids::FUNC_DEFAULTCOLOR | ids::FUNC_BACKGROUNDCOLOR | ids::FUNC_PRINTMODE => {
                let idx = if i(1) != 0 { d.resolve(i(0)) } else { Some(d.write_index) };
                let v = idx.map_or(0, |x| {
                    let p = &*im(x);
                    match name {
                        "func__blend" => -i64::from(p.compatible_mode == 32 && p.alpha_disabled == 0),
                        "func__defaultcolor" => i64::from(p.color),
                        "func__backgroundcolor" => i64::from(p.background_color),
                        _ => i64::from(p.print_mode),
                    }
                });
                out = Some(V::I(v));
            }
            // _PRINTMODE {_FILLBACKGROUND|_KEEPBACKGROUND|_ONLYBACKGROUND}[, image]:
            // a text page only fills its background
            ids::SUB_PRINTMODE => {
                let idx = if i(2) != 0 { d.resolve(i(1)) } else { Some(d.write_index) };
                if let Some(x) = idx {
                    let mode = i(0);
                    if (*im(x)).text != 0 && mode != 1 {
                        gerr(d, 5);
                    } else if let Some(m) = [3u8, 1, 2].get((mode - 1) as usize) {
                        (*im(x)).print_mode = *m;
                    }
                }
            }
            // _COPYPALETTE [source][, destination]: the read page to the write page by default
            ids::SUB_COPYPALETTE => {
                let passed = i(2);
                let src = if passed & 1 != 0 { d.resolve(i(0)) } else { Some(d.read_index) };
                if let Some(s) = src {
                    if (*im(s)).pal.is_null() {
                        gerr(d, 5);
                    } else {
                        let dst = if passed & 2 != 0 { d.resolve(i(1)) } else { Some(d.write_index) };
                        if let Some(t) = dst {
                            if (*im(t)).pal.is_null() {
                                gerr(d, 5);
                            } else {
                                core::ptr::copy((*im(s)).pal, (*im(t)).pal, 256);
                            }
                        }
                    }
                }
            }
            ids::SUB_BLINK => BLINK.store(i(0) == 1, Ordering::Relaxed),
            ids::FUNC_BLINK => out = Some(V::I(-i64::from(BLINK.load(Ordering::Relaxed)))),
            // _CONTROLCHR OFF: PRINT shows characters 0-31 as glyphs instead of acting on them
            ids::SUB_CONTROLCHR => console::set_control_chars_off(i(0) == 2),
            ids::FUNC_CONTROLCHR => out = Some(V::I(-i64::from(console::control_chars_off()))),
            // _CLIPBOARDIMAGE: a new 32-bit image of the clipboard's picture, -1 without one
            ids::FUNC_CLIPBOARDIMAGE => {
                let h = match qb_runtime::clipboard::get_image() {
                    Some(img) if img.width > 0 && img.height > 0 => {
                        let h = d.newimage(img.width, img.height, 32, 1);
                        if h < -1 {
                            let p = &*im((-h) as u32);
                            let n = usize::from(p.width) * usize::from(p.height);
                            core::slice::from_raw_parts_mut(p.offset32(), n).copy_from_slice(&img.pixels[..n]);
                        }
                        h
                    }
                    _ => -1,
                };
                out = Some(V::I(h.into()));
            }
            // _CLIPBOARDIMAGE = image: a text page has no picture
            ids::SUB_CLIPBOARDIMAGE => {
                if let Some(x) = d.resolve(i(0)) {
                    let p = &*im(x);
                    if p.text != 0 {
                        gerr(d, 5);
                    } else {
                        let n = usize::from(p.width) * usize::from(p.height);
                        let pixels: Vec<u32> = if p.bytes_per_pixel == 4 {
                            core::slice::from_raw_parts(p.offset32(), n).to_vec()
                        } else {
                            let pal = gfx::palette::shown(p, gfx::palette::blink());
                            core::slice::from_raw_parts(p.offset, n).iter().map(|&c| pal[usize::from(c)]).collect()
                        };
                        qb_runtime::clipboard::set_image(&qb_runtime::clipboard::Image { width: p.width.into(), height: p.height.into(), pixels });
                    }
                }
            }
            ids::SUB_PALETTECOLOR => {
                let idx = if i(3) != 0 { d.resolve(i(2)) } else { Some(d.write_index) };
                if let Some(x) = idx {
                    gerr(d, gfx::imgops::qb_gfx_palettecolor_set(im(x), i(0), u(1)));
                }
            }
            ids::SUB_PALETTEUSING => {
                // (element address or the array itself, array, bits an element): one
                // PALETTE a attribute of the screen mode; an element of -1 leaves its
                // attribute as it is
                let size = if i(2) == 16 { 2u64 } else { 4 };
                let last: u64 = match (*wp).compatible_mode {
                    13 | 256 => 255,
                    1 | 10 => 3,
                    2 | 11 => 1,
                    _ => 15,
                };
                match ext {
                    Some((base, total)) => {
                        let elem = if a[0].p() == a[1].p() { base } else { a[0].p() };
                        if elem < base || elem + (last + 1) * size > base + total {
                            d.err(code::ILLEGAL_FUNCTION_CALL); // the array does not hold a value for every attribute
                        } else {
                            for k in 0..=last {
                                let at = (elem + k * size) as *const u8;
                                let v = if size == 2 { i32::from(at.cast::<i16>().read_unaligned()) } else { at.cast::<i32>().read_unaligned() };
                                if v != -1 {
                                    let r = gfx::palette::qb_gfx_palette(wp, k as u32, v as u32, 1);
                                    if r != 0 {
                                        d.err(r);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    None => d.err(code::ILLEGAL_FUNCTION_CALL),
                }
            }
            ids::SUB_GRAPHICS_GET | ids::SUB_GRAPHICS_PUT => {
                // element address and the bytes from there to the end of its array
                let ep = if name == "sub_graphics_get" { 4 } else { 2 };
                let elem = a[ep].p();
                let (base, total) = match ext {
                    Some(x) => x,
                    None => {
                        d.err(code::ILLEGAL_FUNCTION_CALL);
                        (0, 0)
                    }
                };
                let len = (base + total).saturating_sub(elem) as i32;
                if name == "sub_graphics_get" {
                    gerr(d, gfx::getput::qb_gfx_get(d.rp(), f32_(0), f32_(1), f32_(2), f32_(3), elem as *mut u8, len, u(6), i(7)));
                } else {
                    gerr(d, gfx::getput::qb_gfx_put(wp, f32_(0), f32_(1), elem as *const u8, len, i(4), u(5), i(6)));
                }
            }
            ids::SUB_FONT => d.font(i(0), i(1), i(2)),
            ids::FUNC_FONT => {
                let idx = if i(1) != 0 { d.resolve(i(0)) } else { Some(d.write_index) };
                out = Some(V::I(idx.map_or(0, |x| i64::from((*im(x)).font))));
            }
            ids::FUNC_FONTWIDTH | ids::FUNC_FONTHEIGHT => {
                let height = name == "func__fontheight";
                let v = if i(1) != 0 {
                    d.font_metric(i(0), height)
                } else {
                    let f = (*wp).font as usize;
                    if height { d.fontheight[f] } else { d.fontwidth[f] }
                };
                out = Some(V::I(v.into()));
            }
            ids::FUNC_LOADFONT => {
                // size: a DOUBLE argument truncated to int32, as QB64 passes it
                let v = d.loadfont(a[0].s(), f(1) as i32, a[2].s(), i(3));
                out = Some(V::I(v.into()));
            }
            ids::SUB_FREEFONT => d.freefont(i(0)),
            ids::FUNC_LOADIMAGE => {
                let v = d.loadimage(a[0].s(), i(1), i(2));
                out = Some(V::I(v.into()));
            }
            ids::FUNC_PRINTWIDTH => {
                let v = d.printwidth(cmem, a[0].s(), i(1), i(2));
                out = Some(V::I(v.into()));
            }
            ids::SCREENPRINT => {
                // one PRINT item: makefit (new line first when it does not fit), then print
                let mut h = VmHost { d, cmem };
                console::text::makefit(&mut h, a[0].s());
                console::text::print(&mut h, a[0].s(), false);
            }
            ids::SCREENNL => {
                let mut h = VmHost { d, cmem };
                console::text::print(&mut h, b"", true);
            }
            ids::SCREENZONE => {
                let mut h = VmHost { d, cmem };
                console::text::tab(&mut h);
            }
            ids::SCREENTAB | ids::SCREENSPC => {
                // As on stdout: past the line width of a text page QB takes the count MOD
                // the width; a graphics page has no column count here, so at most 32767
                // (QBasic's INTEGER argument). Unbounded, SPC(2000000000) printed for minutes.
                let wp = d.wp();
                let cols = if (*wp).text != 0 { i64::from((*wp).width).max(1) } else { 0 };
                let mut h = VmHost { d, cmem };
                let n = a[0].i().max(0);
                let n = if cols == 0 { n.min(32767) } else if n > cols { n % cols } else { n };
                if name == "SCREENSPC" {
                    console::text::print(&mut h, &vec![b' '; n.max(0) as usize], false);
                } else {
                    // As on stdout: a cursor already past column n moves to column n of the
                    // next line.
                    let pos = console::text::pos(&mut h) as i64;
                    if n > 0 && pos > n {
                        console::text::print(&mut h, b"", true);
                        console::text::print(&mut h, &vec![b' '; (n - 1) as usize], false);
                    } else if n > 0 && pos < n {
                        console::text::print(&mut h, &vec![b' '; (n - pos) as usize], false);
                    }
                }
            }
            ids::SUB_SETALPHA => {
                // (a, c, c2, image, passed): image passed = 2
                let t = if i(4) & 2 != 0 { d.resolve(i(3)) } else { Some(d.write_index) };
                if let Some(x) = t {
                    gerr(d, gfx::imgops::qb_gfx_setalpha(im(x), i(0), u(1), u(2), i(4)));
                }
            }
            ids::SUB_CLEARCOLOR => {
                // (c, image, passed): _NONE = 1, colour = 2, image = 4
                let t = if i(2) & 4 != 0 { d.resolve(i(1)) } else { Some(d.write_index) };
                if let Some(x) = t {
                    gerr(d, gfx::imgops::qb_gfx_clearcolor(im(x), u(0), i(2)));
                }
            }
            ids::FUNC_CLEARCOLOR => {
                let t = if i(1) != 0 { d.resolve(i(0)) } else { Some(d.write_index) };
                out = Some(V::I(match t {
                    None => 0,
                    Some(x) => {
                        let p = &*im(x);
                        if p.text != 0 {
                            -1
                        } else if p.compatible_mode == 32 {
                            0
                        } else {
                            i64::from(p.transparent_color)
                        }
                    }
                }));
            }
            ids::SUB_PUTIMAGE => {
                // (dx1, dy1, dx2, dy2, src, dst, sx1, sy1, sx2, sy2, passed); software surfaces only
                let mut passed = i(10);
                let s = if passed & 8 != 0 { d.resolve(i(4)) } else { Some(d.read_index) };
                let t = if passed & 32 != 0 { d.resolve(i(5)) } else { Some(d.write_index) };
                if let (Some(sx), Some(tx)) = (s, t) {
                    let sp = im(sx);
                    let mut tp = im(tx);
                    if (*sp).text != 0 || (*tp).text != 0 || ((*sp).bytes_per_pixel == 4 && (*tp).bytes_per_pixel == 1) {
                        gerr(d, 5);
                    } else {
                        let c = gfx::putimage::PutCoords { dx1: f(0), dy1: f(1), dx2: f(2), dy2: f(3), sx1: f(6), sy1: f(7), sx2: f(8), sy2: f(9) };
                        if let Some(err) = gfx::canvas::put(sx, tx, c, passed) {
                            gerr(d, err);
                            return Some(chk(d).map(|_| None));
                        }
                        gfx::canvas::settle(sx);
                        gfx::canvas::settle(tx);
                        let mut tmp = 0;
                        let mut src = sp;
                        if sx == tx {
                            // a surface cannot be put onto itself: through a temporary copy
                            tmp = d.copyimage(-(sx as i32), 0, 0);
                            passed |= 8;
                            // the copy can grow the image table and move it
                            tp = im(tx);
                            if tmp < 0 {
                                src = im((-tmp) as u32);
                            }
                        }
                        // tmp >= 0 with the same surface: the copy failed (error already set)
                        if sx != tx || tmp < 0 {
                            gerr(d, gfx::putimage::qb_gfx_putimage(src, tp, &c, passed));
                        }
                        if tmp < 0 {
                            d.freeimage(tmp, 1);
                        }
                    }
                }
            }
            ids::SUB_DEPTHBUFFER => {
                // (option 1 ON / 2 OFF / 3 LOCK / 4 _CLEAR, handle, passed): the depth
                // buffer the 3D form of _MAPTRIANGLE uses on that image (default: the
                // write page); 0/1 as in QB64 stand for the screen
                let target = if i(2) & 1 != 0 {
                    let h = i(1);
                    if h == 0 || h == 1 {
                        Some(d.write_index)
                    } else if h > 1 {
                        gerr(d, 5);
                        None
                    } else {
                        d.resolve(h)
                    }
                } else {
                    Some(d.write_index)
                };
                if let Some(x) = target {
                    match i(0) {
                        1 => {
                            d.depth_mode.insert(x, qb_runtime::raster::DEPTH_ON);
                        }
                        2 => {
                            d.depth_mode.insert(x, qb_runtime::raster::DEPTH_OFF);
                        }
                        3 => {
                            d.depth_mode.insert(x, qb_runtime::raster::DEPTH_LOCKED);
                        }
                        4 => {
                            if let Some(e) = d.depth.get_mut(&x) {
                                e.2.fill(f32::INFINITY);
                            }
                            qb_runtime::maptri3d::clear_depth(x);
                        }
                        _ => gerr(d, 5),
                    }
                }
            }
            ids::QBSUB_WIDTH => {
                d.width(cmem, i(0), i(1), i(2), i(3), i(4), i(5));
                // WIDTH LPRINT n (checked by width)
                if i(0) == 2 && i(5) == 1 && (1..=255).contains(&i(1)) {
                    rt.lprint.width = i(1) as usize;
                }
            }
            ids::SUB_TITLE => {
                d.title = a[0].s().to_vec();
                #[cfg(not(target_arch = "wasm32"))]
                if d.window {
                    super::window::set_title(&d.title);
                }
            }
            ids::FUNC_TITLE => out = Some(V::S(d.title.clone())),
            ids::SUB_DELAY => {}
            _ => {}
        }
    }
    let r = chk(&mut vm.rt().display);
    Some(r.map(|_| out))
}
