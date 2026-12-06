//! Image processing on tensors, in the spirit of OpenCV, Pillow and torchvision.
//!
//! An image is a [`Tensor`] of shape `[H, W, C]` with `C` = 1 (gray), 3 (RGB) or
//! 4 (RGBA) and `f32` values in 0..1. A plain `[H, W]` tensor is read as a gray
//! image everywhere, and functions that keep the number of channels give back the
//! same kind of shape they were given. Row 0 is the top of the picture.
//!
//! Neural networks want batches of shape `[N, C, H, W]`: see [`to_chw`],
//! [`to_hwc`] and [`batch`].
//!
//! Everything here is plain computation (no `unsafe`, no threads), so it also runs
//! on wasm. Files are read and written with `std::fs`.

use crate::tensor::fmt_shape;
use crate::{Result, Tensor, bail, rng};
use std::path::Path;

// ====================================================================== helpers

/// Height, width and channel count of an image; `[H, W]` counts as one channel.
pub(crate) fn dims(img: &Tensor) -> Result<(usize, usize, usize)> {
    let (h, w, c) = match *img.shape() {
        [h, w] => (h, w, 1),
        [h, w, c] => (h, w, c),
        _ => bail!("an image must have shape [H, W] or [H, W, C], got {}", fmt_shape(img.shape())),
    };
    if !matches!(c, 1 | 3 | 4) {
        bail!("an image must have 1, 3 or 4 channels, got {c}");
    }
    if h == 0 || w == 0 {
        bail!("the image is empty (shape {})", fmt_shape(img.shape()));
    }
    Ok((h, w, c))
}

/// A tensor like `like`: `[H, W]` when `like` was 2-D and there is one channel,
/// otherwise `[H, W, C]`.
pub(crate) fn rebuild(like: &Tensor, h: usize, w: usize, c: usize, data: Vec<f32>) -> Result<Tensor> {
    if like.ndim() == 2 && c == 1 { Tensor::new(&[h, w], data) } else { Tensor::new(&[h, w, c], data) }
}

/// The channels of interleaved pixels as separate planes.
fn split(data: &[f32], c: usize) -> Vec<Vec<f32>> {
    (0..c).map(|k| data.iter().skip(k).step_by(c).copied().collect()).collect()
}

/// Planes back to interleaved pixels.
fn join(planes: &[Vec<f32>]) -> Vec<f32> {
    let c = planes.len();
    let n = planes[0].len();
    let mut out = vec![0.0; n * c];
    for (k, p) in planes.iter().enumerate() {
        for (i, &v) in p.iter().enumerate() {
            out[i * c + k] = v;
        }
    }
    out
}

/// Runs `f(plane, h, w)` on every channel and puts the results back together.
fn per_plane(img: &Tensor, f: impl Fn(&[f32], usize, usize) -> Vec<f32>) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    if c == 1 {
        return rebuild(img, h, w, 1, f(img.data(), h, w));
    }
    let planes: Vec<Vec<f32>> = split(img.data(), c).iter().map(|p| f(p, h, w)).collect();
    rebuild(img, h, w, c, join(&planes))
}

/// Applies `f` to the color channels only (the alpha channel of RGBA is kept).
fn map_color(img: &Tensor, f: impl Fn(f32) -> f32) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let mut data = img.data().to_vec();
    for px in data.chunks_mut(c) {
        let n = if c == 4 { 3 } else { c };
        for v in &mut px[..n] {
            *v = f(*v);
        }
    }
    rebuild(img, h, w, c, data)
}

/// BT.601 luma of one pixel.
pub(crate) fn luma(r: f32, g: f32, b: f32) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// The gray values of an image (alpha ignored) as one plane.
fn gray_plane(img: &Tensor) -> Result<(usize, usize, Vec<f32>)> {
    let (h, w, c) = dims(img)?;
    let d = img.data();
    let p = if c == 1 { d.to_vec() } else { d.chunks(c).map(|px| luma(px[0], px[1], px[2])).collect() };
    Ok((h, w, p))
}

/// A float in 0..1 as a byte.
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn clamp_idx(i: isize, n: usize) -> usize {
    i.clamp(0, n as isize - 1) as usize
}

/// How [`resize`] picks values between pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    /// The closest source pixel (blocky, keeps exact values).
    Nearest,
    /// Linear mixing of the four closest pixels with half-pixel centers, like
    /// OpenCV `INTER_LINEAR`.
    Bilinear,
}

impl Interp {
    /// `"nearest"` or `"bilinear"` (any case).
    pub fn parse(name: &str) -> Result<Interp> {
        match name.trim().to_ascii_lowercase().as_str() {
            "nearest" => Ok(Interp::Nearest),
            "bilinear" | "linear" => Ok(Interp::Bilinear),
            other => bail!("unknown resize method \"{other}\" (use \"nearest\" or \"bilinear\")"),
        }
    }
}

// ================================================================== shapes: CHW

/// `[H, W, C]` (or `[H, W]`) to `[C, H, W]`.
pub fn to_chw(img: &Tensor) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    img.reshape_dims(&[h, w, c])?.permute(&[2, 0, 1])
}

/// `[C, H, W]` to `[H, W, C]`.
pub fn to_hwc(chw: &Tensor) -> Result<Tensor> {
    let &[c, h, w] = chw.shape() else {
        bail!("to_hwc needs shape [C, H, W], got {}", fmt_shape(chw.shape()));
    };
    if h == 0 || w == 0 || !matches!(c, 1 | 3 | 4) {
        bail!("to_hwc: bad image shape {}", fmt_shape(chw.shape()));
    }
    chw.permute(&[1, 2, 0])
}

/// Stacks images of the same size into one `[N, C, H, W]` batch.
pub fn batch(images: &[&Tensor]) -> Result<Tensor> {
    if images.is_empty() {
        bail!("batch needs at least one image");
    }
    let first = dims(images[0])?;
    let mut parts = Vec::with_capacity(images.len());
    for (i, im) in images.iter().enumerate() {
        if dims(im)? != first {
            bail!("image {i} is {} but the first image is [{}, {}, {}]", fmt_shape(im.shape()), first.0, first.1, first.2);
        }
        parts.push(to_chw(im)?);
    }
    let refs: Vec<&Tensor> = parts.iter().collect();
    Tensor::stack(&refs, 0)
}

// ======================================================================== files

/// Reads a PNG, JPEG, BMP or binary PPM/PGM file (the format is recognised from the
/// first bytes, not from the name). Gives `[H, W, C]` in 0..1: gray files have
/// 1 channel, color files 3, files with transparency 4 (gray+alpha becomes RGBA).
/// 16-bit PNGs keep their full precision.
pub fn load(path: &Path) -> Result<Tensor> {
    let bytes = std::fs::read(path).map_err(|e| crate::MlError(format!("cannot read {}: {e}", path.display())))?;
    decode(&bytes).map_err(|e| crate::MlError(format!("{}: {}", path.display(), e.0)))
}

/// Decodes an image file held in memory (same formats as [`load`]).
pub fn decode(bytes: &[u8]) -> Result<Tensor> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        decode_png(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        decode_jpeg(bytes)
    } else if bytes.starts_with(b"BM") {
        decode_bmp(bytes)
    } else if bytes.len() >= 2 && bytes[0] == b'P' && (bytes[1] == b'5' || bytes[1] == b'6') {
        decode_pnm(bytes)
    } else {
        bail!("not a supported image file (supported: .png, .jpg/.jpeg, .bmp, .ppm, .pgm)")
    }
}

/// Writes an image; the format comes from the extension: `.png`, `.bmp`, `.ppm`
/// or `.pgm`. JPEG files can be read but not written (there is no JPEG encoder).
/// PNG keeps gray, RGB and RGBA; BMP writes 24-bit (32-bit with alpha); PPM/PGM
/// have no alpha (a gray image saved as `.ppm` is expanded, a color image saved as
/// `.pgm` becomes gray).
pub fn save(path: &Path, img: &Tensor) -> Result<()> {
    let (h, w, c) = dims(img)?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let bytes: Vec<u8> = match ext.as_str() {
        "png" => encode_png(img, h, w, c)?,
        "bmp" => encode_bmp(img, h, w, c),
        "ppm" => encode_pnm(&to_rgb(img)?, h, w, 3),
        "pgm" => encode_pnm(&grayscale(img)?, h, w, 1),
        "jpg" | "jpeg" => bail!("saving JPEG is not supported (there is no JPEG encoder); use .png, .bmp, .ppm or .pgm"),
        _ => bail!("cannot save \"{}\": the extension must be .png, .bmp, .ppm or .pgm", path.display()),
    };
    std::fs::write(path, bytes).map_err(|e| crate::MlError(format!("cannot write {}: {e}", path.display())))
}

/// Largest decoded picture (bytes of pixels) a PNG or JPEG file may ask for.
const MAX_DECODED_BYTES: usize = 256 << 20;

fn decode_png(bytes: &[u8]) -> Result<Tensor> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_limits(png::Limits { bytes: MAX_DECODED_BYTES });
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(|e| crate::MlError(format!("bad PNG: {e}")))?;
    let Some(size) = reader.output_buffer_size() else { bail!("PNG is too large") };
    let mut buf = vec![0u8; size];
    let info = reader.next_frame(&mut buf).map_err(|e| crate::MlError(format!("bad PNG: {e}")))?;
    let (w, h) = (info.width as usize, info.height as usize);
    let step = if info.bit_depth == png::BitDepth::Sixteen { 2 } else { 1 };
    let comp = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => bail!("bad PNG: palette was not expanded"),
    };
    if h == 0 || w == 0 {
        bail!("bad PNG: empty picture");
    }
    let scale = if step == 2 { 1.0 / 65535.0 } else { 1.0 / 255.0 };
    let sample = |row: &[u8], i: usize| -> f32 {
        if step == 2 { u16::from_be_bytes([row[2 * i], row[2 * i + 1]]) as f32 * scale } else { row[i] as f32 * scale }
    };
    let out_c = match comp {
        1 => 1,
        2 | 4 => 4,
        _ => 3,
    };
    let mut data = Vec::with_capacity(w * h * out_c);
    for y in 0..h {
        let row = buf.get(y * info.line_size..(y + 1) * info.line_size).ok_or_else(|| crate::MlError("bad PNG: short data".into()))?;
        for x in 0..w {
            match comp {
                2 => {
                    let g = sample(row, x * 2);
                    data.extend([g, g, g, sample(row, x * 2 + 1)]);
                }
                _ => {
                    for k in 0..comp {
                        data.push(sample(row, x * comp + k));
                    }
                }
            }
        }
    }
    Tensor::new(&[h, w, out_c], data)
}

fn encode_png(img: &Tensor, h: usize, w: usize, c: usize) -> Result<Vec<u8>> {
    let mut raw = Vec::with_capacity(h * w * c);
    raw.extend(img.data().iter().map(|&v| to_u8(v)));
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(match c {
            1 => png::ColorType::Grayscale,
            3 => png::ColorType::Rgb,
            _ => png::ColorType::Rgba,
        });
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(|e| crate::MlError(format!("cannot write PNG: {e}")))?;
        wr.write_image_data(&raw).map_err(|e| crate::MlError(format!("cannot write PNG: {e}")))?;
    }
    Ok(out)
}

fn decode_jpeg(bytes: &[u8]) -> Result<Tensor> {
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    dec.decode_headers().map_err(|e| crate::MlError(format!("bad JPEG: {e:?}")))?;
    if let Some(info) = dec.info()
        && usize::from(info.width) * usize::from(info.height) * 3 > MAX_DECODED_BYTES
    {
        bail!("JPEG of {}x{} is too large", info.width, info.height);
    }
    let px = dec.decode().map_err(|e| crate::MlError(format!("bad JPEG: {e:?}")))?;
    let Some(info) = dec.info() else { bail!("bad JPEG: no header") };
    let (w, h) = (info.width as usize, info.height as usize);
    if w == 0 || h == 0 || px.len() != w * h * 3 {
        bail!("bad JPEG: unexpected pixel data");
    }
    Tensor::new(&[h, w, 3], px.iter().map(|&b| b as f32 / 255.0).collect())
}

fn le16(b: &[u8], o: usize) -> u32 {
    u16::from_le_bytes([b[o], b[o + 1]]) as u32
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn decode_bmp(b: &[u8]) -> Result<Tensor> {
    if b.len() < 54 {
        bail!("bad BMP: file too short");
    }
    let offset = le32(b, 10) as usize;
    let dib = le32(b, 14);
    if dib < 40 {
        bail!("unsupported BMP: only BITMAPINFOHEADER (40 bytes) or newer headers are read");
    }
    let width = le32(b, 18) as i32;
    let height = le32(b, 22) as i32;
    let bpp = le16(b, 28);
    let compression = le32(b, 30);
    if width <= 0 || height == 0 {
        bail!("bad BMP: size {width} x {height}");
    }
    if bpp != 24 && bpp != 32 {
        bail!("unsupported BMP: {bpp} bits per pixel (only 24 and 32 are read)");
    }
    if compression == 3 && bpp == 32 {
        let masks = if b.len() >= 66 { [le32(b, 54), le32(b, 58), le32(b, 62)] } else { [0; 3] };
        if masks != [0x00FF_0000, 0x0000_FF00, 0x0000_00FF] {
            bail!("unsupported BMP: 32-bit pixels with unusual channel masks");
        }
    } else if compression != 0 {
        bail!("unsupported BMP: compressed data (compression type {compression})");
    }
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    let bytes_pp = (bpp / 8) as usize;
    let stride = (w * bytes_pp).div_ceil(4) * 4;
    let need = stride.checked_mul(h).and_then(|n| n.checked_add(offset));
    if need.is_none_or(|n| n > b.len()) {
        bail!("bad BMP: the pixel data is shorter than the header says");
    }
    let top_down = height < 0;
    // 32-bit files without any alpha value set are plain RGB
    let has_alpha = bpp == 32
        && (0..h).any(|y| (0..w).any(|x| b[offset + y * stride + x * 4 + 3] != 0));
    let c = if has_alpha { 4 } else { 3 };
    let mut data = Vec::with_capacity(w * h * c);
    for y in 0..h {
        let src_row = if top_down { y } else { h - 1 - y };
        let row = &b[offset + src_row * stride..];
        for x in 0..w {
            let p = &row[x * bytes_pp..];
            data.extend([p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0]);
            if has_alpha {
                data.push(p[3] as f32 / 255.0);
            }
        }
    }
    Tensor::new(&[h, w, c], data)
}

fn encode_bmp(img: &Tensor, h: usize, w: usize, c: usize) -> Vec<u8> {
    let alpha = c == 4;
    let bpp = if alpha { 4 } else { 3 };
    let stride = (w * bpp).div_ceil(4) * 4;
    let size = 54 + stride * h;
    let mut out = Vec::with_capacity(size);
    out.extend(b"BM");
    out.extend((size as u32).to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend((w as u32).to_le_bytes());
    out.extend((h as u32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(((bpp * 8) as u16).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(((stride * h) as u32).to_le_bytes());
    out.extend([0u8; 16]);
    let d = img.data();
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let p = &d[(y * w + x) * c..(y * w + x + 1) * c];
            let (r, g, b) = if c == 1 { (p[0], p[0], p[0]) } else { (p[0], p[1], p[2]) };
            out.extend([to_u8(b), to_u8(g), to_u8(r)]);
            if alpha {
                out.push(to_u8(p[3]));
            }
        }
        out.resize(start + stride, 0);
    }
    out
}

fn decode_pnm(b: &[u8]) -> Result<Tensor> {
    let mut pos = 2;
    let token = |pos: &mut usize| -> Result<usize> {
        loop {
            match b.get(*pos) {
                Some(c) if c.is_ascii_whitespace() => *pos += 1,
                Some(b'#') => {
                    while b.get(*pos).is_some_and(|&c| c != b'\n') {
                        *pos += 1;
                    }
                }
                _ => break,
            }
        }
        let start = *pos;
        while b.get(*pos).is_some_and(|c| c.is_ascii_digit()) {
            *pos += 1;
        }
        std::str::from_utf8(&b[start..*pos]).ok().and_then(|s| s.parse().ok()).ok_or_else(|| crate::MlError("bad PPM/PGM header".into()))
    };
    let w = token(&mut pos)?;
    let h = token(&mut pos)?;
    let maxval = token(&mut pos)?;
    pos += 1; // the single whitespace byte after the header
    if w == 0 || h == 0 || maxval == 0 || maxval > 65535 {
        bail!("bad PPM/PGM header: {w} x {h}, maximum {maxval}");
    }
    let c = if b[1] == b'6' { 3 } else { 1 };
    let wide = maxval > 255;
    let n = w.checked_mul(h).and_then(|n| n.checked_mul(c)).ok_or_else(|| crate::MlError("PPM/PGM is too large".into()))?;
    let need = n * if wide { 2 } else { 1 };
    let Some(body) = b.get(pos..).filter(|r| r.len() >= need) else { bail!("bad PPM/PGM: the pixel data is too short") };
    let m = maxval as f32;
    let data: Vec<f32> = if wide {
        (0..n).map(|i| u16::from_be_bytes([body[2 * i], body[2 * i + 1]]) as f32 / m).collect()
    } else {
        body[..n].iter().map(|&v| v as f32 / m).collect()
    };
    Tensor::new(&[h, w, c], data)
}

fn encode_pnm(img: &Tensor, h: usize, w: usize, c: usize) -> Vec<u8> {
    let mut out = format!("P{}\n{w} {h}\n255\n", if c == 3 { 6 } else { 5 }).into_bytes();
    out.extend(img.data().iter().map(|&v| to_u8(v)));
    out
}

// ============================================================== screen interop

/// Pixels as QBNex/QB64 `_RGB32` values `0xAARRGGBB`, row by row from the top.
/// Gray images give `r = g = b`; images without alpha are opaque (255).
pub fn to_rgba32(img: &Tensor) -> Result<Vec<u32>> {
    let (_, _, c) = dims(img)?;
    Ok(img
        .data()
        .chunks(c)
        .map(|p| {
            let (r, g, b) = if c == 1 { (p[0], p[0], p[0]) } else { (p[0], p[1], p[2]) };
            let a = if c == 4 { to_u8(p[3]) } else { 255 };
            (a as u32) << 24 | (to_u8(r) as u32) << 16 | (to_u8(g) as u32) << 8 | to_u8(b) as u32
        })
        .collect())
}

/// `0xAARRGGBB` pixels to an image of shape `[h, w, 4]` (`keep_alpha`) or `[h, w, 3]`.
pub fn from_rgba32(pixels: &[u32], w: usize, h: usize, keep_alpha: bool) -> Result<Tensor> {
    if w == 0 || h == 0 || pixels.len() != w * h {
        bail!("{} pixels do not fill an image of {w} x {h}", pixels.len());
    }
    let c = if keep_alpha { 4 } else { 3 };
    let mut data = Vec::with_capacity(w * h * c);
    for &p in pixels {
        data.extend([(p >> 16 & 255) as f32 / 255.0, (p >> 8 & 255) as f32 / 255.0, (p & 255) as f32 / 255.0]);
        if keep_alpha {
            data.push((p >> 24) as f32 / 255.0);
        }
    }
    Tensor::new(&[h, w, c], data)
}

// ========================================================================= color

/// Gray image `[H, W, 1]` from BT.601 luma (0.299 R + 0.587 G + 0.114 B); alpha is dropped.
pub fn grayscale(img: &Tensor) -> Result<Tensor> {
    let (h, w, p) = gray_plane(img)?;
    Tensor::new(&[h, w, 1], p)
}

/// Gray becomes 3 equal channels, RGBA loses its alpha, RGB stays. Always `[H, W, 3]`.
pub fn to_rgb(img: &Tensor) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let data = match c {
        1 => img.data().iter().flat_map(|&v| [v, v, v]).collect(),
        3 => img.data().to_vec(),
        _ => img.data().chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
    };
    Tensor::new(&[h, w, 3], data)
}

/// RGB (or RGBA) to HSV with hue, saturation and value all in 0..1 (hue 0.5 is cyan,
/// i.e. 180 degrees). Alpha is kept.
pub fn rgb_to_hsv(img: &Tensor) -> Result<Tensor> {
    color_space(img, |r, g, b| {
        let mx = r.max(g).max(b);
        let d = mx - r.min(g).min(b);
        let hue = if d == 0.0 {
            0.0
        } else if mx == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if mx == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (hue / 6.0, if mx > 0.0 { d / mx } else { 0.0 }, mx)
    })
}

/// The inverse of [`rgb_to_hsv`].
pub fn hsv_to_rgb(img: &Tensor) -> Result<Tensor> {
    color_space(img, |h, s, v| {
        let h6 = h.rem_euclid(1.0) * 6.0;
        let i = h6.floor();
        let f = h6 - i;
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        match i as i32 % 6 {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        }
    })
}

fn color_space(img: &Tensor, f: impl Fn(f32, f32, f32) -> (f32, f32, f32)) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    if c == 1 {
        bail!("this needs a color image with 3 or 4 channels");
    }
    let mut data = img.data().to_vec();
    for px in data.chunks_mut(c) {
        let (a, b, d) = f(px[0], px[1], px[2]);
        px[..3].copy_from_slice(&[a, b, d]);
    }
    Tensor::new(&[h, w, c], data)
}

/// Multiplies the color values by `factor` (1 = unchanged, 0 = black) and clips to 0..1.
pub fn adjust_brightness(img: &Tensor, factor: f32) -> Result<Tensor> {
    map_color(img, |v| (v * factor).clamp(0.0, 1.0))
}

/// Moves values away from (`factor` > 1) or toward (`factor` < 1) the mean gray of the
/// picture; 0 gives a flat gray image, 1 leaves it unchanged. Clipped to 0..1.
pub fn adjust_contrast(img: &Tensor, factor: f32) -> Result<Tensor> {
    let (_, _, p) = gray_plane(img)?;
    let mean = (p.iter().map(|&v| v as f64).sum::<f64>() / p.len() as f64) as f32;
    map_color(img, |v| ((v - mean) * factor + mean).clamp(0.0, 1.0))
}

/// `1 - value` for the color channels (a photographic negative); alpha is kept.
pub fn invert(img: &Tensor) -> Result<Tensor> {
    map_color(img, |v| 1.0 - v)
}

// ===================================================================== geometry

fn axis_map(dst: usize, src: usize, method: Interp) -> Vec<(usize, usize, f32)> {
    let scale = src as f64 / dst as f64;
    (0..dst)
        .map(|d| match method {
            Interp::Nearest => {
                let i = ((d as f64 * scale).floor() as usize).min(src - 1);
                (i, i, 0.0)
            }
            Interp::Bilinear => {
                let s = ((d as f64 + 0.5) * scale - 0.5).clamp(0.0, (src - 1) as f64);
                let i0 = s.floor() as usize;
                (i0, (i0 + 1).min(src - 1), (s - i0 as f64) as f32)
            }
        })
        .collect()
}

/// Scales an image to `h` x `w` pixels. Bilinear uses half-pixel centers like OpenCV
/// `INTER_LINEAR` (no smoothing when shrinking a lot; blur first for that).
pub fn resize(img: &Tensor, h: usize, w: usize, method: Interp) -> Result<Tensor> {
    let (sh, sw, c) = dims(img)?;
    if h == 0 || w == 0 {
        bail!("resize to {h} x {w}: sizes must be at least 1");
    }
    let ys = axis_map(h, sh, method);
    let xs = axis_map(w, sw, method);
    let d = img.data();
    let mut out = Vec::with_capacity(h * w * c);
    for &(y0, y1, fy) in &ys {
        for &(x0, x1, fx) in &xs {
            for k in 0..c {
                let at = |y: usize, x: usize| d[(y * sw + x) * c + k];
                let top = at(y0, x0) + (at(y0, x1) - at(y0, x0)) * fx;
                let bot = at(y1, x0) + (at(y1, x1) - at(y1, x0)) * fx;
                out.push(top + (bot - top) * fy);
            }
        }
    }
    rebuild(img, h, w, c, out)
}

/// The `h` x `w` window whose top-left corner is at (`top`, `left`). It must lie inside the image.
pub fn crop(img: &Tensor, top: usize, left: usize, h: usize, w: usize) -> Result<Tensor> {
    let (ih, iw, c) = dims(img)?;
    if h == 0 || w == 0 || top + h > ih || left + w > iw {
        bail!("crop of {h} x {w} at ({top}, {left}) does not fit in an image of {ih} x {iw}");
    }
    let d = img.data();
    let mut out = Vec::with_capacity(h * w * c);
    for y in top..top + h {
        out.extend_from_slice(&d[(y * iw + left) * c..(y * iw + left + w) * c]);
    }
    rebuild(img, h, w, c, out)
}

/// The `h` x `w` window in the middle of the image (it must not be larger than the image).
pub fn center_crop(img: &Tensor, h: usize, w: usize) -> Result<Tensor> {
    let (ih, iw, _) = dims(img)?;
    if h > ih || w > iw {
        bail!("center_crop of {h} x {w} is larger than the image ({ih} x {iw})");
    }
    crop(img, (ih - h) / 2, (iw - w) / 2, h, w)
}

/// Adds `value`-filled borders (every channel gets `value`).
pub fn pad(img: &Tensor, top: usize, bottom: usize, left: usize, right: usize, value: f32) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let (nh, nw) = (h + top + bottom, w + left + right);
    let mut out = vec![value; nh * nw * c];
    let d = img.data();
    for y in 0..h {
        let dst = ((y + top) * nw + left) * c;
        out[dst..dst + w * c].copy_from_slice(&d[y * w * c..(y + 1) * w * c]);
    }
    rebuild(img, nh, nw, c, out)
}

/// Mirrors left to right.
pub fn flip_horizontal(img: &Tensor) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let d = img.data();
    let mut out = Vec::with_capacity(d.len());
    for y in 0..h {
        for x in (0..w).rev() {
            out.extend_from_slice(&d[(y * w + x) * c..(y * w + x + 1) * c]);
        }
    }
    rebuild(img, h, w, c, out)
}

/// Mirrors top to bottom.
pub fn flip_vertical(img: &Tensor) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let d = img.data();
    let mut out = Vec::with_capacity(d.len());
    for y in (0..h).rev() {
        out.extend_from_slice(&d[y * w * c..(y + 1) * w * c]);
    }
    rebuild(img, h, w, c, out)
}

/// Turns the picture by `times` quarter turns counter-clockwise (negative: clockwise).
/// An odd number of turns swaps height and width.
pub fn rotate90(img: &Tensor, times: i32) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let d = img.data();
    let k = times.rem_euclid(4);
    let (nh, nw) = if k % 2 == 1 { (w, h) } else { (h, w) };
    let mut out = Vec::with_capacity(d.len());
    for y in 0..nh {
        for x in 0..nw {
            let (sy, sx) = match k {
                0 => (y, x),
                1 => (x, w - 1 - y),
                2 => (h - 1 - y, w - 1 - x),
                _ => (h - 1 - x, y),
            };
            out.extend_from_slice(&d[(sy * w + sx) * c..(sy * w + sx + 1) * c]);
        }
    }
    rebuild(img, nh, nw, c, out)
}

/// Rotates by `degrees` counter-clockwise about the center, keeping the size.
/// Bilinear sampling; places that come from outside the picture get `fill`.
pub fn rotate(img: &Tensor, degrees: f32, fill: f32) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let (s, co) = (degrees as f64).to_radians().sin_cos();
    let (cy, cx) = ((h as f64 - 1.0) / 2.0, (w as f64 - 1.0) / 2.0);
    let d = img.data();
    let mut out = Vec::with_capacity(d.len());
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy);
            let sx = cx + dx * co - dy * s;
            let sy = cy + dx * s + dy * co;
            let (x0, y0) = (sx.floor(), sy.floor());
            let (fx, fy) = ((sx - x0) as f32, (sy - y0) as f32);
            let (x0, y0) = (x0 as isize, y0 as isize);
            for k in 0..c {
                let at = |yy: isize, xx: isize| -> f32 {
                    if yy < 0 || xx < 0 || yy >= h as isize || xx >= w as isize {
                        fill
                    } else {
                        d[(yy as usize * w + xx as usize) * c + k]
                    }
                };
                let top = at(y0, x0) + (at(y0, x0 + 1) - at(y0, x0)) * fx;
                let bot = at(y0 + 1, x0) + (at(y0 + 1, x0 + 1) - at(y0 + 1, x0)) * fx;
                out.push(top + (bot - top) * fy);
            }
        }
    }
    rebuild(img, h, w, c, out)
}

// ==================================================================== filtering

/// Correlation of one plane with a `kh` x `kw` kernel; the kernel's anchor is its
/// middle element (`k / 2`) and values beyond the edge repeat the edge pixel.
fn filter_plane(p: &[f32], h: usize, w: usize, k: &[f32], kh: usize, kw: usize) -> Vec<f32> {
    let (ah, aw) = ((kh / 2) as isize, (kw / 2) as isize);
    let mut out = vec![0.0; h * w];
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for i in 0..kh {
                let yy = clamp_idx(y as isize + i as isize - ah, h);
                for j in 0..kw {
                    let xx = clamp_idx(x as isize + j as isize - aw, w);
                    s += k[i * kw + j] * p[yy * w + xx];
                }
            }
            out[y * w + x] = s;
        }
    }
    out
}

/// Filters rows with `kx` and then columns with `ky` (edge pixels repeat).
fn separable_plane(p: &[f32], h: usize, w: usize, kx: &[f32], ky: &[f32]) -> Vec<f32> {
    let tmp = filter_plane(p, h, w, kx, 1, kx.len());
    filter_plane(&tmp, h, w, ky, ky.len(), 1)
}

/// Correlates every channel with `kernel` (shape `[kh, kw]`), keeping the image size.
/// The kernel is not flipped (like OpenCV `filter2D`); its anchor is element
/// `(kh / 2, kw / 2)`; the edge pixels are repeated beyond the border.
pub fn filter2d(img: &Tensor, kernel: &Tensor) -> Result<Tensor> {
    let &[kh, kw] = kernel.shape() else { bail!("the kernel must have shape [kh, kw], got {}", fmt_shape(kernel.shape())) };
    if kh == 0 || kw == 0 {
        bail!("the kernel is empty");
    }
    per_plane(img, |p, h, w| filter_plane(p, h, w, kernel.data(), kh, kw))
}

fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let r = ((3.0 * sigma).ceil() as isize).max(1);
    let mut k: Vec<f32> = (-r..=r).map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp()).collect();
    let s: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= s);
    k
}

fn gaussian_plane(p: &[f32], h: usize, w: usize, sigma: f32) -> Vec<f32> {
    let k = gaussian_kernel(sigma);
    separable_plane(p, h, w, &k, &k)
}

/// Gaussian blur of standard deviation `sigma` pixels (kernel radius `ceil(3 sigma)`),
/// computed as a row pass and a column pass.
pub fn gaussian_blur(img: &Tensor, sigma: f32) -> Result<Tensor> {
    if sigma.is_nan() || sigma <= 0.0 {
        bail!("gaussian_blur needs sigma > 0, got {sigma}");
    }
    per_plane(img, |p, h, w| gaussian_plane(p, h, w, sigma))
}

/// Replaces every pixel by the mean of the `k` x `k` square around it.
pub fn box_blur(img: &Tensor, k: usize) -> Result<Tensor> {
    if k == 0 {
        bail!("box_blur needs k >= 1");
    }
    let kern = vec![1.0 / k as f32; k];
    per_plane(img, |p, h, w| separable_plane(p, h, w, &kern, &kern))
}

/// Replaces every pixel by the median of the `k` x `k` square around it (`k` odd);
/// removes salt-and-pepper noise while keeping edges.
pub fn median_blur(img: &Tensor, k: usize) -> Result<Tensor> {
    if k == 0 || k.is_multiple_of(2) {
        bail!("median_blur needs an odd k, got {k}");
    }
    let a = (k / 2) as isize;
    per_plane(img, |p, h, w| {
        let mut out = vec![0.0; h * w];
        let mut win = Vec::with_capacity(k * k);
        for y in 0..h {
            for x in 0..w {
                win.clear();
                for i in -a..=a {
                    for j in -a..=a {
                        win.push(p[clamp_idx(y as isize + i, h) * w + clamp_idx(x as isize + j, w)]);
                    }
                }
                let mid = win.len() / 2;
                out[y * w + x] = *win.select_nth_unstable_by(mid, f32::total_cmp).1;
            }
        }
        out
    })
}

/// Unsharp masking: `img + amount * (img - blurred)` with a Gaussian of sigma 1,
/// clipped to 0..1. `amount` 0 changes nothing; 1 is a usual strength.
pub fn sharpen(img: &Tensor, amount: f32) -> Result<Tensor> {
    let blurred = gaussian_blur(img, 1.0)?;
    let (_, _, c) = dims(img)?;
    let mut data = img.data().to_vec();
    for (i, v) in data.iter_mut().enumerate() {
        if c == 4 && i % 4 == 3 {
            continue;
        }
        *v = (*v + amount * (*v - blurred.data()[i])).clamp(0.0, 1.0);
    }
    Tensor::new(img.shape(), data)
}

const SOBEL_X: [f32; 9] = [-1.0, 0.0, 1.0, -2.0, 0.0, 2.0, -1.0, 0.0, 1.0];
const SOBEL_Y: [f32; 9] = [-1.0, -2.0, -1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 1.0];

fn sobel_planes(img: &Tensor) -> Result<(usize, usize, Vec<f32>, Vec<f32>)> {
    let (h, w, p) = gray_plane(img)?;
    Ok((h, w, filter_plane(&p, h, w, &SOBEL_X, 3, 3), filter_plane(&p, h, w, &SOBEL_Y, 3, 3)))
}

/// Horizontal and vertical Sobel derivatives `(gx, gy)` of the gray version of the
/// image, each `[H, W]`. `gx` is positive where values grow to the right, `gy`
/// where they grow downward.
pub fn sobel_xy(img: &Tensor) -> Result<(Tensor, Tensor)> {
    let (h, w, gx, gy) = sobel_planes(img)?;
    Ok((Tensor::new(&[h, w], gx)?, Tensor::new(&[h, w], gy)?))
}

/// Edge strength `sqrt(gx^2 + gy^2)` from the Sobel derivatives of the gray image, `[H, W]`.
pub fn sobel(img: &Tensor) -> Result<Tensor> {
    let (h, w, gx, gy) = sobel_planes(img)?;
    Tensor::new(&[h, w], gx.iter().zip(&gy).map(|(&a, &b)| a.hypot(b)).collect())
}

/// The Laplacian (second derivative, 4-neighbour kernel `[0 1 0; 1 -4 1; 0 1 0]`) of
/// the gray image, `[H, W]`; not clipped, so values can be negative.
pub fn laplacian(img: &Tensor) -> Result<Tensor> {
    let (h, w, p) = gray_plane(img)?;
    let k = [0.0, 1.0, 0.0, 1.0, -4.0, 1.0, 0.0, 1.0, 0.0];
    Tensor::new(&[h, w], filter_plane(&p, h, w, &k, 3, 3))
}

/// Canny edge detector: Gaussian blur (sigma 1.4), Sobel gradients, thinning of
/// the edges to one pixel (non-maximum suppression), then hysteresis: pixels with
/// strength of at least `high` are edges, and so are weaker ones (at least `low`)
/// that touch an edge (8 neighbours). The strength is the Sobel magnitude of the
/// 0..1 gray image, so useful thresholds are around 0.2 to 1. Gives `[H, W]` of 0 and 1.
pub fn canny(img: &Tensor, low: f32, high: f32) -> Result<Tensor> {
    let (low, high) = if low <= high { (low, high) } else { (high, low) };
    let (h, w, p) = gray_plane(img)?;
    let blur = gaussian_plane(&p, h, w, 1.4);
    let gx = filter_plane(&blur, h, w, &SOBEL_X, 3, 3);
    let gy = filter_plane(&blur, h, w, &SOBEL_Y, 3, 3);
    let mag: Vec<f32> = gx.iter().zip(&gy).map(|(&a, &b)| a.hypot(b)).collect();
    let at = |y: isize, x: isize| -> f32 {
        if y < 0 || x < 0 || y >= h as isize || x >= w as isize { 0.0 } else { mag[y as usize * w + x as usize] }
    };
    let mut thin = vec![0.0f32; h * w];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let m = mag[i];
            if m < low || m <= 0.0 {
                continue;
            }
            let mut a = gy[i].atan2(gx[i]).to_degrees();
            if a < 0.0 {
                a += 180.0;
            }
            let (dy, dx): (isize, isize) = if !(22.5..157.5).contains(&a) {
                (0, 1)
            } else if a < 67.5 {
                (1, 1)
            } else if a < 112.5 {
                (1, 0)
            } else {
                (1, -1)
            };
            let (yi, xi) = (y as isize, x as isize);
            if m > at(yi - dy, xi - dx) && m >= at(yi + dy, xi + dx) {
                thin[i] = m;
            }
        }
    }
    let mut edge = vec![0.0f32; h * w];
    let mut stack: Vec<usize> = (0..h * w).filter(|&i| thin[i] >= high && thin[i] > 0.0).collect();
    for &i in &stack {
        edge[i] = 1.0;
    }
    while let Some(i) = stack.pop() {
        let (y, x) = ((i / w) as isize, (i % w) as isize);
        for dy in -1..=1isize {
            for dx in -1..=1isize {
                let (yy, xx) = (y + dy, x + dx);
                if yy < 0 || xx < 0 || yy >= h as isize || xx >= w as isize {
                    continue;
                }
                let j = yy as usize * w + xx as usize;
                if edge[j] == 0.0 && thin[j] >= low && thin[j] > 0.0 {
                    edge[j] = 1.0;
                    stack.push(j);
                }
            }
        }
    }
    Tensor::new(&[h, w], edge)
}

// ===================================================== thresholds, morphology

/// 1 where the value is greater than `t`, else 0 (every channel on its own).
pub fn threshold(img: &Tensor, t: f32) -> Result<Tensor> {
    dims(img)?;
    Ok(img.map(|v| if v > t { 1.0 } else { 0.0 }))
}

/// Otsu's threshold of a gray image: the value that best separates dark from bright
/// pixels (the split with the largest variance between the two groups, found over
/// 256 levels). Use it with [`threshold`]; when many levels tie the middle one is returned.
pub fn otsu_threshold(gray: &Tensor) -> Result<f32> {
    let (_, _, p) = gray_plane(gray)?;
    let mut hist = [0u64; 256];
    for &v in &p {
        hist[(v.clamp(0.0, 1.0) * 255.0 + 0.5) as usize] += 1;
    }
    let total = p.len() as f64;
    let sum_all: f64 = hist.iter().enumerate().map(|(i, &n)| i as f64 * n as f64).sum();
    let (mut w0, mut sum0) = (0.0f64, 0.0f64);
    let mut best = -1.0f64;
    let (mut first, mut last) = (0usize, 0usize);
    for (k, &n) in hist.iter().enumerate() {
        w0 += n as f64;
        sum0 += k as f64 * n as f64;
        let w1 = total - w0;
        if w0 == 0.0 || w1 == 0.0 {
            continue;
        }
        let (m0, m1) = (sum0 / w0, (sum_all - sum0) / w1);
        let var = w0 * w1 * (m0 - m1) * (m0 - m1);
        if var > best * (1.0 + 1e-12) {
            best = var;
            first = k;
            last = k;
        } else if var >= best * (1.0 - 1e-12) {
            last = k;
        }
    }
    Ok(((first + last) as f32 / 2.0 + 0.5) / 255.0)
}

/// Local mean threshold of a gray image: a pixel is 1 when it is greater than the
/// mean of the `block` x `block` square around it minus `c`. Works with uneven lighting.
pub fn adaptive_threshold(gray: &Tensor, block: usize, c: f32) -> Result<Tensor> {
    if block == 0 {
        bail!("adaptive_threshold needs block >= 1");
    }
    let (h, w, p) = gray_plane(gray)?;
    let kern = vec![1.0 / block as f32; block];
    let mean = separable_plane(&p, h, w, &kern, &kern);
    Tensor::new(&[h, w], p.iter().zip(&mean).map(|(&v, &m)| if v > m - c { 1.0 } else { 0.0 }).collect())
}

/// Minimum or maximum over a `k` x `k` square (anchor `k / 2`), per channel.
fn rank_filter(img: &Tensor, k: usize, take_max: bool) -> Result<Tensor> {
    if k == 0 {
        bail!("the structuring element size k must be at least 1");
    }
    let a = k / 2;
    let pick = |x: f32, y: f32| if take_max { x.max(y) } else { x.min(y) };
    per_plane(img, |p, h, w| {
        let mut rows = vec![0.0; h * w];
        for y in 0..h {
            for x in 0..w {
                let (lo, hi) = (x.saturating_sub(a), (x + k - a).min(w));
                rows[y * w + x] = p[y * w + lo + 1..y * w + hi].iter().fold(p[y * w + lo], |m, &v| pick(m, v));
            }
        }
        let mut out = vec![0.0; h * w];
        for y in 0..h {
            let (lo, hi) = (y.saturating_sub(a), (y + k - a).min(h));
            for x in 0..w {
                out[y * w + x] = (lo + 1..hi).fold(rows[lo * w + x], |m, yy| pick(m, rows[yy * w + x]));
            }
        }
        out
    })
}

/// Each pixel becomes the smallest value in the `k` x `k` square around it: bright
/// regions shrink, small bright specks vanish.
pub fn erode(img: &Tensor, k: usize) -> Result<Tensor> {
    rank_filter(img, k, false)
}

/// Each pixel becomes the largest value in the `k` x `k` square around it: bright
/// regions grow, small dark holes fill.
pub fn dilate(img: &Tensor, k: usize) -> Result<Tensor> {
    rank_filter(img, k, true)
}

/// Erode then dilate: removes bright specks smaller than the square, keeps the rest.
pub fn opening(img: &Tensor, k: usize) -> Result<Tensor> {
    dilate(&erode(img, k)?, k)
}

/// Dilate then erode: fills dark holes smaller than the square, keeps the rest.
pub fn closing(img: &Tensor, k: usize) -> Result<Tensor> {
    erode(&dilate(img, k)?, k)
}

/// Labels the groups of touching foreground pixels (value above 0.5) of a one-channel
/// image, with 8-neighbour connectivity. Returns `[H, W]` with 0 for background and
/// 1, 2, ... in the order the groups are first met scanning rows from the top, and the
/// number of groups.
pub fn connected_components(binary: &Tensor) -> Result<(Tensor, usize)> {
    let (h, w, c) = dims(binary)?;
    if c != 1 {
        bail!("connected_components needs a one-channel image, got {c} channels");
    }
    let d = binary.data();
    let mut labels = vec![0.0f32; h * w];
    let mut count = 0usize;
    let mut stack = Vec::new();
    for start in 0..h * w {
        if d[start] <= 0.5 || labels[start] != 0.0 {
            continue;
        }
        count += 1;
        labels[start] = count as f32;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (y, x) = ((i / w) as isize, (i % w) as isize);
            for dy in -1..=1isize {
                for dx in -1..=1isize {
                    let (yy, xx) = (y + dy, x + dx);
                    if yy < 0 || xx < 0 || yy >= h as isize || xx >= w as isize {
                        continue;
                    }
                    let j = yy as usize * w + xx as usize;
                    if d[j] > 0.5 && labels[j] == 0.0 {
                        labels[j] = count as f32;
                        stack.push(j);
                    }
                }
            }
        }
    }
    Ok((Tensor::new(&[h, w], labels)?, count))
}

// ====================================================================== analysis

/// Counts of the gray values (0..1) in `bins` equal-width bins, shape `[bins]`.
pub fn histogram(gray: &Tensor, bins: usize) -> Result<Tensor> {
    if bins == 0 {
        bail!("histogram needs at least 1 bin");
    }
    let (_, _, p) = gray_plane(gray)?;
    let mut out = vec![0.0f32; bins];
    for &v in &p {
        let b = ((v.clamp(0.0, 1.0) * bins as f32) as usize).min(bins - 1);
        out[b] += 1.0;
    }
    Tensor::new(&[bins], out)
}

/// Histogram equalization of a gray image (256 levels): spreads the values so every
/// level is used about equally, which raises contrast of dull pictures. Same shape out.
pub fn equalize_hist(gray: &Tensor) -> Result<Tensor> {
    let (h, w, c) = dims(gray)?;
    let (_, _, p) = gray_plane(gray)?;
    let level = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as usize;
    let mut hist = [0usize; 256];
    for &v in &p {
        hist[level(v)] += 1;
    }
    let mut cdf = [0usize; 256];
    let mut run = 0;
    for (i, &n) in hist.iter().enumerate() {
        run += n;
        cdf[i] = run;
    }
    let cdf_min = cdf.iter().copied().find(|&n| n > 0).unwrap_or(0);
    let n = p.len();
    let out: Vec<f32> = if n == cdf_min {
        p
    } else {
        p.iter()
            .map(|&v| ((cdf[level(v)] - cdf_min) as f32 / (n - cdf_min) as f32 * 255.0).round() / 255.0)
            .collect()
    };
    if c == 1 { rebuild(gray, h, w, 1, out) } else { Tensor::new(&[h, w, 1], out) }
}

/// `(value - mean) / std` per channel, e.g. ImageNet's `[0.485, 0.456, 0.406]` and
/// `[0.229, 0.224, 0.225]`. Both lists need one entry per channel (or a single entry
/// used for all channels); no `std` may be 0.
pub fn normalize(img: &Tensor, mean: &[f32], std: &[f32]) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    for (name, v) in [("mean", mean), ("std", std)] {
        if v.len() != c && v.len() != 1 {
            bail!("normalize: {name} has {} values but the image has {c} channels", v.len());
        }
    }
    if std.contains(&0.0) {
        bail!("normalize: std must not be 0");
    }
    let pick = |v: &[f32], k: usize| if v.len() == 1 { v[0] } else { v[k] };
    let data = img.data().iter().enumerate().map(|(i, &x)| (x - pick(mean, i % c)) / pick(std, i % c)).collect();
    rebuild(img, h, w, c, data)
}

/// Summed-area table of the gray image, shape `[H + 1, W + 1]`: entry `(y, x)` is the
/// sum of all pixels above and left of it (so the sum over any rectangle takes four lookups).
pub fn integral_image(img: &Tensor) -> Result<Tensor> {
    let (h, w, p) = gray_plane(img)?;
    let mut out = vec![0.0f32; (h + 1) * (w + 1)];
    let mut acc = vec![0.0f64; (h + 1) * (w + 1)];
    for y in 0..h {
        for x in 0..w {
            let s = p[y * w + x] as f64 + acc[y * (w + 1) + x + 1] + acc[(y + 1) * (w + 1) + x] - acc[y * (w + 1) + x];
            acc[(y + 1) * (w + 1) + x + 1] = s;
            out[(y + 1) * (w + 1) + x + 1] = s as f32;
        }
    }
    Tensor::new(&[h + 1, w + 1], out)
}

// ====================================================================== drawing

/// How an RGB color is written into a pixel of `c` channels (gray uses its luma; alpha is untouched).
pub(crate) fn paint(data: &mut [f32], w: usize, h: usize, c: usize, y: isize, x: isize, color: [f32; 3]) {
    if y < 0 || x < 0 || y >= h as isize || x >= w as isize {
        return;
    }
    let i = (y as usize * w + x as usize) * c;
    if c == 1 {
        data[i] = luma(color[0], color[1], color[2]);
    } else {
        data[i..i + 3].copy_from_slice(&color);
    }
}

/// A copy of the image with a rectangle outline drawn on it (for showing detections).
/// The rectangle has its top-left corner at (`top`, `left`) and is `h` x `w` pixels;
/// the line is `thickness` pixels wide, growing inward. Parts outside the picture are clipped.
pub fn draw_rect(img: &Tensor, top: isize, left: isize, h: usize, w: usize, color: [f32; 3], thickness: usize) -> Result<Tensor> {
    let (ih, iw, c) = dims(img)?;
    let mut data = img.data().to_vec();
    let t = thickness.max(1) as isize;
    let (h, w) = (h as isize, w as isize);
    for y in top.max(0)..(top + h).min(ih as isize) {
        for x in left.max(0)..(left + w).min(iw as isize) {
            let ring = (y - top).min(top + h - 1 - y).min(x - left).min(left + w - 1 - x);
            if ring < t {
                paint(&mut data, iw, ih, c, y, x, color);
            }
        }
    }
    rebuild(img, ih, iw, c, data)
}

/// A copy of the image with a 1-pixel line from (`y0`, `x0`) to (`y1`, `x1`), both ends
/// included (Bresenham). Parts outside the picture are clipped.
pub fn draw_line(img: &Tensor, y0: isize, x0: isize, y1: isize, x1: isize, color: [f32; 3]) -> Result<Tensor> {
    let (h, w, c) = dims(img)?;
    let mut data = img.data().to_vec();
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    loop {
        paint(&mut data, w, h, c, y, x, color);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    rebuild(img, h, w, c, data)
}

// ================================================================== augmentation

/// Mirrors left to right with probability `p`.
pub fn random_flip(img: &Tensor, p: f32) -> Result<Tensor> {
    if rng::with(|r| r.uniform()) < p { flip_horizontal(img) } else { dims(img).map(|_| img.clone()) }
}

/// Pads `pad` zero pixels on every side, then cuts a random `h` x `w` window (the
/// usual CIFAR augmentation).
pub fn random_crop(img: &Tensor, h: usize, w: usize, pad_px: usize) -> Result<Tensor> {
    let padded = if pad_px > 0 { pad(img, pad_px, pad_px, pad_px, pad_px, 0.0)? } else { img.clone() };
    let (ph, pw, _) = dims(&padded)?;
    if h == 0 || w == 0 || h > ph || w > pw {
        bail!("random_crop of {h} x {w} does not fit in {ph} x {pw} (after padding)");
    }
    let (top, left) = rng::with(|r| (r.below(ph - h + 1), r.below(pw - w + 1)));
    crop(&padded, top, left, h, w)
}

/// Rotates by a random angle between `-max_degrees` and `max_degrees` (corners get 0).
pub fn random_rotate(img: &Tensor, max_degrees: f32) -> Result<Tensor> {
    let a = rng::with(|r| r.uniform()) * 2.0 - 1.0;
    rotate(img, a * max_degrees, 0.0)
}

/// Random brightness and contrast: the brightness factor is drawn between
/// `1 - brightness` and `1 + brightness`, the contrast factor likewise (factors
/// below 0 become 0); a spread of 0 leaves that property unchanged.
pub fn color_jitter(img: &Tensor, brightness: f32, contrast: f32) -> Result<Tensor> {
    let draw = |spread: f32| {
        let u = rng::with(|r| r.uniform());
        (1.0 + (u * 2.0 - 1.0) * spread.max(0.0)).max(0.0)
    };
    let b = draw(brightness);
    let c = draw(contrast);
    adjust_contrast(&adjust_brightness(img, b)?, c)
}

// ===================================================================== datasets

/// Reads a file in the IDX format (MNIST, Fashion-MNIST). The shape comes from the
/// file; the values are the raw numbers as `f32`, not scaled (MNIST pixels are 0..255).
/// Compressed `.gz` files must be decompressed first.
pub fn load_idx(path: &Path) -> Result<Tensor> {
    let bytes = std::fs::read(path).map_err(|e| crate::MlError(format!("cannot read {}: {e}", path.display())))?;
    parse_idx(&bytes).map_err(|e| crate::MlError(format!("{}: {}", path.display(), e.0)))
}

/// Parses IDX data held in memory (see [`load_idx`]): big-endian header, element
/// types unsigned/signed byte, 16-bit and 32-bit integer, float and double.
pub fn parse_idx(b: &[u8]) -> Result<Tensor> {
    if b.starts_with(&[0x1F, 0x8B]) {
        bail!("this file is gzip-compressed: decompress the .gz file first");
    }
    if b.len() < 4 || b[0] != 0 || b[1] != 0 {
        bail!("not an IDX file (the first two bytes must be 0)");
    }
    let (kind, nd) = (b[2], b[3] as usize);
    let size = match kind {
        0x08 | 0x09 => 1,
        0x0B => 2,
        0x0C | 0x0D => 4,
        0x0E => 8,
        _ => bail!("unknown IDX element type 0x{kind:02X}"),
    };
    if b.len() < 4 + 4 * nd {
        bail!("the IDX header is cut short");
    }
    let shape: Vec<usize> = (0..nd).map(|i| u32::from_be_bytes([b[4 + 4 * i], b[5 + 4 * i], b[6 + 4 * i], b[7 + 4 * i]]) as usize).collect();
    let n = shape.iter().try_fold(1usize, |a, &d| a.checked_mul(d)).ok_or_else(|| crate::MlError("the IDX shape is too large".into()))?;
    let body = &b[4 + 4 * nd..];
    if n.checked_mul(size).is_none_or(|need| body.len() < need) {
        bail!("the IDX data is shorter than its header says ({n} values of {size} bytes, found {} bytes)", body.len());
    }
    let data: Vec<f32> = body
        .chunks_exact(size)
        .take(n)
        .map(|c| match kind {
            0x08 => c[0] as f32,
            0x09 => c[0] as i8 as f32,
            0x0B => i16::from_be_bytes([c[0], c[1]]) as f32,
            0x0C => i32::from_be_bytes([c[0], c[1], c[2], c[3]]) as f32,
            0x0D => f32::from_be_bytes([c[0], c[1], c[2], c[3]]),
            _ => f64::from_be_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) as f32,
        })
        .collect();
    Tensor::new(&shape, data)
}

/// Reads a CIFAR-10 binary batch file (`data_batch_1.bin`, `test_batch.bin`): images
/// `[N, 32, 32, 3]` scaled to 0..1 and labels `[N]` (class numbers 0 to 9).
pub fn load_cifar10(path: &Path) -> Result<(Tensor, Tensor)> {
    let bytes = std::fs::read(path).map_err(|e| crate::MlError(format!("cannot read {}: {e}", path.display())))?;
    parse_cifar10(&bytes).map_err(|e| crate::MlError(format!("{}: {}", path.display(), e.0)))
}

/// Parses CIFAR-10 batch data held in memory (see [`load_cifar10`]): records of one
/// label byte followed by the red, green and blue planes of 32 x 32 bytes each.
pub fn parse_cifar10(b: &[u8]) -> Result<(Tensor, Tensor)> {
    const REC: usize = 1 + 3 * 32 * 32;
    if b.is_empty() || !b.len().is_multiple_of(REC) {
        bail!("not a CIFAR-10 batch: the size must be a multiple of {REC} bytes, got {}", b.len());
    }
    let n = b.len() / REC;
    let mut images = Vec::with_capacity(n * 3072);
    let mut labels = Vec::with_capacity(n);
    for rec in b.chunks(REC) {
        labels.push(rec[0] as f32);
        let planes = &rec[1..];
        for i in 0..1024 {
            for k in 0..3 {
                images.push(planes[k * 1024 + i] as f32 / 255.0);
            }
        }
    }
    Ok((Tensor::new(&[n, 32, 32, 3], images)?, Tensor::new(&[n], labels)?))
}

/// Loads an image folder with one sub-folder per class (the ImageNet/torchvision
/// `ImageFolder` layout). Every `.png`, `.jpg`, `.jpeg`, `.bmp`, `.ppm` and `.pgm`
/// file is read, turned into RGB and resized (bilinear) to `h` x `w`; other files are
/// skipped. Classes and files are taken in sorted order, so the result is the same on
/// every run. Returns images `[N, h, w, 3]`, labels `[N]` (index into the class
/// names) and the sorted class names.
pub fn load_folder(dir: &Path, h: usize, w: usize) -> Result<(Tensor, Tensor, Vec<String>)> {
    if h == 0 || w == 0 {
        bail!("load_folder needs an image size of at least 1 x 1");
    }
    let list = |p: &Path| -> Result<Vec<std::path::PathBuf>> {
        let rd = std::fs::read_dir(p).map_err(|e| crate::MlError(format!("cannot read folder {}: {e}", p.display())))?;
        let mut v: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        v.sort();
        Ok(v)
    };
    let visible = |p: &Path| !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
    let mut classes = Vec::new();
    let mut images = Vec::new();
    let mut labels = Vec::new();
    let mut count = 0usize;
    for sub in list(dir)?.into_iter().filter(|p| p.is_dir() && visible(p)) {
        let label = classes.len() as f32;
        classes.push(sub.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        for file in list(&sub)?.into_iter().filter(|p| p.is_file()) {
            let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "ppm" | "pgm") {
                continue;
            }
            let img = resize(&to_rgb(&load(&file)?)?, h, w, Interp::Bilinear)?;
            images.extend_from_slice(img.data());
            labels.push(label);
            count += 1;
        }
    }
    if count == 0 {
        bail!("no images found in the sub-folders of {}", dir.display());
    }
    Ok((Tensor::new(&[count, h, w, 3], images)?, Tensor::new(&[count], labels)?, classes))
}

// ======================================================================== tests

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("qb_ml_vision_{}_{name}", std::process::id()))
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    /// A gray image from rows of numbers.
    fn gray(rows: &[&[f32]]) -> Tensor {
        let data: Vec<f32> = rows.iter().flat_map(|r| r.iter().copied()).collect();
        Tensor::new(&[rows.len(), rows[0].len()], data).unwrap()
    }

    /// An RGB image whose values are multiples of 1/255 (exact in 8-bit files).
    fn test_rgb(h: usize, w: usize) -> Tensor {
        let data = (0..h * w * 3).map(|i| ((i * 37 + 11) % 256) as f32 / 255.0).collect();
        Tensor::new(&[h, w, 3], data).unwrap()
    }

    fn same(a: &Tensor, b: &Tensor) {
        assert_eq!(a.shape(), b.shape());
        for (x, y) in a.data().iter().zip(b.data()) {
            assert!(close(*x, *y), "{x} vs {y}");
        }
    }

    #[test]
    fn png_round_trip() {
        let p = temp("rt.png");
        let rgb = test_rgb(5, 7);
        save(&p, &rgb).unwrap();
        same(&load(&p).unwrap(), &rgb);
        let g = Tensor::new(&[3, 4, 1], (0..12).map(|i| i as f32 / 11.0 * 255.0).map(|v| v.round() / 255.0).collect()).unwrap();
        save(&p, &g).unwrap();
        same(&load(&p).unwrap(), &g);
        let rgba = Tensor::new(&[2, 3, 4], (0..24).map(|i| (i * 10) as f32 / 255.0).collect()).unwrap();
        save(&p, &rgba).unwrap();
        same(&load(&p).unwrap(), &rgba);
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn bmp_round_trip_with_row_padding() {
        let p = temp("rt.bmp");
        for w in [1usize, 2, 3, 5] {
            let rgb = test_rgb(4, w);
            save(&p, &rgb).unwrap();
            same(&load(&p).unwrap(), &rgb);
        }
        let rgba = Tensor::new(&[2, 3, 4], (0..24).map(|i| (i * 10 + 5) as f32 / 255.0).collect()).unwrap();
        save(&p, &rgba).unwrap();
        same(&load(&p).unwrap(), &rgba);
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn ppm_and_pgm_round_trip() {
        let p = temp("rt.ppm");
        let rgb = test_rgb(3, 5);
        save(&p, &rgb).unwrap();
        same(&load(&p).unwrap(), &rgb);
        let q = temp("rt.pgm");
        let g = Tensor::new(&[3, 5, 1], (0..15).map(|i| (i * 16) as f32 / 255.0).collect()).unwrap();
        save(&q, &g).unwrap();
        same(&load(&q).unwrap(), &g);
        std::fs::remove_file(&p).ok();
        std::fs::remove_file(&q).ok();
        // header with a comment and 16-bit samples
        let mut b = b"P5\n# made by hand\n2 1\n65535\n".to_vec();
        b.extend([0xFF, 0xFF, 0x00, 0x00]);
        let t = decode(&b).unwrap();
        assert_eq!(t.data(), &[1.0, 0.0]);
    }

    #[test]
    fn unsupported_extension_names_the_supported_ones() {
        let e = save(&temp("x.jpg"), &Tensor::zeros(&[2, 2, 3])).unwrap_err();
        assert!(e.0.contains("JPEG") && e.0.contains(".png"));
        let e = save(&temp("x.gif"), &Tensor::zeros(&[2, 2, 3])).unwrap_err();
        assert!(e.0.contains(".png") && e.0.contains(".bmp") && e.0.contains(".ppm"));
        assert!(decode(b"hello world").is_err());
    }

    #[test]
    fn resize_nearest_and_bilinear_known_values() {
        let g = gray(&[&[0.0, 1.0]]);
        let up = resize(&g, 1, 4, Interp::Bilinear).unwrap();
        for (a, b) in up.data().iter().zip([0.0, 0.25, 0.75, 1.0]) {
            assert!(close(*a, b), "{a} vs {b}");
        }
        let near = resize(&g, 1, 4, Interp::Nearest).unwrap();
        assert_eq!(near.data(), &[0.0, 0.0, 1.0, 1.0]);
        // a horizontal gradient shrunk to half
        let grad = gray(&[&[0.0, 1.0, 2.0, 3.0]]);
        let half = resize(&grad, 1, 2, Interp::Bilinear).unwrap();
        assert!(close(half.data()[0], 0.5) && close(half.data()[1], 2.5));
        assert_eq!(resize(&grad, 1, 2, Interp::Nearest).unwrap().data(), &[0.0, 2.0]);
        assert_eq!(Interp::parse("Bilinear").unwrap(), Interp::Bilinear);
        assert!(Interp::parse("cubic").is_err());
    }

    #[test]
    fn gaussian_blur_keeps_a_constant_image() {
        let img = Tensor::full(&[8, 9, 3], 0.7);
        let b = gaussian_blur(&img, 1.5).unwrap();
        assert!((b.sum() - img.sum()).abs() < 1e-2);
        assert!(b.data().iter().all(|&v| close(v, 0.7)));
        // a single spot spreads out but keeps its total
        let mut d = vec![0.0; 21 * 21];
        d[10 * 21 + 10] = 1.0;
        let spot = Tensor::new(&[21, 21], d).unwrap();
        let s = gaussian_blur(&spot, 2.0).unwrap();
        assert!((s.sum() - 1.0).abs() < 1e-4);
        assert!(s.data()[10 * 21 + 10] < 0.2);
    }

    #[test]
    fn sobel_finds_a_vertical_edge() {
        let mut d = Vec::new();
        for _ in 0..5 {
            d.extend([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        }
        let img = Tensor::new(&[5, 6], d).unwrap();
        let (gx, gy) = sobel_xy(&img).unwrap();
        let m = sobel(&img).unwrap();
        for y in 0..5 {
            for x in 0..6 {
                let i = y * 6 + x;
                assert!(close(gy.data()[i], 0.0));
                let edge = x == 2 || x == 3;
                assert_eq!(m.data()[i] > 1.0, edge, "pixel {y},{x}");
                assert_eq!(gx.data()[i] > 1.0, edge);
            }
        }
        assert!(close(gx.data()[2], 4.0));
    }

    #[test]
    fn canny_on_a_white_square_gives_a_closed_border() {
        let n = 24;
        let mut d = vec![0.0f32; n * n];
        for y in 8..16 {
            for x in 8..16 {
                d[y * n + x] = 1.0;
            }
        }
        let img = Tensor::new(&[n, n], d).unwrap();
        let e = canny(&img, 0.3, 0.6).unwrap();
        assert!(e.data().iter().all(|&v| v == 0.0 || v == 1.0));
        // no edge far from the square or in its middle
        assert_eq!(e.data()[0], 0.0);
        assert_eq!(e.data()[12 * n + 12], 0.0);
        // every side of the square has edge pixels
        let at = |y: usize, x: usize| e.data()[y * n + x];
        for k in 9..15 {
            assert!((6..11).any(|y| at(y, k) == 1.0), "top side at column {k}");
            assert!((13..18).any(|y| at(y, k) == 1.0), "bottom side at column {k}");
            assert!((6..11).any(|x| at(k, x) == 1.0), "left side at row {k}");
            assert!((13..18).any(|x| at(k, x) == 1.0), "right side at row {k}");
        }
        // the outside cannot reach the inside without crossing an edge (4-connected walk)
        let mut seen = vec![false; n * n];
        let mut stack = vec![0usize];
        seen[0] = true;
        while let Some(i) = stack.pop() {
            let (y, x) = ((i / n) as isize, (i % n) as isize);
            for (dy, dx) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                let (yy, xx) = (y + dy, x + dx);
                if yy < 0 || xx < 0 || yy >= n as isize || xx >= n as isize {
                    continue;
                }
                let j = yy as usize * n + xx as usize;
                if !seen[j] && e.data()[j] == 0.0 {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        assert!(!seen[12 * n + 12], "the border has a gap");
    }

    #[test]
    fn otsu_splits_a_bimodal_image() {
        let mut d = vec![0.2f32; 50];
        d.extend(vec![0.8f32; 50]);
        let img = Tensor::new(&[10, 10], d).unwrap();
        let t = otsu_threshold(&img).unwrap();
        assert!(t > 0.2 && t < 0.8, "threshold {t}");
        let b = threshold(&img, t).unwrap();
        assert_eq!(b.sum(), 50.0);
        assert!(b.data()[..50].iter().all(|&v| v == 0.0));
    }

    #[test]
    fn connected_components_counts_blobs() {
        let mut d = vec![0.0f32; 7 * 8];
        for (y, x) in [(0, 0), (0, 1), (1, 0), (1, 4), (1, 5), (2, 4), (4, 1), (5, 2)] {
            d[y * 8 + x] = 1.0;
        }
        let img = Tensor::new(&[7, 8], d).unwrap();
        let (labels, n) = connected_components(&img).unwrap();
        assert_eq!(n, 3);
        let l = labels.data();
        assert_eq!((l[0], l[1], l[8]), (1.0, 1.0, 1.0));
        assert_eq!((l[8 + 4], l[8 + 5], l[16 + 4]), (2.0, 2.0, 2.0));
        assert_eq!((l[4 * 8 + 1], l[5 * 8 + 2]), (3.0, 3.0)); // touching diagonally
        assert_eq!(l[3 * 8 + 3], 0.0);
        assert!(connected_components(&Tensor::zeros(&[2, 2, 3])).is_err());
    }

    #[test]
    fn erode_and_dilate_on_a_known_pattern() {
        let mut d = vec![0.0f32; 25];
        d[12] = 1.0;
        let dot = Tensor::new(&[5, 5], d).unwrap();
        let grown = dilate(&dot, 3).unwrap();
        for y in 0..5 {
            for x in 0..5 {
                let inside = (1..=3).contains(&y) && (1..=3).contains(&x);
                assert_eq!(grown.data()[y * 5 + x], if inside { 1.0 } else { 0.0 });
            }
        }
        let back = erode(&grown, 3).unwrap();
        assert_eq!(back, dot);
        // opening removes a lone speck but keeps a big block
        let mut e = vec![0.0f32; 49];
        for y in 1..5 {
            for x in 1..5 {
                e[y * 7 + x] = 1.0;
            }
        }
        e[6 * 7 + 6] = 1.0;
        let img = Tensor::new(&[7, 7], e).unwrap();
        let o = opening(&img, 3).unwrap();
        assert_eq!(o.data()[6 * 7 + 6], 0.0);
        assert_eq!(o.data()[2 * 7 + 2], 1.0);
        // closing fills a one-pixel hole
        let mut f = vec![1.0f32; 25];
        f[12] = 0.0;
        assert_eq!(closing(&Tensor::new(&[5, 5], f).unwrap(), 3).unwrap().sum(), 25.0);
    }

    #[test]
    fn rgba32_round_trip() {
        let rgba = Tensor::new(&[1, 2, 4], vec![1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0]).unwrap();
        let px = to_rgba32(&rgba).unwrap();
        assert_eq!(px, vec![0xFFFF_0000, 0x0000_FF00]);
        same(&from_rgba32(&px, 2, 1, true).unwrap(), &rgba);
        let g = Tensor::new(&[1, 1, 1], vec![1.0]).unwrap();
        assert_eq!(to_rgba32(&g).unwrap(), vec![0xFFFF_FFFF]);
        assert_eq!(from_rgba32(&px, 2, 1, false).unwrap().shape(), &[1, 2, 3]);
        assert!(from_rgba32(&px, 3, 1, false).is_err());
        let rgb = test_rgb(3, 3);
        same(&from_rgba32(&to_rgba32(&rgb).unwrap(), 3, 3, false).unwrap(), &rgb);
    }

    #[test]
    fn idx_parser_reads_a_hand_built_buffer() {
        let mut b = vec![0, 0, 0x08, 3];
        for d in [2u32, 2, 3] {
            b.extend(d.to_be_bytes());
        }
        b.extend(0u8..12);
        let t = parse_idx(&b).unwrap();
        assert_eq!(t.shape(), &[2, 2, 3]);
        assert_eq!(t.data()[11], 11.0);
        // labels as a 1-D byte file, and 32-bit signed integers
        let l = parse_idx(&[0, 0, 8, 1, 0, 0, 0, 2, 7, 9]).unwrap();
        assert_eq!(l.data(), &[7.0, 9.0]);
        let i = parse_idx(&[0, 0, 0x0C, 1, 0, 0, 0, 1, 0xFF, 0xFF, 0xFF, 0xFE]).unwrap();
        assert_eq!(i.data(), &[-2.0]);
        let f = parse_idx(&[0, 0, 0x0D, 1, 0, 0, 0, 1, 0x3F, 0x80, 0, 0]).unwrap();
        assert_eq!(f.data(), &[1.0]);
        assert!(parse_idx(&[0, 0, 8, 1, 0, 0, 0, 5, 1]).is_err());
        assert!(parse_idx(&[0x1F, 0x8B, 8, 0]).unwrap_err().0.contains("decompress"));
    }

    #[test]
    fn cifar_parser_reads_two_records() {
        let mut b = Vec::new();
        for (label, base) in [(3u8, 10u8), (7, 100)] {
            b.push(label);
            b.extend(vec![base; 1024]); // red plane
            b.extend(vec![base + 1; 1024]);
            b.extend(vec![base + 2; 1024]);
        }
        let (x, y) = parse_cifar10(&b).unwrap();
        assert_eq!(x.shape(), &[2, 32, 32, 3]);
        assert_eq!(y.data(), &[3.0, 7.0]);
        assert!(close(x.data()[0], 10.0 / 255.0) && close(x.data()[1], 11.0 / 255.0) && close(x.data()[2], 12.0 / 255.0));
        assert!(close(x.data()[3072], 100.0 / 255.0));
        assert!(parse_cifar10(&b[..3000]).is_err());
    }

    #[test]
    fn geometry_operations() {
        let g = gray(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]]);
        assert_eq!(flip_horizontal(&g).unwrap().data(), &[3.0, 2.0, 1.0, 6.0, 5.0, 4.0]);
        assert_eq!(flip_vertical(&g).unwrap().data(), &[4.0, 5.0, 6.0, 1.0, 2.0, 3.0]);
        let r = rotate90(&g, 1).unwrap(); // counter-clockwise
        assert_eq!(r.shape(), &[3, 2]);
        assert_eq!(r.data(), &[3.0, 6.0, 2.0, 5.0, 1.0, 4.0]);
        assert_eq!(rotate90(&g, -1).unwrap().data(), &[4.0, 1.0, 5.0, 2.0, 6.0, 3.0]);
        assert_eq!(rotate90(&rotate90(&g, 2).unwrap(), 2).unwrap(), g);
        assert_eq!(crop(&g, 0, 1, 2, 2).unwrap().data(), &[2.0, 3.0, 5.0, 6.0]);
        assert!(crop(&g, 1, 1, 2, 2).is_err());
        assert_eq!(center_crop(&g, 2, 1).unwrap().data(), &[2.0, 5.0]);
        let p = pad(&g, 1, 0, 0, 1, 9.0).unwrap();
        assert_eq!(p.shape(), &[3, 4]);
        assert_eq!(p.data(), &[9.0, 9.0, 9.0, 9.0, 1.0, 2.0, 3.0, 9.0, 4.0, 5.0, 6.0, 9.0]);
        same(&rotate(&g, 0.0, 0.0).unwrap(), &g);
        // a quarter turn about the center of a square image equals rotate90
        let sq = gray(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0], &[7.0, 8.0, 9.0]]);
        same(&rotate(&sq, 90.0, 0.0).unwrap(), &rotate90(&sq, 1).unwrap());
    }

    #[test]
    fn color_functions() {
        let red = Tensor::new(&[1, 1, 3], vec![1.0, 0.0, 0.0]).unwrap();
        assert!(close(grayscale(&red).unwrap().data()[0], 0.299));
        let hsv = rgb_to_hsv(&Tensor::new(&[1, 1, 3], vec![0.0, 1.0, 1.0]).unwrap()).unwrap();
        assert!(close(hsv.data()[0], 0.5) && close(hsv.data()[1], 1.0) && close(hsv.data()[2], 1.0));
        let img = test_rgb(4, 4);
        same(&hsv_to_rgb(&rgb_to_hsv(&img).unwrap()).unwrap(), &img);
        assert_eq!(to_rgb(&gray(&[&[0.5]])).unwrap().data(), &[0.5, 0.5, 0.5]);
        let rgba = Tensor::new(&[1, 1, 4], vec![0.2, 0.4, 0.6, 0.5]).unwrap();
        same(&invert(&rgba).unwrap(), &Tensor::new(&[1, 1, 4], vec![0.8, 0.6, 0.4, 0.5]).unwrap());
        assert_eq!(adjust_brightness(&gray(&[&[0.4, 0.8]]), 2.0).unwrap().data(), &[0.8, 1.0]);
        let flat = adjust_contrast(&gray(&[&[0.0, 1.0]]), 0.0).unwrap();
        assert_eq!(flat.data(), &[0.5, 0.5]);
    }

    #[test]
    fn filters_and_statistics() {
        let g = gray(&[&[0.0, 0.0, 0.0], &[0.0, 9.0, 0.0], &[0.0, 0.0, 0.0]]);
        let b = box_blur(&g, 3).unwrap();
        assert!(b.data().iter().all(|&v| close(v, 1.0)));
        let k = Tensor::new(&[1, 3], vec![1.0, 0.0, -1.0]).unwrap();
        let f = filter2d(&gray(&[&[1.0, 2.0, 4.0]]), &k).unwrap();
        assert_eq!(f.data(), &[-1.0, -3.0, -2.0]); // left minus right, edges repeated
        let noisy = gray(&[&[0.5, 0.5, 0.5], &[0.5, 1.0, 0.5], &[0.5, 0.5, 0.5]]);
        assert_eq!(median_blur(&noisy, 3).unwrap().data()[4], 0.5);
        assert!(median_blur(&noisy, 2).is_err());
        let l = laplacian(&g).unwrap();
        assert_eq!(l.data()[4], -36.0);
        let h = histogram(&gray(&[&[0.0, 0.1, 0.9, 1.0]]), 2).unwrap();
        assert_eq!(h.data(), &[2.0, 2.0]);
        let eq = equalize_hist(&gray(&[&[0.2, 0.2, 0.4, 0.4]])).unwrap();
        assert!(close(eq.data()[0], 0.0) && close(eq.data()[2], 1.0));
        let n = normalize(&Tensor::full(&[1, 1, 3], 0.5), &[0.5, 0.0, 0.25], &[0.5, 0.5, 0.25]).unwrap();
        assert_eq!(n.data(), &[0.0, 1.0, 1.0]);
        let ii = integral_image(&gray(&[&[1.0, 2.0], &[3.0, 4.0]])).unwrap();
        assert_eq!(ii.shape(), &[3, 3]);
        assert_eq!(ii.data()[8], 10.0);
        let at = adaptive_threshold(&gray(&[&[0.1, 0.1, 0.1], &[0.1, 0.9, 0.1], &[0.1, 0.1, 0.1]]), 3, 0.0).unwrap();
        assert_eq!(at.data()[4], 1.0);
        assert_eq!(at.data()[0], 0.0);
    }

    #[test]
    fn batches_and_layout() {
        let a = test_rgb(2, 3);
        let chw = to_chw(&a).unwrap();
        assert_eq!(chw.shape(), &[3, 2, 3]);
        assert_eq!(to_hwc(&chw).unwrap(), a);
        let b = batch(&[&a, &a]).unwrap();
        assert_eq!(b.shape(), &[2, 3, 2, 3]);
        assert!(batch(&[&a, &test_rgb(3, 3)]).is_err());
        assert!(batch(&[]).is_err());
    }

    #[test]
    fn drawing_and_augmentation() {
        let img = Tensor::zeros(&[6, 6, 3]);
        let r = draw_rect(&img, 1, 1, 4, 4, [1.0, 0.0, 0.0], 1).unwrap();
        assert_eq!(r.data()[(6 + 1) * 3], 1.0);
        assert_eq!(r.data()[(2 * 6 + 2) * 3], 0.0); // inside stays empty
        let l = draw_line(&img, 0, 0, 5, 5, [0.0, 1.0, 0.0]).unwrap();
        assert!((0..6).all(|i| l.data()[(i * 6 + i) * 3 + 1] == 1.0));
        // always-flip and never-flip
        let g = gray(&[&[1.0, 2.0]]);
        assert_eq!(random_flip(&g, 1.1).unwrap().data(), &[2.0, 1.0]);
        assert_eq!(random_flip(&g, 0.0).unwrap().data(), &[1.0, 2.0]);
        let c = random_crop(&test_rgb(8, 8), 6, 5, 2).unwrap();
        assert_eq!(c.shape(), &[6, 5, 3]);
        assert_eq!(random_rotate(&test_rgb(5, 5), 10.0).unwrap().shape(), &[5, 5, 3]);
        let j = color_jitter(&test_rgb(4, 4), 0.3, 0.3).unwrap();
        assert!(j.data().iter().all(|&v| (0.0..=1.0).contains(&v)));
        same(&color_jitter(&test_rgb(4, 4), 0.0, 0.0).unwrap(), &test_rgb(4, 4));
    }

    #[test]
    fn load_folder_reads_classes_in_order() {
        let root = temp("folder");
        std::fs::create_dir_all(root.join("cats")).unwrap();
        std::fs::create_dir_all(root.join("dogs")).unwrap();
        save(&root.join("dogs").join("a.png"), &test_rgb(6, 4)).unwrap();
        save(&root.join("cats").join("b.bmp"), &test_rgb(3, 3)).unwrap();
        save(&root.join("cats").join("a.ppm"), &test_rgb(5, 5)).unwrap();
        std::fs::write(root.join("cats").join("notes.txt"), "skip me").unwrap();
        let (x, y, names) = load_folder(&root, 8, 8).unwrap();
        assert_eq!(names, vec!["cats".to_string(), "dogs".to_string()]);
        assert_eq!(x.shape(), &[3, 8, 8, 3]);
        assert_eq!(y.data(), &[0.0, 0.0, 1.0]);
        std::fs::remove_dir_all(&root).ok();
    }
}
