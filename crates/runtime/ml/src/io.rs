//! Tensor files shared with the Python world:
//!
//! - safetensors (`.safetensors`): named tensors, the weight format of PyTorch
//!   and Hugging Face. Read: F32, F64, F16, BF16, I64, I32, I16, I8, U8, BOOL;
//!   written as F32.
//! - NumPy `.npy`: one array (`np.save` / `np.load`), C order. Read: float
//!   (2, 4, 8 bytes), signed and unsigned integers, bool, either byte order;
//!   written as little-endian `<f4`.
//! - CSV: a table of numbers, with or without a header row.

use std::path::Path;

use crate::tensor::{Tensor, checked_numel};
use crate::{MlError, Result, bail};

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| MlError(format!("cannot read {}: {e}", path.display())))
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).map_err(|e| MlError(format!("cannot write {}: {e}", path.display())))
}

/// IEEE half precision to f32.
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let frac = (h & 0x3ff) as u32;
    let bits = match exp {
        0 if frac == 0 => sign,
        0 => {
            // subnormal: normalize
            let mut e = 127 - 15 + 1;
            let mut f = frac;
            while f & 0x400 == 0 {
                f <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((f & 0x3ff) << 13)
        }
        0x1f => sign | 0x7f80_0000 | (frac << 13),
        _ => sign | ((exp + 127 - 15) << 23) | (frac << 13),
    };
    f32::from_bits(bits)
}

/// Turns the little-endian bytes of one element into an f32.
type Decode = fn(&[u8]) -> f32;

/// Element decoder for a dtype: (bytes per element, decoder).
fn decoder(dtype: &str) -> Option<(usize, Decode)> {
    Some(match dtype {
        "F32" => (4, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        "F64" => (8, |b| f64::from_le_bytes(b[..8].try_into().unwrap()) as f32),
        "F16" => (2, |b| f16_to_f32(u16::from_le_bytes([b[0], b[1]]))),
        "BF16" => (2, |b| f32::from_bits((u16::from_le_bytes([b[0], b[1]]) as u32) << 16)),
        "I64" => (8, |b| i64::from_le_bytes(b[..8].try_into().unwrap()) as f32),
        "I32" => (4, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32),
        "I16" => (2, |b| i16::from_le_bytes([b[0], b[1]]) as f32),
        "I8" => (1, |b| b[0] as i8 as f32),
        "U8" | "BOOL" => (1, |b| b[0] as f32),
        _ => return None,
    })
}

// ------------------------------------------------------------- safetensors

/// Writes named tensors as F32 safetensors (names in the given order).
pub fn save_safetensors(path: &Path, tensors: &[(String, &Tensor)]) -> Result<()> {
    let mut header = serde_json::Map::new();
    let mut at = 0usize;
    for (name, t) in tensors {
        let len = t.numel() * 4;
        header.insert(
            name.clone(),
            serde_json::json!({ "dtype": "F32", "shape": t.shape(), "data_offsets": [at, at + len] }),
        );
        at += len;
    }
    let mut h = serde_json::Value::Object(header).to_string().into_bytes();
    // the data starts 8-byte aligned, as the format recommends
    while !(8 + h.len()).is_multiple_of(8) {
        h.push(b' ');
    }
    let mut out = Vec::with_capacity(8 + h.len() + at);
    out.extend_from_slice(&(h.len() as u64).to_le_bytes());
    out.extend_from_slice(&h);
    for (_, t) in tensors {
        for v in t.data() {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    write(path, &out)
}

/// Reads every tensor of a safetensors file, in the order of their data.
pub fn load_safetensors(path: &Path) -> Result<Vec<(String, Tensor)>> {
    parse_safetensors(&read(path)?).map_err(|e| MlError(format!("{}: {e}", path.display())))
}

pub fn parse_safetensors(bytes: &[u8]) -> Result<Vec<(String, Tensor)>> {
    if bytes.len() < 8 {
        bail!("not a safetensors file (too short)");
    }
    let hlen = u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize;
    if hlen > bytes.len() - 8 {
        bail!("not a safetensors file (header length {hlen} is past the end)");
    }
    let header: serde_json::Value =
        serde_json::from_slice(&bytes[8..8 + hlen]).map_err(|e| MlError(format!("bad safetensors header: {e}")))?;
    let data = &bytes[8 + hlen..];
    let obj = header.as_object().ok_or_else(|| MlError("bad safetensors header: not an object".into()))?;
    let mut out = Vec::new();
    for (name, info) in obj {
        if name == "__metadata__" {
            continue;
        }
        let dtype = info["dtype"].as_str().unwrap_or("");
        let (size, dec) = decoder(dtype).ok_or_else(|| MlError(format!("tensor \"{name}\" has unsupported dtype {dtype}")))?;
        let shape: Vec<usize> = info["shape"]
            .as_array()
            .ok_or_else(|| MlError(format!("tensor \"{name}\" has no shape")))?
            .iter()
            .map(|d| d.as_u64().map(|d| d as usize))
            .collect::<Option<_>>()
            .ok_or_else(|| MlError(format!("tensor \"{name}\" has a bad shape")))?;
        let off = info["data_offsets"].as_array().ok_or_else(|| MlError(format!("tensor \"{name}\" has no data_offsets")))?;
        let (s, e) = match (off.first().and_then(|v| v.as_u64()), off.get(1).and_then(|v| v.as_u64())) {
            (Some(s), Some(e)) => (s as usize, e as usize),
            _ => bail!("tensor \"{name}\" has bad data_offsets"),
        };
        if s > e || e > data.len() || checked_numel(&shape).and_then(|n| n.checked_mul(size)) != Some(e - s) {
            bail!("tensor \"{name}\": data_offsets do not match its shape and dtype");
        }
        let vals: Vec<f32> = data[s..e].chunks_exact(size).map(dec).collect();
        out.push((s, name.clone(), Tensor::new(&shape, vals)?));
    }
    out.sort_by_key(|(s, n, _)| (*s, n.clone()));
    Ok(out.into_iter().map(|(_, n, t)| (n, t)).collect())
}

// ------------------------------------------------------------------- .npy

/// Writes one tensor as a NumPy `.npy` file (`<f4`, C order).
pub fn save_npy(path: &Path, t: &Tensor) -> Result<()> {
    write(path, &npy_bytes(t))
}

pub fn npy_bytes(t: &Tensor) -> Vec<u8> {
    let shape = match t.shape() {
        [] => "()".to_string(),
        [d] => format!("({d},)"),
        s => format!("({})", s.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(", ")),
    };
    let mut h = format!("{{'descr': '<f4', 'fortran_order': False, 'shape': {shape}, }}");
    // magic (6) + version (2) + length (2) + header, padded to 64 bytes, ending in \n
    while (10 + h.len() + 1) % 64 != 0 {
        h.push(' ');
    }
    h.push('\n');
    let mut out = Vec::with_capacity(10 + h.len() + t.numel() * 4);
    out.extend_from_slice(b"\x93NUMPY\x01\x00");
    out.extend_from_slice(&(h.len() as u16).to_le_bytes());
    out.extend_from_slice(h.as_bytes());
    for v in t.data() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

pub fn load_npy(path: &Path) -> Result<Tensor> {
    parse_npy(&read(path)?).map_err(|e| MlError(format!("{}: {e}", path.display())))
}

pub fn parse_npy(b: &[u8]) -> Result<Tensor> {
    if b.len() < 10 || &b[..6] != b"\x93NUMPY" {
        bail!("not a .npy file");
    }
    let (hlen, start) = match b[6] {
        1 => (u16::from_le_bytes([b[8], b[9]]) as usize, 10),
        2 | 3 if b.len() >= 12 => (u32::from_le_bytes([b[8], b[9], b[10], b[11]]) as usize, 12),
        v => bail!(".npy version {v} is not supported"),
    };
    if start + hlen > b.len() {
        bail!(".npy header is past the end of the file");
    }
    let h = String::from_utf8_lossy(&b[start..start + hlen]);
    let field = |key: &str| -> Option<String> {
        let at = h.find(&format!("'{key}'"))? + key.len() + 2;
        let rest = h[at..].trim_start().strip_prefix(':')?.trim_start();
        Some(rest.to_string())
    };
    let descr = field("descr").and_then(|r| r.strip_prefix('\'').and_then(|r| r.split('\'').next()).map(str::to_string));
    let descr = descr.ok_or_else(|| MlError(".npy header has no descr".into()))?;
    if field("fortran_order").is_some_and(|r| r.starts_with("True")) {
        bail!(".npy files in Fortran order are not supported; save with np.ascontiguousarray");
    }
    let shape_txt = field("shape").ok_or_else(|| MlError(".npy header has no shape".into()))?;
    let inner = shape_txt.trim_start_matches('(').split(')').next().unwrap_or("");
    let shape: Vec<usize> = inner
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('L').parse::<usize>().map_err(|_| MlError(format!("bad .npy shape {shape_txt}"))))
        .collect::<Result<_>>()?;
    let (Some(order), Some(kind), Some(size)) = (descr.get(..1), descr.get(1..2), descr.get(2..)) else {
        bail!(".npy dtype {descr} is not supported")
    };
    let big = order == ">";
    let size: usize = size.parse().map_err(|_| MlError(format!(".npy dtype {descr} is not supported")))?;
    let dec: fn(&[u8]) -> f32 = match (kind, size) {
        ("f", 4) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        ("f", 8) => |b| f64::from_le_bytes(b[..8].try_into().unwrap()) as f32,
        ("f", 2) => |b| f16_to_f32(u16::from_le_bytes([b[0], b[1]])),
        ("i", 1) => |b| b[0] as i8 as f32,
        ("i", 2) => |b| i16::from_le_bytes([b[0], b[1]]) as f32,
        ("i", 4) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
        ("i", 8) => |b| i64::from_le_bytes(b[..8].try_into().unwrap()) as f32,
        ("u", 1) | ("b", 1) => |b| b[0] as f32,
        ("u", 2) => |b| u16::from_le_bytes([b[0], b[1]]) as f32,
        ("u", 4) => |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
        ("u", 8) => |b| u64::from_le_bytes(b[..8].try_into().unwrap()) as f32,
        _ => bail!(".npy dtype {descr} is not supported"),
    };
    let data = &b[start + hlen..];
    let Some(bytes) = checked_numel(&shape).and_then(|n| n.checked_mul(size)) else { bail!(".npy shape {shape_txt} is too large") };
    if data.len() < bytes {
        bail!(".npy data is shorter than its shape needs");
    }
    let vals = data[..bytes]
        .chunks_exact(size)
        .map(|c| {
            if big && size > 1 {
                let mut r = c.to_vec();
                r.reverse();
                dec(&r)
            } else {
                dec(c)
            }
        })
        .collect();
    Tensor::new(&shape, vals)
}

// -------------------------------------------------------------------- CSV

/// Reads a CSV table of numbers as [rows, columns]. With `header`, the first row
/// is names (returned). Empty cells are NaN; quoted cells are allowed.
pub fn load_csv(path: &Path, header: bool, delimiter: u8) -> Result<(Tensor, Vec<String>)> {
    let text = String::from_utf8_lossy(&read(path)?).into_owned();
    parse_csv(&text, header, delimiter).map_err(|e| MlError(format!("{}: {e}", path.display())))
}

fn split_csv_line(line: &str, delim: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == delim && !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

pub fn parse_csv(text: &str, header: bool, delimiter: u8) -> Result<(Tensor, Vec<String>)> {
    let delim = delimiter as char;
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty());
    let names = if header { lines.next().map(|l| split_csv_line(l, delim)).unwrap_or_default() } else { Vec::new() };
    let mut data = Vec::new();
    let mut width = if header { Some(names.len()) } else { None };
    let mut rows = 0;
    for (r, line) in lines.enumerate() {
        let cells = split_csv_line(line, delim);
        if *width.get_or_insert(cells.len()) != cells.len() {
            bail!("row {} has {} cells, expected {}", r + 1 + usize::from(header), cells.len(), width.unwrap_or(0));
        }
        for (c, cell) in cells.iter().enumerate() {
            let s = cell.trim();
            if s.is_empty() {
                data.push(f32::NAN);
                continue;
            }
            match s.parse::<f32>() {
                Ok(v) => data.push(v),
                Err(_) => bail!("row {}, column {}: \"{s}\" is not a number", r + 1 + usize::from(header), c + 1),
            }
        }
        rows += 1;
    }
    let t = Tensor::new(&[rows, width.unwrap_or(0)], data)?;
    Ok((t, names.into_iter().map(|n| n.trim().to_string()).collect()))
}

/// Writes a 1- or 2-axis tensor as CSV (a vector is one column).
pub fn save_csv(path: &Path, t: &Tensor, header: &[String]) -> Result<()> {
    let (rows, cols) = match t.shape() {
        [n] => (*n, 1),
        [r, c] => (*r, *c),
        _ => bail!("CSV needs a tensor with 1 or 2 axes"),
    };
    let mut s = String::new();
    if !header.is_empty() {
        s.push_str(&header.join(","));
        s.push('\n');
    }
    for r in 0..rows {
        let row: Vec<String> = t.data()[r * cols..(r + 1) * cols].iter().map(|v| v.to_string()).collect();
        s.push_str(&row.join(","));
        s.push('\n');
    }
    write(path, s.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("qbml-io-{}-{name}", std::process::id()))
    }

    #[test]
    fn safetensors_round_trip_keeps_names_and_order() {
        let a = Tensor::parse("[[1, 2, 3], [4, 5, 6]]").unwrap();
        let b = Tensor::from_vec(vec![0.5, -1.0]);
        let p = tmp("w.safetensors");
        save_safetensors(&p, &[("0.weight".into(), &a), ("0.bias".into(), &b)]).unwrap();
        let back = load_safetensors(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(back, vec![("0.weight".to_string(), a), ("0.bias".to_string(), b)]);
    }

    /// Sizes whose product wraps to 0 must not give a tensor with that shape and no values.
    #[test]
    fn shapes_that_overflow_are_errors() {
        let header = br#"{"w":{"dtype":"F32","shape":[8589934592,2147483648],"data_offsets":[0,0]}}"#;
        let mut st = (header.len() as u64).to_le_bytes().to_vec();
        st.extend_from_slice(header);
        assert!(parse_safetensors(&st).is_err());
        let mut npy = b"\x93NUMPY\x01\x00".to_vec();
        let h = b"{'descr': '<f4', 'fortran_order': False, 'shape': (8589934592, 2147483648), }\n";
        npy.extend_from_slice(&(h.len() as u16).to_le_bytes());
        npy.extend_from_slice(h);
        assert!(parse_npy(&npy).is_err());
    }

    #[test]
    fn short_npy_dtypes_are_errors_not_panics() {
        for descr in ["", "<", "<é4", "é4"] {
            let h = format!("{{'descr': '{descr}', 'fortran_order': False, 'shape': (1,), }}\n");
            let mut npy = b"\x93NUMPY\x01\x00".to_vec();
            npy.extend_from_slice(&(h.len() as u16).to_le_bytes());
            npy.extend_from_slice(h.as_bytes());
            npy.extend_from_slice(&[0; 8]);
            assert!(parse_npy(&npy).is_err(), "{descr:?}");
        }
    }

    #[test]
    fn safetensors_reads_half_precision() {
        // 1.0 and -2.0 as F16, 1.5 as BF16
        let header = r#"{"h":{"dtype":"F16","shape":[2],"data_offsets":[0,4]},"b":{"dtype":"BF16","shape":[1],"data_offsets":[4,6]}}"#;
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(&0x3C00u16.to_le_bytes());
        bytes.extend_from_slice(&0xC000u16.to_le_bytes());
        bytes.extend_from_slice(&0x3FC0u16.to_le_bytes());
        let t = parse_safetensors(&bytes).unwrap();
        assert_eq!(t[0].1.data(), &[1.0, -2.0]);
        assert_eq!(t[1].1.data(), &[1.5]);
        assert!(parse_safetensors(&bytes[..10]).is_err());
    }

    #[test]
    fn npy_round_trip_and_other_dtypes() {
        let a = Tensor::parse("[[1, 2], [3, 4], [5, 6]]").unwrap();
        assert_eq!(parse_npy(&npy_bytes(&a)).unwrap(), a);
        let b = npy_bytes(&a);
        assert_eq!((10 + u16::from_le_bytes([b[8], b[9]]) as usize) % 64, 0, "the data must start 64-byte aligned");
        // int64 big-endian, as numpy writes '>i8'
        let h = "{'descr': '>i8', 'fortran_order': False, 'shape': (2,), }";
        let mut b = b"\x93NUMPY\x01\x00".to_vec();
        b.extend_from_slice(&(h.len() as u16).to_le_bytes());
        b.extend_from_slice(h.as_bytes());
        b.extend_from_slice(&7i64.to_be_bytes());
        b.extend_from_slice(&(-3i64).to_be_bytes());
        assert_eq!(parse_npy(&b).unwrap().data(), &[7.0, -3.0]);
        assert_eq!(parse_npy(&npy_bytes(&Tensor::scalar(2.0))).unwrap().shape(), &[] as &[usize]);
    }

    #[test]
    fn csv_with_header_quotes_and_blanks() {
        let (t, names) = parse_csv("x,\"y\"\n1,2\n3,\n\"5\",6\n", true, b',').unwrap();
        assert_eq!(names, vec!["x", "y"]);
        assert_eq!(t.shape(), &[3, 2]);
        assert!(t.data()[3].is_nan());
        assert!(parse_csv("1,2\n3\n", false, b',').is_err());
        assert!(parse_csv("a,b\n1,x\n", true, b',').unwrap_err().0.contains("row 2, column 2"));
    }

    #[test]
    fn f16_special_values() {
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert_eq!(f16_to_f32(0x7C00), f32::INFINITY);
        assert!(f16_to_f32(0x7E00).is_nan());
        assert_eq!(f16_to_f32(0x0001), 5.960_464_5e-8);
    }
}
