//! DRAW (`sub_draw`, `draw_num`): the graphics macro language.
//!
//! `VARPTR$` arguments (`=` numbers and `X` sub-strings) point into the
//! conventional memory block `cmem` (offset 1280 = DBLOCK), so the caller
//! passes `cmem`.

use crate::error::code;
use super::line::fast_line;
use super::paint::paint_color;
use super::{qbr_i32, ImgStruct};

const DBLOCK: usize = 1280;
const STACK_MAX: usize = 8192;
const ERR: i32 = code::ILLEGAL_FUNCTION_CALL;

/// Truncating `double` -> `int64` cast (`cvttsd2si`): toward zero, `INT64_MIN` when out of range.
fn cvt_i64(v: f64) -> i64 {
    if v.is_nan() || v >= -(i64::MIN as f64) || v < i64::MIN as f64 {
        i64::MIN
    } else {
        v as i64
    }
}


/// Where `DRAW` is, and what the next line does (`B`: it is not drawn, `N`: back to its start).
struct Pen {
    x: f64,
    y: f64,
    prefix_b: bool,
    prefix_n: bool,
}

impl Pen {
    /// Draws the line to `(x, y)` in color `col` as the prefixes say, and uses them up.
    ///
    /// # Safety
    /// See [`draw`].
    unsafe fn go_to(&mut self, im: &mut ImgStruct, x: f64, y: f64, col: u32) {
        if !self.prefix_b {
            // SAFETY: fast_line clips to the view.
            unsafe { fast_line(im, qbr_i32(self.x), qbr_i32(self.y), qbr_i32(x), qbr_i32(y), col) };
        }
        if !self.prefix_n {
            (self.x, self.y) = (x, y);
        }
        self.prefix_b = false;
        self.prefix_n = false;
    }
}

struct Parser {
    cp: *const u8,
    len: i32,
    i: i32,
    cmem: *const u8,
    invalid: bool,
    undefined: bool,
}

impl Parser {
    fn at(&self, k: i32) -> u8 {
        // SAFETY: callers check k < len; the string or cmem block holds len bytes.
        unsafe { *self.cp.add(k as usize) }
    }

    /// Goes to the next character that is no blank; `None` at the end of the string.
    fn next_char(&mut self) -> Option<u8> {
        loop {
            self.i += 1;
            if self.i >= self.len {
                return None;
            }
            let c = self.at(self.i);
            if c != 32 && c != 9 {
                return Some(c);
            }
        }
    }

    /// The `len` bytes of the variable at VARPTR$ offset `offset`, zero padded.
    fn cmem_var(&self, offset: usize, len: usize) -> [u8; 10] {
        let mut b = [0u8; 10];
        // SAFETY: VARPTR$ offsets address variables inside cmem; `len` is the
        // size of the variable's type.
        unsafe { core::ptr::copy_nonoverlapping(self.cmem.add(DBLOCK + offset), b.as_mut_ptr(), len.min(10)) };
        b
    }

    /// Legacy `draw_num`.
    fn num(&mut self) -> f64 {
        self.invalid = false;
        self.undefined = true;
        let mut d = 0f64;
        let mut dp = false;
        let mut dp_mult = 0f64;
        let mut sgn = 1f64;
        let mut vptr = false;
        loop {
            if self.i >= self.len {
                return d * sgn;
            }
            let c = self.at(self.i);
            if vptr {
                if self.i + 2 >= self.len {
                    self.invalid = true;
                    return 0.0;
                }
                let offset = self.at(self.i + 2) as usize * 256 + self.at(self.i + 1) as usize;
                self.i += 3;
                // (the PLAY decoder; DRAW has no _BIT references. An x87 value:
                // unsupported encodings load as the indefinite NaN, finite
                // values round to nearest.)
                // (memory is read only for a type that names a variable)
                let value = match qb_audio::mml::varptr_size(c) {
                    Some(n) if c & 64 == 0 => qb_audio::mml::varptr_value(c, &self.cmem_var(offset, n)),
                    _ => None,
                };
                d = match value {
                    Some(v) => v,
                    None => {
                        self.invalid = true;
                        return 0.0;
                    }
                };
                self.invalid = false;
                self.undefined = false;
                return d;
            }
            match c {
                32 | 9 => self.i += 1,
                48..=57 => {
                    let v = f64::from(c - 48);
                    if dp {
                        d += v * dp_mult;
                        dp_mult /= 10.0;
                    } else {
                        d = d * 10.0 + v;
                    }
                    self.undefined = false;
                    self.invalid = false;
                    self.i += 1;
                }
                45 => {
                    if dp || !self.undefined {
                        return d * sgn;
                    }
                    sgn = -sgn;
                    self.invalid = true;
                    self.i += 1;
                }
                43 => {
                    if dp || !self.undefined {
                        return d * sgn;
                    }
                    self.invalid = true;
                    self.i += 1;
                }
                46 => {
                    if dp {
                        return d * sgn;
                    }
                    dp = true;
                    dp_mult = 0.1;
                    if !self.undefined {
                        self.invalid = true;
                    }
                    self.i += 1;
                }
                61 => {
                    if self.invalid || dp || !self.undefined {
                        self.invalid = true;
                        return 0.0;
                    }
                    vptr = true;
                    self.i += 1;
                }
                _ => return d * sgn,
            }
        }
    }

    /// The number an argument must have.
    fn number(&mut self) -> Result<f64, i32> {
        let d = self.num();
        if self.invalid || self.undefined { Err(ERR) } else { Ok(d) }
    }

    /// A number that must be whole: a color.
    fn color(&mut self) -> Result<u32, i32> {
        let d = self.number()?;
        let c = cvt_i64(d);
        if c as f64 == d { Ok(c as u32) } else { Err(ERR) }
    }

    /// Legacy read the byte after the first number even when it was one past the
    /// end of the string; whatever it was (terminator or comma), the command
    /// failed: a comma left the second number empty. Callers do not guarantee
    /// that byte exists, so the end is checked instead.
    fn comma(&mut self) -> Result<(), i32> {
        if self.i >= self.len || self.at(self.i) != b',' {
            return Err(ERR);
        }
        self.i += 1;
        Ok(())
    }
}

/// The steps of U, R, E and F; D, L, G and H go the opposite way.
struct Steps {
    up: (f64, f64),
    right: (f64, f64),
    up_right: (f64, f64),
    down_right: (f64, f64),
}

impl Steps {
    /// `aspect`: the height of a pixel in pixel widths; `angle` in degrees.
    fn new(aspect: f64, angle: f64) -> Steps {
        let d = angle * 0.0174532925199433;
        let (sin, cos) = (d.sin(), d.cos());
        let rotated = |x: f64, y: f64| (x * cos + y * sin, y * cos - x * sin);
        Steps {
            up: rotated(0.0, -1.0),
            right: rotated(aspect, 0.0),
            up_right: rotated(aspect, -1.0),
            down_right: rotated(aspect, 1.0),
        }
    }
}

/// `DRAW s$`. Returns a QBasic error code (state changes made before the
/// error are kept, as in legacy).
///
/// # Safety
/// `im` must be a valid surface whose VIEW lies inside it; `s` readable for
/// `len` bytes; `cmem` must be the conventional memory block when the string
/// uses `VARPTR$` (it may be null otherwise). No terminator is needed: the
/// parser never reads at or past `len`.
pub unsafe fn draw(im: &mut ImgStruct, s: *const u8, len: i32, cmem: *const u8) -> i32 {
    if im.text != 0 {
        return ERR;
    }
    let aspect = match im.compatible_mode {
        1 | 7 | 13 => 4.0 / ((3.0 / 200.0) * 320.0),
        2 | 8 => 4.0 / ((3.0 / 200.0) * 640.0),
        9 | 10 => 4.0 / ((3.0 / 350.0) * 640.0),
        // 11 and 12 have square pixels, as 32-bit and 256-color images do
        _ => 1.0,
    };
    let (x, y) = to_pixels(im);
    let mut drawing = Drawing {
        steps: Steps::new(aspect, im.draw_ta),
        aspect,
        col: im.draw_color,
        pen: Pen { x, y, prefix_b: false, prefix_n: false },
        p: Parser { cp: s, len, i: 0, cmem, invalid: false, undefined: true },
        stack: Vec::new(),
        im,
    };
    // SAFETY: guaranteed by the caller.
    match unsafe { drawing.run() } {
        Ok(()) => 0,
        Err(e) => e,
    }
}

/// The graphics cursor in pixels: mapped with float arithmetic, then kept as double.
fn to_pixels(im: &ImgStruct) -> (f64, f64) {
    match im.clipping_or_scaling {
        0 => (f64::from(im.x), f64::from(im.y)),
        2 => (
            f64::from(im.x * im.scaling_x + im.scaling_offset_x + im.view_offset_x as f32),
            f64::from(im.y * im.scaling_y + im.scaling_offset_y + im.view_offset_y as f32),
        ),
        _ => (f64::from(im.x + im.view_offset_x as f32), f64::from(im.y + im.view_offset_y as f32)),
    }
}

/// The other way: where the pixel `(px, py)` is for VIEW and WINDOW.
fn from_pixels(im: &ImgStruct, px: f64, py: f64) -> (f64, f64) {
    match im.clipping_or_scaling {
        0 => (px, py),
        2 => (
            (px - f64::from(im.view_offset_x) - f64::from(im.scaling_offset_x)) / f64::from(im.scaling_x),
            (py - f64::from(im.view_offset_y) - f64::from(im.scaling_offset_y)) / f64::from(im.scaling_y),
        ),
        _ => (px - f64::from(im.view_offset_x), py - f64::from(im.view_offset_y)),
    }
}

/// A `DRAW` statement at work.
struct Drawing<'a> {
    im: &'a mut ImgStruct,
    p: Parser,
    pen: Pen,
    steps: Steps,
    aspect: f64,
    col: u32,
    /// The strings that `X` left, to go on with: start, length and position
    /// (full-width: a string over 64 KiB must not truncate).
    stack: Vec<(*const u8, i32, i32)>,
}

impl Drawing<'_> {
    /// # Safety
    /// See [`draw`].
    unsafe fn run(&mut self) -> Result<(), i32> {
        loop {
            if self.p.i < self.p.len {
                // SAFETY: guaranteed by the caller.
                unsafe { self.command()? };
            } else if let Some((cp, len, i)) = self.stack.pop() {
                (self.p.cp, self.p.len, self.p.i) = (cp, len, i);
            } else {
                let (x, y) = from_pixels(self.im, self.pen.x, self.pen.y);
                (self.im.x, self.im.y) = (x as f32, y as f32);
                return Ok(());
            }
        }
    }

    /// Runs the command at the position of the parser and moves it past it.
    ///
    /// # Safety
    /// See [`draw`].
    unsafe fn command(&mut self) -> Result<(), i32> {
        let back = |(x, y): (f64, f64)| (-x, -y);
        let c = self.p.at(self.p.i).to_ascii_uppercase();
        let step = match c {
            // SAFETY: guaranteed by the caller.
            b'M' => return unsafe { self.move_to() },
            b'U' => self.steps.up,
            b'D' => back(self.steps.up),
            b'L' => back(self.steps.right),
            b'R' => self.steps.right,
            b'E' => self.steps.up_right,
            b'F' => self.steps.down_right,
            b'G' => back(self.steps.up_right),
            b'H' => back(self.steps.down_right),
            b'T' => return self.turn(),
            _ => {
                self.p.i += 1;
                match c {
                    b' ' | b'\t' | b';' => {}
                    b'B' => self.pen.prefix_b = true,
                    b'N' => self.pen.prefix_n = true,
                    b'A' => return self.quarter_turns(),
                    b'C' => {
                        self.col = self.p.color()?;
                        self.im.draw_color = self.col;
                    }
                    b'S' => {
                        let d = self.p.number()?;
                        if d < 0.0 {
                            return Err(ERR);
                        }
                        self.im.draw_scale = d / 4.0;
                    }
                    // SAFETY: guaranteed by the caller.
                    b'P' => return unsafe { self.paint() },
                    // SAFETY: guaranteed by the caller.
                    b'X' => return unsafe { self.sub_string() },
                    _ => return Err(ERR),
                }
                return Ok(());
            }
        };
        self.p.i += 1;
        let mut d = self.p.num();
        if self.p.invalid {
            return Err(ERR);
        }
        if self.p.undefined {
            d = 1.0;
        }
        let (xx, yy) = (step.0 * d * (1.0 / self.aspect), step.1 * d);
        // SAFETY: guaranteed by the caller.
        unsafe { self.line_by(xx, yy) };
        Ok(())
    }

    /// Draws a line to a place given from the pen on, in the scale of `S`.
    ///
    /// # Safety
    /// See [`draw`].
    unsafe fn line_by(&mut self, xx: f64, yy: f64) {
        let scale = self.im.draw_scale;
        let (x, y) = (self.pen.x + xx * scale, self.pen.y + yy * scale);
        // SAFETY: guaranteed by the caller.
        unsafe { self.pen.go_to(self.im, x, y, self.col) };
    }

    /// `M x,y`; with a sign before x the place is relative to the pen.
    ///
    /// # Safety
    /// See [`draw`].
    unsafe fn move_to(&mut self) -> Result<(), i32> {
        let first = self.p.next_char().ok_or(ERR)?;
        let x = self.p.number()?;
        self.p.comma()?;
        let y = self.p.number()?;
        if first == b'+' || first == b'-' {
            let ((hx, hy), (vx, vy)) = (self.steps.right, self.steps.up);
            let ir = 1.0 / self.aspect;
            // SAFETY: guaranteed by the caller.
            unsafe { self.line_by((x * ir) * hx - (y * ir) * vx, x * hy - y * vy) };
        } else {
            // SAFETY: guaranteed by the caller.
            unsafe { self.pen.go_to(self.im, x, y, self.col) };
        }
        Ok(())
    }

    /// `TA degrees`.
    fn turn(&mut self) -> Result<(), i32> {
        if !matches!(self.p.next_char(), Some(b'A' | b'a')) {
            return Err(ERR);
        }
        self.p.i += 1;
        let angle = self.p.number()?;
        self.set_angle(angle);
        Ok(())
    }

    /// `A0` to `A3`.
    fn quarter_turns(&mut self) -> Result<(), i32> {
        let turns = self.p.number()?;
        if ![0.0, 1.0, 2.0, 3.0].contains(&turns) {
            return Err(ERR);
        }
        self.set_angle(turns.abs() * 90.0); // (-0 is 0)
        Ok(())
    }

    fn set_angle(&mut self, angle: f64) {
        self.im.draw_ta = angle;
        self.steps = Steps::new(self.aspect, angle);
    }

    /// `P fill,border`.
    ///
    /// # Safety
    /// See [`draw`].
    unsafe fn paint(&mut self) -> Result<(), i32> {
        let fill = self.p.color()?;
        self.p.comma()?;
        let border = self.p.color()?;
        let (x, y) = from_pixels(self.im, self.pen.x, self.pen.y);
        // SAFETY: guaranteed by the caller; cannot fail (not a text surface).
        unsafe { paint_color(self.im, x as f32, y as f32, fill, border, 2 + 4) };
        self.col = fill;
        Ok(())
    }

    /// `X` + `VARPTR$(text$)`: goes on with that string, then with the rest of this one.
    ///
    /// # Safety
    /// See [`draw`].
    unsafe fn sub_string(&mut self) -> Result<(), i32> {
        const STRING: u8 = 3;
        let p = &mut self.p;
        if p.i + 2 >= p.len || p.at(p.i) != STRING {
            return Err(ERR);
        }
        let offset = usize::from(u16::from_le_bytes([p.at(p.i + 1), p.at(p.i + 2)]));
        p.i += 3;
        if self.stack.len() == STACK_MAX {
            return Err(code::OVERFLOW);
        }
        self.stack.push((p.cp, p.len, p.i));
        // string descriptor in DBLOCK: u16 length, u16 offset
        let word = |k: usize| u16::from_le_bytes([p.cmem_var(offset + k, 1)[0], p.cmem_var(offset + k + 1, 1)[0]]);
        let (len, start) = (word(0), word(2));
        // SAFETY: the descriptor addresses a string inside cmem.
        p.cp = unsafe { p.cmem.add(DBLOCK + usize::from(start)) };
        p.len = i32::from(len);
        p.i = 0;
        Ok(())
    }
}

/// `DRAW` on `write_page`.
///
/// # Safety
/// See [`draw`].
pub unsafe fn qb_gfx_draw(im: *mut ImgStruct, s: *const u8, len: i32, cmem: *const u8) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { draw(&mut *im, s, len, cmem) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::testutil::TestImage;

    fn run(t: &mut TestImage, s: &str) -> i32 {
        let mut b = s.as_bytes().to_vec();
        b.push(0); // terminator, as qbs strings provide
        unsafe { draw(&mut t.img, b.as_ptr(), s.len() as i32, core::ptr::null()) }
    }

    #[test]
    fn moves_and_lines() {
        let mut t = TestImage::new(64, 64, 12); // aspect 1
        t.img.draw_color = 4;
        assert_eq!(run(&mut t, "BM10,10 R5 D5 L5 U5"), 0);
        assert_eq!((t.p8(10, 10), t.p8(15, 10), t.p8(15, 15), t.p8(10, 15)), (4, 4, 4, 4));
        assert_eq!(t.p8(9, 9), 0);
        assert_eq!((t.img.x, t.img.y), (10.0, 10.0));
        assert_eq!(run(&mut t, "c2 nE3 bm+0,10 f2"), 0);
        assert_eq!((t.p8(13, 7), t.p8(12, 22)), (2, 2));
        assert_eq!(t.img.draw_color, 2);
    }

    #[test]
    fn scale_angle_and_paint() {
        let mut t = TestImage::new(64, 64, 12);
        assert_eq!(run(&mut t, "S8 BM20,20 C3 R4 D4 L4 U4 BM+1,1 P5,3"), 0);
        assert_eq!((t.p8(28, 20), t.p8(24, 24)), (3, 5));
        assert_eq!(t.img.draw_scale, 2.0);
        let mut t = TestImage::new(64, 64, 12);
        assert_eq!(run(&mut t, "BM30,30 A1 C1 U5"), 0);
        assert_eq!(t.p8(25, 30), 1); // A1: up turns into left
        assert_eq!(t.img.draw_ta, 90.0);
        assert_eq!(run(&mut t, "TA0"), 0);
        assert_eq!(t.img.draw_ta, 0.0);
    }

    #[test]
    fn errors() {
        let mut t = TestImage::new(16, 16, 13);
        assert_eq!(run(&mut t, "Q"), 5);
        assert_eq!(run(&mut t, "M5"), 5);
        assert_eq!(run(&mut t, "C1.5"), 5);
        assert_eq!(run(&mut t, "A4"), 5);
        assert_eq!(run(&mut t, "S-1"), 5);
        assert_eq!(run(&mut t, "TB"), 5);
        let mut t = TestImage::new(16, 16, 0);
        assert_eq!(run(&mut t, "R1"), 5);
    }

    #[test]
    fn m_and_p_stop_at_the_end_of_the_string() {
        // the bytes after `len` are not part of the string (callers pass no
        // terminator); a comma there must not be taken as the separator
        let mut t = TestImage::new(16, 16, 13);
        let b = b"M5,5";
        assert_eq!(unsafe { draw(&mut t.img, b.as_ptr(), 2, core::ptr::null()) }, 5);
        let b = b"BM3,3P1,1";
        assert_eq!(unsafe { draw(&mut t.img, b.as_ptr(), 7, core::ptr::null()) }, 5);
        assert_eq!(t.count_nonzero(), 0);
        // an exact-size buffer with nothing after it
        t.img.draw_color = 4;
        let b: Box<[u8]> = b"BM2,2 R3".to_vec().into_boxed_slice();
        assert_eq!(unsafe { draw(&mut t.img, b.as_ptr(), b.len() as i32, core::ptr::null()) }, 0);
        assert_eq!((t.p8(2, 2), t.p8(5, 2), t.p8(6, 2)), (4, 4, 0));
    }
}
