//! `_SCREENIMAGE`, `_SCREENCLICK` and `_SCREENPRINT`: desktop capture and
//! synthetic mouse/keyboard input.
//!
//! The event sequences are computed by pure functions (`win_*`, `mac_*`,
//! `screen_region`) that reproduce QB64 exactly, quirks included. Thin
//! platform layers send them:
//!
//! | | Windows | macOS | Linux (X11) |
//! | --- | --- | --- | --- |
//! | `_SCREENIMAGE` | GDI `BitBlt` + `GetDIBits` | `CGDisplayCreateImageForRect` | `XGetImage` of the root window |
//! | `_SCREENCLICK` | `SendInput` | CoreGraphics mouse events | XTest motion + button events |
//! | `_SCREENPRINT` | `SendInput` + `VkKeyScanA` | CoreGraphics key events | XTest key events |
//!
//! On Linux libX11 and libXtst are loaded at run time (x11-dl), so a program
//! still starts where they are missing. Without an X server (no `DISPLAY`,
//! for example a Wayland session without XWayland), or when macOS refuses the
//! capture, they behave as QB64 does off Windows: `_SCREENIMAGE` gives a blank
//! image and `_SCREENCLICK`/`_SCREENPRINT` do nothing.

/// `INPUT_MOUSE` flags, as the Win32 API defines them.
pub const MOUSEEVENTF_MOVE: u32 = 0x0001;
pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
pub const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
pub const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
pub const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
pub const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
pub const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;

/// Windows virtual keys used by `_SCREENPRINT`.
pub const VK_BACK: u16 = 0x08;
pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_SHIFT: u16 = 0x10;
pub const VK_CONTROL: u16 = 0x11;
pub const VK_PRIOR: u16 = 0x21;
pub const VK_NEXT: u16 = 0x22;
pub const VK_END: u16 = 0x23;
pub const VK_HOME: u16 = 0x24;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_INSERT: u16 = 0x2D;
pub const VK_DELETE: u16 = 0x2E;

/// One `SendInput` mouse record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mouse {
    pub flags: u32,
    pub dx: i32,
    pub dy: i32,
}

/// One `SendInput` keyboard record (`KEYEVENTF_KEYUP` when `up`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinKey {
    pub vk: u16,
    pub up: bool,
}

/// CoreGraphics event flags set with `CGEventSetFlags`.
pub const CG_FLAG_SHIFT: u64 = 0x0002_0000;
pub const CG_FLAG_COMMAND: u64 = 0x0010_0000;

/// One `CGEventCreateKeyboardEvent` + `CGEventPost` (flags 0: not set).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacKey {
    pub code: u16,
    pub down: bool,
    pub flags: u64,
}

/// One CoreGraphics left-button event at a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacClick {
    pub x: i32,
    pub y: i32,
    pub down: bool,
}

pub const MACVK_TAB: u16 = 0x30;
pub const MACVK_COMMAND: u16 = 0x37;
pub const MACVK_SHIFT: u16 = 0x38;
pub const MACVK_HELP: u16 = 0x72;
pub const MACVK_HOME: u16 = 0x73;
pub const MACVK_PAGE_UP: u16 = 0x74;
pub const MACVK_FORWARD_DELETE: u16 = 0x75;
pub const MACVK_END: u16 = 0x77;
pub const MACVK_PAGE_DOWN: u16 = 0x79;
pub const MACVK_LEFT_ARROW: u16 = 0x7B;
pub const MACVK_RIGHT_ARROW: u16 = 0x7C;
pub const MACVK_DOWN_ARROW: u16 = 0x7D;
pub const MACVK_UP_ARROW: u16 = 0x7E;

/// Legacy `ASCII_TO_MACVK`: key code in the high byte, ASCII value in the low
/// 7 bits (0 = no key), bit 7 = SHIFT needed.
#[rustfmt::skip]
pub static ASCII_TO_MACVK: [u16; 256] = [
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x3308, 0x3009, 0x0000, 0x0000, 0x0000, 0x240D, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x351B, 0x0000, 0x0000, 0x0000, 0x0000,
    0x3120, 0x12A1, 0x27A2, 0x14A3, 0x15A4, 0x17A5, 0x1AA6, 0x2727,
    0x19A8, 0x1DA9, 0x1CAA, 0x18AB, 0x2B2C, 0x1B2D, 0x2F2E, 0x2C2F,
    0x1D30, 0x1231, 0x1332, 0x1433, 0x1534, 0x1735, 0x1636, 0x1A37,
    0x1C38, 0x1939, 0x29BA, 0x293B, 0x2BBC, 0x183D, 0x2FBE, 0x2CBF,
    0x13C0, 0x00C1, 0x0BC2, 0x08C3, 0x02C4, 0x0EC5, 0x03C6, 0x05C7,
    0x04C8, 0x22C9, 0x26CA, 0x28CB, 0x25CC, 0x2ECD, 0x2DCE, 0x1FCF,
    0x23D0, 0x0CD1, 0x0FD2, 0x01D3, 0x11D4, 0x20D5, 0x09D6, 0x0DD7,
    0x07D8, 0x10D9, 0x06DA, 0x215B, 0x2A5C, 0x1E5D, 0x16DE, 0x1BDF,
    0x3260, 0x0061, 0x0B62, 0x0863, 0x0264, 0x0E65, 0x0366, 0x0567,
    0x0468, 0x2269, 0x266A, 0x286B, 0x256C, 0x2E6D, 0x2D6E, 0x1F6F,
    0x2370, 0x0C71, 0x0F72, 0x0173, 0x1174, 0x2075, 0x0976, 0x0D77,
    0x0778, 0x1079, 0x067A, 0x21FB, 0x2AFC, 0x1EFD, 0x32FE, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
];

/// `_SCREENIMAGE` capture rectangle `(x, y, width, height)` on a screen of
/// `screen_w` x `screen_h` pixels. Only the far edges are clipped when a
/// region is given (legacy behaviour).
pub fn screen_region(screen_w: i32, screen_h: i32, x1: i32, y1: i32, x2: i32, y2: i32, passed: bool) -> (i32, i32, i32, i32) {
    if !passed {
        return (0, 0, screen_w, screen_h);
    }
    let (x1, y1) = (x1.max(0), y1.max(0));
    let (x2, y2) = (x2.min(screen_w - 1), y2.min(screen_h - 1));
    // In i64: a far edge near i32::MIN wrapped to a huge positive size, which the
    // callers' "size <= 0" check let through to a capture of gigabytes.
    let size = |lo: i32, hi: i32| (i64::from(hi) - i64::from(lo) + 1).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    (x1, y1, size(x1, x2), size(y1, y2))
}

/// `_SCREENCLICK x, y[, button]` on Windows.
pub fn win_screenclick(x: i32, y: i32, button: i32, passed: bool, screen_w: i32, screen_h: i32) -> Vec<Mouse> {
    // Legacy: fx = x * (65535.0f / width), stored into a LONG (truncation).
    let scale = |v: i32, size: i32| (f64::from(v) * (65535.0f64 / f64::from(size))) as i32;
    let m = |flags| Mouse { flags, dx: 0, dy: 0 };
    // (legacy also pressed the left button before the requested one and never
    // released it: `_SCREENCLICK x, y, 2` left the left button held down)
    let mut ev = vec![Mouse { flags: MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE, dx: scale(x, screen_w), dy: scale(y, screen_h) }];
    if passed {
        let (down, up) = match button {
            1 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            2 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            3 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => (0, 0),
        };
        ev.extend([m(down), m(up)]);
    } else {
        ev.extend([m(MOUSEEVENTF_LEFTDOWN), m(MOUSEEVENTF_LEFTUP)]);
    }
    ev
}

/// `_SCREENCLICK` on macOS: left button down and up (the button is ignored).
pub fn mac_screenclick(x: i32, y: i32) -> Vec<MacClick> {
    vec![MacClick { x, y, down: true }, MacClick { x, y, down: false }]
}

/// `_SCREENPRINT text$` on Windows. `vk_key_scan` is `VkKeyScanA`.
pub fn win_screenprint(txt: &[u8], vk_key_scan: impl Fn(u8) -> i16) -> Vec<WinKey> {
    let mut ev = Vec::new();
    let tap = |ev: &mut Vec<WinKey>, vk| ev.extend([WinKey { vk, up: false }, WinKey { vk, up: true }]);
    let held = |ev: &mut Vec<WinKey>, modifier, vk| {
        ev.push(WinKey { vk: modifier, up: false });
        tap(ev, vk);
        ev.push(WinKey { vk: modifier, up: true });
    };
    let mut i = 0;
    while i < txt.len() {
        let c = txt[i];
        match c {
            9 => tap(&mut ev, VK_TAB),
            8 => tap(&mut ev, VK_BACK),
            13 => tap(&mut ev, VK_RETURN),
            1..=26 => held(&mut ev, VK_CONTROL, (vk_key_scan(64 + c) & 255) as u16),
            0 => {
                if i + 1 < txt.len() {
                    i += 1;
                    let vk = match txt[i] {
                        15 => {
                            held(&mut ev, VK_SHIFT, VK_TAB);
                            None
                        }
                        75 => Some(VK_LEFT),
                        77 => Some(VK_RIGHT),
                        72 => Some(VK_UP),
                        80 => Some(VK_DOWN),
                        82 => Some(VK_INSERT),
                        71 => Some(VK_HOME),
                        83 => Some(VK_DELETE),
                        79 => Some(VK_END),
                        81 => Some(VK_NEXT),
                        73 => Some(VK_PRIOR),
                        _ => None,
                    };
                    if let Some(vk) = vk {
                        tap(&mut ev, vk);
                    }
                }
            }
            32..=126 => {
                let x = vk_key_scan(c);
                let vk = (x & 255) as u16;
                if (x >> 8) & 1 != 0 {
                    held(&mut ev, VK_SHIFT, vk);
                } else {
                    tap(&mut ev, vk);
                }
            }
            _ => {}
        }
        i += 1;
    }
    ev
}

/// `_SCREENPRINT text$` on macOS.
pub fn mac_screenprint(txt: &[u8]) -> Vec<MacKey> {
    let mut ev = Vec::new();
    let tap = |ev: &mut Vec<MacKey>, code| {
        ev.extend([MacKey { code, down: true, flags: 0 }, MacKey { code, down: false, flags: 0 }]);
    };
    let held = |ev: &mut Vec<MacKey>, modifier, code, flags| {
        ev.extend([
            MacKey { code: modifier, down: true, flags: 0 },
            MacKey { code, down: true, flags },
            MacKey { code, down: false, flags: 0 },
            MacKey { code: modifier, down: false, flags: 0 },
        ]);
    };
    let mut i = 0;
    while i < txt.len() {
        let c = txt[i];
        if (1..=26).contains(&c) && c != 8 && c != 9 && c != 13 {
            // COMMAND replaces CONTROL on macOS.
            held(&mut ev, MACVK_COMMAND, ASCII_TO_MACVK[usize::from(c) + 96] >> 8, CG_FLAG_COMMAND);
        } else if c == 0 {
            if i + 1 < txt.len() {
                i += 1;
                let code = match txt[i] {
                    15 => {
                        held(&mut ev, MACVK_SHIFT, MACVK_TAB, CG_FLAG_SHIFT);
                        None
                    }
                    75 => Some(MACVK_LEFT_ARROW),
                    77 => Some(MACVK_RIGHT_ARROW),
                    72 => Some(MACVK_UP_ARROW),
                    80 => Some(MACVK_DOWN_ARROW),
                    82 => Some(MACVK_HELP),
                    71 => Some(MACVK_HOME),
                    83 => Some(MACVK_FORWARD_DELETE),
                    79 => Some(MACVK_END),
                    81 => Some(MACVK_PAGE_DOWN),
                    73 => Some(MACVK_PAGE_UP),
                    _ => None,
                };
                if let Some(code) = code {
                    tap(&mut ev, code);
                }
            }
        } else {
            let x = ASCII_TO_MACVK[usize::from(c)];
            if x & 127 != 0 {
                if x & 128 != 0 {
                    held(&mut ev, MACVK_SHIFT, x >> 8, CG_FLAG_SHIFT);
                } else {
                    tap(&mut ev, x >> 8);
                }
            }
        }
        i += 1;
    }
    ev
}

/// X11 keysyms used by `_SCREENPRINT` (printable ASCII keysyms equal the character).
pub const XK_BACKSPACE: u32 = 0xFF08;
pub const XK_TAB: u32 = 0xFF09;
pub const XK_RETURN: u32 = 0xFF0D;
pub const XK_HOME: u32 = 0xFF50;
pub const XK_LEFT: u32 = 0xFF51;
pub const XK_UP: u32 = 0xFF52;
pub const XK_RIGHT: u32 = 0xFF53;
pub const XK_DOWN: u32 = 0xFF54;
pub const XK_PRIOR: u32 = 0xFF55;
pub const XK_NEXT: u32 = 0xFF56;
pub const XK_END: u32 = 0xFF57;
pub const XK_INSERT: u32 = 0xFF63;
pub const XK_SHIFT_L: u32 = 0xFFE1;
pub const XK_CONTROL_L: u32 = 0xFFE3;
pub const XK_DELETE: u32 = 0xFFFF;

/// One key event: an XTest keycode (`XTestFakeKeyEvent`), or a keysym for the
/// desktop portal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XKey<K = u8> {
    pub code: K,
    pub down: bool,
}

/// `_SCREENCLICK` on X11: the X button to press, or none (only the pointer
/// moves) for a button other than 1-3, as on Windows. QB numbers the buttons
/// left, right, middle; X numbers them left, middle, right.
pub fn x11_screenclick(button: i32, passed: bool) -> Option<u32> {
    if !passed {
        return Some(1);
    }
    match button {
        1 => Some(1),
        2 => Some(3),
        3 => Some(2),
        _ => None,
    }
}

/// `_SCREENPRINT text$` on X11, with the same keys as on Windows. `lookup`
/// gives the keycode that types a keysym and whether SHIFT is needed for it
/// on the current keyboard layout; keys it cannot find are left out.
pub fn x11_screenprint<K: Copy>(txt: &[u8], lookup: impl Fn(u32) -> Option<(K, bool)>) -> Vec<XKey<K>> {
    let mut ev = Vec::new();
    let code = |sym| lookup(sym).map(|(c, _)| c);
    let tap = |ev: &mut Vec<XKey<K>>, code: K| ev.extend([XKey { code, down: true }, XKey { code, down: false }]);
    let held = |ev: &mut Vec<XKey<K>>, modifier: Option<K>, key: Option<K>| {
        if let (Some(m), Some(k)) = (modifier, key) {
            ev.push(XKey { code: m, down: true });
            tap(ev, k);
            ev.push(XKey { code: m, down: false });
        }
    };
    let mut i = 0;
    while i < txt.len() {
        let c = txt[i];
        let sym = match c {
            9 => Some(XK_TAB),
            8 => Some(XK_BACKSPACE),
            13 => Some(XK_RETURN),
            1..=26 => {
                // CTRL + the letter's unshifted key
                held(&mut ev, code(XK_CONTROL_L), code(96 + u32::from(c)));
                None
            }
            0 => {
                let mut sym = None;
                if i + 1 < txt.len() {
                    i += 1;
                    sym = match txt[i] {
                        15 => {
                            held(&mut ev, code(XK_SHIFT_L), code(XK_TAB));
                            None
                        }
                        75 => Some(XK_LEFT),
                        77 => Some(XK_RIGHT),
                        72 => Some(XK_UP),
                        80 => Some(XK_DOWN),
                        82 => Some(XK_INSERT),
                        71 => Some(XK_HOME),
                        83 => Some(XK_DELETE),
                        79 => Some(XK_END),
                        81 => Some(XK_NEXT),
                        73 => Some(XK_PRIOR),
                        _ => None,
                    };
                }
                sym
            }
            32..=126 => match lookup(u32::from(c)) {
                Some((k, true)) => {
                    held(&mut ev, code(XK_SHIFT_L), Some(k));
                    None
                }
                Some((k, false)) => {
                    tap(&mut ev, k);
                    None
                }
                None => None,
            },
            _ => None,
        };
        if let Some(k) = sym.and_then(code) {
            tap(&mut ev, k);
        }
        i += 1;
    }
    ev
}

/// Scales the bits of `pixel` under `mask` to 0-255 (an `XImage` colour channel).
pub fn mask_channel(pixel: u64, mask: u64) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let bits = (mask >> shift).count_ones();
    let v = (pixel & mask) >> shift;
    let v = if bits >= 8 { v >> (bits - 8) } else { v * 255 / ((1u64 << bits) - 1) };
    v as u32
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetDesktopWindow, GetWindowRect};

    pub fn desktop_size() -> (i32, i32) {
        // SAFETY: plain Win32 calls with a local RECT.
        unsafe {
            let mut r: RECT = zeroed();
            GetWindowRect(GetDesktopWindow(), &mut r);
            (r.right - r.left, r.bottom - r.top)
        }
    }

    fn send(input: &INPUT) {
        // SAFETY: one fully initialised INPUT record.
        unsafe { SendInput(1, input, size_of::<INPUT>() as i32) };
    }

    pub fn send_mouse(events: &[Mouse]) {
        for e in events {
            // SAFETY: INPUT is plain data; zero is a valid bit pattern.
            let mut input: INPUT = unsafe { zeroed() };
            input.r#type = INPUT_MOUSE;
            input.Anonymous.mi.dwFlags = e.flags;
            input.Anonymous.mi.dx = e.dx;
            input.Anonymous.mi.dy = e.dy;
            send(&input);
        }
    }

    pub fn send_keys(events: &[WinKey]) {
        for e in events {
            // SAFETY: INPUT is plain data; zero is a valid bit pattern.
            let mut input: INPUT = unsafe { zeroed() };
            input.r#type = INPUT_KEYBOARD;
            input.Anonymous.ki.wVk = e.vk;
            input.Anonymous.ki.dwFlags = if e.up { KEYEVENTF_KEYUP } else { 0 };
            send(&input);
        }
    }

    pub fn vk_key_scan(c: u8) -> i16 {
        // SAFETY: plain Win32 call.
        unsafe { VkKeyScanA(c as i8) }
    }

    /// Captures a desktop rectangle as top-down BGRA pixels with alpha 255.
    pub fn capture(x: i32, y: i32, w: i32, h: i32) -> Vec<u32> {
        let mut px = vec![0u32; (w as usize) * (h as usize)];
        // SAFETY: GDI objects are created and released locally; GetDIBits
        // writes at most w*h 32-bit pixels into `px`.
        unsafe {
            let hdc = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(hdc);
            let bitmap = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(mem, bitmap);
            BitBlt(mem, 0, 0, w, h, hdc, x, y, SRCCOPY);
            SelectObject(mem, old);
            let mut bi: BITMAPINFO = zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h; // top-down
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            GetDIBits(mem, bitmap, 0, h as u32, px.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
            DeleteObject(bitmap);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), hdc);
        }
        for p in &mut px {
            *p |= 0xFF00_0000; // legacy: _SETALPHA 255
        }
        px
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGPoint,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayBounds(display: u32) -> CGRect;
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: *mut c_void, info: u32) -> *mut c_void;
        fn CGContextDrawImage(ctx: *mut c_void, rect: CGRect, image: *mut c_void);
        fn CGContextRelease(ctx: *mut c_void);
        fn CGImageRelease(image: *mut c_void);
        fn CGEventSourceCreate(state: i32) -> *mut c_void;
        fn CGEventCreateKeyboardEvent(src: *mut c_void, key: u16, down: bool) -> *mut c_void;
        fn CGEventCreateMouseEvent(src: *mut c_void, kind: u32, at: CGPoint, button: u32) -> *mut c_void;
        fn CGEventSetFlags(e: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, e: *mut c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    const COMBINED_SESSION_STATE: i32 = 0;
    const HID_EVENT_TAP: u32 = 0;
    const ANNOTATED_SESSION_EVENT_TAP: u32 = 2;
    const LEFT_MOUSE_DOWN: u32 = 1;
    const LEFT_MOUSE_UP: u32 = 2;

    pub fn send_keys(events: &[MacKey]) {
        // SAFETY: CoreGraphics objects are created, posted and released here.
        unsafe {
            let es = CGEventSourceCreate(COMBINED_SESSION_STATE);
            for k in events {
                let e = CGEventCreateKeyboardEvent(es, k.code, k.down);
                if e.is_null() {
                    continue;
                }
                if k.flags != 0 {
                    CGEventSetFlags(e, k.flags);
                }
                CGEventPost(ANNOTATED_SESSION_EVENT_TAP, e);
                CFRelease(e);
            }
            if !es.is_null() {
                CFRelease(es);
            }
        }
    }

    pub fn send_clicks(events: &[MacClick]) {
        // SAFETY: as above.
        unsafe {
            for c in events {
                let kind = if c.down { LEFT_MOUSE_DOWN } else { LEFT_MOUSE_UP };
                let e = CGEventCreateMouseEvent(std::ptr::null_mut(), kind, CGPoint { x: c.x as f64, y: c.y as f64 }, 0);
                if e.is_null() {
                    continue;
                }
                CGEventPost(HID_EVENT_TAP, e);
                CFRelease(e);
            }
        }
    }

    /// Size of the main display in points.
    pub fn desktop_size() -> (i32, i32) {
        // SAFETY: plain CoreGraphics calls.
        let r = unsafe { CGDisplayBounds(CGMainDisplayID()) };
        (r.size.x as i32, r.size.y as i32)
    }

    type CreateImageForRect = unsafe extern "C" fn(u32, CGRect) -> *mut c_void;

    /// Captures a rectangle of the main display (in points) as `w` x `h`
    /// top-down BGRA pixels with alpha 255. `CGDisplayCreateImageForRect` is
    /// looked up at run time, as newer SDKs no longer declare it; `None` when
    /// it is gone or the capture is refused.
    pub fn capture(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u32>> {
        // kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little: B, G, R, X in memory
        const BGRX: u32 = 6 | (2 << 12);
        // SAFETY: dlsym on the default namespace (CoreGraphics is linked); the
        // bitmap context writes at most w*h 32-bit pixels into `px`, and every
        // CoreGraphics object is released here.
        unsafe {
            let sym = libc::dlsym(libc::RTLD_DEFAULT, c"CGDisplayCreateImageForRect".as_ptr());
            if sym.is_null() {
                return None;
            }
            let create: CreateImageForRect = std::mem::transmute(sym);
            let rect = |x: i32, y: i32| CGRect { origin: CGPoint { x: x as f64, y: y as f64 }, size: CGPoint { x: w as f64, y: h as f64 } };
            let image = create(CGMainDisplayID(), rect(x, y));
            if image.is_null() {
                return None;
            }
            let mut px = vec![0u32; (w as usize) * (h as usize)];
            let space = CGColorSpaceCreateDeviceRGB();
            let ctx = CGBitmapContextCreate(px.as_mut_ptr().cast(), w as usize, h as usize, 8, w as usize * 4, space, BGRX);
            if !ctx.is_null() {
                // scaled to w x h points on a Retina display
                CGContextDrawImage(ctx, rect(0, 0), image);
                CGContextRelease(ctx);
            }
            CGColorSpaceRelease(space);
            CGImageRelease(image);
            if ctx.is_null() {
                return None;
            }
            for p in &mut px {
                *p |= 0xFF00_0000;
            }
            Some(px)
        }
    }
}

#[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
mod platform {
    use super::*;
    use std::os::raw::{c_int, c_ulong};
    use std::sync::OnceLock;
    use x11_dl::xlib::{Display, Xlib};
    // (x11-dl names its XTest function table `Xf86vmode`)
    use x11_dl::xtest::Xf86vmode as XTest;

    const Z_PIXMAP: c_int = 2;
    const ALL_PLANES: c_ulong = !0;
    const CURRENT_TIME: c_ulong = 0;

    fn xlib() -> Option<&'static Xlib> {
        static LIB: OnceLock<Option<Xlib>> = OnceLock::new();
        LIB.get_or_init(|| Xlib::open().ok()).as_ref()
    }

    fn xtest() -> Option<&'static XTest> {
        static LIB: OnceLock<Option<XTest>> = OnceLock::new();
        LIB.get_or_init(|| XTest::open().ok()).as_ref()
    }

    /// A connection to the X server that `DISPLAY` names, closed on drop.
    /// None without libX11 or without an X server (a Wayland session
    /// without XWayland).
    pub struct Conn {
        x: &'static Xlib,
        dpy: *mut Display,
    }

    impl Conn {
        pub fn open() -> Option<Self> {
            let x = xlib()?;
            // SAFETY: XOpenDisplay(NULL) reads DISPLAY; a null result is checked.
            let dpy = unsafe { (x.XOpenDisplay)(std::ptr::null()) };
            // not then_some: that builds the Conn first, and dropping one with a null
            // display would close it
            if dpy.is_null() { None } else { Some(Conn { x, dpy }) }
        }

        pub fn screen_size(&self) -> (i32, i32) {
            // SAFETY: `dpy` is an open display.
            unsafe {
                let s = (self.x.XDefaultScreen)(self.dpy);
                ((self.x.XDisplayWidth)(self.dpy, s), (self.x.XDisplayHeight)(self.dpy, s))
            }
        }

        /// Captures a rectangle of the root window as top-down BGRA pixels
        /// with alpha 255. The rectangle must lie inside the screen: X
        /// reports anything else as a fatal BadMatch error.
        // (c_ulong is u64 only on 64-bit Linux: the casts are needed elsewhere)
        #[allow(clippy::unnecessary_cast)]
        pub fn capture(&self, x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u32>> {
            // SAFETY: `dpy` is open; the XImage is read inside its bounds
            // through its own get_pixel and freed through its own destroy_image.
            unsafe {
                let root = (self.x.XDefaultRootWindow)(self.dpy);
                let img = (self.x.XGetImage)(self.dpy, root, x, y, w as u32, h as u32, ALL_PLANES, Z_PIXMAP);
                if img.is_null() {
                    return None;
                }
                let im = &*img;
                let px = im.funcs.get_pixel.map(|get| {
                    let (r, g, b) = (im.red_mask as u64, im.green_mask as u64, im.blue_mask as u64);
                    let mut px = Vec::with_capacity((w as usize) * (h as usize));
                    for row in 0..h.min(im.height) {
                        for col in 0..w.min(im.width) {
                            let p = get(img, col, row) as u64;
                            px.push(0xFF00_0000 | mask_channel(p, r) << 16 | mask_channel(p, g) << 8 | mask_channel(p, b));
                        }
                    }
                    px
                });
                if let Some(destroy) = im.funcs.destroy_image {
                    destroy(img);
                }
                px.filter(|px| px.len() == (w as usize) * (h as usize))
            }
        }

        pub fn click(&self, x: i32, y: i32, button: Option<u32>) {
            let Some(t) = xtest() else { return };
            // SAFETY: `dpy` is open; XSync delivers the events before the close.
            unsafe {
                (t.XTestFakeMotionEvent)(self.dpy, -1, x, y, CURRENT_TIME);
                if let Some(b) = button {
                    (t.XTestFakeButtonEvent)(self.dpy, b, 1, CURRENT_TIME);
                    (t.XTestFakeButtonEvent)(self.dpy, b, 0, CURRENT_TIME);
                }
                (self.x.XSync)(self.dpy, 0);
            }
        }

        /// The keycode that types `sym` and whether SHIFT is needed for it.
        pub fn lookup(&self, sym: u32) -> Option<(u8, bool)> {
            // SAFETY: `dpy` is open.
            unsafe {
                let code = (self.x.XKeysymToKeycode)(self.dpy, c_ulong::from(sym));
                if code == 0 {
                    return None;
                }
                let level = |n| (self.x.XkbKeycodeToKeysym)(self.dpy, code, 0, n);
                let sym = c_ulong::from(sym);
                Some((code, level(0) != sym && level(1) == sym))
            }
        }

        /// Whether the keyboard indicator `name` ("Caps Lock", "Num Lock", "Scroll Lock")
        /// is lit; None when the server has no such indicator.
        pub fn indicator(&self, name: &std::ffi::CStr) -> Option<bool> {
            // SAFETY: `dpy` is open; the out pointer is a local, the others may be null.
            unsafe {
                let atom = (self.x.XInternAtom)(self.dpy, name.as_ptr(), 1);
                if atom == 0 {
                    return None;
                }
                let mut on: c_int = 0;
                let null = std::ptr::null_mut();
                ((self.x.XkbGetNamedIndicator)(self.dpy, atom, null, &mut on, null.cast(), null) != 0).then_some(on != 0)
            }
        }

        /// Presses and releases the key that types `sym` (a lock key changes its lock).
        pub fn tap(&self, sym: u32) {
            let Some(t) = xtest() else { return };
            // SAFETY: `dpy` is open.
            unsafe {
                let code = (self.x.XKeysymToKeycode)(self.dpy, c_ulong::from(sym));
                if code == 0 {
                    return;
                }
                (t.XTestFakeKeyEvent)(self.dpy, u32::from(code), 1, CURRENT_TIME);
                (t.XTestFakeKeyEvent)(self.dpy, u32::from(code), 0, CURRENT_TIME);
                (self.x.XSync)(self.dpy, 0);
            }
        }

        pub fn keys(&self, events: &[XKey]) {
            let Some(t) = xtest() else { return };
            // SAFETY: `dpy` is open.
            unsafe {
                for k in events {
                    (t.XTestFakeKeyEvent)(self.dpy, u32::from(k.code), c_int::from(k.down), CURRENT_TIME);
                }
                (self.x.XSync)(self.dpy, 0);
            }
        }
    }

    impl Drop for Conn {
        fn drop(&mut self) {
            // SAFETY: closes the display opened in `open`, once.
            unsafe { (self.x.XCloseDisplay)(self.dpy) };
        }
    }
}

// --- Keyboard lock keys (_CAPSLOCK, _NUMLOCK, _SCROLLLOCK) -----------------------

/// A keyboard lock key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockKey {
    Caps,
    Num,
    Scroll,
}

#[cfg(windows)]
impl LockKey {
    fn vk(self) -> u16 {
        match self {
            LockKey::Caps => 0x14,
            LockKey::Num => 0x90,
            LockKey::Scroll => 0x91,
        }
    }
}

#[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
impl LockKey {
    /// The X keyboard indicator and the keysym of the key.
    fn x11(self) -> (&'static std::ffi::CStr, u32) {
        match self {
            LockKey::Caps => (c"Caps Lock", 0xFFE5),
            LockKey::Num => (c"Num Lock", 0xFF7F),
            LockKey::Scroll => (c"Scroll Lock", 0xFF14),
        }
    }

    /// The lock's flag on the Linux text console (`KDGKBLED` / `KDSKBLED`).
    fn console_flag(self) -> u8 {
        match self {
            LockKey::Scroll => 1,
            LockKey::Num => 2,
            LockKey::Caps => 4,
        }
    }
}

/// The lock flags of the Linux text console (not an X or Wayland desktop): the
/// keyboard of the virtual terminal on standard input, where it is one.
#[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
mod console_leds {
    const KDGKBLED: libc::c_ulong = 0x4B64;
    const KDSKBLED: libc::c_ulong = 0x4B65;

    /// The flags byte: the current locks in bits 0-2, the defaults in bits 4-6.
    pub fn get() -> Option<u8> {
        let mut flags: libc::c_char = 0;
        // SAFETY: KDGKBLED writes one char; another descriptor than a console fails.
        (unsafe { libc::ioctl(0, KDGKBLED as _, &mut flags) } == 0).then_some(flags as u8)
    }

    pub fn set(flags: u8) -> bool {
        // SAFETY: KDSKBLED takes the flags as its argument.
        unsafe { libc::ioctl(0, KDSKBLED as _, libc::c_ulong::from(flags)) == 0 }
    }
}

/// The modifier locks of macOS (IOKit's HID system): Caps Lock, and Num Lock on a
/// keyboard that has it. Scroll Lock does not exist there.
#[cfg(target_os = "macos")]
mod hid_locks {
    use std::ffi::{c_char, c_void};

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> *mut c_void;
        fn IOServiceGetMatchingService(main_port: u32, matching: *mut c_void) -> u32;
        fn IOServiceOpen(service: u32, owning_task: u32, kind: u32, connect: *mut u32) -> i32;
        fn IOServiceClose(connect: u32) -> i32;
        fn IOObjectRelease(object: u32) -> i32;
        fn IOHIDGetModifierLockState(connect: u32, selector: i32, state: *mut bool) -> i32;
        fn IOHIDSetModifierLockState(connect: u32, selector: i32, state: bool) -> i32;
    }
    unsafe extern "C" {
        static mach_task_self_: u32;
    }

    /// `kIOHIDParamConnectType`.
    const PARAM_CONNECT: u32 = 1;

    /// Runs `f` on a connection to the HID system; None when it cannot be opened.
    fn with<R>(f: impl FnOnce(u32) -> R) -> Option<R> {
        // SAFETY: IOKit calls with valid arguments; the service and the connection
        // are released here (IOServiceGetMatchingService takes the matching dictionary).
        unsafe {
            let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOHIDSystem".as_ptr()));
            if service == 0 {
                return None;
            }
            let mut connect = 0;
            let opened = IOServiceOpen(service, mach_task_self_, PARAM_CONNECT, &mut connect) == 0;
            IOObjectRelease(service);
            if !opened {
                return None;
            }
            let r = f(connect);
            IOServiceClose(connect);
            Some(r)
        }
    }

    /// `kIOHIDCapsLockState` / `kIOHIDNumLockState`.
    pub fn selector(key: super::LockKey) -> Option<i32> {
        match key {
            super::LockKey::Caps => Some(1),
            super::LockKey::Num => Some(2),
            super::LockKey::Scroll => None,
        }
    }

    pub fn get(selector: i32) -> Option<bool> {
        with(|c| {
            let mut on = false;
            // SAFETY: an open connection; one bool written.
            (unsafe { IOHIDGetModifierLockState(c, selector, &mut on) } == 0).then_some(on)
        })
        .flatten()
    }

    pub fn set(selector: i32, on: bool) {
        // SAFETY: an open connection.
        with(|c| unsafe { IOHIDSetModifierLockState(c, selector, on) });
    }
}

/// State of a lock key as `_CAPSLOCK` returns it: -1 when the lock is on, 0 when it
/// is off (on Windows the negated `GetKeyState` value). Linux reads the X keyboard
/// indicators, or the text console's flags without X; macOS the HID system's locks.
/// 0 where the keyboard cannot be reached (a headless run, Wayland without XWayland,
/// Scroll Lock on macOS).
pub fn lock_key_state(key: LockKey) -> i32 {
    #[cfg(windows)]
    {
        // SAFETY: plain Win32 call.
        let state = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(i32::from(key.vk())) };
        // bit 0 is the lock; the high bit only says the key is held down right now
        -i32::from(state & 1)
    }
    #[cfg(target_os = "macos")]
    {
        -i32::from(hid_locks::selector(key).and_then(hid_locks::get).unwrap_or(false))
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    {
        let x = (crate::window::qb_window_headless() == 0).then(platform::Conn::open).flatten();
        let on = match x.and_then(|c| c.indicator(key.x11().0)) {
            Some(on) => on,
            None => console_leds::get().is_some_and(|f| f & key.console_flag() != 0),
        };
        -i32::from(on)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = key;
        0
    }
}

/// What `_CAPSLOCK ON | OFF | _TOGGLE` asks for (the statement's option number).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockChange {
    On,
    Off,
    Toggle,
}

impl LockChange {
    /// `1` = ON, `2` = OFF, anything else toggles.
    pub fn from_option(n: i32) -> Self {
        match n {
            1 => LockChange::On,
            2 => LockChange::Off,
            _ => LockChange::Toggle,
        }
    }

    /// Whether a key in `state` (see [`lock_key_state`]) has to be pressed to get there.
    pub fn needs_press(self, state: i32) -> bool {
        match self {
            LockChange::On => state != -1,
            LockChange::Off => state != 0,
            LockChange::Toggle => true,
        }
    }
}

/// `_CAPSLOCK ON | OFF | _TOGGLE` and its siblings: changes the lock when it is not in
/// the wanted state. Windows and Linux under X press the key (X through XTest); the
/// Linux text console sets its flags; macOS sets the HID system's lock. Nothing
/// happens where the keyboard cannot be reached (see [`lock_key_state`]).
pub fn set_lock_key(key: LockKey, change: LockChange) {
    #[cfg(windows)]
    if change.needs_press(lock_key_state(key)) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, keybd_event};
        const SCAN: u8 = 0x45;
        // SAFETY: plain Win32 calls.
        unsafe {
            keybd_event(key.vk() as u8, SCAN, KEYEVENTF_EXTENDEDKEY, 0);
            keybd_event(key.vk() as u8, SCAN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(sel) = hid_locks::selector(key)
        && let Some(on) = hid_locks::get(sel)
        && change.needs_press(-i32::from(on))
    {
        hid_locks::set(sel, !on);
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    {
        let x = (crate::window::qb_window_headless() == 0).then(platform::Conn::open).flatten();
        let (indicator, sym) = key.x11();
        if let Some(conn) = x
            && let Some(on) = conn.indicator(indicator)
        {
            if change.needs_press(-i32::from(on)) {
                conn.tap(sym);
            }
        } else if let Some(flags) = console_leds::get() {
            let bit = key.console_flag();
            if change.needs_press(-i32::from(flags & bit != 0)) {
                console_leds::set(flags ^ bit);
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (key, change);
}

/// Size of the desktop in pixels (`_DESKTOPWIDTH`, `_DESKTOPHEIGHT`) without a window:
/// the Windows desktop, the main macOS display (in points), the X screen on Linux;
/// (0, 0) where it cannot be measured (a headless run, Wayland without XWayland, the
/// browser).
pub fn desktop() -> (i32, i32) {
    #[cfg(any(windows, target_os = "macos"))]
    {
        platform::desktop_size()
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    {
        if crate::window::qb_window_headless() != 0 {
            return (0, 0);
        }
        platform::Conn::open().map_or((0, 0), |c| c.screen_size())
    }
    #[cfg(target_arch = "wasm32")]
    {
        (0, 0)
    }
}

/// `_SCREENIMAGE`: the size and the top-down BGRA pixels, or no pixels where
/// capture is not supported (the caller then makes a blank image of the
/// screen size). No pixels with a non-positive size means "invalid region".
pub fn qb_screenimage(x1: i32, y1: i32, x2: i32, y2: i32, passed: i32) -> (i32, i32, Option<Vec<u32>>) {
    #[cfg(windows)]
    {
        use std::sync::OnceLock;
        // QB64 measured the desktop once, on the first call.
        static SIZE: OnceLock<(i32, i32)> = OnceLock::new();
        let (sw, sh) = *SIZE.get_or_init(platform::desktop_size);
        let (x, y, cw, ch) = screen_region(sw, sh, x1, y1, x2, y2, passed != 0);
        if cw <= 0 || ch <= 0 {
            return (cw, ch, None);
        }
        let px = platform::capture(x, y, cw, ch);
        (cw, ch, (!px.is_empty()).then_some(px))
    }
    #[cfg(target_os = "macos")]
    {
        let (sw, sh) = platform::desktop_size();
        let (x, y, cw, ch) = screen_region(sw, sh, x1, y1, x2, y2, passed != 0);
        if cw <= 0 || ch <= 0 {
            return (cw, ch, None);
        }
        match platform::capture(x, y, cw, ch) {
            Some(px) => (cw, ch, Some(px)),
            None => (1, 1, None),
        }
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    {
        // a headless run has no desktop: X11 is not loaded at all
        if crate::window::qb_window_headless() != 0 {
            return (1, 1, None);
        }
        let Some(conn) = platform::Conn::open() else {
            // Wayland with no X server: the desktop portal, or a blank image
            let Some((sw, sh, px)) = crate::portal::screenshot() else { return (1, 1, None) };
            let (x, y, cw, ch) = screen_region(sw, sh, x1, y1, x2, y2, passed != 0);
            if cw <= 0 || ch <= 0 {
                return (cw, ch, None);
            }
            return (cw, ch, Some(crate::portal::crop(&px, sw, sh, x, y, cw, ch)));
        };
        let (sw, sh) = conn.screen_size();
        let (x, y, cw, ch) = screen_region(sw, sh, x1, y1, x2, y2, passed != 0);
        if cw <= 0 || ch <= 0 {
            return (cw, ch, None);
        }
        match conn.capture(x, y, cw, ch) {
            Some(px) => (cw, ch, Some(px)),
            None => (1, 1, None),
        }
    }
    #[cfg(not(any(windows, target_os = "macos", all(unix, not(target_arch = "wasm32")))))]
    {
        let _ = (x1, y1, x2, y2, passed);
        (1, 1, None)
    }
}

/// `_SCREENCLICK x, y[, button]`.
pub fn qb_screenclick(x: i32, y: i32, button: i32, passed: i32) {
    #[cfg(windows)]
    {
        let (sw, sh) = platform::desktop_size();
        platform::send_mouse(&win_screenclick(x, y, button, passed != 0, sw, sh));
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (button, passed);
        platform::send_clicks(&mac_screenclick(x, y));
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    if crate::window::qb_window_headless() == 0 {
        match platform::Conn::open() {
            Some(conn) => conn.click(x, y, x11_screenclick(button, passed != 0)),
            None => crate::portal::remote_click(x, y, x11_screenclick(button, passed != 0)),
        }
    }
    #[cfg(not(any(windows, target_os = "macos", all(unix, not(target_arch = "wasm32")))))]
    let _ = (x, y, button, passed);
}

/// `_SCREENPRINT text$`.
pub fn qb_screenprint(txt: &[u8]) {
    #[cfg(windows)]
    platform::send_keys(&win_screenprint(txt, platform::vk_key_scan));
    #[cfg(target_os = "macos")]
    platform::send_keys(&mac_screenprint(txt));
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    if crate::window::qb_window_headless() == 0 {
        match platform::Conn::open() {
            Some(conn) => conn.keys(&x11_screenprint(txt, |sym| conn.lookup(sym))),
            // the desktop finds the keys (and the SHIFT) for a keysym itself
            None => crate::portal::remote_keys(&x11_screenprint(txt, |sym| Some((sym, false)))),
        }
    }
    #[cfg(not(any(windows, target_os = "macos", all(unix, not(target_arch = "wasm32")))))]
    let _ = txt;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_key_is_pressed_only_when_its_state_differs() {
        assert_eq!(LockChange::from_option(1), LockChange::On);
        assert_eq!(LockChange::from_option(2), LockChange::Off);
        assert_eq!(LockChange::from_option(3), LockChange::Toggle);
        assert!(!LockChange::On.needs_press(-1) && LockChange::On.needs_press(0));
        assert!(!LockChange::Off.needs_press(0) && LockChange::Off.needs_press(-1));
        assert!(LockChange::Toggle.needs_press(0) && LockChange::Toggle.needs_press(-1));
        // reading the state never changes it, on every system
        for key in [LockKey::Caps, LockKey::Num, LockKey::Scroll] {
            let s = lock_key_state(key);
            assert!(s == 0 || s == -1, "{key:?} {s}");
            assert_eq!(lock_key_state(key), s);
        }
    }

    fn k(vk: u16, up: bool) -> WinKey {
        WinKey { vk, up }
    }

    fn tap(vk: u16) -> [WinKey; 2] {
        [k(vk, false), k(vk, true)]
    }

    /// US layout: letters need SHIFT when upper case; '!' is SHIFT+'1'.
    fn us_scan(c: u8) -> i16 {
        match c {
            b'a'..=b'z' => i16::from(c - 32),
            b'A'..=b'Z' => 0x100 | i16::from(c),
            b'0'..=b'9' | b' ' => i16::from(c),
            b'!' => 0x100 | 0x31,
            b'~' => -1, // no key for it
            _ => 0xBA,
        }
    }

    #[test]
    fn region_defaults_to_whole_screen() {
        assert_eq!(screen_region(1920, 1080, 5, 5, 6, 6, false), (0, 0, 1920, 1080));
    }

    #[test]
    fn region_clips_only_far_edges() {
        assert_eq!(screen_region(800, 600, 10, 20, 109, 219, true), (10, 20, 100, 200));
        assert_eq!(screen_region(800, 600, -5, -5, 2000, 2000, true), (0, 0, 800, 600));
        assert_eq!(screen_region(800, 600, 100, 100, 50, 50, true), (100, 100, -49, -49));
        assert_eq!(screen_region(800, 600, 900, 0, 1000, 0, true), (900, 0, -100, 1));
        // a far edge at i32::MIN is an empty region, not a wrapped huge one
        let (_, _, w, h) = screen_region(800, 600, 5, 5, i32::MIN, i32::MIN, true);
        assert!(w <= 0 && h <= 0, "{w} x {h}");
    }

    #[test]
    fn click_sends_move_then_buttons() {
        let mv = Mouse { flags: MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE, dx: 32767, dy: 32767 };
        let m = |flags| Mouse { flags, dx: 0, dy: 0 };
        // one press and release of the button (legacy pressed the left one first
        // and left it down)
        assert_eq!(
            win_screenclick(400, 300, 0, false, 800, 600),
            [mv, m(MOUSEEVENTF_LEFTDOWN), m(MOUSEEVENTF_LEFTUP)]
        );
        assert_eq!(
            win_screenclick(400, 300, 2, true, 800, 600),
            [mv, m(MOUSEEVENTF_RIGHTDOWN), m(MOUSEEVENTF_RIGHTUP)]
        );
        assert_eq!(
            win_screenclick(400, 300, 3, true, 800, 600)[1..],
            [m(MOUSEEVENTF_MIDDLEDOWN), m(MOUSEEVENTF_MIDDLEUP)]
        );
        assert_eq!(win_screenclick(400, 300, 1, true, 800, 600)[1..], [m(MOUSEEVENTF_LEFTDOWN), m(MOUSEEVENTF_LEFTUP)]);
        assert_eq!(win_screenclick(400, 300, 7, true, 800, 600)[1..], [m(0), m(0)]);
        assert_eq!(win_screenclick(1, 1, 1, true, 3, 3)[0], Mouse { dx: 21845, dy: 21845, ..mv });
        assert_eq!(win_screenclick(-1, 10_000, 1, true, 1024, 768)[0], Mouse { dx: -63, dy: 853_320, ..mv });
    }

    #[test]
    fn mac_click_is_left_down_up() {
        assert_eq!(
            mac_screenclick(3, 4),
            [MacClick { x: 3, y: 4, down: true }, MacClick { x: 3, y: 4, down: false }]
        );
    }

    #[test]
    fn win_print_plain_and_shifted_characters() {
        assert_eq!(win_screenprint(b"a", us_scan), tap(b'A' as u16));
        assert_eq!(
            win_screenprint(b"A!", us_scan),
            [
                k(VK_SHIFT, false), k(b'A' as u16, false), k(b'A' as u16, true), k(VK_SHIFT, true),
                k(VK_SHIFT, false), k(0x31, false), k(0x31, true), k(VK_SHIFT, true),
            ]
        );
        // VkKeyScan = -1: legacy still sends SHIFT and key 255.
        assert_eq!(win_screenprint(b"~", us_scan), [k(VK_SHIFT, false), k(255, false), k(255, true), k(VK_SHIFT, true)]);
        // 127..255 and other control characters are skipped.
        assert_eq!(win_screenprint(&[127, 128, 200, 255, 27, 31], us_scan), []);
    }

    #[test]
    fn win_print_control_characters() {
        assert_eq!(win_screenprint(b"\t\x08\r", us_scan), [tap(VK_TAB), tap(VK_BACK), tap(VK_RETURN)].concat());
        // CTRL+C (3): VkKeyScan(64 + 3) & 255, SHIFT bit ignored.
        assert_eq!(
            win_screenprint(&[3], us_scan),
            [k(VK_CONTROL, false), k(b'C' as u16, false), k(b'C' as u16, true), k(VK_CONTROL, true)]
        );
        assert_eq!(win_screenprint(&[26], us_scan)[1], k(b'Z' as u16, false));
    }

    #[test]
    fn win_print_extended_keys() {
        let ext = |c: u8| win_screenprint(&[0, c], us_scan);
        assert_eq!(ext(75), tap(VK_LEFT));
        assert_eq!(ext(77), tap(VK_RIGHT));
        assert_eq!(ext(72), tap(VK_UP));
        assert_eq!(ext(80), tap(VK_DOWN));
        assert_eq!(ext(82), tap(VK_INSERT));
        assert_eq!(ext(71), tap(VK_HOME));
        assert_eq!(ext(83), tap(VK_DELETE));
        assert_eq!(ext(79), tap(VK_END));
        assert_eq!(ext(81), tap(VK_NEXT));
        assert_eq!(ext(73), tap(VK_PRIOR));
        assert_eq!(ext(15), [k(VK_SHIFT, false), k(VK_TAB, false), k(VK_TAB, true), k(VK_SHIFT, true)]);
        assert_eq!(ext(59), []); // F1: not implemented in legacy
        assert_eq!(win_screenprint(&[0], us_scan), []); // trailing CHR$(0)
        assert_eq!(win_screenprint(&[0, 75, b'a'], us_scan), [tap(VK_LEFT), tap(b'A' as u16)].concat());
    }

    fn mk(code: u16, down: bool, flags: u64) -> MacKey {
        MacKey { code, down, flags }
    }

    #[test]
    fn mac_print_uses_table_and_shift() {
        assert_eq!(mac_screenprint(b"a"), [mk(0x00, true, 0), mk(0x00, false, 0)]);
        assert_eq!(
            mac_screenprint(b"A"),
            [mk(MACVK_SHIFT, true, 0), mk(0x00, true, CG_FLAG_SHIFT), mk(0x00, false, 0), mk(MACVK_SHIFT, false, 0)]
        );
        assert_eq!(mac_screenprint(b"\t"), [mk(MACVK_TAB, true, 0), mk(MACVK_TAB, false, 0)]);
        assert_eq!(mac_screenprint(&[200]), []);
    }

    #[test]
    fn mac_print_command_and_extended() {
        // CTRL+C becomes COMMAND+C (key code of 'c' = 0x08).
        assert_eq!(
            mac_screenprint(&[3]),
            [mk(MACVK_COMMAND, true, 0), mk(0x08, true, CG_FLAG_COMMAND), mk(0x08, false, 0), mk(MACVK_COMMAND, false, 0)]
        );
        assert_eq!(mac_screenprint(&[0, 75]), [mk(MACVK_LEFT_ARROW, true, 0), mk(MACVK_LEFT_ARROW, false, 0)]);
        assert_eq!(mac_screenprint(&[0, 83]), [mk(MACVK_FORWARD_DELETE, true, 0), mk(MACVK_FORWARD_DELETE, false, 0)]);
        assert_eq!(
            mac_screenprint(&[0, 15]),
            [mk(MACVK_SHIFT, true, 0), mk(MACVK_TAB, true, CG_FLAG_SHIFT), mk(MACVK_TAB, false, 0), mk(MACVK_SHIFT, false, 0)]
        );
        assert_eq!(mac_screenprint(&[0]), []);
    }

    #[test]
    fn x11_click_maps_qb_buttons_to_x_buttons() {
        assert_eq!(x11_screenclick(0, false), Some(1));
        assert_eq!(x11_screenclick(1, true), Some(1));
        assert_eq!(x11_screenclick(2, true), Some(3)); // right
        assert_eq!(x11_screenclick(3, true), Some(2)); // middle
        assert_eq!(x11_screenclick(7, true), None); // only moves
    }

    /// A small US-like X keymap: keycode = the unshifted character for
    /// printable keys, 128 + position in a list for the special keys; SHIFT
    /// for upper case and '!'.
    fn us_x11(sym: u32) -> Option<(u8, bool)> {
        const SPECIAL: [u32; 15] = [
            XK_BACKSPACE, XK_TAB, XK_RETURN, XK_HOME, XK_LEFT, XK_UP, XK_RIGHT, XK_DOWN, XK_PRIOR, XK_NEXT, XK_END,
            XK_INSERT, XK_SHIFT_L, XK_CONTROL_L, XK_DELETE,
        ];
        match sym {
            0x61..=0x7A | 0x30..=0x39 | 0x20 => Some((sym as u8, false)),
            0x41..=0x5A => Some((sym as u8 + 32, true)),
            0x21 => Some((0x31, true)),
            _ => SPECIAL.iter().position(|&s| s == sym).map(|i| (128 + i as u8, false)),
        }
    }

    fn xk(sym: u32) -> u8 {
        us_x11(sym).unwrap().0
    }

    fn xtap(code: u8) -> [XKey; 2] {
        [XKey { code, down: true }, XKey { code, down: false }]
    }

    fn xheld(modifier: u32, code: u8) -> [XKey; 4] {
        let m = xk(modifier);
        [XKey { code: m, down: true }, XKey { code, down: true }, XKey { code, down: false }, XKey { code: m, down: false }]
    }

    #[test]
    fn x11_print_plain_shifted_and_unknown_characters() {
        assert_eq!(x11_screenprint(b"a ", us_x11), [xtap(b'a'), xtap(b' ')].concat());
        assert_eq!(x11_screenprint(b"A!", us_x11), [xheld(XK_SHIFT_L, b'a'), xheld(XK_SHIFT_L, 0x31)].concat());
        // no key for '~', and bytes outside printable ASCII are skipped
        assert_eq!(x11_screenprint(&[b'~', 127, 200, 27], us_x11), []);
    }

    #[test]
    fn x11_print_control_and_extended_keys() {
        assert_eq!(
            x11_screenprint(b"\t\x08\r", us_x11),
            [xtap(xk(XK_TAB)), xtap(xk(XK_BACKSPACE)), xtap(xk(XK_RETURN))].concat()
        );
        assert_eq!(x11_screenprint(&[3], us_x11), xheld(XK_CONTROL_L, b'c'));
        assert_eq!(x11_screenprint(&[0, 75, b'a'], us_x11), [xtap(xk(XK_LEFT)), xtap(b'a')].concat());
        assert_eq!(x11_screenprint(&[0, 83], us_x11), xtap(xk(XK_DELETE)));
        assert_eq!(x11_screenprint(&[0, 15], us_x11), xheld(XK_SHIFT_L, xk(XK_TAB)));
        assert_eq!(x11_screenprint(&[0, 59], us_x11), []);
        assert_eq!(x11_screenprint(&[0], us_x11), []);
    }

    #[test]
    fn x_image_channels_scale_to_eight_bits() {
        // 24-bit TrueColor
        let p = 0x00AB_CDEF;
        assert_eq!(mask_channel(p, 0xFF_0000), 0xAB);
        assert_eq!(mask_channel(p, 0x00_FF00), 0xCD);
        assert_eq!(mask_channel(p, 0x00_00FF), 0xEF);
        // 16-bit 5-6-5
        assert_eq!(mask_channel(0xFFFF, 0xF800), 255);
        assert_eq!(mask_channel(0x07E0, 0x07E0), 255);
        assert_eq!(mask_channel(0x0000, 0x001F), 0);
        // 30-bit (10 bits a channel) keeps the top 8 bits
        assert_eq!(mask_channel(0x3FF << 20, 0x3FF << 20), 255);
        assert_eq!(mask_channel(5, 0), 0);
    }
}
