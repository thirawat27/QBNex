//! A glTF 2.0 reader for `_LOADMODEL`: a `.glb` file, or a `.gltf` whose buffers and
//! images are embedded as base64 `data:` URIs (a program loads one file, so an external
//! file is refused). It reads what the scene renderer draws: triangle primitives with
//! positions, normals, the first texture coordinates and indices (sparse accessors
//! included), the base colour and base colour texture (PNG or JPEG), and the default
//! scene's node hierarchy. Every index, offset, stride and count in the file is checked
//! against the data before it is used, so a malformed file gives an error, never a
//! panic, a hang or a huge allocation.

use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

use crate::scene::Image;

/// Most pixels a model's textures may have together (1 GiB of RGBA): a larger one is
/// refused rather than its size overflowing or exhausting memory.
const MAX_IMAGE_PIXELS: u64 = 1 << 28;

/// Most elements one accessor may have (an accessor without a buffer view is all
/// zeros, so its count alone sets what is allocated).
const MAX_ELEMENTS: usize = 1 << 24;

/// Most elements the accessors of all primitives together may have: many primitives can
/// name one accessor, so a file of a few hundred bytes could ask for any amount of memory.
const MAX_TOTAL_ELEMENTS: usize = 1 << 26;

/// A triangle primitive placed in the scene.
pub(crate) struct Primitive {
    pub pos: Vec<[f32; 3]>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub uv: Option<Vec<[f32; 2]>>,
    pub indices: Option<Vec<u32>>,
    pub base_color: [f32; 4],
    /// Index into [`File::images`].
    pub image: Option<usize>,
    pub world: Mat4,
}

pub(crate) struct File {
    pub primitives: Vec<Primitive>,
    pub images: Vec<Image>,
}

type Result<T> = std::result::Result<T, String>;

/// Whether a file that requires this extension still shows its shape here: those that only
/// change how a surface or the light looks, and KHR_mesh_quantization, which is read for
/// texture coordinates and an error of its own for positions. Others (compressed meshes, other image formats) leave nothing or something wrong to draw.
fn readable_without(extension: &str) -> bool {
    extension.starts_with("KHR_materials_") || matches!(extension, "KHR_mesh_quantization" | "KHR_texture_transform" | "KHR_lights_punctual")
}

/// Reads a `.glb` or `.gltf` file.
pub(crate) fn read(bytes: &[u8]) -> Result<File> {
    let (json, bin) = split_glb(bytes)?;
    let doc: Value = serde_json::from_slice(json).map_err(|e| format!("not a glTF file: {e}"))?;
    if !doc.is_object() {
        return Err("not a glTF file".into());
    }
    let version = doc["asset"]["version"].as_str().unwrap_or("");
    if !version.starts_with("2.") {
        return Err(format!("glTF version {version:?} is not 2.x"));
    }
    for name in list(&doc, "extensionsRequired").iter().filter_map(Value::as_str) {
        if !readable_without(name) {
            return Err(format!("the file needs the glTF extension {name}, which is not supported"));
        }
    }
    let buffers = buffers(&doc, bin)?;
    let (mut images, mut pixels) = (Vec::new(), 0);
    for (i, im) in list(&doc, "images").iter().enumerate() {
        let im = image(&doc, &buffers, im, MAX_IMAGE_PIXELS - pixels).map_err(|e| format!("image {i}: {e}"))?;
        pixels += u64::from(im.width) * u64::from(im.height);
        images.push(im);
    }
    let (mut primitives, mut elements) = (Vec::new(), 0);
    for (node, world) in scene_nodes(&doc)? {
        let Some(mesh) = index(node, "mesh")? else { continue };
        let mesh = item(&doc, "meshes", mesh)?;
        for prim in list(mesh, "primitives") {
            if let Some(p) = primitive(&doc, &buffers, prim, world, &mut elements)? {
                primitives.push(p);
            }
        }
    }
    Ok(File { primitives, images })
}

const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

/// The JSON text and the binary chunk of a `.glb`; a `.gltf` is all JSON.
fn split_glb(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>)> {
    if !bytes.starts_with(b"glTF") {
        return Ok((bytes, None));
    }
    let word = |i: usize| bytes.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("the .glb file is cut short");
    if word(4)? != 2 {
        return Err(format!("a .glb of version {} (only 2 is read)", word(4)?));
    }
    let length = word(8)? as usize;
    let body = bytes.get(..length).filter(|_| length >= 12).ok_or("the .glb file is shorter than its header says")?;
    let (mut json, mut bin) = (None, None);
    let mut i = 12;
    while i + 8 <= body.len() {
        let len = word(i)? as usize;
        let kind = word(i + 4)?;
        let data = (i + 8).checked_add(len).and_then(|end| body.get(i + 8..end)).ok_or("a .glb chunk runs past the end of the file")?;
        match kind {
            CHUNK_JSON if json.is_none() => json = Some(data),
            CHUNK_BIN if json.is_some() && bin.is_none() => bin = Some(data),
            _ => {}
        }
        i += 8 + len;
    }
    Ok((json.ok_or("the .glb file has no JSON chunk")?, bin))
}

// ----- the JSON -----

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `v[key]` as a count or an index (absent: `None`).
fn index(v: &Value, key: &str) -> Result<Option<usize>> {
    match v.get(key) {
        None => Ok(None),
        Some(n) => n.as_u64().and_then(|n| usize::try_from(n).ok()).map(Some).ok_or_else(|| format!("{key} is not a whole number: {n}")),
    }
}

fn number(v: &Value, key: &str) -> Result<usize> {
    index(v, key)?.ok_or_else(|| format!("no {key}"))
}

fn item<'a>(doc: &'a Value, key: &str, i: usize) -> Result<&'a Value> {
    list(doc, key).get(i).ok_or_else(|| format!("{key}[{i}] does not exist"))
}

fn floats<const N: usize>(v: &Value, key: &str, default: [f32; N]) -> Result<[f32; N]> {
    let Some(a) = v.get(key) else { return Ok(default) };
    let a = a.as_array().filter(|a| a.len() == N).ok_or_else(|| format!("{key} is not {N} numbers"))?;
    let mut out = default;
    for (o, x) in out.iter_mut().zip(a) {
        *o = x.as_f64().ok_or_else(|| format!("{key} is not {N} numbers"))? as f32;
    }
    Ok(out)
}

// ----- buffers -----

fn buffers<'a>(doc: &Value, bin: Option<&'a [u8]>) -> Result<Vec<std::borrow::Cow<'a, [u8]>>> {
    let mut out = Vec::new();
    for (i, b) in list(doc, "buffers").iter().enumerate() {
        let length = number(b, "byteLength").map_err(|e| format!("buffer {i}: {e}"))?;
        let data: std::borrow::Cow<[u8]> = match b.get("uri").and_then(Value::as_str) {
            Some(uri) => data_uri(uri).map_err(|e| format!("buffer {i}: {e}"))?.into(),
            None if i == 0 => bin.ok_or("buffer 0 has no data (no .glb binary chunk)")?.into(),
            None => return Err(format!("buffer {i} has no data")),
        };
        if data.len() < length {
            return Err(format!("buffer {i} holds {} bytes, not the {length} it says", data.len()));
        }
        out.push(match data {
            std::borrow::Cow::Borrowed(d) => std::borrow::Cow::Borrowed(&d[..length]),
            std::borrow::Cow::Owned(mut d) => {
                d.truncate(length);
                std::borrow::Cow::Owned(d)
            }
        });
    }
    Ok(out)
}

/// The bytes of a base64 `data:` URI.
fn data_uri(uri: &str) -> Result<Vec<u8>> {
    let Some(rest) = uri.strip_prefix("data:") else {
        return Err(format!("{:?} is another file; embed it (a .glb, or a base64 data: URI)", uri.chars().take(80).collect::<String>()));
    };
    let (head, data) = rest.split_once(',').ok_or("a data: URI without a comma")?;
    if !head.ends_with(";base64") {
        return Err("a data: URI that is not base64".into());
    }
    base64(data.as_bytes()).ok_or_else(|| "a data: URI with bad base64".into())
}

/// Standard base64, padding optional.
fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let text = text.strip_suffix(b"==").or_else(|| text.strip_suffix(b"=")).unwrap_or(text);
    if text.len() % 4 == 1 {
        return None;
    }
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    for group in text.chunks(4) {
        let mut n = 0;
        for (k, &c) in group.iter().enumerate() {
            n |= value(c)? << (18 - 6 * k);
        }
        out.extend(&n.to_be_bytes()[1..group.len()]);
    }
    Some(out)
}

/// A buffer view: its bytes, and the stride between elements when it sets one.
fn view<'a>(doc: &Value, buffers: &'a [std::borrow::Cow<[u8]>], i: usize) -> Result<(&'a [u8], Option<usize>)> {
    let v = item(doc, "bufferViews", i)?;
    let buffer = buffers.get(number(v, "buffer")?).ok_or_else(|| format!("bufferViews[{i}] names a buffer that does not exist"))?;
    let offset = index(v, "byteOffset")?.unwrap_or(0);
    let length = number(v, "byteLength")?;
    let data = offset.checked_add(length).and_then(|end| buffer.get(offset..end)).ok_or_else(|| format!("bufferViews[{i}] runs past its buffer"))?;
    let stride = index(v, "byteStride")?;
    if stride.is_some_and(|s| !(4..=252).contains(&s)) {
        return Err(format!("bufferViews[{i}] has a byteStride outside 4..=252"));
    }
    Ok((data, stride))
}

// ----- accessors -----

const BYTE: u64 = 5120;
const UNSIGNED_BYTE: u64 = 5121;
const SHORT: u64 = 5122;
const UNSIGNED_SHORT: u64 = 5123;
const UNSIGNED_INT: u64 = 5125;
const FLOAT: u64 = 5126;

/// One accessor, checked against its data.
struct Accessor<'a> {
    component: u64,
    size: usize,
    n: usize,
    count: usize,
    /// The elements from the buffer view (none: all zero), with their stride.
    base: Option<(&'a [u8], usize)>,
    sparse: Option<Sparse<'a>>,
}

struct Sparse<'a> {
    count: usize,
    indices: &'a [u8],
    index_size: usize,
    values: &'a [u8],
}

fn component_size(c: u64) -> Result<usize> {
    match c {
        BYTE | UNSIGNED_BYTE => Ok(1),
        SHORT | UNSIGNED_SHORT => Ok(2),
        UNSIGNED_INT | FLOAT => Ok(4),
        _ => Err(format!("unknown componentType {c}")),
    }
}

fn accessor<'a>(doc: &Value, buffers: &'a [std::borrow::Cow<[u8]>], i: usize) -> Result<Accessor<'a>> {
    let a = item(doc, "accessors", i)?;
    let component = a["componentType"].as_u64().ok_or("no componentType")?;
    let size = component_size(component)?;
    let n = match a["type"].as_str() {
        Some("SCALAR") => 1,
        Some("VEC2") => 2,
        Some("VEC3") => 3,
        Some("VEC4" | "MAT2") => 4,
        Some("MAT3") => 9,
        Some("MAT4") => 16,
        t => return Err(format!("accessor {i}: unknown type {t:?}")),
    };
    let count = number(a, "count")?;
    if count == 0 || count > MAX_ELEMENTS {
        return Err(format!("accessor {i}: a count of {count}"));
    }
    let elem = n * size;
    let base = match index(a, "bufferView")? {
        None => None,
        Some(v) => {
            let (data, stride) = view(doc, buffers, v)?;
            let stride = stride.unwrap_or(elem);
            if stride < elem {
                return Err(format!("accessor {i}: elements overlap (stride {stride} < {elem})"));
            }
            let offset = index(a, "byteOffset")?.unwrap_or(0);
            let need = stride.checked_mul(count - 1).and_then(|s| s.checked_add(elem)).and_then(|s| s.checked_add(offset));
            let data = need.and_then(|end| data.get(offset..end)).ok_or_else(|| format!("accessor {i} runs past its buffer view"))?;
            Some((data, stride))
        }
    };
    let sparse = match a.get("sparse") {
        None => None,
        Some(s) => {
            let scount = number(s, "count")?;
            if scount == 0 || scount > count {
                return Err(format!("accessor {i}: a sparse count of {scount}"));
            }
            let part = |key: &str, width: usize| -> Result<&'a [u8]> {
                let p = &s[key];
                let (data, _) = view(doc, buffers, number(p, "bufferView")?)?;
                let offset = index(p, "byteOffset")?.unwrap_or(0);
                offset.checked_add(width * scount).and_then(|end| data.get(offset..end)).ok_or_else(|| format!("accessor {i}: the sparse {key} run past their buffer view"))
            };
            let index_component = s["indices"]["componentType"].as_u64().unwrap_or(0);
            if !matches!(index_component, UNSIGNED_BYTE | UNSIGNED_SHORT | UNSIGNED_INT) {
                return Err(format!("accessor {i}: sparse indices of componentType {index_component}"));
            }
            let index_size = component_size(index_component)?;
            Some(Sparse { count: scount, indices: part("indices", index_size)?, index_size, values: part("values", elem)? })
        }
    };
    Ok(Accessor { component, size, n, count, base, sparse })
}

fn uint(b: &[u8]) -> u32 {
    match *b {
        [x] => x.into(),
        [x, y] => u16::from_le_bytes([x, y]).into(),
        [x, y, z, w] => u32::from_le_bytes([x, y, z, w]),
        _ => 0,
    }
}

impl Accessor<'_> {
    /// Calls `f(element, bytes)` for each stored element, then for each sparse
    /// replacement (which comes after, so it wins).
    fn visit(&self, mut f: impl FnMut(usize, &[u8])) -> Result<()> {
        let elem = self.n * self.size;
        if let Some((data, stride)) = self.base {
            for k in 0..self.count {
                f(k, &data[k * stride..k * stride + elem]);
            }
        }
        if let Some(s) = &self.sparse {
            for k in 0..s.count {
                let i = uint(&s.indices[k * s.index_size..(k + 1) * s.index_size]) as usize;
                if i >= self.count {
                    return Err(format!("a sparse index {i} past the {} elements", self.count));
                }
                f(i, &s.values[k * elem..(k + 1) * elem]);
            }
        }
        Ok(())
    }

    fn component(&self, b: &[u8], normalize: bool) -> f32 {
        match self.component {
            FLOAT => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            BYTE if normalize => (b[0] as i8 as f32 / 127.0).max(-1.0),
            UNSIGNED_BYTE if normalize => b[0] as f32 / 255.0,
            SHORT if normalize => (i16::from_le_bytes([b[0], b[1]]) as f32 / 32767.0).max(-1.0),
            UNSIGNED_SHORT if normalize => u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.0,
            BYTE => b[0] as i8 as f32,
            SHORT => i16::from_le_bytes([b[0], b[1]]) as f32,
            _ => uint(b) as f32,
        }
    }

    /// The elements as `N` floats each.
    fn floats<const N: usize>(&self, normalize: bool) -> Result<Vec<[f32; N]>> {
        if self.n != N {
            return Err(format!("{} components where {N} were expected", self.n));
        }
        let mut out = Vec::new();
        out.try_reserve_exact(self.count).map_err(|_| "out of memory")?;
        out.resize(self.count, [0.0; N]);
        self.visit(|i, b| {
            for (c, o) in out[i].iter_mut().enumerate() {
                *o = self.component(&b[c * self.size..], normalize);
            }
        })?;
        Ok(out)
    }

    fn uints(&self) -> Result<Vec<u32>> {
        if self.n != 1 || !matches!(self.component, UNSIGNED_BYTE | UNSIGNED_SHORT | UNSIGNED_INT) {
            return Err("indices that are not unsigned whole numbers".into());
        }
        let mut out = Vec::new();
        out.try_reserve_exact(self.count).map_err(|_| "out of memory")?;
        out.resize(self.count, 0);
        self.visit(|i, b| out[i] = uint(b))?;
        Ok(out)
    }
}

// ----- meshes -----

const TRIANGLES: usize = 4;

fn primitive(doc: &Value, buffers: &[std::borrow::Cow<[u8]>], prim: &Value, world: Mat4, elements: &mut usize) -> Result<Option<Primitive>> {
    if index(prim, "mode")?.unwrap_or(TRIANGLES) != TRIANGLES {
        return Ok(None);
    }
    let attrs = &prim["attributes"];
    let Some(pos) = index(attrs, "POSITION")? else { return Ok(None) };
    let mut accessor = |i| {
        let a = accessor(doc, buffers, i)?;
        *elements += a.count;
        if *elements > MAX_TOTAL_ELEMENTS { Err("the model has too many vertices".to_string()) } else { Ok(a) }
    };
    let pos_acc = accessor(pos)?;
    if pos_acc.component != FLOAT {
        return Err("positions that are not floats".into());
    }
    let pos = pos_acc.floats::<3>(false).map_err(|e| format!("positions: {e}"))?;
    let normals = match index(attrs, "NORMAL")? {
        None => None,
        Some(i) => {
            let a = accessor(i)?;
            if a.component != FLOAT {
                return Err("normals that are not floats".into());
            }
            Some(a.floats::<3>(false).map_err(|e| format!("normals: {e}"))?)
        }
    };
    let uv = match index(attrs, "TEXCOORD_0")? {
        None => None,
        // whole-number texture coordinates are always read normalized
        Some(i) => Some(accessor(i)?.floats::<2>(true).map_err(|e| format!("texture coordinates: {e}"))?),
    };
    let indices = match index(prim, "indices")? {
        None => None,
        Some(i) => Some(accessor(i)?.uints()?),
    };
    let (mut base_color, mut image) = ([1.0; 4], None);
    if let Some(m) = index(prim, "material")? {
        let pbr = &item(doc, "materials", m)?["pbrMetallicRoughness"];
        base_color = floats(pbr, "baseColorFactor", base_color)?;
        if let Some(t) = index(&pbr["baseColorTexture"], "index")? {
            image = index(item(doc, "textures", t)?, "source")?;
        }
    }
    Ok(Some(Primitive { pos, normals, uv, indices, base_color, image, world }))
}

/// Nodes of the default scene (or of the file) with their world matrices.
/// A node reached twice, e.g. through a cycle in a malformed file, is visited
/// once.
fn scene_nodes(doc: &Value) -> Result<Vec<(&Value, Mat4)>> {
    let scene = match index(doc, "scene")? {
        Some(s) => Some(item(doc, "scenes", s)?),
        None => list(doc, "scenes").first(),
    };
    let roots: Vec<usize> = match scene {
        Some(s) => list(s, "nodes").iter().map(|n| n.as_u64().map(|n| n as usize).ok_or("a scene node that is not an index")).collect::<std::result::Result<_, _>>()?,
        // no scene: every node that is nobody's child
        None => {
            let nodes = list(doc, "nodes");
            let children: std::collections::HashSet<u64> = nodes.iter().flat_map(|n| list(n, "children")).filter_map(Value::as_u64).collect();
            (0..nodes.len()).filter(|&n| !children.contains(&(n as u64))).collect()
        }
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut stack: Vec<(usize, Mat4)> = roots.into_iter().map(|n| (n, Mat4::IDENTITY)).collect();
    while let Some((i, parent)) = stack.pop() {
        if !seen.insert(i) {
            continue;
        }
        let node = item(doc, "nodes", i)?;
        let m = parent * local_matrix(node)?;
        for c in list(node, "children") {
            stack.push((c.as_u64().map(|c| c as usize).ok_or("a child that is not an index")?, m));
        }
        out.push((node, m));
    }
    Ok(out)
}

fn local_matrix(node: &Value) -> Result<Mat4> {
    if node.get("matrix").is_some() {
        return Ok(Mat4::from_cols_array(&floats(node, "matrix", [0.0; 16])?));
    }
    let t = floats(node, "translation", [0.0; 3])?;
    let r = Quat::from_array(floats(node, "rotation", [0.0, 0.0, 0.0, 1.0])?);
    let r = if r.length_squared() > 0.0 { r.normalize() } else { Quat::IDENTITY };
    let s = floats(node, "scale", [1.0; 3])?;
    Ok(Mat4::from_scale_rotation_translation(Vec3::from(s), r, Vec3::from(t)))
}

// ----- images -----

fn image(doc: &Value, buffers: &[std::borrow::Cow<[u8]>], im: &Value, max_pixels: u64) -> Result<Image> {
    let owned;
    let bytes: &[u8] = match (im.get("uri").and_then(Value::as_str), index(im, "bufferView")?) {
        (Some(uri), _) => {
            owned = data_uri(uri)?;
            &owned
        }
        (None, Some(v)) => view(doc, buffers, v)?.0,
        (None, None) => return Err("no data".into()),
    };
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png_rgba(bytes, max_pixels)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg_rgba(bytes, max_pixels)
    } else {
        Err("neither PNG nor JPEG".into())
    }
}

fn too_large(w: u64, h: u64, max_pixels: u64) -> Result<()> {
    if w * h > max_pixels { Err(format!("a texture of {w} x {h} pixels is too large")) } else { Ok(()) }
}

/// Samples of `comp` channels (gray, gray+alpha, RGB, RGBA) as RGBA.
fn to_rgba(samples: &[u8], comp: usize) -> Vec<u8> {
    match comp {
        1 => samples.iter().flat_map(|&c| [c, c, c, 255]).collect(),
        2 => samples.as_chunks::<2>().0.iter().flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        3 => samples.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        _ => samples.to_vec(),
    }
}

fn png_rgba(bytes: &[u8], max_pixels: u64) -> Result<Image> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_limits(png::Limits { bytes: (MAX_IMAGE_PIXELS * 4) as usize });
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| format!("PNG: {e}"))?;
    let (w, h) = (reader.info().width, reader.info().height);
    too_large(w.into(), h.into(), max_pixels)?;
    let size = reader.output_buffer_size().ok_or("PNG: too large")?;
    let mut buf = Vec::new();
    buf.try_reserve_exact(size).map_err(|_| "PNG: out of memory")?;
    buf.resize(size, 0);
    let out = reader.next_frame(&mut buf).map_err(|e| format!("PNG: {e}"))?;
    let comp = match out.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("PNG: palette left unexpanded".into()),
    };
    let n = w as usize * h as usize;
    let samples = buf.get(..n * comp).ok_or("PNG: short image data")?;
    Ok(Image { width: w, height: h, rgba: to_rgba(samples, comp) })
}

fn jpeg_rgba(bytes: &[u8], max_pixels: u64) -> Result<Image> {
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA).set_max_width(1 << 16).set_max_height(1 << 16);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    // zune-jpeg allocates without a fallible path: check the size first
    dec.decode_headers().map_err(|e| format!("JPEG: {e:?}"))?;
    let (w, h) = dec.dimensions().ok_or("JPEG: no size")?;
    too_large(w as u64, h as u64, max_pixels)?;
    let mut probe: Vec<u8> = Vec::new();
    probe.try_reserve_exact(w * h * 12).map_err(|_| "JPEG: out of memory")?;
    drop(probe);
    let rgba = dec.decode().map_err(|e| format!("JPEG: {e:?}"))?;
    if rgba.len() != w * h * 4 {
        return Err("JPEG: short image data".into());
    }
    Ok(Image { width: w as u32, height: h as u32, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A child is placed by its parent also in a file that names no scene.
    #[test]
    fn a_file_without_scenes_keeps_the_place_of_a_parent() {
        let doc: Value = serde_json::from_str(r#"{"nodes":[{"translation":[100,0,0],"children":[1]},{"translation":[1,0,0]}]}"#).unwrap();
        let places: Vec<Vec3> = scene_nodes(&doc).unwrap().iter().map(|(_, m)| m.transform_point3(Vec3::ZERO)).collect();
        assert_eq!(places, [Vec3::new(100.0, 0.0, 0.0), Vec3::new(101.0, 0.0, 0.0)]);
    }

    #[test]
    fn a_required_extension_that_hides_the_shape_is_an_error() {
        let file = |name: &str| read(format!(r#"{{"asset":{{"version":"2.0"}},"extensionsRequired":["{name}"]}}"#).as_bytes());
        assert!(file("KHR_draco_mesh_compression").is_err_and(|e| e.contains("KHR_draco_mesh_compression")));
        assert!(file("KHR_materials_unlit").is_ok());
    }

    /// A `.glb` holding one quad (4 positions, 6 indices) under a moved, scaled node.
    fn quad_glb(extra_json: &str) -> Vec<u8> {
        let mut bin = Vec::new();
        for p in [[-0.5f32, -0.5, 0.0], [0.5, -0.5, 0.0], [0.5, 0.5, 0.0], [-0.5, 0.5, 0.0]] {
            for c in p {
                bin.extend(c.to_le_bytes());
            }
        }
        for i in [0u16, 1, 2, 0, 2, 3] {
            bin.extend(i.to_le_bytes());
        }
        let json = format!(
            concat!(
                r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"#,
                r#""nodes":[{{"mesh":0,"translation":[1,0,0],"scale":[2,2,2]}}],"#,
                r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],"#,
                r#""materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[0,1,0,1]}}}}],"#,
                r#""buffers":[{{"byteLength":{}}}],"#,
                r#""bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":12}}],"#,
                r#""accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3"}},"#,
                r#"{{"bufferView":1,"componentType":5123,"count":6,"type":"SCALAR"}}]{}}}"#
            ),
            bin.len(),
            extra_json
        );
        let mut j = json.into_bytes();
        while j.len() % 4 != 0 {
            j.push(b' ');
        }
        let total = 12 + 8 + j.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        out.extend((j.len() as u32).to_le_bytes());
        out.extend(CHUNK_JSON.to_le_bytes());
        out.extend(&j);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(CHUNK_BIN.to_le_bytes());
        out.extend(&bin);
        out
    }

    #[test]
    fn a_glb_quad() {
        let f = read(&quad_glb("")).unwrap();
        assert_eq!(f.primitives.len(), 1);
        let p = &f.primitives[0];
        assert_eq!(p.pos, [[-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.5, 0.5, 0.0], [-0.5, 0.5, 0.0]]);
        assert_eq!(p.indices.as_deref(), Some(&[0, 1, 2, 0, 2, 3][..]));
        assert_eq!(p.base_color, [0.0, 1.0, 0.0, 1.0]);
        assert!(p.normals.is_none() && p.uv.is_none() && p.image.is_none());
        assert_eq!(p.world.transform_point3(Vec3::new(0.5, 0.5, 0.0)), Vec3::new(2.0, 1.0, 0.0));
    }

    /// The same quad as a `.gltf` with a base64 buffer, a rotation, a sparse change to
    /// one position, byte texture coordinates and a PNG texture.
    #[test]
    fn an_embedded_gltf_with_sparse_data_and_a_texture() {
        let mut bin = Vec::new();
        for p in [[0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            p.iter().for_each(|c| bin.extend(c.to_le_bytes()));
        }
        bin.extend([0u8, 0, 255, 0, 0, 255, 0, 0]); // uv: (0,0) (1,0) (0,1) as normalized bytes, then 2 bytes of padding
        bin.extend([2u8, 0, 0, 0]); // sparse index (u8), padded
        [9f32, 9.0, 9.0].iter().for_each(|c| bin.extend(c.to_le_bytes())); // sparse value
        let mut png = Vec::new();
        {
            let mut e = png::Encoder::new(&mut png, 2, 1);
            e.set_color(png::ColorType::Rgb);
            e.write_header().unwrap().write_image_data(&[10, 20, 30, 40, 50, 60]).unwrap();
        }
        let b64 = |d: &[u8]| -> String {
            const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            d.chunks(3)
                .flat_map(|c| {
                    let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
                    (0..4).map(move |k| if k <= c.len() { A[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' })
                })
                .collect()
        };
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"nodes":[{{"mesh":0,"rotation":[0,0,0.7071068,0.7071068]}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"material":0}}]}}],
            "materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],
            "textures":[{{"source":0}}],"images":[{{"uri":"data:image/png;base64,{}"}}],
            "buffers":[{{"byteLength":{},"uri":"data:application/octet-stream;base64,{}"}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}},
                           {{"buffer":0,"byteOffset":44,"byteLength":1}},{{"buffer":0,"byteOffset":48,"byteLength":12}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                           "sparse":{{"count":1,"indices":{{"bufferView":2,"componentType":5121}},"values":{{"bufferView":3}}}}}},
                         {{"bufferView":1,"componentType":5121,"normalized":true,"count":3,"type":"VEC2"}}]}}"#,
            b64(&png),
            bin.len(),
            b64(&bin)
        );
        let f = read(json.as_bytes()).unwrap();
        let p = &f.primitives[0];
        assert_eq!(p.pos, [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [9.0, 9.0, 9.0]]);
        assert_eq!(p.uv.as_deref(), Some(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]][..]));
        assert!(p.indices.is_none());
        assert_eq!(p.image, Some(0));
        assert!(p.world.transform_point3(Vec3::X).abs_diff_eq(Vec3::Y, 1e-5));
        assert_eq!((f.images[0].width, f.images[0].height), (2, 1));
        assert_eq!(f.images[0].rgba, [10, 20, 30, 255, 40, 50, 60, 255]);
    }

    #[test]
    fn base64_decoding() {
        assert_eq!(base64(b"").unwrap(), b"");
        assert_eq!(base64(b"TWFu").unwrap(), b"Man");
        assert_eq!(base64(b"TWE=").unwrap(), b"Ma");
        assert_eq!(base64(b"TQ==").unwrap(), b"M");
        assert_eq!(base64(b"TQ").unwrap(), b"M");
        assert!(base64(b"T").is_none());
        assert!(base64(b"TW*u").is_none());
    }

    /// Bad files give an error; none panics.
    #[test]
    fn malformed_files_are_refused() {
        let bad = |extra: &str| read(&quad_glb(extra)).err().unwrap_or_default();
        // an accessor past its view, a stride that overlaps, a huge count, indices that
        // name nothing, an unknown component type, glTF 1
        for (from, to) in [
            (r#""count":4"#, r#""count":5"#),
            (r#""byteLength":48}"#, r#""byteLength":48,"byteStride":4}"#),
            (r#""count":6"#, r#""count":99999999999"#),
            (r#""indices":1"#, r#""indices":7"#),
            (r#""mesh":0"#, r#""mesh":3"#),
            (r#""nodes":[0]"#, r#""nodes":[5]"#),
            (r#""componentType":5126"#, r#""componentType":5000"#),
            (r#""version":"2.0""#, r#""version":"1.0""#),
        ] {
            let mut glb = quad_glb("");
            let json_end = 20 + u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
            let json = String::from_utf8(glb[20..json_end].to_vec()).unwrap().replacen(from, to, 1);
            assert_ne!(json.trim_end(), String::from_utf8_lossy(&glb[20..json_end]).trim_end(), "{from}");
            let mut j = json.trim_end().as_bytes().to_vec();
            while j.len() % 4 != 0 {
                j.push(b' ');
            }
            let bin = glb.split_off(json_end);
            let total = 20 + j.len() + bin.len();
            let mut out = b"glTF".to_vec();
            out.extend(2u32.to_le_bytes());
            out.extend((total as u32).to_le_bytes());
            out.extend((j.len() as u32).to_le_bytes());
            out.extend(CHUNK_JSON.to_le_bytes());
            out.extend(&j);
            out.extend(bin);
            assert!(read(&out).is_err(), "{to} was taken");
        }
        assert!(bad(r#","images":[{"uri":"texture.png"}]"#).contains("another file"));
        assert!(bad(r#","images":[{"uri":"data:image/png;base64,AAAA"}]"#).contains("neither PNG nor JPEG"));
        assert!(read(b"glTF\x02\x00\x00\x00\xff\xff\x00\x00").is_err());
        assert!(read(b"not a model").is_err());
        assert!(read(b"[]").is_err());
    }

    /// Every one-byte change to a `.glb`, and every cut, is read or refused, never a panic.
    #[test]
    fn changed_bytes_never_panic() {
        let glb = quad_glb("");
        for i in 0..glb.len() {
            for x in [0x00, 0x01, 0x7f, 0x80, 0xff, b'9', b'"', b'-'] {
                let mut g = glb.clone();
                g[i] = x;
                let _ = read(&g);
            }
            let _ = read(&glb[..i]);
        }
    }

    /// A cycle in the node hierarchy of a malformed file does not hang the loader.
    #[test]
    fn cyclic_node_hierarchy_terminates() {
        let doc: Value = serde_json::from_str(r#"{"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"children":[1]},{"children":[0,1]}]}"#).unwrap();
        assert_eq!(scene_nodes(&doc).unwrap().len(), 2);
    }

    /// Many primitives over one accessor without data: a small file, a lot of memory.
    #[test]
    fn a_small_file_cannot_ask_for_endless_memory() {
        let model = |n: usize, count: usize| {
            let prims = vec![r#"{"attributes":{"POSITION":0}}"#; n].join(",");
            format!(r#"{{"asset":{{"version":"2.0"}},"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{prims}]}}],"accessors":[{{"componentType":5126,"count":{count},"type":"VEC3"}}]}}"#)
        };
        assert_eq!(read(model(3, 300).as_bytes()).unwrap().primitives.len(), 3);
        let mut elements = MAX_TOTAL_ELEMENTS - 500;
        let doc: Value = serde_json::from_str(&model(1, 300)).unwrap();
        let prim = &doc["meshes"][0]["primitives"][0];
        assert!(primitive(&doc, &[], prim, Mat4::IDENTITY, &mut elements).is_ok());
        assert!(primitive(&doc, &[], prim, Mat4::IDENTITY, &mut elements).is_err());
        // the textures share one limit as well
        let mut png = Vec::new();
        let mut e = png::Encoder::new(&mut png, 4, 4);
        e.set_color(png::ColorType::Grayscale);
        e.write_header().unwrap().write_image_data(&[7; 16]).unwrap();
        assert!(png_rgba(&png, 16).is_ok());
        assert!(png_rgba(&png, 15).is_err());
    }

    /// A texture whose width times height overflows 32 bits (or is merely huge)
    /// is refused before it is allocated.
    #[test]
    fn oversized_textures_are_refused() {
        assert!(too_large(65_536, 65_536, MAX_IMAGE_PIXELS).is_err());
        assert!(too_large(1 << 20, 1 << 9, MAX_IMAGE_PIXELS).is_err());
        assert!(too_large(16_384, 16_384, MAX_IMAGE_PIXELS).is_ok());
        let mut png = Vec::new();
        {
            let mut e = png::Encoder::new(&mut png, 1, 1);
            e.set_color(png::ColorType::Grayscale);
            e.write_header().unwrap().write_image_data(&[7]).unwrap();
        }
        // the same file claiming 65536 x 65536 pixels
        png[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
        assert!(png_rgba(&png, MAX_IMAGE_PIXELS).is_err());
        assert_eq!(to_rgba(&[1, 2], 2), [1, 1, 1, 2]);
        assert_eq!(to_rgba(&[5], 1), [5, 5, 5, 255]);
    }
}
