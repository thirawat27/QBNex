//! The aligned text table of a frame, the way pandas prints one.

use super::{Col, Frame};

/// Number column as text: the same count of decimals for every value (at most 6, as few as
/// show every value), whole numbers without decimals, `NaN` for a missing value.
fn num_strings(v: &[f64]) -> Vec<String> {
    let finite: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    let any_missing = v.iter().any(|x| x.is_nan());
    let odd = finite.iter().any(|x| *x != 0.0 && (x.abs() < 1e-5 || x.abs() >= 1e16));
    let whole = finite.iter().all(|x| x.fract() == 0.0);
    let decimals = if odd || whole {
        0
    } else {
        finite
            .iter()
            .map(|x| {
                let s = format!("{x:.6}");
                let t = s.trim_end_matches('0');
                t.len() - t.find('.').map_or(t.len(), |p| p + 1)
            })
            .max()
            .unwrap_or(0)
    };
    v.iter()
        .map(|&x| {
            if x.is_nan() {
                "NaN".to_string()
            } else if x.is_infinite() {
                if x > 0.0 { "inf".into() } else { "-inf".into() }
            } else if odd {
                // 1.000000e-9 -> 1.000000e-09
                let s = format!("{x:.6e}");
                match s.split_once('e') {
                    Some((m, e)) => {
                        let (sign, d) = e.strip_prefix('-').map_or(("+", e), |d| ("-", d));
                        format!("{m}e{sign}{d:0>2}")
                    }
                    None => s,
                }
            } else if whole {
                if any_missing { format!("{x:.1}") } else { format!("{x:.0}") }
            } else {
                format!("{x:.decimals$}")
            }
        })
        .collect()
}

fn cells(c: &Col) -> Vec<String> {
    match c {
        Col::Num(v) => num_strings(v),
        Col::Text(v) => v.iter().map(|s| s.clone().unwrap_or_else(|| "NaN".to_string())).collect(),
    }
}

fn width(s: &str) -> usize {
    s.chars().count()
}

impl Frame {
    /// The table as text. More than `max_rows` rows (when `max_rows` > 0) show the first and last
    /// half with a `...` row between, and a line with the size below.
    pub fn to_table(&self, max_rows: usize) -> String {
        if self.nrows == 0 || self.cols.is_empty() {
            let cols: Vec<String> = self.names.clone();
            return format!("Empty DataFrame\nColumns: [{}]\nIndex: []", cols.join(", "));
        }
        let cut = max_rows > 0 && self.nrows > max_rows;
        let rows: Vec<usize> = if cut {
            let head = max_rows.div_ceil(2);
            let tail = max_rows / 2;
            (0..head).chain(self.nrows - tail..self.nrows).collect()
        } else {
            (0..self.nrows).collect()
        };
        let head = if cut { max_rows.div_ceil(2) } else { rows.len() };
        let mut labels: Vec<String> = rows.iter().map(|&r| self.label(r)).collect();
        let mut table: Vec<Vec<String>> = Vec::new();
        for c in &self.cols {
            // formatted from the shown rows only, so a hidden outlier cannot change the decimals
            table.push(cells(&c.take(&rows)));
        }
        if cut {
            labels.insert(head, "..".to_string());
            for col in &mut table {
                col.insert(head, "...".to_string());
            }
        }
        let wl = labels.iter().map(|s| width(s)).max().unwrap_or(0);
        // pandas gives every value a leading space and joins columns with one space; a number
        // column's header gets that leading space too, a text column's does not
        let widths: Vec<usize> = self
            .names
            .iter()
            .zip(&table)
            .zip(&self.cols)
            .map(|((n, c), col)| {
                let cell = c.iter().map(|s| width(s)).max().unwrap_or(0);
                match col {
                    Col::Num(_) => 2 + cell.max(width(n)),
                    Col::Text(_) => (cell + 2).max(width(n) + 1),
                }
            })
            .collect();
        let pad_left = |s: &str, w: usize| format!("{}{s}", " ".repeat(w.saturating_sub(width(s))));
        let mut out = String::new();
        out.push_str(&" ".repeat(wl));
        for (n, w) in self.names.iter().zip(&widths) {
            out.push_str(&pad_left(n, *w));
        }
        for (i, label) in labels.iter().enumerate() {
            out.push('\n');
            out.push_str(label);
            out.push_str(&" ".repeat(wl - width(label)));
            for (col, w) in table.iter().zip(&widths) {
                out.push_str(&pad_left(&col[i], *w));
            }
        }
        if cut {
            out.push_str(&format!("\n\n[{} rows x {} columns]", self.nrows, self.cols.len()));
        }
        out
    }
}
