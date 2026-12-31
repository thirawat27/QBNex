//! PAINT: color fill (`sub_paint` 8-bit, `sub_paint32`, `sub_paint32x`) and
//! tiled fill (`sub_paint` with a pattern string).
//!
//! The legacy fills walk outwards from the start point, one pixel after the other.
//! Every pixel is tested before it is painted, so the filled set is the 4-connected
//! region of fillable pixels around the start point inside the VIEW, whatever the order.
//! The Rust code fills a run of a row at a time.

use crate::error::code;
use super::blend::blend_fill;
use super::{map_point_f2l, move_cursor, ImgStruct};

/// The fill shared by every PAINT variant. `test(offset)` tells whether a pixel not yet
/// painted is filled; `plot(offset, x, y, n)` paints `n` pixels to the right from (x, y).
/// The start pixel is painted whatever its test says.
fn flood(im: &ImgStruct, ix: i32, iy: i32, test: impl Fn(usize) -> bool, mut plot: impl FnMut(usize, i32, i32, usize)) {
    let width = im.width as usize;
    let (left, right) = (im.view_x1 as usize, im.view_x2 as usize);
    let mut done = vec![false; width * im.height as usize];
    // one pixel of every run still to fill
    let mut seeds = vec![(ix as usize, iy)];
    let mut first = true;
    while let Some((x, y)) = seeds.pop() {
        let row = y as usize * width;
        if done[row + x] {
            continue;
        }
        debug_assert!(first || test(row + x));
        first = false;
        let open = |done: &[bool], o: usize| !done[o] && test(o);
        let (mut x1, mut x2) = (x, x);
        while x1 > left && open(&done, row + x1 - 1) {
            x1 -= 1;
        }
        while x2 < right && open(&done, row + x2 + 1) {
            x2 += 1;
        }
        done[row + x1..=row + x2].fill(true);
        plot(row + x1, x1 as i32, y, x2 - x1 + 1);
        for y in [y - 1, y + 1] {
            if y < im.view_y1 || y > im.view_y2 {
                continue;
            }
            let row = y as usize * width;
            let mut inside = false;
            for x in x1..=x2 {
                let now = open(&done, row + x);
                if now && !inside {
                    seeds.push((x, y));
                }
                inside = now;
            }
        }
    }
}

/// Moves the graphics cursor (STEP or absolute) and maps it to pixels;
/// `None` when the point is outside the VIEW.
fn start_point(im: &mut ImgStruct, x: f32, y: f32, passed: i32) -> Option<(i32, i32)> {
    move_cursor(im, x, y, passed & 1 != 0);
    let (ix, iy) = map_point_f2l(im, im.x, im.y);
    if ix < im.view_x1 || iy < im.view_y1 || ix > im.view_x2 || iy > im.view_y2 {
        return None;
    }
    Some((ix, iy))
}

/// `PAINT [STEP](x, y)[, fill[, border]]`; passed: 1 = STEP, 2 = fill,
/// 4 = border, 8 = background string (illegal with a color fill).
///
/// # Safety
/// `im` must be a valid surface whose VIEW lies inside it.
pub unsafe fn paint_color(im: &mut ImgStruct, x: f32, y: f32, mut fillcol: u32, mut bordercol: u32, passed: i32) -> i32 {
    if im.text != 0 || passed & 8 != 0 {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    if passed & 2 == 0 {
        fillcol = im.color;
    }
    if passed & 4 == 0 {
        bordercol = fillcol;
    }
    if im.bytes_per_pixel != 4 {
        fillcol &= im.mask;
        bordercol &= im.mask;
    }
    im.draw_color = fillcol;
    let Some((ix, iy)) = start_point(im, x, y, passed) else { return 0 };
    let start = (iy * i32::from(im.width) + ix) as usize;
    let im: &ImgStruct = im;
    if im.bytes_per_pixel == 4 {
        let p = im.offset32();
        // SAFETY (all accesses): offsets come from points inside the view.
        let get = |o: usize| unsafe { *p.add(o) };
        if get(start) == bordercol {
            return 0;
        }
        flood(im, ix, iy, |o| get(o) != bordercol, |o, _, _, n| {
            let run = unsafe { core::slice::from_raw_parts_mut(p.add(o), n) };
            if im.alpha_disabled != 0 {
                run.fill(fillcol);
            } else {
                blend_fill(run, fillcol);
            }
        });
    } else {
        let p = im.offset;
        let get = |o: usize| u32::from(unsafe { *p.add(o) });
        if get(start) == bordercol {
            return 0;
        }
        flood(im, ix, iy, |o| get(o) != bordercol, |o, _, _, n| unsafe { p.add(o).write_bytes(fillcol as u8, n) });
    }
    0
}

/// Pattern decoding of the legacy `getptsize_*`/`getptcol_*` helpers.
#[derive(Clone, Copy)]
enum Pattern {
    Bpp1,
    Bpp2,
    Bpp4,
    Bpp8,
}

impl Pattern {
    fn for_mode(mode: u16) -> Pattern {
        match mode {
            1 => Pattern::Bpp2,
            2 => Pattern::Bpp1,
            13 => Pattern::Bpp8,
            _ => Pattern::Bpp4, // 7, 8, 9, 12 and every other mode
        }
    }
    fn size(self, len: usize) -> (usize, usize) {
        match self {
            Pattern::Bpp1 => (8, len),
            Pattern::Bpp2 => (4, len),
            Pattern::Bpp4 => (8, len.div_ceil(4)),
            Pattern::Bpp8 => (1, len),
        }
    }
    fn color(self, s: &[u8], x: usize, y: usize) -> u8 {
        match self {
            Pattern::Bpp1 => (s[y] >> (7 - x)) & 1,
            Pattern::Bpp2 => (s[y] >> ((3 - x) << 1)) & 3,
            Pattern::Bpp4 => {
                let mut c = 0u8;
                for i in 0..4 {
                    let byte = s.get(y * 4 + i).copied().unwrap_or(0);
                    if byte & (1 << (7 - x)) != 0 {
                        c |= 1 << i;
                    }
                }
                c
            }
            Pattern::Bpp8 => s[y],
        }
    }
}

/// `PAINT [STEP](x, y), tile$[, border]`; passed as for [`paint_color`]
/// (2 is required). A border of 0 counts as "not given": the fill then
/// spreads over pixels equal to the start pixel. A tile holds attributes:
/// a 32-bit page is error 5.
///
/// # Safety
/// `im` must be a valid surface whose VIEW lies inside it.
pub unsafe fn paint_tile(im: &mut ImgStruct, x: f32, y: f32, tile: &[u8], mut bordercol: u32, passed: i32) -> i32 {
    if passed & 2 == 0 || tile.is_empty() || im.bytes_per_pixel != 1 {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    let pat = Pattern::for_mode(im.compatible_mode);
    let (sx, sy) = pat.size(tile.len());
    // Legacy 8 x 64 byte tile table, indexed [x][y] and filled column by
    // column; rows >= 64 alias the next column exactly as in that flat array.
    let mut t = vec![0u8; 8 * 64 + sy];
    for xx in 0..sx {
        for yy in 0..sy {
            t[xx * 64 + yy] = pat.color(tile, xx, yy);
        }
    }
    let tile_at = |x: i32, y: i32| t[(x as usize % sx) * 64 + (y as usize % sy)];
    bordercol &= im.mask;
    let Some((ix, iy)) = start_point(im, x, y, passed) else { return 0 };
    let im: &ImgStruct = im;
    let p = im.offset;
    let start = (iy * i32::from(im.width) + ix) as usize;
    // SAFETY (all accesses): offsets come from points inside the view.
    let get = |o: usize| u32::from(unsafe { *p.add(o) });
    let first = get(start) & im.mask;
    if bordercol != 0 && get(start) == bordercol {
        return 0;
    }
    let test = |o: usize| if bordercol != 0 { get(o) != bordercol } else { get(o) == first };
    flood(im, ix, iy, test, |o, x, y, n| (0..n).for_each(|i| unsafe { *p.add(o + i) = tile_at(x + i as i32, y) }));
    0
}

// --- entry points ----------------------------------------------------------------

/// # Safety
/// `im` must be `write_page`.
pub unsafe fn qb_gfx_paint(im: *mut ImgStruct, x: f32, y: f32, fillcol: u32, bordercol: u32, passed: i32) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { paint_color(&mut *im, x, y, fillcol, bordercol, passed) }
}

/// # Safety
/// `im` must be `write_page`; `tile` readable for `len` bytes.
pub unsafe fn qb_gfx_paint_tile(
    im: *mut ImgStruct,
    x: f32,
    y: f32,
    tile: *const u8,
    len: i32,
    bordercol: u32,
    passed: i32,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let s = if tile.is_null() || len <= 0 { &[][..] } else { core::slice::from_raw_parts(tile, len as usize) };
        paint_tile(&mut *im, x, y, s, bordercol, passed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::line::sub_line;
    use crate::gfx::testutil::TestImage;

    /// The legacy walk, one pixel after the other: what [`flood`] must fill.
    #[allow(clippy::int_plus_one)] // same comparisons as legacy
    fn walk(
        im: &ImgStruct,
        ix: i32,
        iy: i32,
        mut test: impl FnMut(usize) -> bool,
        mut plot: impl FnMut(usize, i32, i32),
    ) {
        let width = i32::from(im.width);
        let mut done = vec![false; usize::from(im.width) * usize::from(im.height)];
        done[(iy * width + ix) as usize] = true;
        // node: (x, y, type) where type bits are 1 left, 2 right, 4 above, 8 below
        let mut a: Vec<(i32, i32, u8)> = vec![(ix, iy, 15)];
        let mut b: Vec<(i32, i32, u8)> = Vec::new();
        loop {
            b.clear();
            for &(x, y, t) in &a {
                let mut visit = |x2: i32, y2: i32, nt: u8| {
                    let off = (y2 * width + x2) as usize;
                    if !done[off] {
                        done[off] = true;
                        if test(off) {
                            plot(off, x2, y2);
                            b.push((x2, y2, nt));
                        }
                    }
                };
                if t & 1 != 0 && x - 1 >= im.view_x1 {
                    visit(x - 1, y, 13);
                }
                if t & 2 != 0 && x + 1 <= im.view_x2 {
                    visit(x + 1, y, 14);
                }
                if t & 4 != 0 && y - 1 >= im.view_y1 {
                    visit(x, y - 1, 7);
                }
                if t & 8 != 0 && y + 1 <= im.view_y2 {
                    visit(x, y + 1, 11);
                }
            }
            if b.is_empty() {
                return;
            }
            core::mem::swap(&mut a, &mut b);
        }
    }

    #[test]
    fn runs_fill_what_the_legacy_walk_filled() {
        let mut seed = 0xD1B5_4A32_D192_ED03u64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 20) % n
        };
        for round in 0..3000 {
            let (w, h) = (1 + rnd(30) as u16, 1 + rnd(20) as u16);
            let mut t = TestImage::new(w, h, 13);
            let walls = rnd(60);
            for o in 0..usize::from(w) * usize::from(h) {
                // SAFETY: inside the image.
                unsafe { *t.img.offset.add(o) = u8::from(rnd(100) < walls) };
            }
            if rnd(2) == 0 {
                (t.img.view_x1, t.img.view_y1) = (rnd(w.into()) as i32, rnd(h.into()) as i32);
                t.img.view_x2 = t.img.view_x1 + rnd((i32::from(w) - t.img.view_x1) as u64) as i32;
                t.img.view_y2 = t.img.view_y1 + rnd((i32::from(h) - t.img.view_y1) as u64) as i32;
            }
            let ix = t.img.view_x1 + rnd((t.img.view_x2 - t.img.view_x1 + 1) as u64) as i32;
            let iy = t.img.view_y1 + rnd((t.img.view_y2 - t.img.view_y1 + 1) as u64) as i32;
            let start = iy as usize * usize::from(w) + ix as usize;
            let open = |o: usize| t.bytes()[o] == 0;
            let mut want = vec![0; t.bytes().len()];
            want[start] = 1;
            walk(&t.img, ix, iy, open, |o, _, _| want[o] += 1);
            let mut got = vec![0; want.len()];
            flood(&t.img, ix, iy, open, |o, x, y, n| {
                assert_eq!(o, y as usize * usize::from(w) + x as usize);
                got[o..o + n].iter_mut().for_each(|c| *c += 1);
            });
            assert_eq!(got, want, "round {round}: {w} x {h} from {ix}, {iy}");
        }
    }

    fn boxed(mode: u16) -> Box<TestImage> {
        let mut t = TestImage::new(16, 16, mode);
        let c = if mode == 32 { 0xFFFF_FFFF } else { 15 };
        unsafe { sub_line(&mut t.img, 2.0, 2.0, 10.0, 10.0, c, 1, 0, 1 | 8) };
        t
    }

    #[test]
    fn fills_inside_border_only() {
        let mut t = boxed(13);
        assert_eq!(unsafe { paint_color(&mut t.img, 5.0, 5.0, 4, 15, 1 << 1 | 1 << 2) }, 0);
        assert_eq!(t.p8(5, 5), 4);
        assert_eq!(t.p8(3, 9), 4);
        assert_eq!(t.p8(2, 2), 15);
        assert_eq!(t.p8(1, 1), 0);
        assert_eq!(t.p8(12, 12), 0);
        assert_eq!(t.img.draw_color, 4);
        assert_eq!((t.img.x, t.img.y), (5.0, 5.0));
    }

    #[test]
    fn border_defaults_to_fill_color() {
        let mut t = boxed(13);
        t.img.color = 15;
        unsafe { paint_color(&mut t.img, 0.0, 0.0, 0, 0, 0) }; // fill outside with 15
        assert_eq!(t.p8(0, 0), 15);
        assert_eq!(t.p8(15, 15), 15);
        assert_eq!(t.p8(5, 5), 0);
    }

    #[test]
    fn start_on_border_does_nothing() {
        let mut t = boxed(13);
        unsafe { paint_color(&mut t.img, 2.0, 2.0, 4, 15, 6) };
        assert_eq!(t.p8(5, 5), 0);
    }

    #[test]
    fn fill_32bit_with_and_without_blending() {
        let mut t = boxed(32);
        unsafe { paint_color(&mut t.img, 5.0, 5.0, 0xFF00_FF00, 0xFFFF_FFFF, 6) };
        assert_eq!(t.p32(5, 5), 0xFF00_FF00);
        assert_eq!(t.p32(0, 0), 0);
        let mut t = boxed(32);
        unsafe { paint_color(&mut t.img, 5.0, 5.0, 0x8000_FE00, 0xFFFF_FFFF, 6) };
        assert_eq!(t.p32(5, 5) & 0xFFFFFF, 0x007F00);
        let mut t = boxed(32);
        t.img.alpha_disabled = 1;
        unsafe { paint_color(&mut t.img, 5.0, 5.0, 0x1200_FE00, 0xFFFF_FFFF, 6) };
        assert_eq!(t.p32(5, 5), 0x1200_FE00);
    }

    #[test]
    fn color_paint_errors() {
        let mut t = TestImage::new(8, 8, 0);
        assert_eq!(unsafe { paint_color(&mut t.img, 0.0, 0.0, 1, 1, 6) }, 5);
        let mut t = boxed(13);
        assert_eq!(unsafe { paint_color(&mut t.img, 0.0, 0.0, 1, 1, 8) }, 5);
    }

    #[test]
    fn tile_screen13_uses_one_byte_per_pixel() {
        let mut t = boxed(13);
        // tile rows: 2 rows of single-byte colors 7 and 9
        assert_eq!(unsafe { paint_tile(&mut t.img, 5.0, 5.0, &[7, 9], 15, 2 | 4) }, 0);
        assert_eq!(t.p8(5, 4), 7); // row 4 even -> 7
        assert_eq!(t.p8(5, 5), 9);
        assert_eq!(t.p8(1, 1), 0);
    }

    #[test]
    fn tile_screen12_planar_bits() {
        let mut t = boxed(12);
        // 4 planes, one row: plane0 = &H80 -> leftmost pixel gets bit 0
        unsafe { paint_tile(&mut t.img, 5.0, 5.0, &[0x80, 0x80, 0, 0], 15, 2 | 4) };
        assert_eq!(t.p8(8, 5), 3); // x % 8 == 0 -> colour 1+2
        assert_eq!(t.p8(5, 5), 0);
    }

    #[test]
    fn tile_errors() {
        let mut t = boxed(13);
        assert_eq!(unsafe { paint_tile(&mut t.img, 5.0, 5.0, &[], 15, 2) }, 5);
        assert_eq!(unsafe { paint_tile(&mut t.img, 5.0, 5.0, &[1], 15, 0) }, 5);
    }

    /// A tile holds attributes, one byte a pixel: a 32-bit page has none (the bytes
    /// were written into the first quarter of its rows).
    #[test]
    fn tile_on_a_32bit_page_is_an_error() {
        let mut t = boxed(32);
        let before = t.pixels.clone();
        assert_eq!(unsafe { paint_tile(&mut t.img, 5.0, 5.0, &[7, 9], 15, 2 | 4) }, 5);
        assert_eq!(t.pixels, before);
    }

    #[test]
    fn tile_without_border_fills_first_color_region() {
        let mut t = boxed(13);
        // border 0 means "not given": fill pixels equal to the start color
        unsafe { paint_tile(&mut t.img, 5.0, 5.0, &[3], 0, 2) };
        assert_eq!(t.p8(5, 5), 3);
        assert_eq!(t.p8(1, 1), 0);
    }
}
