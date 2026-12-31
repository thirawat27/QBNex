//! Software alpha blending and the `pset`/`pset_and_clip` pixel writers, as in QB64.
//!
//! QB64 looked every channel up in tables (`cblend`/`ablend`, 16 MB for all alphas)
//! of `CINT(a/255*src + (1-a/255)*dst)`. The exact quotient is never halfway between two
//! integers (255 is odd), so it is `(a*src + (255-a)*dst + 127) / 255` in integers: the
//! same bytes without the tables (see `blend_matches_the_legacy_tables`).

use super::{ImgStruct, IMG_HARDWARE};

/// `s` over `d` (ARGB), the result of the legacy tables for every alpha.
#[inline(always)]
fn over(d: u32, s: u32) -> u32 {
    const LOW: u32 = 0x00FF_00FF;
    let a = s >> 24;
    let inv = 255 - a;
    // two channels at a time, 16 bits apart; x / 255 rounded = (x + 128 + ((x + 128) >> 8)) >> 8
    let rb = (s & LOW) * a + (d & LOW) * inv + 0x0080_0080;
    let rb = (rb + (rb >> 8 & LOW)) >> 8 & LOW;
    // the alpha: 255 over the destination's
    let ag = (s >> 8 & 0xFF | 0x00FF_0000) * a + (d >> 8 & LOW) * inv + 0x0080_0080;
    let ag = (ag + (ag >> 8 & LOW)) & !LOW;
    rb | ag
}

/// The legacy blend of `s` onto `d`: alpha 127 and 128 take the average of the colors.
#[inline(always)]
fn blend(d: u32, s: u32) -> u32 {
    let o = over(d, s);
    if (s >> 24).wrapping_sub(127) < 2 {
        ((d & 0xFE_FEFE) + (s & 0xFE_FEFE)) >> 1 | o & 0xFF00_0000
    } else {
        o
    }
}

/// Blends `col` (ARGB) onto `*p`.
///
/// # Safety
/// `p` must be valid for reads and writes.
#[inline]
pub unsafe fn blend_onto(p: *mut u32, col: u32) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        match col >> 24 {
            255 => *p = col,
            0 => {}
            _ => *p = blend(*p, col),
        }
    }
}

/// Blends the pixels of `src` onto those of `dst`, as [`blend_onto`] one by one.
pub fn blend_row(dst: &mut [u32], src: &[u32]) {
    let (d4, d_rest) = dst.as_chunks_mut::<4>();
    let (s4, s_rest) = src.as_chunks::<4>();
    for (d, s) in d4.iter_mut().zip(s4) {
        // pictures are mostly runs of solid or clear pixels
        let (all, any) = (s[0] & s[1] & s[2] & s[3], s[0] | s[1] | s[2] | s[3]);
        if all >> 24 == 255 {
            *d = *s;
        } else if any >> 24 != 0 {
            *d = [blend(d[0], s[0]), blend(d[1], s[1]), blend(d[2], s[2]), blend(d[3], s[3])];
        }
    }
    for (d, s) in d_rest.iter_mut().zip(s_rest) {
        *d = blend(*d, *s);
    }
}

/// Blends `col` onto every pixel of `dst`.
pub fn blend_fill(dst: &mut [u32], col: u32) {
    match col >> 24 {
        255 => dst.fill(col),
        0 => {}
        // (the test for the average is outside the loop, which the compiler then vectorizes)
        127 | 128 => dst.iter_mut().for_each(|d| *d = ((*d & 0xFE_FEFE) + (col & 0xFE_FEFE)) >> 1 | over(*d, col) & 0xFF00_0000),
        _ => dst.iter_mut().for_each(|d| *d = over(*d, col)),
    }
}

/// Legacy `pset(x,y,col)`: writes one pixel of `im` without clipping.
///
/// # Safety
/// `(x, y)` must lie inside `im`, whose pixel buffer must be valid.
#[inline]
pub unsafe fn pset(im: &ImgStruct, x: i32, y: i32, col: u32) {
    if im.flags & IMG_HARDWARE != 0 && super::canvas::fill(im, x, y, x, y, col) {
        return;
    }
    // Cannot overflow for an in-surface point: registry::qb_imgframe caps a
    // surface at i32::MAX bytes, so width * height fits in i32.
    let idx = (y * i32::from(im.width) + x) as isize;
    // SAFETY: guaranteed by the caller.
    unsafe {
        if im.bytes_per_pixel == 1 {
            *im.offset.offset(idx) = (col & im.mask) as u8;
        } else if im.alpha_disabled != 0 {
            *im.offset32().offset(idx) = col;
        } else {
            blend_onto(im.offset32().offset(idx), col);
        }
    }
}

/// Legacy `pset_and_clip`: `pset` limited to the VIEW rectangle.
///
/// # Safety
/// The VIEW rectangle must lie inside `im`.
#[inline]
pub unsafe fn pset_and_clip(im: &ImgStruct, x: i32, y: i32, col: u32) {
    if x >= im.view_x1 && x <= im.view_x2 && y >= im.view_y1 && y <= im.view_y2 {
        // SAFETY: inside the view, hence inside the image.
        unsafe { pset(im, x, y, col) };
    }
}

/// Plots one pixel with blending (custom fonts).
///
/// # Safety
/// `im` must be a valid surface and `(x, y)` inside it.
pub unsafe fn qb_gfx_pset(im: *const ImgStruct, x: i32, y: i32, col: u32) {
    // SAFETY: guaranteed by the caller.
    unsafe { pset(&*im, x, y, col) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::testutil::TestImage;

    /// Every alpha with every pair of source and destination bytes gives what the tables
    /// of QB64 held, built here the way it built them.
    #[test]
    fn blend_matches_the_legacy_tables() {
        use crate::gfx::qbr_f2l;
        for a in 0..256u32 {
            let f = (f64::from(a as f32) / 255.0) as f32;
            let inv = 1.0 - f64::from(f);
            for s in 0..256u32 {
                for d in 0..256u32 {
                    let color = qbr_f2l((f64::from(f * s as f32) + inv * f64::from(d as f32)) as f32) as u32;
                    // (the tables were not used for the average, nor for 0 and 255)
                    let color = match a {
                        127 | 128 => ((d & 0xFE) + (s & 0xFE)) >> 1,
                        _ => color,
                    };
                    let f1 = (1.0 - f64::from(f)) as f32;
                    let f2 = (1.0 - f64::from((f64::from(d as f32) / 255.0) as f32)) as f32;
                    let alpha = qbr_f2l(((1.0 - f64::from(f1 * f2)) * 255.0) as f32) as u32;
                    let got = blend(d * 0x0101_0101, (a << 24) | (s * 0x01_0101));
                    assert_eq!(got, (alpha << 24) | (color * 0x01_0101), "alpha {a}, {s} over {d}");
                }
            }
        }
    }

    #[test]
    fn rows_blend_as_single_pixels() {
        let mix = |i: u32| i.wrapping_mul(0x9E37_79B1).rotate_left(i % 31);
        for len in 0..40usize {
            for kind in 0..4 {
                let src: Vec<u32> = (0..len as u32)
                    .map(|i| match kind {
                        0 => mix(i + 7),
                        1 => mix(i) | 0xFF00_0000,
                        2 => mix(i) & 0xFF_FFFF,
                        _ => mix(i) & 0xFF_FFFF | [0, 255, 127, 128, 200][i as usize / 3 % 5] << 24,
                    })
                    .collect();
                let dst: Vec<u32> = (0..len as u32).map(|i| mix(i + 1000)).collect();
                let one_by_one = |color: &dyn Fn(usize) -> u32| {
                    let mut d = dst.clone();
                    // SAFETY: `p` is a pixel of `d`.
                    d.iter_mut().enumerate().for_each(|(i, p)| unsafe { blend_onto(p, color(i)) });
                    d
                };
                let mut got = dst.clone();
                blend_row(&mut got, &src);
                assert_eq!(got, one_by_one(&|i| src[i]), "row of {len}, kind {kind}");
                for &col in &src {
                    let mut got = dst.clone();
                    blend_fill(&mut got, col);
                    assert_eq!(got, one_by_one(&|_| col), "fill of {len} with {col:08X}");
                }
            }
        }
    }

    #[test]
    fn pset_8bit_masks_color() {
        let t = TestImage::new(4, 4, 12);
        unsafe { pset(&t.img, 1, 2, 0x1F) };
        assert_eq!(t.p8(1, 2), 0x0F);
    }

    #[test]
    fn pset_32bit_alpha_paths() {
        let mut t = TestImage::new(4, 1, 32);
        t.pixels[0] = 0xFF00_0000;
        unsafe { pset(&t.img, 0, 0, 0x00FF_FFFF) }; // alpha 0: no change
        assert_eq!(t.p32(0, 0), 0xFF00_0000);
        unsafe { pset(&t.img, 0, 0, 0x80FE_FEFE) }; // half: average
        assert_eq!(t.p32(0, 0) & 0xFFFFFF, 0x7F7F7F);
        assert_eq!(t.p32(0, 0) >> 24, 0xFF);
        unsafe { pset(&t.img, 1, 0, 0x4000_00FF) };
        assert_eq!(t.p32(1, 0) & 0xFF, 64);
        t.img.alpha_disabled = 1;
        unsafe { pset(&t.img, 2, 0, 0x1234_5678) };
        assert_eq!(t.p32(2, 0), 0x1234_5678);
    }

    #[test]
    fn pset_and_clip_respects_view() {
        let mut t = TestImage::new(4, 4, 13);
        t.img.view_x1 = 1;
        t.img.view_y1 = 1;
        t.img.view_x2 = 2;
        t.img.view_y2 = 2;
        unsafe {
            pset_and_clip(&t.img, 0, 0, 9);
            pset_and_clip(&t.img, 2, 2, 9);
        }
        assert_eq!(t.p8(0, 0), 0);
        assert_eq!(t.p8(2, 2), 9);
    }
}
