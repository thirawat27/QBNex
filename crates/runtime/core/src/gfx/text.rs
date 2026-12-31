//! Text in graphics modes with the built-in 8x8, 8x14 and 8x16 fonts
//! (the default-font part of `printchr`). Custom fonts (`_LOADFONT`) and text
//! surfaces are drawn elsewhere.

use super::blend::{blend_onto, pset};
use super::data::{charset8x16, charset8x8};
use super::{ImgStruct, IMG_HARDWARE};

/// Height and glyphs of built-in font 8, 14 or 16: 8 bytes a row, `rows` rows of every
/// character `cell` bytes apart. `None` for another font number.
struct Font {
    rows: i32,
    cell: usize,
    glyphs: &'static [u8],
}

impl Font {
    fn of(im: &ImgStruct) -> Option<Font> {
        match im.font {
            8 => Some(Font { rows: 8, cell: 64, glyphs: &charset8x8[..] }),
            // rows 1..=14 of the 8x16 glyph
            14 => Some(Font { rows: 14, cell: 128, glyphs: &charset8x16[8..] }),
            16 => Some(Font { rows: 16, cell: 128, glyphs: &charset8x16[..] }),
            _ => None,
        }
    }

    /// Draws character `ch` with its top left corner at (`left`, `top`) in the colors and
    /// the `_PRINTMODE` of `im` (1 keep background, 2 only background, 3 fill), the part
    /// inside the rectangle `clip` (x1, y1, x2, y2; inclusive).
    ///
    /// # Safety
    /// `im` must be a valid surface and `clip` inside it.
    unsafe fn draw(&self, im: &ImgStruct, ch: u8, left: i32, top: i32, clip: [i32; 4]) {
        let (ink, paper) = match im.print_mode {
            3 => (true, true),
            1 => (true, false),
            2 => (false, true),
            _ => return,
        };
        let (left, top) = (i64::from(left), i64::from(top));
        let [x1, y1, x2, y2] = clip.map(i64::from);
        let (from, to) = ((x1 - left).max(0), (x2 - left + 1).min(8));
        if from >= to {
            return;
        }
        let start = usize::from(ch) * self.cell;
        let (color, background) = (im.color, im.background_color);
        for y in (y1 - top).max(0)..(y2 - top + 1).min(i64::from(self.rows)) {
            let row = &self.glyphs[start + y as usize * 8..][from as usize..to as usize];
            let (px, py) = ((left + from) as i32, (top + y) as i32);
            let shown = row.iter().map(|&g| if g != 0 { ink.then_some(color) } else { paper.then_some(background) });
            // SAFETY: the run is inside `clip`, so inside `im`.
            unsafe {
                if im.flags & IMG_HARDWARE != 0 || im.bytes_per_pixel != 4 {
                    for (x, c) in (px..).zip(shown) {
                        if let Some(c) = c {
                            pset(im, x, py, c);
                        }
                    }
                    continue;
                }
                let at = im.offset32().offset((py * i32::from(im.width) + px) as isize);
                for (p, c) in core::slice::from_raw_parts_mut(at, row.len()).iter_mut().zip(shown) {
                    match c {
                        Some(c) if im.alpha_disabled != 0 => *p = c,
                        Some(c) => blend_onto(p, c),
                        None => {}
                    }
                }
            }
        }
    }
}

/// Draws `character` at the text cursor of graphics surface `im` with font
/// 8, 14 or 16. Other font numbers draw nothing.
///
/// # Safety
/// `im` must be a valid surface. Pixels of the cell outside it are skipped (legacy
/// did not clip, and wrote past the buffer of an image smaller than one cell).
pub unsafe fn printchr_builtin(im: &ImgStruct, character: i32) {
    let Some(font) = Font::of(im) else { return };
    let x = 8 * (i32::from(im.cursor_x) - 1);
    let y = font.rows * (i32::from(im.cursor_y) - 1);
    let clip = [0, 0, i32::from(im.width) - 1, i32::from(im.height) - 1];
    // SAFETY: guaranteed by the caller; the built-in fonts are not unicode.
    unsafe { font.draw(im, character as u8, x, y, clip) };
}

/// `_PRINTSTRING` with font 8, 14 or 16: `text` with the top left corner of its
/// first character at pixel (`x`, `y`), 8 pixels a character, clipped to the
/// VIEW of `im`. Other font numbers draw nothing.
///
/// # Safety
/// `im` must be a valid graphics surface.
pub unsafe fn printstring_builtin(im: &ImgStruct, x: i32, y: i32, text: &[u8]) {
    let Some(font) = Font::of(im) else { return };
    let clip = [im.view_x1, im.view_y1, im.view_x2, im.view_y2];
    for (n, &ch) in text.iter().enumerate() {
        let left = x.saturating_add((n as i32).saturating_mul(8));
        // SAFETY: the VIEW rectangle lies inside the surface.
        unsafe { font.draw(im, ch, left, y, clip) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::testutil::TestImage;

    #[test]
    fn glyph_cell_position_and_modes() {
        let mut t = TestImage::new(32, 32, 13); // font 8
        t.img.cursor_x = 2;
        t.img.cursor_y = 3;
        t.img.color = 5;
        t.img.background_color = 1;
        unsafe { printchr_builtin(&t.img, 'A' as i32) };
        // the cell (8..16, 16..24) is fully painted: ink 5, paper 1
        let cell: Vec<u8> = (16..24).flat_map(|y| (8..16).map(move |x| (x, y))).map(|(x, y)| t.p8(x, y)).collect();
        assert!(cell.iter().all(|c| *c == 5 || *c == 1));
        assert!(cell.contains(&5) && cell.contains(&1));
        assert_eq!(t.p8(7, 16), 0);
        // print mode 1 keeps the background
        let mut u = TestImage::new(32, 32, 13);
        u.img.print_mode = 1;
        u.img.color = 5;
        unsafe { printchr_builtin(&u.img, 'A' as i32 + 256) }; // only the low byte counts
        assert!((0..8).flat_map(|y| (0..8).map(move |x| (x, y))).all(|(x, y)| u.p8(x, y) == 5 || u.p8(x, y) == 0));
        assert_eq!(u.count_nonzero(), cell.iter().filter(|c| **c == 5).count());
    }

    #[test]
    fn printstring_draws_at_a_pixel_position_and_clips() {
        let mut t = TestImage::new(20, 10, 13); // font 8
        t.img.color = 7;
        t.img.background_color = 2;
        t.img.print_mode = 3;
        // the third character starts at x 19 and runs past the right edge; rows 3..10 of 8 fit
        unsafe { printstring_builtin(&t.img, 3, 3, b"ABC") };
        assert_eq!(t.p8(2, 3), 0);
        assert_eq!(t.p8(3, 2), 0);
        for y in 3..10 {
            for x in 3..20 {
                let (ch, gx) = (b"ABC"[(x - 3) / 8], (x - 3) % 8);
                let ink = charset8x8[usize::from(ch) * 64 + (y - 3) * 8 + gx] != 0;
                assert_eq!(t.p8(x, y), if ink { 7 } else { 2 }, "pixel {x},{y}");
            }
        }
        // entirely outside: nothing is written
        let u = TestImage::new(8, 8, 13);
        unsafe { printstring_builtin(&u.img, -100, 50, b"A") };
        assert_eq!(u.count_nonzero(), 0);
    }

    #[test]
    fn font14_uses_rows_1_to_14_of_8x16() {
        let mut t = TestImage::new(8, 14, 9);
        t.img.color = 15;
        t.img.print_mode = 1;
        unsafe { printchr_builtin(&t.img, 'H' as i32) };
        for y in 0..14 {
            for x in 0..8 {
                let ink = charset8x16['H' as usize * 128 + (y + 1) * 8 + x] != 0;
                assert_eq!(t.p8(x, y) == 15, ink);
            }
        }
    }
}
