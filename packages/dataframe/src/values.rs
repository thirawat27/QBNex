//! Numbers as text, the form in which they move between a frame and a tensor.
//!
//! The dataframe and tensor libraries are separate packages with separate handle stores,
//! so a tensor handle means nothing here. Instead the BASIC module `dfai` asks one library
//! for the numbers as text and gives that text to the other. The `ai` package reads and
//! writes the same form (`qb_ml_values_text` / `qb_ml_from_values_text`).
//!
//! The form: the first line is the shape (sizes split by commas, `3, 2`; empty for a
//! single value), then the values in row-major order, one row of the last axis per line,
//! split by commas. A missing value is `NaN`.
//!
//! ```text
//! 3, 2
//! 1, 2.5
//! 3, NaN
//! 5, 6
//! ```

use crate::{DfError, Result, bail};

/// The text of `data` with `shape` (`data.len()` must be the product of `shape`).
pub fn write(shape: &[usize], data: &[f64]) -> String {
    let mut out = shape.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
    out.push('\n');
    let row = shape.last().copied().unwrap_or(1).max(1);
    for chunk in data.chunks(row) {
        let line: Vec<String> = chunk.iter().map(|v| num(*v)).collect();
        out.push_str(&line.join(", "));
        out.push('\n');
    }
    out
}

/// A value written so that reading it back gives the same `f64`.
fn num(v: f64) -> String {
    if v.is_nan() {
        "NaN".into()
    } else {
        // `{}` writes the shortest text that reads back as the same number
        format!("{v}")
    }
}

/// The shape and the values of the text.
pub fn read(text: &str) -> Result<(Vec<usize>, Vec<f64>)> {
    let text = text.trim_start_matches('\u{feff}');
    let (head, rest) = text.split_once('\n').unwrap_or((text, ""));
    let head = head.trim().trim_start_matches(['(', '[']).trim_end_matches([')', ']']);
    let shape: Vec<usize> = head
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<usize>().map_err(|_| DfError(format!("'{s}' is not a size in the shape line '{head}'"))))
        .collect::<Result<_>>()?;
    let data: Vec<f64> = rest
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f64>().map_err(|_| DfError(format!("'{s}' is not a number"))))
        .collect::<Result<_>>()?;
    let want = shape.iter().try_fold(1usize, |a, &d| a.checked_mul(d));
    match want {
        Some(n) if n == data.len() => Ok((shape, data)),
        Some(n) => bail!("the shape ({head}) needs {n} values, the text has {}", data.len()),
        None => bail!("the shape ({head}) is too large"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let data = [1.0, 2.5, f64::NAN, -0.1, 1e300, f64::INFINITY];
        let s = write(&[3, 2], &data);
        assert_eq!(s.lines().next(), Some("3, 2"));
        let (shape, back) = read(&s).unwrap();
        assert_eq!(shape, [3, 2]);
        for (a, b) in data.iter().zip(&back) {
            assert!(a == b || (a.is_nan() && b.is_nan()));
        }
    }

    #[test]
    fn scalars_empty_and_mistakes() {
        assert_eq!(read(&write(&[], &[4.0])).unwrap(), (vec![], vec![4.0]));
        assert_eq!(read("0, 3\n").unwrap(), (vec![0, 3], vec![]));
        assert_eq!(read("(2)\r\n1\r\n2\r\n").unwrap(), (vec![2], vec![1.0, 2.0]));
        assert!(read("2, 2\n1, 2, 3\n").is_err());
        assert!(read("2\n1, x\n").is_err());
        assert!(read("a\n1\n").is_err());
    }
}
