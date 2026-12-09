//! `_CLIPBOARD$` (read/write) and `_CLIPBOARDIMAGE` (read/write).
//!
//! Windows keeps the legacy formats byte for byte: text is `CF_TEXT` (raw
//! bytes, read up to the first NUL), images are `CF_BITMAP`. Linux and macOS
//! use `arboard`; the system clipboard there is UTF-8, so text that is not
//! valid UTF-8 is stored with U+FFFD replacements (documented deviation). When no
//! system clipboard is reachable (no display), a clipboard private to the
//! process is used instead, like legacy's `internal_clipboard`.
//!
//! Images are top-down BGRA pixels (`0xAARRGGBB` words);
//! images read from the clipboard always have alpha 255.

/// An image as top-down `0xAARRGGBB` pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

pub use platform::{get_image, get_text, set_image, set_text};

/// A zeroed pixel buffer for a clipboard image of `w` x `h` read from another program,
/// or None when no image surface can be that size (a side over
/// [`IMG_MAX_SIDE`](crate::gfx::registry::IMG_MAX_SIDE), more than `i32::MAX` bytes) or
/// memory is short. The size comes from outside the program: an infallible allocation
/// of a huge or corrupt size aborted the whole program.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn pixel_buffer(w: i64, h: i64) -> Option<Vec<u32>> {
    let side = i64::from(crate::gfx::registry::IMG_MAX_SIDE);
    if !(1..=side).contains(&w) || !(1..=side).contains(&h) || w * h * 4 > i64::from(i32::MAX) {
        return None;
    }
    let n = (w * h) as usize;
    let mut v = Vec::new();
    v.try_reserve_exact(n).ok()?;
    v.resize(n, 0);
    Some(v)
}

/// Clipboard text up to its first NUL, or the whole block when it has none.
#[cfg(any(windows, test))]
fn until_nul<T: Copy + Default + PartialEq>(block: &[T]) -> &[T] {
    let end = block.iter().position(|&c| c == T::default()).unwrap_or(block.len());
    &block[..end]
}

#[cfg(windows)]
mod platform {
    use super::Image;
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::DataExchange::*;
    use windows_sys::Win32::System::Memory::*;
    use windows_sys::Win32::System::Ole::{CF_BITMAP, CF_TEXT, CF_UNICODETEXT};

    /// Opens the clipboard, waiting up to about 100 ms while another program has it
    /// open: clipboard history and clipboard tools open it right after every change,
    /// and a single try lost the program's `_CLIPBOARD$ =` text now and then.
    fn open() -> bool {
        for k in 0..20 {
            // SAFETY: plain call; no owner window.
            if unsafe { OpenClipboard(null_mut()) } != 0 {
                return true;
            }
            if k < 19 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        false
    }

    /// Puts `text` on the clipboard (legacy `sub__clipboard`): UTF-8 text with
    /// letters outside ASCII as `CF_UNICODETEXT`, as the rest of the runtime reads
    /// text (as `CF_TEXT` it was read in the ANSI code page, so สวัสดี pasted as
    /// mojibake); other bytes as `CF_TEXT`, byte for byte as before.
    pub fn set_text(text: &[u8]) {
        let text = &text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())];
        let wide: Option<Vec<u16>> = (!text.is_ascii()).then(|| std::str::from_utf8(text).ok()).flatten().map(|s| s.encode_utf16().chain([0]).collect());
        // SAFETY: the global block is allocated with room for the text and a
        // NUL, filled while locked and handed to the clipboard.
        unsafe {
            if !open() {
                return;
            }
            EmptyClipboard();
            let (bytes, format) = match &wide {
                Some(w) => (std::slice::from_raw_parts(w.as_ptr().cast::<u8>(), w.len() * 2), CF_UNICODETEXT),
                None => (text, CF_TEXT),
            };
            let nul = if wide.is_some() { 0 } else { 1 };
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len() + nul);
            if !h.is_null() {
                let p = GlobalLock(h).cast::<u8>();
                // the block is the clipboard's only once SetClipboardData took it
                let mut given = false;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                    if nul == 1 {
                        *p.add(bytes.len()) = 0;
                    }
                    GlobalUnlock(h);
                    given = !SetClipboardData(u32::from(format), h).is_null();
                }
                if !given {
                    windows_sys::Win32::Foundation::GlobalFree(h);
                }
            }
            CloseClipboard();
        }
    }

    /// The clipboard text up to the first NUL (legacy `func__clipboard`): as UTF-8
    /// when the program that put it there gave Unicode text first (Explorer, Notepad,
    /// a browser: a copied Thai path became ?), else the `CF_TEXT` bytes as before.
    pub fn get_text() -> Vec<u8> {
        let mut out = Vec::new();
        // SAFETY: the clipboard block is only read while locked; CF_TEXT data
        // is NUL-terminated, CF_UNICODETEXT data NUL-terminated in u16 units.
        unsafe {
            if !open() {
                return out;
            }
            // formats come in the order they were put; the ones Windows makes from
            // them come after
            let mut f = 0;
            let mut first_text = 0u32;
            loop {
                f = EnumClipboardFormats(f);
                if f == 0 {
                    break;
                }
                if f == u32::from(CF_TEXT) || f == u32::from(CF_UNICODETEXT) {
                    first_text = f;
                    break;
                }
            }
            if first_text == u32::from(CF_UNICODETEXT) {
                let h = GetClipboardData(u32::from(CF_UNICODETEXT));
                if !h.is_null() {
                    let p = GlobalLock(h).cast::<u16>();
                    if !p.is_null() {
                        // the scan stops at the end of the block: another program may
                        // put text there without the NUL, and reading on ran past it
                        let block = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
                        out = String::from_utf16_lossy(super::until_nul(block)).into_bytes();
                        GlobalUnlock(h);
                    }
                }
            } else if IsClipboardFormatAvailable(u32::from(CF_TEXT)) != 0 {
                let h = GetClipboardData(u32::from(CF_TEXT));
                if !h.is_null() {
                    let p = GlobalLock(h).cast::<u8>();
                    if !p.is_null() {
                        let block = std::slice::from_raw_parts(p, GlobalSize(h));
                        out = super::until_nul(block).to_vec();
                        GlobalUnlock(h);
                    }
                }
            }
            CloseClipboard();
        }
        out
    }

    fn header(w: i32, h: i32) -> BITMAPINFO {
        // SAFETY: BITMAPINFO is plain data.
        let mut bi: BITMAPINFO = unsafe { zeroed() };
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = h; // negative: top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        bi
    }

    /// Puts a screen-compatible `CF_BITMAP` copy of the image on the
    /// clipboard (legacy `sub__clipboardimage`).
    pub fn set_image(img: &Image) {
        let (w, h) = (img.width, img.height);
        // SAFETY: GDI objects are created and released here; the DIB section
        // holds w*h 32-bit pixels. The bitmap given to the clipboard belongs
        // to the system afterwards and is not deleted.
        unsafe {
            let hdc = GetDC(null_mut());
            let bi = header(w, -h);
            let mut bits: *mut std::ffi::c_void = null_mut();
            let dib = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() || bits.is_null() {
                ReleaseDC(null_mut(), hdc);
                return;
            }
            // the section holds w*h pixels, whatever the image's pixel list says
            let n = img.pixels.len().min(w.max(0) as usize * h.max(0) as usize);
            std::ptr::copy_nonoverlapping(img.pixels.as_ptr(), bits.cast::<u32>(), n);
            let copy = CreateCompatibleBitmap(hdc, w, h);
            let dst = CreateCompatibleDC(hdc);
            let src = CreateCompatibleDC(hdc);
            let old_dst = SelectObject(dst, copy);
            let old_src = SelectObject(src, dib);
            BitBlt(dst, 0, 0, w, h, src, 0, 0, SRCCOPY);
            SelectObject(dst, old_dst);
            SelectObject(src, old_src);
            DeleteDC(dst);
            DeleteDC(src);
            ReleaseDC(null_mut(), hdc);
            DeleteObject(dib);
            if open() {
                EmptyClipboard();
                if SetClipboardData(u32::from(CF_BITMAP), copy).is_null() {
                    DeleteObject(copy);
                }
                CloseClipboard();
            } else {
                DeleteObject(copy);
            }
        }
    }

    /// The `CF_BITMAP` image as 32-bit pixels with alpha 255 (legacy
    /// `func__clipboardimage`).
    pub fn get_image() -> Option<Image> {
        // SAFETY: the clipboard-owned bitmap is only read while the clipboard
        // is open; GetDIBits writes at most w*h pixels.
        unsafe {
            if !open() {
                return None;
            }
            let mut result = None;
            if IsClipboardFormatAvailable(u32::from(CF_BITMAP)) != 0 {
                let bitmap = GetClipboardData(u32::from(CF_BITMAP));
                let mut info: BITMAP = zeroed();
                GetObjectW(bitmap, size_of::<BITMAP>() as i32, (&mut info as *mut BITMAP).cast());
                let (w, h) = (info.bmWidth, info.bmHeight);
                if let Some(mut px) = super::pixel_buffer(i64::from(w), i64::from(h)) {
                    let mut bi = header(w, -h);
                    let hdc = GetDC(null_mut());
                    GetDIBits(hdc, bitmap, 0, h as u32, px.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
                    ReleaseDC(null_mut(), hdc);
                    for p in &mut px {
                        *p |= 0xFF00_0000;
                    }
                    result = Some(Image { width: w, height: h, pixels: px });
                }
            }
            CloseClipboard();
            result
        }
    }
}

#[cfg(all(not(windows), not(target_arch = "wasm32")))]
mod platform {
    use super::Image;
    use std::sync::Mutex;

    enum Backend {
        System(arboard::Clipboard),
        /// No display: a clipboard private to this process.
        Private { text: Vec<u8>, image: Option<Image> },
    }

    static CLIP: Mutex<Option<Backend>> = Mutex::new(None);

    fn with<T>(f: impl FnOnce(&mut Backend) -> T) -> T {
        let mut guard = CLIP.lock().unwrap_or_else(|e| e.into_inner());
        let backend = guard.get_or_insert_with(|| match arboard::Clipboard::new() {
            Ok(c) => Backend::System(c),
            Err(_) => Backend::Private { text: Vec::new(), image: None },
        });
        f(backend)
    }

    fn until_nul(b: &[u8]) -> &[u8] {
        &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]
    }

    pub fn set_text(text: &[u8]) {
        with(|b| match b {
            Backend::System(c) => {
                let _ = c.set_text(String::from_utf8_lossy(text).into_owned());
            }
            Backend::Private { text: t, .. } => *t = text.to_vec(),
        })
    }

    pub fn get_text() -> Vec<u8> {
        with(|b| match b {
            Backend::System(c) => c.get_text().map(|s| until_nul(s.as_bytes()).to_vec()).unwrap_or_default(),
            Backend::Private { text, .. } => until_nul(text).to_vec(),
        })
    }

    pub fn set_image(img: &Image) {
        with(|b| match b {
            Backend::System(c) => {
                let bytes: Vec<u8> = img
                    .pixels
                    .iter()
                    .flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8])
                    .collect();
                let _ = c.set_image(arboard::ImageData {
                    width: img.width as usize,
                    height: img.height as usize,
                    bytes: bytes.into(),
                });
            }
            Backend::Private { image, .. } => *image = Some(img.clone()),
        })
    }

    pub fn get_image() -> Option<Image> {
        with(|b| match b {
            Backend::System(c) => {
                let data = c.get_image().ok()?;
                // `as i32` of a size past 2^31 from another program wrapped negative
                let (w, h) = (i64::try_from(data.width).ok()?, i64::try_from(data.height).ok()?);
                let mut pixels = super::pixel_buffer(w, h)?;
                for (out, p) in pixels.iter_mut().zip(data.bytes.as_chunks::<4>().0) {
                    *out = 0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]);
                }
                Some(Image { width: w as i32, height: h as i32, pixels })
            }
            Backend::Private { image, .. } => image.clone().map(|mut i| {
                i.pixels.iter_mut().for_each(|p| *p |= 0xFF00_0000);
                i
            }),
        })
    }
}

/// Browser build: no system clipboard reachable synchronously, so
/// the clipboard is private to the page.
#[cfg(target_arch = "wasm32")]
mod platform {
    use super::Image;
    use std::sync::Mutex;

    static CLIP: Mutex<(Vec<u8>, Option<Image>)> = Mutex::new((Vec::new(), None));

    fn with<T>(f: impl FnOnce(&mut (Vec<u8>, Option<Image>)) -> T) -> T {
        f(&mut CLIP.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn set_text(text: &[u8]) {
        with(|c| c.0 = text.to_vec());
    }

    pub fn get_text() -> Vec<u8> {
        with(|c| c.0[..c.0.iter().position(|&b| b == 0).unwrap_or(c.0.len())].to_vec())
    }

    pub fn set_image(img: &Image) {
        with(|c| c.1 = Some(img.clone()));
    }

    pub fn get_image() -> Option<Image> {
        with(|c| c.1.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_text_stops_at_the_end_of_its_block() {
        assert_eq!(until_nul(b"ab\0cd"), b"ab");
        assert_eq!(until_nul(b"abc"), b"abc", "no NUL: the block's size ends it");
        assert_eq!(until_nul::<u16>(&[0x41, 0x42]), &[0x41, 0x42]);
        assert_eq!(until_nul::<u8>(&[]), b"");
    }

    #[test]
    fn foreign_image_sizes_are_checked_before_allocating() {
        assert_eq!(pixel_buffer(4, 3).map(|v| v.len()), Some(12));
        assert_eq!(pixel_buffer(65535, 1).map(|v| v.len()), Some(65535));
        for (w, h) in [(0, 5), (5, 0), (-1, 5), (65536, 1), (1, 1 << 31), (65535, 65535), (i64::MAX, i64::MAX)] {
            assert!(pixel_buffer(w, h).is_none(), "{w} x {h}");
        }
    }

    /// One test touches the real clipboard so nothing runs concurrently with
    /// it. The user's text is put back afterwards. Without a desktop session
    /// (CI service accounts, headless Linux) the private clipboard is used,
    /// and the same assertions hold.
    #[test]
    fn clipboard_round_trips() {
        let saved = get_text();

        set_text(b"QBNex clipboard test");
        assert_eq!(get_text(), b"QBNex clipboard test");
        set_text(b"");
        assert_eq!(get_text(), b"");
        set_text(b"line 1\r\nline 2\t!");
        assert_eq!(get_text(), b"line 1\r\nline 2\t!");
        set_text(b"ab\0cd");
        assert_eq!(get_text(), b"ab", "text ends at the first NUL");
        #[cfg(windows)]
        {
            set_text(b"caf\xe9 \xa9");
            assert_eq!(get_text(), b"caf\xe9 \xa9", "CF_TEXT keeps bytes");
        }
        // UTF-8 text goes both ways unchanged (CF_UNICODETEXT on Windows)
        set_text("สวัสดี D:\\งาน\\a.txt".as_bytes());
        assert_eq!(get_text(), "สวัสดี D:\\งาน\\a.txt".as_bytes());

        let pixels: Vec<u32> = (0..12u32).map(|i| 0xFF00_0000 | (i * 0x0010_2030)).collect();
        let img = Image { width: 4, height: 3, pixels };
        set_image(&img);
        if let Some(got) = get_image() {
            assert_eq!(got, img);
            assert_eq!(get_image(), Some(img.clone()), "a second read still works");
        } else {
            eprintln!("clipboard image unavailable here; skipped image assertions");
        }
        set_image(&Image { width: 1, height: 1, pixels: vec![0x0012_3456] });
        if let Some(got) = get_image() {
            assert_eq!(got.pixels, [0xFF12_3456], "alpha is forced to 255");
        }

        set_text(&saved);
    }
}
