//! Weight matrices kept in the format they were stored in (f32, f16, bf16 or
//! one of GGUF's block formats) and turned into f32 one row at a time while
//! they are multiplied, so a model takes the memory of its file, not four
//! bytes per weight.
//!
//! The block layouts follow `ggml-common.h`; the dequantization follows
//! `dequantize_row_*` in `ggml-quants.c`.

use std::cell::RefCell;

use rayon::prelude::*;

use super::iq_tables::{
    IQ1S_GRID, IQ2S_GRID, IQ2XS_GRID, IQ2XXS_GRID, IQ3S_GRID, IQ3XXS_GRID, KMASK_IQ2XS, KSIGNS_IQ2XS, KVALUES_IQ4NL,
};
use crate::io::f16_to_f32;
use crate::{Result, bail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WKind {
    F32,
    F16,
    Bf16,
    Q8_0,
    Q8_1,
    Q4_0,
    Q4_1,
    Q5_0,
    Q5_1,
    Q2K,
    Q3K,
    Q4K,
    Q5K,
    Q6K,
    Q8K,
    Iq4Nl,
    Iq4Xs,
    Iq3Xxs,
    Iq3S,
    Iq2Xxs,
    Iq2Xs,
    Iq2S,
    Iq1S,
    Iq1M,
}

impl WKind {
    /// (values, bytes) of one block.
    pub fn block(self) -> (usize, usize) {
        match self {
            WKind::F32 => (1, 4),
            WKind::F16 | WKind::Bf16 => (1, 2),
            WKind::Q8_0 => (32, 34),
            WKind::Q8_1 => (32, 36),
            WKind::Q4_0 | WKind::Iq4Nl => (32, 18),
            WKind::Q4_1 => (32, 20),
            WKind::Q5_0 => (32, 22),
            WKind::Q5_1 => (32, 24),
            WKind::Q2K => (256, 84),
            WKind::Q3K | WKind::Iq3S => (256, 110),
            WKind::Q4K => (256, 144),
            WKind::Q5K => (256, 176),
            WKind::Q6K => (256, 210),
            WKind::Q8K => (256, 292),
            WKind::Iq4Xs => (256, 136),
            WKind::Iq3Xxs => (256, 98),
            WKind::Iq2Xxs => (256, 66),
            WKind::Iq2Xs => (256, 74),
            WKind::Iq2S => (256, 82),
            WKind::Iq1S => (256, 50),
            WKind::Iq1M => (256, 56),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            WKind::F32 => "f32",
            WKind::F16 => "f16",
            WKind::Bf16 => "bf16",
            WKind::Q8_0 => "q8_0",
            WKind::Q8_1 => "q8_1",
            WKind::Q4_0 => "q4_0",
            WKind::Q4_1 => "q4_1",
            WKind::Q5_0 => "q5_0",
            WKind::Q5_1 => "q5_1",
            WKind::Q2K => "q2_k",
            WKind::Q3K => "q3_k",
            WKind::Q4K => "q4_k",
            WKind::Q5K => "q5_k",
            WKind::Q6K => "q6_k",
            WKind::Q8K => "q8_k",
            WKind::Iq4Nl => "iq4_nl",
            WKind::Iq4Xs => "iq4_xs",
            WKind::Iq3Xxs => "iq3_xxs",
            WKind::Iq3S => "iq3_s",
            WKind::Iq2Xxs => "iq2_xxs",
            WKind::Iq2Xs => "iq2_xs",
            WKind::Iq2S => "iq2_s",
            WKind::Iq1S => "iq1_s",
            WKind::Iq1M => "iq1_m",
        }
    }
}

/// A GGUF tensor type number as a [`WKind`].
pub fn kind_from_ggml(t: u32) -> Result<WKind> {
    Ok(match t {
        0 => WKind::F32,
        1 => WKind::F16,
        30 => WKind::Bf16,
        2 => WKind::Q4_0,
        3 => WKind::Q4_1,
        6 => WKind::Q5_0,
        7 => WKind::Q5_1,
        8 => WKind::Q8_0,
        9 => WKind::Q8_1,
        10 => WKind::Q2K,
        11 => WKind::Q3K,
        12 => WKind::Q4K,
        13 => WKind::Q5K,
        14 => WKind::Q6K,
        15 => WKind::Q8K,
        16 => WKind::Iq2Xxs,
        17 => WKind::Iq2Xs,
        18 => WKind::Iq3Xxs,
        19 => WKind::Iq1S,
        20 => WKind::Iq4Nl,
        21 => WKind::Iq3S,
        22 => WKind::Iq2S,
        23 => WKind::Iq4Xs,
        29 => WKind::Iq1M,
        _ => {
            let name = match t {
                24 => "I8",
                25 => "I16",
                26 => "I32",
                27 => "I64",
                28 => "F64",
                34 => "TQ1_0",
                35 => "TQ2_0",
                39 => "MXFP4",
                _ => "unknown",
            };
            bail!(
                "GGUF tensor type {name} ({t}) is not supported; these are: F32, F16, BF16, Q4_0, Q4_1, Q5_0, Q5_1, Q8_0, Q8_1, \
                 Q2_K, Q3_K, Q4_K, Q5_K, Q6_K, Q8_K, IQ1_S, IQ1_M, IQ2_XXS, IQ2_XS, IQ2_S, IQ3_XXS, IQ3_S, IQ4_NL, IQ4_XS"
            )
        }
    })
}

/// f32 weights are kept as f32 so the product reads them in place; every
/// other kind stays as the bytes of the file.
#[derive(Clone)]
enum Store {
    F32(Vec<f32>),
    Bytes(Vec<u8>),
}

/// A weight matrix: `rows` outputs by `cols` inputs (the layout of a Hugging
/// Face `nn.Linear.weight`), each row a whole number of blocks.
#[derive(Clone)]
pub struct Matrix {
    pub kind: WKind,
    pub rows: usize,
    pub cols: usize,
    data: Store,
}

impl std::fmt::Debug for Matrix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Matrix({}, {}x{})", self.kind.name(), self.rows, self.cols)
    }
}

/// f32 to IEEE half precision, rounding to nearest even (what ggml and numpy do).
pub(crate) fn f32_to_f16(v: f32) -> u16 {
    let x = v.to_bits();
    let sign = ((x >> 16) & 0x8000) as u16;
    let exp = ((x >> 23) & 0xff) as i32;
    let man = x & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    let round = |half: u32, rem: u32, mid: u32| if rem > mid || (rem == mid && half & 1 == 1) { half + 1 } else { half };
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        return sign | round(m >> shift, m & ((1 << shift) - 1), 1 << (shift - 1)) as u16;
    }
    // a carry out of the mantissa moves into the exponent, up to infinity, as it should
    sign | round(((e as u32) << 10) | (man >> 13), man & 0x1fff, 0x1000) as u16
}

#[inline]
fn half_at(b: &[u8], at: usize) -> f32 {
    f16_to_f32(u16::from_le_bytes([b[at], b[at + 1]]))
}

/// Scale and minimum `j` (0..8) of a Q4_K / Q5_K block (`get_scale_min_k4`).
#[inline]
fn scale_min_k4(j: usize, q: &[u8]) -> (f32, f32) {
    if j < 4 {
        ((q[j] & 63) as f32, (q[j + 4] & 63) as f32)
    } else {
        (((q[j + 4] & 0xf) | ((q[j - 4] >> 6) << 4)) as f32, ((q[j + 4] >> 4) | ((q[j] >> 6) << 4)) as f32)
    }
}

#[inline]
fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

#[inline]
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// `v`, negated when bit `j` of `signs` is set (the i-quants' sign masks).
#[inline]
fn signed(v: f32, signs: u8, j: usize) -> f32 {
    if signs & KMASK_IQ2XS[j] != 0 { -v } else { v }
}

/// Bit `j` of the high bits `qh` of a Q5_0 / Q5_1 block, as 16 or 0, for
/// value `j` (low nibbles) and value `j + 16` (high nibbles).
#[inline]
fn q5_high(qh: u32, j: usize) -> (u8, u8) {
    ((((qh >> j) << 4) & 0x10) as u8, ((qh >> (j + 12)) & 0x10) as u8)
}

/// The 16 six-bit scales of a Q3_K block, unpacked from its 12 bytes.
#[inline]
fn q3k_scales(s: &[u8]) -> [i8; 16] {
    const KMASK1: u32 = 0x0303_0303;
    const KMASK2: u32 = 0x0f0f_0f0f;
    let (a0, a1, tmp) = (u32_at(s, 0), u32_at(s, 4), u32_at(s, 8));
    let aux = [
        (a0 & KMASK2) | ((tmp & KMASK1) << 4),
        (a1 & KMASK2) | (((tmp >> 2) & KMASK1) << 4),
        ((a0 >> 4) & KMASK2) | (((tmp >> 4) & KMASK1) << 4),
        ((a1 >> 4) & KMASK2) | (((tmp >> 6) & KMASK1) << 4),
    ];
    let mut out = [0i8; 16];
    for (o, a) in out.as_chunks_mut::<4>().0.iter_mut().zip(aux) {
        *o = a.to_le_bytes().map(|b| b as i8);
    }
    out
}

/// Blocks of `kind` (`b` holds whole blocks) as f32 values into `y`.
fn dequant(kind: WKind, b: &[u8], y: &mut [f32]) {
    let (n, size) = kind.block();
    match kind {
        WKind::F32 => {
            for (v, c) in y.iter_mut().zip(b.as_chunks::<4>().0) {
                *v = f32::from_le_bytes(*c);
            }
        }
        WKind::F16 => {
            for (v, c) in y.iter_mut().zip(b.as_chunks::<2>().0) {
                *v = f16_to_f32(u16::from_le_bytes(*c));
            }
        }
        WKind::Bf16 => {
            for (v, c) in y.iter_mut().zip(b.as_chunks::<2>().0) {
                *v = f32::from_bits((u16::from_le_bytes(*c) as u32) << 16);
            }
        }
        WKind::Q8_0 => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                for (v, &q) in y.iter_mut().zip(&blk[2..]) {
                    *v = q as i8 as f32 * d;
                }
            }
        }
        WKind::Q8_1 => {
            // the second half is d times the sum of the quants, which the values do not need
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                for (v, &q) in y.iter_mut().zip(&blk[4..]) {
                    *v = q as i8 as f32 * d;
                }
            }
        }
        WKind::Q8K => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = f32::from_le_bytes([blk[0], blk[1], blk[2], blk[3]]);
                for (v, &q) in y.iter_mut().zip(&blk[4..260]) {
                    *v = d * q as i8 as f32;
                }
            }
        }
        WKind::Q4_0 => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let qs = &blk[2..18];
                for i in 0..16 {
                    y[i] = ((qs[i] & 0xf) as i32 - 8) as f32 * d;
                    y[i + 16] = ((qs[i] >> 4) as i32 - 8) as f32 * d;
                }
            }
        }
        WKind::Q4_1 => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let (d, m) = (half_at(blk, 0), half_at(blk, 2));
                let qs = &blk[4..20];
                for i in 0..16 {
                    y[i] = (qs[i] & 0xf) as f32 * d + m;
                    y[i + 16] = (qs[i] >> 4) as f32 * d + m;
                }
            }
        }
        WKind::Q5_0 => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let qh = u32_at(blk, 2);
                let qs = &blk[6..22];
                for j in 0..16 {
                    let (h0, h1) = q5_high(qh, j);
                    y[j] = (((qs[j] & 0xf) | h0) as i32 - 16) as f32 * d;
                    y[j + 16] = (((qs[j] >> 4) | h1) as i32 - 16) as f32 * d;
                }
            }
        }
        WKind::Q5_1 => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let (d, m) = (half_at(blk, 0), half_at(blk, 2));
                let qh = u32_at(blk, 4);
                let qs = &blk[8..24];
                for j in 0..16 {
                    let (h0, h1) = q5_high(qh, j);
                    y[j] = ((qs[j] & 0xf) | h0) as f32 * d + m;
                    y[j + 16] = ((qs[j] >> 4) | h1) as f32 * d + m;
                }
            }
        }
        WKind::Q2K => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let (scales, qs) = (&blk[..16], &blk[16..80]);
                let (d, dmin) = (half_at(blk, 80), half_at(blk, 82));
                // 16 groups of 16 values: group g takes bits 2*(g/2 % 4) of bytes
                // (g % 2) * 16.. of the 32 bytes of its half
                for (g, y) in y.as_chunks_mut::<16>().0.iter_mut().enumerate() {
                    let sc = scales[g];
                    let (dl, ml) = (d * (sc & 0xf) as f32, dmin * (sc >> 4) as f32);
                    let q = &qs[32 * (g / 8) + 16 * (g % 2)..][..16];
                    let shift = 2 * ((g / 2) % 4);
                    for (v, &q) in y.iter_mut().zip(q) {
                        *v = dl * ((q >> shift) & 3) as f32 - ml;
                    }
                }
            }
        }
        WKind::Q3K => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let (hm, qs) = (&blk[..32], &blk[32..96]);
                let scales = q3k_scales(&blk[96..108]);
                let d = half_at(blk, 108);
                for (g, y) in y.as_chunks_mut::<16>().0.iter_mut().enumerate() {
                    let dl = d * (scales[g] as i32 - 32) as f32;
                    let off = 16 * (g % 2);
                    let q = &qs[32 * (g / 8) + off..][..16];
                    let h = &hm[off..off + 16];
                    let shift = 2 * ((g / 2) % 4);
                    // the high-bit mask moves on one bit every 32 values, over the whole block
                    let m = 1u8 << (g / 2);
                    for ((v, &q), &h) in y.iter_mut().zip(q).zip(h) {
                        let hi = if h & m != 0 { 0 } else { 4 };
                        *v = dl * (((q >> shift) & 3) as i32 - hi) as f32;
                    }
                }
            }
        }
        WKind::Q4K => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let (d, dmin) = (half_at(blk, 0), half_at(blk, 2));
                let scales = &blk[4..16];
                let qs = &blk[16..144];
                for g in 0..4 {
                    let (sc1, m1) = scale_min_k4(2 * g, scales);
                    let (sc2, m2) = scale_min_k4(2 * g + 1, scales);
                    let (d1, m1, d2, m2) = (d * sc1, dmin * m1, d * sc2, dmin * m2);
                    let q = &qs[32 * g..32 * g + 32];
                    let y = &mut y[64 * g..64 * g + 64];
                    for l in 0..32 {
                        y[l] = d1 * (q[l] & 0xf) as f32 - m1;
                        y[l + 32] = d2 * (q[l] >> 4) as f32 - m2;
                    }
                }
            }
        }
        WKind::Q5K => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let (d, dmin) = (half_at(blk, 0), half_at(blk, 2));
                let scales = &blk[4..16];
                let qh = &blk[16..48];
                let qs = &blk[48..176];
                for g in 0..4 {
                    let (sc1, m1) = scale_min_k4(2 * g, scales);
                    let (sc2, m2) = scale_min_k4(2 * g + 1, scales);
                    let (d1, m1, d2, m2) = (d * sc1, dmin * m1, d * sc2, dmin * m2);
                    let (u1, u2) = (1u8 << (2 * g), 2u8 << (2 * g));
                    let q = &qs[32 * g..32 * g + 32];
                    let y = &mut y[64 * g..64 * g + 64];
                    for l in 0..32 {
                        let hi1 = if qh[l] & u1 != 0 { 16 } else { 0 };
                        let hi2 = if qh[l] & u2 != 0 { 16 } else { 0 };
                        y[l] = d1 * ((q[l] & 0xf) + hi1) as f32 - m1;
                        y[l + 32] = d2 * ((q[l] >> 4) + hi2) as f32 - m2;
                    }
                }
            }
        }
        WKind::Q6K => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 208);
                for half in 0..2 {
                    let ql = &blk[64 * half..64 * half + 64];
                    let qh = &blk[128 + 32 * half..128 + 32 * half + 32];
                    let sc = &blk[192 + 8 * half..192 + 8 * half + 8];
                    let y = &mut y[128 * half..128 * half + 128];
                    for l in 0..32 {
                        let is = l / 16;
                        let q1 = ((ql[l] & 0xf) | ((qh[l] & 3) << 4)) as i32 - 32;
                        let q2 = ((ql[l + 32] & 0xf) | (((qh[l] >> 2) & 3) << 4)) as i32 - 32;
                        let q3 = ((ql[l] >> 4) | (((qh[l] >> 4) & 3) << 4)) as i32 - 32;
                        let q4 = ((ql[l + 32] >> 4) | (((qh[l] >> 6) & 3) << 4)) as i32 - 32;
                        y[l] = d * sc[is] as i8 as f32 * q1 as f32;
                        y[l + 32] = d * sc[is + 2] as i8 as f32 * q2 as f32;
                        y[l + 64] = d * sc[is + 4] as i8 as f32 * q3 as f32;
                        y[l + 96] = d * sc[is + 6] as i8 as f32 * q4 as f32;
                    }
                }
            }
        }
        WKind::Iq4Nl => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let qs = &blk[2..18];
                for j in 0..16 {
                    y[j] = d * KVALUES_IQ4NL[(qs[j] & 0xf) as usize] as f32;
                    y[j + 16] = d * KVALUES_IQ4NL[(qs[j] >> 4) as usize] as f32;
                }
            }
        }
        WKind::Iq4Xs => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let sh = u16_at(blk, 2);
                let (sl, qs) = (&blk[4..8], &blk[8..136]);
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let ls = ((sl[ib / 2] >> (4 * (ib % 2))) & 0xf) as i32 | ((((sh >> (2 * ib)) & 3) as i32) << 4);
                    let dl = d * (ls - 32) as f32;
                    let q = &qs[16 * ib..16 * ib + 16];
                    for j in 0..16 {
                        y[j] = dl * KVALUES_IQ4NL[(q[j] & 0xf) as usize] as f32;
                        y[j + 16] = dl * KVALUES_IQ4NL[(q[j] >> 4) as usize] as f32;
                    }
                }
            }
        }
        WKind::Iq2Xxs => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let at = 2 + 8 * ib;
                    let (idx, aux) = (&blk[at..at + 4], u32_at(blk, at + 4));
                    let db = d * (0.5 + (aux >> 28) as f32) * 0.25;
                    for (l, y) in y.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let grid = IQ2XXS_GRID[idx[l] as usize].to_le_bytes();
                        let signs = KSIGNS_IQ2XS[((aux >> (7 * l)) & 127) as usize];
                        for (j, v) in y.iter_mut().enumerate() {
                            *v = signed(db * grid[j] as f32, signs, j);
                        }
                    }
                }
            }
        }
        WKind::Iq2Xs => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let scales = &blk[66..74];
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let db = [d * (0.5 + (scales[ib] & 0xf) as f32) * 0.25, d * (0.5 + (scales[ib] >> 4) as f32) * 0.25];
                    for (l, y) in y.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let q = u16_at(blk, 2 + 2 * (4 * ib + l));
                        let grid = IQ2XS_GRID[(q & 511) as usize].to_le_bytes();
                        let signs = KSIGNS_IQ2XS[(q >> 9) as usize];
                        for (j, v) in y.iter_mut().enumerate() {
                            *v = signed(db[l / 2] * grid[j] as f32, signs, j);
                        }
                    }
                }
            }
        }
        WKind::Iq2S => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let (qs, signs, qh, scales) = (&blk[2..34], &blk[34..66], &blk[66..74], &blk[74..82]);
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let db = [d * (0.5 + (scales[ib] & 0xf) as f32) * 0.25, d * (0.5 + (scales[ib] >> 4) as f32) * 0.25];
                    for (l, y) in y.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let idx = qs[4 * ib + l] as usize | (((qh[ib] as usize) << (8 - 2 * l)) & 0x300);
                        let grid = IQ2S_GRID[idx].to_le_bytes();
                        let s = signs[4 * ib + l];
                        for (j, v) in y.iter_mut().enumerate() {
                            *v = signed(db[l / 2] * grid[j] as f32, s, j);
                        }
                    }
                }
            }
        }
        WKind::Iq3Xxs => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let qs = &blk[2..66];
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let aux = u32_at(blk, 66 + 4 * ib);
                    let db = d * (0.5 + (aux >> 28) as f32) * 0.5;
                    let q = &qs[8 * ib..8 * ib + 8];
                    for (l, y) in y.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let signs = KSIGNS_IQ2XS[((aux >> (7 * l)) & 127) as usize];
                        let g1 = IQ3XXS_GRID[q[2 * l] as usize].to_le_bytes();
                        let g2 = IQ3XXS_GRID[q[2 * l + 1] as usize].to_le_bytes();
                        for j in 0..4 {
                            y[j] = signed(db * g1[j] as f32, signs, j);
                            y[j + 4] = signed(db * g2[j] as f32, signs, j + 4);
                        }
                    }
                }
            }
        }
        WKind::Iq3S => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let (qs, qh, signs, scales) = (&blk[2..66], &blk[66..74], &blk[74..106], &blk[106..110]);
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let sc = (scales[ib / 2] >> (4 * (ib % 2))) & 0xf;
                    let db = d * (1 + 2 * sc as i32) as f32;
                    let (q, h, s) = (&qs[8 * ib..8 * ib + 8], qh[ib] as usize, &signs[4 * ib..4 * ib + 4]);
                    for (l, y) in y.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let g1 = IQ3S_GRID[q[2 * l] as usize | ((h << (8 - 2 * l)) & 256)].to_le_bytes();
                        let g2 = IQ3S_GRID[q[2 * l + 1] as usize | ((h << (7 - 2 * l)) & 256)].to_le_bytes();
                        for j in 0..4 {
                            y[j] = signed(db * g1[j] as f32, s[l], j);
                            y[j + 4] = signed(db * g2[j] as f32, s[l], j + 4);
                        }
                    }
                }
            }
        }
        WKind::Iq1S => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let d = half_at(blk, 0);
                let qs = &blk[2..34];
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let qh = u16_at(blk, 34 + 2 * ib) as usize;
                    let dl = d * (2 * ((qh >> 12) & 7) + 1) as f32;
                    let delta = if qh & 0x8000 != 0 { -IQ1S_DELTA } else { IQ1S_DELTA };
                    for (l, y) in y.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let grid = IQ1S_GRID[qs[4 * ib + l] as usize | (((qh >> (3 * l)) & 7) << 8)].to_le_bytes();
                        for (v, g) in y.iter_mut().zip(grid) {
                            *v = dl * (g as i8 as f32 + delta);
                        }
                    }
                }
            }
        }
        WKind::Iq1M => {
            for (blk, y) in b.chunks_exact(size).zip(y.chunks_exact_mut(n)) {
                let (qs, qh) = (&blk[..32], &blk[32..48]);
                let sc = [u16_at(blk, 48), u16_at(blk, 50), u16_at(blk, 52), u16_at(blk, 54)];
                // the block's f16 scale is spread over the top four bits of the four scale words
                let d = f16_to_f32((sc[0] >> 12) | ((sc[1] >> 8) & 0x00f0) | ((sc[2] >> 4) & 0x0f00) | (sc[3] & 0xf000));
                for (ib, y) in y.as_chunks_mut::<32>().0.iter_mut().enumerate() {
                    let s = sc[ib / 2] >> (6 * (ib % 2));
                    let dl = [d * (2 * (s & 7) + 1) as f32, d * (2 * ((s >> 3) & 7) + 1) as f32];
                    let (q, h) = (&qs[4 * ib..4 * ib + 4], &qh[2 * ib..2 * ib + 2]);
                    for (l, y) in y.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let hb = (h[l / 2] >> (4 * (l % 2))) as usize;
                        let grid = IQ1S_GRID[q[l] as usize | ((hb & 7) << 8)].to_le_bytes();
                        let delta = if hb & 8 != 0 { -IQ1S_DELTA } else { IQ1S_DELTA };
                        for (v, g) in y.iter_mut().zip(grid) {
                            *v = dl[l / 2] * (g as i8 as f32 + delta);
                        }
                    }
                }
            }
        }
    }
}

/// The offset IQ1_S and IQ1_M add to every grid value (`IQ1S_DELTA`).
const IQ1S_DELTA: f32 = 0.125;

/// Q8_0 blocks of `v` (a multiple of 32 values) appended to `out`, as ggml's
/// `quantize_row_q8_0_ref` makes them.
fn q8_0_blocks(v: &[f32], out: &mut Vec<u8>) {
    for blk in v.as_chunks::<32>().0 {
        let amax = blk.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let d = amax / 127.0;
        let id = if d != 0.0 { 1.0 / d } else { 0.0 };
        out.extend_from_slice(&f32_to_f16(d).to_le_bytes());
        out.extend(blk.iter().map(|&x| (x * id).round() as i8 as u8));
    }
}

/// Dot product with eight running sums, so the loop vectorizes.
#[inline]
pub(crate) fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let ((ca, ra), (cb, rb)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    for (x, y) in ca.iter().zip(cb) {
        for ((s, &p), &q) in acc.iter_mut().zip(x).zip(y) {
            *s += p * q;
        }
    }
    acc.iter().sum::<f32>() + ra.iter().zip(rb).map(|(x, y)| x * y).sum::<f32>()
}

thread_local! {
    /// One dequantized row of the matrix being multiplied, per thread: the
    /// product allocates nothing once each thread has seen the widest row.
    static ROW: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// Below this many multiply-adds a product stays on the calling thread:
/// handing out work to the pool costs more than it saves.
const PARALLEL_WORK: usize = 1 << 17;

impl Matrix {
    /// A matrix from the bytes of its file. Checks the length and that a row
    /// is a whole number of blocks.
    pub fn new(kind: WKind, rows: usize, cols: usize, data: Vec<u8>) -> Result<Matrix> {
        let (n, size) = kind.block();
        if !cols.is_multiple_of(n) {
            bail!("a {} matrix needs rows of whole blocks of {n} values, got {cols}", kind.name());
        }
        let want = rows.checked_mul(cols / n).and_then(|b| b.checked_mul(size));
        if want != Some(data.len()) {
            bail!("a {} matrix of {rows}x{cols} takes {} bytes, got {}", kind.name(), want.map_or("too many".into(), |w| w.to_string()), data.len());
        }
        let data = if kind == WKind::F32 { Store::F32(data.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()) } else { Store::Bytes(data) };
        Ok(Matrix { kind, rows, cols, data })
    }

    pub fn from_f32(rows: usize, cols: usize, v: Vec<f32>) -> Matrix {
        assert_eq!(v.len(), rows * cols, "Matrix::from_f32 of {rows}x{cols} given {} values", v.len());
        Matrix { kind: WKind::F32, rows, cols, data: Store::F32(v) }
    }

    /// Q8_0 blocks of `v` [rows, cols] as ggml's `quantize_row_q8_0_ref` makes them.
    pub fn quantize_q8_0(rows: usize, cols: usize, v: &[f32]) -> Result<Matrix> {
        if !cols.is_multiple_of(32) {
            bail!("q8_0 needs rows of a multiple of 32 values, got {cols}");
        }
        if v.len() != rows * cols {
            bail!("q8_0 of {rows}x{cols} given {} values", v.len());
        }
        let mut out = Vec::with_capacity(rows * cols / 32 * 34);
        q8_0_blocks(v, &mut out);
        Matrix::new(WKind::Q8_0, rows, cols, out)
    }

    /// The same matrix as Q8_0, converted one row at a time (no f32 copy of the whole).
    pub fn to_q8_0(&self) -> Result<Matrix> {
        if self.kind == WKind::Q8_0 {
            return Ok(self.clone());
        }
        if !self.cols.is_multiple_of(32) {
            bail!("q8_0 needs rows of a multiple of 32 values, got {}", self.cols);
        }
        let mut row = vec![0.0f32; self.cols];
        let mut bytes = Vec::with_capacity(self.rows * self.cols / 32 * 34);
        for r in 0..self.rows {
            self.row_into(r, &mut row);
            q8_0_blocks(&row, &mut bytes);
        }
        Matrix::new(WKind::Q8_0, self.rows, self.cols, bytes)
    }

    fn row_bytes(&self) -> usize {
        let (n, size) = self.kind.block();
        self.cols / n * size
    }

    /// Row `r` as f32 values into `out` (`cols` long).
    pub fn row_into(&self, r: usize, out: &mut [f32]) {
        match &self.data {
            Store::F32(v) => out.copy_from_slice(&v[r * self.cols..(r + 1) * self.cols]),
            Store::Bytes(b) => {
                let rb = self.row_bytes();
                dequant(self.kind, &b[r * rb..(r + 1) * rb], out);
            }
        }
    }

    /// Row `r` as f32 values (an embedding lookup).
    pub fn row(&self, r: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; self.cols];
        self.row_into(r, &mut out);
        out
    }

    /// Rows `r0..r1` stacked into a matrix of the same kind (a fused
    /// projection split into its parts).
    pub fn rows_slice(&self, r0: usize, r1: usize) -> Matrix {
        let data = match &self.data {
            Store::F32(v) => Store::F32(v[r0 * self.cols..r1 * self.cols].to_vec()),
            Store::Bytes(b) => Store::Bytes(b[r0 * self.row_bytes()..r1 * self.row_bytes()].to_vec()),
        };
        Matrix { kind: self.kind, rows: r1 - r0, cols: self.cols, data }
    }

    /// Matrices of one kind and width stacked row after row (queries, keys
    /// and values as one product). `None` when they differ.
    pub fn concat_rows(parts: &[Matrix]) -> Option<Matrix> {
        let first = parts.first()?;
        if parts.iter().any(|p| p.kind != first.kind || p.cols != first.cols) {
            return None;
        }
        let rows = parts.iter().map(|p| p.rows).sum();
        let data = match &first.data {
            Store::F32(_) => Store::F32(parts.iter().flat_map(|p| if let Store::F32(v) = &p.data { v.as_slice() } else { &[] }).copied().collect()),
            Store::Bytes(_) => Store::Bytes(parts.iter().flat_map(|p| if let Store::Bytes(b) = &p.data { b.as_slice() } else { &[] }).copied().collect()),
        };
        Some(Matrix { kind: first.kind, rows, cols: first.cols, data })
    }

    /// `x` [m, cols] times the transpose: [m, rows].
    pub fn matmul_t(&self, x: &[f32], m: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; m * self.rows];
        self.matmul_t_into(x, m, &mut out);
        out
    }

    /// Rows `r0..` of the product into `dst` laid out [row][i]: each weight row
    /// is made f32 once (into the thread's buffer) and used for every row of `x`.
    fn rows_block(&self, r0: usize, x: &[f32], m: usize, dst: &mut [f32]) {
        let cols = self.cols;
        let n = dst.len() / m;
        match &self.data {
            Store::F32(v) => {
                for (k, d) in dst.chunks_exact_mut(m).enumerate() {
                    let w = &v[(r0 + k) * cols..(r0 + k + 1) * cols];
                    for (i, o) in d.iter_mut().enumerate() {
                        *o = dot(w, &x[i * cols..(i + 1) * cols]);
                    }
                }
            }
            Store::Bytes(b) => ROW.with(|buf| {
                let mut buf = buf.borrow_mut();
                if buf.len() < cols {
                    buf.resize(cols, 0.0);
                }
                let w = &mut buf[..cols];
                let rb = self.row_bytes();
                for k in 0..n {
                    let r = r0 + k;
                    dequant(self.kind, &b[r * rb..(r + 1) * rb], w);
                    for (i, o) in dst[k * m..(k + 1) * m].iter_mut().enumerate() {
                        *o = dot(w, &x[i * cols..(i + 1) * cols]);
                    }
                }
            }),
        }
    }

    /// [`Matrix::matmul_t`] into `out` [m, rows], split by rows of the weight
    /// over the thread pool when the product is large enough to pay for it.
    pub fn matmul_t_into(&self, x: &[f32], m: usize, out: &mut [f32]) {
        assert_eq!(x.len(), m * self.cols, "matmul_t: x is not [{m}, {}]", self.cols);
        assert_eq!(out.len(), m * self.rows, "matmul_t: out is not [{m}, {}]", self.rows);
        if m == 0 || self.rows == 0 {
            return;
        }
        let work = m * self.rows * self.cols;
        let threads = rayon::current_num_threads();
        let run = |dst: &mut [f32]| {
            if work < PARALLEL_WORK || threads == 1 {
                self.rows_block(0, x, m, dst);
            } else {
                // several pieces per thread, so a slow core does not hold the rest up
                let per = self.rows.div_ceil(threads * 4).max(4);
                dst.par_chunks_mut(per * m).enumerate().for_each(|(c, d)| self.rows_block(c * per, x, m, d));
            }
        };
        if m == 1 {
            // [1, rows] and [rows, 1] are the same layout
            run(out);
            return;
        }
        // several rows only come with a prompt, where this buffer is small
        // next to the work; one token (above) needs none
        let mut t = vec![0.0f32; m * self.rows];
        run(&mut t);
        for (r, col) in t.chunks_exact(m).enumerate() {
            for (i, &v) in col.iter().enumerate() {
                out[i * self.rows + r] = v;
            }
        }
    }

    /// Bytes the weights take in memory.
    /// The weights as the file stores them, for every kind but f32.
    pub(crate) fn packed(&self) -> Option<&[u8]> {
        match &self.data {
            Store::Bytes(b) => Some(b),
            Store::F32(_) => None,
        }
    }

    pub fn bytes(&self) -> usize {
        match &self.data {
            Store::F32(v) => v.len() * 4,
            Store::Bytes(b) => b.len(),
        }
    }

    pub fn kind_name(&self) -> &'static str {
        self.kind.name()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::rng::Rng;
    use std::collections::HashMap;
    use std::path::Path;

    /// Every kind gguf-py can dequantize. Q8_1 and Q8_K are not here: gguf-py
    /// has no dequantization for them (ggml only makes them from activations
    /// for its dot products), so they are checked against ggml's formula by hand
    /// in `dequant_matches_gguf_py_for_every_type`.
    const KINDS: [(WKind, &str); 21] = [
        (WKind::Q8_0, "q8_0"),
        (WKind::Q4_0, "q4_0"),
        (WKind::Q4K, "q4_k"),
        (WKind::Q5K, "q5_k"),
        (WKind::Q6K, "q6_k"),
        (WKind::F16, "f16"),
        (WKind::Bf16, "bf16"),
        (WKind::Q4_1, "q4_1"),
        (WKind::Q5_0, "q5_0"),
        (WKind::Q5_1, "q5_1"),
        (WKind::Q2K, "q2_k"),
        (WKind::Q3K, "q3_k"),
        (WKind::Iq4Nl, "iq4_nl"),
        (WKind::Iq4Xs, "iq4_xs"),
        (WKind::Iq3Xxs, "iq3_xxs"),
        (WKind::Iq3S, "iq3_s"),
        (WKind::Iq2Xxs, "iq2_xxs"),
        (WKind::Iq2Xs, "iq2_xs"),
        (WKind::Iq2S, "iq2_s"),
        (WKind::Iq1S, "iq1_s"),
        (WKind::Iq1M, "iq1_m"),
    ];

    /// The kinds gguf-py cannot dequantize, which only the product test sees
    /// against gguf-py-free references.
    const NOT_IN_GGUF_PY: [(WKind, &str); 2] = [(WKind::Q8_1, "q8_1"), (WKind::Q8K, "q8_k")];

    fn blocks() -> HashMap<String, Vec<f32>> {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm/quant/blocks.safetensors");
        crate::io::load_safetensors(&p).unwrap().into_iter().map(|(n, t)| (n, t.data().to_vec())).collect()
    }

    /// Well-formed random bytes of `rows` x `cols` of `kind`: random bits, and
    /// f16 scales that are ordinary numbers (not inf or NaN).
    pub(crate) fn random(kind: WKind, rows: usize, cols: usize, r: &mut Rng) -> Vec<u8> {
        let (n, size) = kind.block();
        let mut b: Vec<u8> = (0..rows * cols / n * size).map(|_| r.next_u64() as u8).collect();
        let half = |r: &mut Rng| f32_to_f16((r.uniform() * 0.5 + 0.01) * if r.uniform() < 0.5 { -1.0 } else { 1.0 }).to_le_bytes();
        let scales: &[usize] = match kind {
            WKind::Q8_0 | WKind::Q4_0 | WKind::Q5_0 | WKind::Iq4Nl | WKind::Iq4Xs => &[0],
            WKind::Iq3Xxs | WKind::Iq3S | WKind::Iq2Xxs | WKind::Iq2Xs | WKind::Iq2S | WKind::Iq1S => &[0],
            WKind::Q4K | WKind::Q5K | WKind::Q4_1 | WKind::Q5_1 | WKind::Q8_1 => &[0, 2],
            WKind::Q2K => &[80, 82],
            WKind::Q3K => &[108],
            WKind::Q6K => &[208],
            WKind::F16 | WKind::Bf16 | WKind::F32 | WKind::Q8K | WKind::Iq1M => &[],
        };
        if matches!(kind, WKind::F16) {
            for c in b.as_chunks_mut::<2>().0 {
                *c = half(r);
            }
        } else if kind == WKind::Bf16 {
            for c in b.as_chunks_mut::<2>().0 {
                let v = r.normal().to_bits() >> 16;
                *c = (v as u16).to_le_bytes();
            }
        } else if kind == WKind::F32 {
            for c in b.as_chunks_mut::<4>().0 {
                *c = r.normal().to_le_bytes();
            }
        }
        for blk in b.chunks_exact_mut(size) {
            for &at in scales {
                blk[at..at + 2].copy_from_slice(&half(r));
            }
            if kind == WKind::Q8K {
                blk[..4].copy_from_slice(&(r.uniform() * 0.05 + 0.001).to_le_bytes());
            } else if kind == WKind::Iq1M {
                // the f16 scale's four nibbles are the top bits of the four scale words
                let h = u16::from_le_bytes(half(r));
                for k in 0..4 {
                    let at = 49 + 2 * k;
                    blk[at] = (blk[at] & 0x0f) | ((((h >> (4 * k)) & 0xf) as u8) << 4);
                }
            }
        }
        b
    }

    #[test]
    fn dequant_matches_gguf_py_for_every_type() {
        let f = blocks();
        for (kind, name) in KINDS {
            let raw: Vec<u8> = f[&format!("raw.{name}")].iter().map(|&v| v as u8).collect();
            let want = &f[&format!("want.{name}")];
            let m = Matrix::new(kind, 1, want.len(), raw).unwrap();
            let got = m.row(0);
            assert_eq!(got.len(), want.len(), "{name}");
            // gguf-py rounds some products in a different order from ggml, so
            // the block kinds are compared to a relative 1e-6; plain halves and
            // the simplest blocks come out bit for bit
            let exact = matches!(kind, WKind::F16 | WKind::Bf16 | WKind::Q8_0 | WKind::Q4_0);
            for (i, (&g, &w)) in got.iter().zip(want).enumerate() {
                if exact {
                    assert_eq!(g.to_bits(), w.to_bits(), "{name} value {i}: {g} against gguf-py's {w}");
                } else {
                    assert!((g - w).abs() <= 1e-6 * w.abs().max(1.0), "{name} value {i}: {g} against gguf-py's {w}");
                }
            }
        }
        // Q8_1 and Q8_K, which gguf-py cannot dequantize: ggml's
        // dequantize_row_q8_1 is d * q (the stored sum is not used), and
        // dequantize_row_q8_K is the f32 d times q
        let mut r = Rng::new(21);
        for (kind, name) in NOT_IN_GGUF_PY {
            let (n, size) = kind.block();
            let raw = random(kind, 1, 2 * n, &mut r);
            let got = Matrix::new(kind, 1, 2 * n, raw.clone()).unwrap().row(0);
            for (bi, blk) in raw.chunks_exact(size).enumerate() {
                let (d, qs) = if kind == WKind::Q8K {
                    (f32::from_le_bytes([blk[0], blk[1], blk[2], blk[3]]), &blk[4..4 + n])
                } else {
                    (half_at(blk, 0), &blk[4..])
                };
                for (j, &q) in qs.iter().enumerate() {
                    let want = d * q as i8 as f32;
                    assert_eq!(got[bi * n + j].to_bits(), want.to_bits(), "{name} value {}", bi * n + j);
                }
            }
        }
    }

    #[test]
    fn matvec_matches_dequant_then_f32_for_every_type() {
        let mut r = Rng::new(3);
        let all = [(WKind::F32, "f32")].into_iter().chain(KINDS).chain(NOT_IN_GGUF_PY);
        for (kind, name) in all {
            // one row of x (the decoding path) and two (the prompt path)
            for m in [1, 2] {
                let (rows, cols) = (3, 512);
                let w = Matrix::new(kind, rows, cols, random(kind, rows, cols, &mut r)).unwrap();
                let x: Vec<f32> = (0..m * cols).map(|_| r.normal()).collect();
                let got = w.matmul_t(&x, m);
                for i in 0..m {
                    for j in 0..rows {
                        let row = w.row(j);
                        let want: f64 = row.iter().zip(&x[i * cols..(i + 1) * cols]).map(|(&a, &b)| a as f64 * b as f64).sum();
                        let scale: f64 = row.iter().zip(&x[i * cols..(i + 1) * cols]).map(|(&a, &b)| (a as f64 * b as f64).abs()).sum();
                        let g = got[i * rows + j] as f64;
                        assert!((g - want).abs() <= 1e-5 * scale.max(1.0), "{name} m={m} [{i}, {j}]: {g} against {want}");
                    }
                }
            }
        }
        // every kind through the thread pool, with several rows of x
        for (kind, name) in KINDS.into_iter().chain(NOT_IN_GGUF_PY) {
            let (rows, cols, m) = (160, 1024, 2);
            let w = Matrix::new(kind, rows, cols, random(kind, rows, cols, &mut r)).unwrap();
            let x: Vec<f32> = (0..m * cols).map(|_| r.normal()).collect();
            let got = w.matmul_t(&x, m);
            for (i, j) in [(0, 0), (1, 77), (1, 159)] {
                let row = w.row(j);
                let want: f64 = row.iter().zip(&x[i * cols..(i + 1) * cols]).map(|(&a, &b)| a as f64 * b as f64).sum();
                let scale: f64 = row.iter().zip(&x[i * cols..(i + 1) * cols]).map(|(&a, &b)| (a as f64 * b as f64).abs()).sum();
                let g = got[i * rows + j] as f64;
                assert!((g - want).abs() <= 1e-5 * scale.max(1.0), "{name} pool [{i}, {j}]: {g} against {want}");
            }
        }
        // large enough to go through the thread pool, with several rows of x
        let (rows, cols, m) = (300, 1024, 3);
        let w = Matrix::new(WKind::Q4K, rows, cols, random(WKind::Q4K, rows, cols, &mut r)).unwrap();
        let x: Vec<f32> = (0..m * cols).map(|_| r.normal()).collect();
        let got = w.matmul_t(&x, m);
        for (i, j) in [(0, 0), (1, 157), (2, 299)] {
            let want: f32 = w.row(j).iter().zip(&x[i * cols..(i + 1) * cols]).map(|(a, b)| a * b).sum();
            assert!((got[i * rows + j] - want).abs() <= 1e-3 * want.abs().max(1.0));
        }
    }

    #[test]
    fn gguf_k_and_iq4_xs_models_load_and_generate() {
        use crate::llm::decoder::Decoder;
        use crate::tensor::Tensor;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm/gguf");
        let max_diff = |a: &[f32], b: &[f32]| {
            assert_eq!(a.len(), b.len());
            a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max)
        };
        for kind in ["q2_k", "iq4_xs", "q4_k", "q5_k", "q6_k"] {
            let d = Decoder::from_gguf(&dir.join(format!("tiny_llama_{kind}.gguf"))).unwrap_or_else(|e| panic!("{kind}: {e}"));
            // the weights stay in the file's type
            assert_eq!(d.kind_name(), kind);
            // the reference is transformers with the weights gguf-py dequantizes from the file
            let p: HashMap<String, Tensor> = crate::io::load_safetensors(&dir.join(format!("parity_llama_{kind}.safetensors"))).unwrap().into_iter().collect();
            let got = d.logits(&p["batch"]).unwrap();
            assert_eq!(got.shape(), p["batch_logits"].shape(), "{kind}");
            let diff = max_diff(got.data(), p["batch_logits"].data());
            assert!(diff <= 1e-4, "{kind}: batch logits differ by {diff}");
            let seq = crate::llm::to_ids(p["ids"].data()).unwrap();
            let mut cache = d.new_cache(d.cfg.context);
            let mut rows = d.infer(&seq[..4], &mut cache, true).unwrap();
            for &t in &seq[4..] {
                rows.extend(d.infer(&[t], &mut cache, false).unwrap());
            }
            let diff = max_diff(&rows, p["logits"].data());
            assert!(diff <= 1e-4, "{kind}: cached logits differ by {diff}");
        }
    }

    #[test]
    fn q8_0_quantize_round_trip() {
        let mut r = Rng::new(9);
        let v: Vec<f32> = (0..64).map(|_| r.normal() * 3.0).collect();
        let m = Matrix::quantize_q8_0(1, 64, &v).unwrap();
        assert_eq!((m.kind, m.bytes()), (WKind::Q8_0, 68));
        let back = m.row(0);
        for blk in 0..2 {
            let part = &v[blk * 32..blk * 32 + 32];
            let max = part.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            for (a, b) in part.iter().zip(&back[blk * 32..blk * 32 + 32]) {
                assert!((a - b).abs() <= max / 127.0, "{a} came back as {b}");
            }
        }
        // a whole matrix converted row by row matches quantizing it at once
        let w = Matrix::from_f32(2, 32, v.clone());
        assert_eq!(w.to_q8_0().unwrap().row(1), Matrix::quantize_q8_0(2, 32, &v).unwrap().row(1));
    }

    #[test]
    fn bad_sizes_are_errors() {
        assert!(Matrix::new(WKind::Q8_0, 1, 32, vec![0; 33]).is_err());
        assert!(Matrix::new(WKind::F16, 2, 3, vec![0; 11]).is_err());
        assert!(Matrix::new(WKind::Q4K, 1, 100, vec![0; 144]).is_err());
        assert!(Matrix::new(WKind::Q4K, 1, 256, vec![0; 144]).is_ok());
        let e = kind_from_ggml(34).unwrap_err();
        assert!(e.0.contains("TQ1_0") && e.0.contains("34") && e.0.contains("IQ4_XS"), "{e}");
        assert_eq!(kind_from_ggml(14).unwrap(), WKind::Q6K);
        for (t, k) in [(3, WKind::Q4_1), (9, WKind::Q8_1), (10, WKind::Q2K), (15, WKind::Q8K), (19, WKind::Iq1S), (23, WKind::Iq4Xs), (29, WKind::Iq1M)] {
            assert_eq!(kind_from_ggml(t).unwrap(), k);
        }
    }

    #[test]
    fn f16_conversion_rounds_like_numpy() {
        for v in [0.0f32, 1.0, -2.5, 65504.0, 1e-7, 3.0e-5, 0.1, 1.0 / 3.0] {
            let h = f32_to_f16(v);
            let back = f16_to_f32(h);
            assert!((back - v).abs() <= v.abs() * 1e-3 + 6e-8, "{v} -> {back}");
        }
        assert_eq!(f32_to_f16(1e6), 0x7c00);
        assert_eq!(f32_to_f16(1.0), 0x3c00);
    }
}
