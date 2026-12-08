//! Data frames: tables of named columns, like a pandas `DataFrame`.
//!
//! A column holds numbers (`f64`, NaN means missing) or text (`Option<String>`,
//! `None` means missing). Every operation returns a new frame; nothing changes
//! in place except the cell setters. A frame also carries row labels (0, 1, 2,
//! ... until a filter or sort keeps the old ones, as pandas keeps its index).
//!
//! The pieces: [`csv`] reads and writes CSV text, [`expr`] is the small
//! expression language for filters and computed columns, [`show`] prints the
//! aligned table, [`group`] has groupby, merge and concat. Everything else
//! (select, sort, describe, fillna, number columns in and out as plain values) is here.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::{DfError, Result, bail};

mod csv;
mod expr;
mod group;
mod show;

pub use csv::delimiter;
pub use group::{Agg, AggFn, parse_aggs};

/// One column of a frame.
#[derive(Clone, Debug)]
pub enum Col {
    Num(Vec<f64>),
    Text(Vec<Option<String>>),
}

impl Col {
    pub fn len(&self) -> usize {
        match self {
            Col::Num(v) => v.len(),
            Col::Text(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// "number" or "text".
    pub fn kind(&self) -> &'static str {
        match self {
            Col::Num(_) => "number",
            Col::Text(_) => "text",
        }
    }

    pub fn is_missing(&self, i: usize) -> bool {
        match self {
            Col::Num(v) => v[i].is_nan(),
            Col::Text(v) => v[i].is_none(),
        }
    }

    /// The rows `idx`, in that order (a row can repeat).
    pub fn take(&self, idx: &[usize]) -> Col {
        match self {
            Col::Num(v) => Col::Num(idx.iter().map(|&i| v[i]).collect()),
            Col::Text(v) => Col::Text(idx.iter().map(|&i| v[i].clone()).collect()),
        }
    }

    /// Like [`take`](Col::take), with `None` giving a missing value.
    pub fn take_opt(&self, idx: &[Option<usize>]) -> Col {
        match self {
            Col::Num(v) => Col::Num(idx.iter().map(|i| i.map_or(f64::NAN, |i| v[i])).collect()),
            Col::Text(v) => Col::Text(idx.iter().map(|i| i.and_then(|i| v[i].clone())).collect()),
        }
    }

    /// The value of row `i` as text (numbers formatted like CSV); `None` when missing.
    pub fn text_at(&self, i: usize) -> Option<String> {
        match self {
            Col::Num(v) => (!v[i].is_nan()).then(|| fmt_num(v[i])),
            Col::Text(v) => v[i].clone(),
        }
    }

    /// Orders rows `a` and `b`; a missing value is always last, also when descending.
    fn cmp_rows(&self, a: usize, b: usize, descending: bool) -> Ordering {
        match (self.is_missing(a), self.is_missing(b)) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                let o = match self {
                    Col::Num(v) => v[a].partial_cmp(&v[b]).unwrap_or(Ordering::Equal),
                    Col::Text(v) => v[a].cmp(&v[b]),
                };
                if descending { o.reverse() } else { o }
            }
        }
    }
}

/// A table of named columns.
#[derive(Clone, Debug)]
pub struct Frame {
    names: Vec<String>,
    cols: Vec<Col>,
    nrows: usize,
    /// Row labels when they are not 0, 1, 2, ...
    labels: Option<Vec<String>>,
}

/// How [`Frame::fillna`] chooses the replacement.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    /// This value (a number for number columns, text for text columns).
    Value(String),
    Mean,
    Median,
    /// The most frequent value (the smallest when several tie).
    Mode,
}

/// What [`Frame::astype`] converts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    Text,
    /// To number, where text that is not a number becomes missing.
    Coerce,
}

/// A number as CSV and `Get` text show it: whole numbers without `.0`.
pub fn fmt_num(v: f64) -> String {
    if v.is_nan() {
        String::new()
    } else if v.is_infinite() {
        if v > 0.0 { "inf".into() } else { "-inf".into() }
    } else if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else if v.abs() >= 1e16 || (v != 0.0 && v.abs() < 1e-5) {
        format!("{v:e}")
    } else {
        format!("{v}")
    }
}

/// A number as written in data: `12`, `-3.5`, `1e5`, `.5`; not `inf` or `nan` words.
pub fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim();
    let first = t.chars().next()?;
    if !(first.is_ascii_digit() || matches!(first, '+' | '-' | '.')) {
        return None;
    }
    t.parse::<f64>().ok()
}

/// A list of names: `a, b, c`; a name with a comma or edge spaces is written between backticks.
pub fn split_list(spec: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    // cur[..keep] is text that stays: quoted text, and unquoted text up to its last non-space
    let mut keep = 0;
    let mut in_quote = false;
    let mut push = |cur: &mut String, keep: &mut usize| {
        cur.truncate(*keep);
        if !cur.is_empty() {
            out.push(std::mem::take(cur));
        }
        *keep = 0;
    };
    for c in spec.chars() {
        match c {
            '`' => in_quote = !in_quote,
            ',' if !in_quote => push(&mut cur, &mut keep),
            c if in_quote => {
                cur.push(c);
                keep = cur.len();
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    cur.push(c);
                }
            }
            c => {
                cur.push(c);
                keep = cur.len();
            }
        }
    }
    push(&mut cur, &mut keep);
    out
}

/// A name as `split_list` reads it back.
pub fn quote_name(n: &str) -> String {
    if n.contains(',') || n.starts_with(' ') || n.ends_with(' ') { format!("`{n}`") } else { n.to_string() }
}

/// `price`, `price desc`, `a asc, b desc` into (column, descending).
pub fn parse_sort(spec: &str, descending: bool) -> Vec<(String, bool)> {
    split_list(spec)
        .into_iter()
        .map(|t| {
            let low = t.to_ascii_lowercase();
            if low.ends_with(" desc") {
                (t[..t.len() - 5].trim().to_string(), true)
            } else if low.ends_with(" asc") {
                (t[..t.len() - 4].trim().to_string(), false)
            } else {
                (t, descending)
            }
        })
        .collect()
}

/// Percentile `q` (0..1) of sorted values, interpolating linearly between neighbours.
pub(crate) fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let pos = (sorted.len() - 1) as f64 * q;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

pub(crate) fn mean_of(v: &[f64]) -> f64 {
    if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 }
}

/// Standard deviation with n - 1 in the divisor (pandas' default).
pub(crate) fn std_of(v: &[f64]) -> f64 {
    if v.len() < 2 {
        return f64::NAN;
    }
    let m = mean_of(v);
    (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
}

fn present(v: &[f64]) -> Vec<f64> {
    v.iter().copied().filter(|x| !x.is_nan()).collect()
}

fn sorted_present(v: &[f64]) -> Vec<f64> {
    let mut p = present(v);
    p.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    p
}

fn num_key(v: f64) -> u64 {
    if v == 0.0 { 0.0f64.to_bits() } else { v.to_bits() }
}

impl Frame {
    /// A frame from columns; names must be different and columns of one length.
    pub fn new(names: Vec<String>, cols: Vec<Col>) -> Result<Frame> {
        if names.len() != cols.len() {
            bail!("{} names for {} columns", names.len(), cols.len());
        }
        let nrows = cols.first().map_or(0, Col::len);
        for (n, c) in names.iter().zip(&cols) {
            if c.len() != nrows {
                bail!("column '{n}' has {} rows, the others {nrows}", c.len());
            }
        }
        for (i, n) in names.iter().enumerate() {
            if names[..i].contains(n) {
                bail!("column name '{n}' appears twice");
            }
        }
        Ok(Frame { names, cols, nrows, labels: None })
    }

    pub fn nrows(&self) -> usize {
        self.nrows
    }

    pub fn ncols(&self) -> usize {
        self.cols.len()
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn columns(&self) -> &[Col] {
        &self.cols
    }

    pub fn index_of(&self, name: &str) -> Result<usize> {
        self.names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| DfError(format!("no column '{name}' (columns: {})", self.names.join(", "))))
    }

    pub fn col(&self, name: &str) -> Result<&Col> {
        Ok(&self.cols[self.index_of(name)?])
    }

    /// The label of row `i`.
    pub fn label(&self, i: usize) -> String {
        self.labels.as_ref().map_or_else(|| i.to_string(), |l| l[i].clone())
    }

    fn with_labels(mut self, labels: Option<Vec<String>>) -> Frame {
        self.labels = labels;
        self
    }

    fn indexes(&self, names: &[String]) -> Result<Vec<usize>> {
        names.iter().map(|n| self.index_of(n)).collect()
    }

    /// The rows `idx` in that order, keeping their labels.
    pub fn take_rows(&self, idx: &[usize]) -> Frame {
        let same = idx.iter().copied().eq(0..self.nrows);
        let labels = if same && self.labels.is_none() { None } else { Some(idx.iter().map(|&i| self.label(i)).collect()) };
        Frame { names: self.names.clone(), cols: self.cols.iter().map(|c| c.take(idx)).collect(), nrows: idx.len(), labels }
    }

    /// Row labels become a text column called `index` (or start again at 0 when `keep` is false).
    pub fn reset_index(&self, keep: bool) -> Result<Frame> {
        let mut f = self.clone();
        if keep {
            let labels: Vec<Option<String>> = (0..self.nrows).map(|i| Some(self.label(i))).collect();
            let mut names = vec!["index".to_string()];
            names.extend(self.names.iter().cloned());
            let mut cols = vec![Col::Text(labels)];
            cols.extend(self.cols.iter().cloned());
            f = Frame::new(names, cols)?;
        }
        f.labels = None;
        Ok(f)
    }

    // ------------------------------------------------------------ shape

    pub fn head(&self, n: i64) -> Frame {
        let end = if n >= 0 { (n as usize).min(self.nrows) } else { self.nrows.saturating_sub(n.unsigned_abs() as usize) };
        self.take_rows(&(0..end).collect::<Vec<_>>())
    }

    pub fn tail(&self, n: i64) -> Frame {
        let start = if n >= 0 { self.nrows.saturating_sub(n as usize) } else { (n.unsigned_abs() as usize).min(self.nrows) };
        self.take_rows(&(start..self.nrows).collect::<Vec<_>>())
    }

    pub fn select(&self, names: &[String]) -> Result<Frame> {
        let idx = self.indexes(names)?;
        let f = Frame::new(names.to_vec(), idx.iter().map(|&i| self.cols[i].clone()).collect())?;
        Ok(Frame { nrows: self.nrows, labels: self.labels.clone(), ..f })
    }

    pub fn drop_cols(&self, names: &[String]) -> Result<Frame> {
        self.indexes(names)?;
        let keep: Vec<String> = self.names.iter().filter(|n| !names.contains(n)).cloned().collect();
        self.select(&keep)
    }

    pub fn rename(&self, old: &str, new: &str) -> Result<Frame> {
        let i = self.index_of(old)?;
        if new.is_empty() {
            bail!("a column name cannot be empty");
        }
        if new != old && self.names.iter().any(|n| n == new) {
            bail!("cannot rename '{old}' to '{new}': a column with that name exists");
        }
        let mut f = self.clone();
        f.names[i] = new.to_string();
        Ok(f)
    }

    // ------------------------------------------------------------ rows

    /// The rows where `condition` holds, e.g. `age > 30 and city = 'Bangkok'`.
    pub fn filter(&self, condition: &str) -> Result<Frame> {
        let e = expr::parse(self, condition)?;
        let mask = e.mask(self)?;
        self.where_mask(&mask)
    }

    /// The rows where `mask` is true.
    pub fn where_mask(&self, mask: &[bool]) -> Result<Frame> {
        if mask.len() != self.nrows {
            bail!("the mask has {} values for {} rows", mask.len(), self.nrows);
        }
        let idx: Vec<usize> = (0..self.nrows).filter(|&i| mask[i]).collect();
        Ok(self.take_rows(&idx))
    }

    /// Sorted by the keys (column, descending); missing values last; ties keep their order.
    pub fn sort(&self, keys: &[(String, bool)]) -> Result<Frame> {
        if keys.is_empty() {
            bail!("sort needs at least one column");
        }
        let cols: Vec<(&Col, bool)> = keys.iter().map(|(n, d)| Ok((self.col(n)?, *d))).collect::<Result<_>>()?;
        let mut idx: Vec<usize> = (0..self.nrows).collect();
        idx.sort_by(|&a, &b| {
            for (c, d) in &cols {
                let o = c.cmp_rows(a, b, *d);
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
        Ok(self.take_rows(&idx))
    }

    /// The different values of a column in order of appearance (missing left out), as text.
    pub fn unique(&self, col: &str) -> Result<Vec<String>> {
        let c = self.col(col)?;
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for i in 0..self.nrows {
            if let Some(s) = c.text_at(i)
                && seen.insert(s.clone())
            {
                out.push(s);
            }
        }
        Ok(out)
    }

    /// How often each value of a column occurs, most frequent first (ties in order of appearance).
    pub fn value_counts(&self, col: &str) -> Result<Frame> {
        let c = self.col(col)?;
        let mut first: HashMap<(u64, Option<&str>), usize> = HashMap::new();
        let mut order: Vec<(usize, f64)> = Vec::new();
        for i in 0..self.nrows {
            if c.is_missing(i) {
                continue;
            }
            let key = match c {
                Col::Num(v) => (num_key(v[i]), None),
                Col::Text(v) => (0, v[i].as_deref()),
            };
            match first.get(&key) {
                Some(&k) => order[k].1 += 1.0,
                None => {
                    first.insert(key, order.len());
                    order.push((i, 1.0));
                }
            }
        }
        let mut perm: Vec<usize> = (0..order.len()).collect();
        perm.sort_by(|&a, &b| order[b].1.partial_cmp(&order[a].1).unwrap_or(Ordering::Equal));
        let rows: Vec<usize> = perm.iter().map(|&k| order[k].0).collect();
        let counts: Vec<f64> = perm.iter().map(|&k| order[k].1).collect();
        let count_name = if col == "count" { "count_" } else { "count" };
        Frame::new(vec![col.to_string(), count_name.to_string()], vec![c.take(&rows), Col::Num(counts)])
    }

    /// Rows where no listed column (all columns when none are listed) is a duplicate of an earlier row.
    pub fn drop_duplicates(&self, cols: &[String]) -> Result<Frame> {
        let idx = if cols.is_empty() { (0..self.cols.len()).collect() } else { self.indexes(cols)? };
        let mut seen = std::collections::HashSet::new();
        let keep: Vec<usize> = (0..self.nrows)
            .filter(|&r| {
                let key: Vec<Option<String>> = idx.iter().map(|&c| self.cols[c].text_at(r)).collect();
                seen.insert(key)
            })
            .collect();
        Ok(self.take_rows(&keep))
    }

    // ------------------------------------------------------------ statistics

    /// count, mean, std, min, 25%, 50%, 75% and max of the number columns (row labels name the statistics).
    pub fn describe(&self) -> Result<Frame> {
        let mut names = Vec::new();
        let mut cols = Vec::new();
        for (n, c) in self.names.iter().zip(&self.cols) {
            let Col::Num(v) = c else { continue };
            let s = sorted_present(v);
            let p = present(v);
            let (min, max) = (s.first().copied().unwrap_or(f64::NAN), s.last().copied().unwrap_or(f64::NAN));
            names.push(n.clone());
            cols.push(Col::Num(vec![
                s.len() as f64,
                mean_of(&p),
                std_of(&p),
                min,
                percentile(&s, 0.25),
                percentile(&s, 0.5),
                percentile(&s, 0.75),
                max,
            ]));
        }
        if cols.is_empty() {
            bail!("describe needs at least one number column");
        }
        let labels = ["count", "mean", "std", "min", "25%", "50%", "75%", "max"].map(String::from).to_vec();
        Ok(Frame::new(names, cols)?.with_labels(Some(labels)))
    }

    // ------------------------------------------------------------ missing values

    /// Replaces missing values in `cols` (every column that fits when none are listed).
    pub fn fillna(&self, fill: &Fill, cols: &[String]) -> Result<Frame> {
        let explicit = !cols.is_empty();
        let targets = if explicit { self.indexes(cols)? } else { (0..self.cols.len()).collect() };
        let mut out = self.clone();
        for t in targets {
            let name = &self.names[t];
            match (&self.cols[t], fill) {
                (Col::Num(v), Fill::Value(s)) => match parse_number(s) {
                    Some(x) => out.cols[t] = Col::Num(v.iter().map(|&a| if a.is_nan() { x } else { a }).collect()),
                    None if explicit => bail!("cannot fill the number column '{name}' with the text '{s}'"),
                    None => {}
                },
                (Col::Text(v), Fill::Value(s)) => {
                    if explicit || parse_number(s).is_none() {
                        out.cols[t] = Col::Text(v.iter().map(|a| a.clone().or_else(|| Some(s.clone()))).collect());
                    }
                }
                (Col::Num(v), Fill::Mean | Fill::Median) => {
                    let m = if *fill == Fill::Mean { mean_of(&present(v)) } else { percentile(&sorted_present(v), 0.5) };
                    if !m.is_nan() {
                        out.cols[t] = Col::Num(v.iter().map(|&a| if a.is_nan() { m } else { a }).collect());
                    }
                }
                (Col::Text(_), Fill::Mean | Fill::Median) => {
                    if explicit {
                        bail!("cannot take the mean or median of the text column '{name}' (use mode)");
                    }
                }
                (Col::Num(v), Fill::Mode) => {
                    let mut counts: HashMap<u64, (f64, usize)> = HashMap::new();
                    for &a in v.iter().filter(|a| !a.is_nan()) {
                        counts.entry(num_key(a)).or_insert((a, 0)).1 += 1;
                    }
                    let best = counts.values().max_by(|a, b| a.1.cmp(&b.1).then(b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal)));
                    if let Some(&(m, _)) = best {
                        out.cols[t] = Col::Num(v.iter().map(|&a| if a.is_nan() { m } else { a }).collect());
                    }
                }
                (Col::Text(v), Fill::Mode) => {
                    let mut counts: HashMap<&str, usize> = HashMap::new();
                    for a in v.iter().flatten() {
                        *counts.entry(a.as_str()).or_insert(0) += 1;
                    }
                    let best = counts.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(s, _)| s.to_string());
                    if let Some(m) = best {
                        out.cols[t] = Col::Text(v.iter().map(|a| a.clone().or_else(|| Some(m.clone()))).collect());
                    }
                }
            }
        }
        Ok(out)
    }

    /// Without the rows that have a missing value in `cols` (in any column when none are listed).
    pub fn dropna(&self, cols: &[String]) -> Result<Frame> {
        let idx = if cols.is_empty() { (0..self.cols.len()).collect() } else { self.indexes(cols)? };
        let keep: Vec<usize> = (0..self.nrows).filter(|&r| idx.iter().all(|&c| !self.cols[c].is_missing(r))).collect();
        Ok(self.take_rows(&keep))
    }

    /// Converts a column to numbers or text.
    pub fn astype(&self, col: &str, kind: Kind) -> Result<Frame> {
        let i = self.index_of(col)?;
        let new = match (&self.cols[i], kind) {
            (Col::Num(_), Kind::Number | Kind::Coerce) | (Col::Text(_), Kind::Text) => return Ok(self.clone()),
            (Col::Num(v), Kind::Text) => Col::Text(v.iter().map(|&a| (!a.is_nan()).then(|| fmt_num(a))).collect()),
            (Col::Text(v), k) => {
                let mut out = Vec::with_capacity(v.len());
                for (r, a) in v.iter().enumerate() {
                    out.push(match a {
                        None => f64::NAN,
                        Some(s) => match parse_number(s) {
                            Some(x) => x,
                            None if k == Kind::Coerce => f64::NAN,
                            None => bail!("column '{col}', row {r}: '{s}' is not a number (use coerce to make it missing)"),
                        },
                    });
                }
                Col::Num(out)
            }
        };
        let mut f = self.clone();
        f.cols[i] = new;
        Ok(f)
    }

    // ------------------------------------------------------------ new columns

    /// Adds a column, or replaces the one with that name.
    pub fn with_col(&self, name: &str, col: Col) -> Result<Frame> {
        if name.is_empty() {
            bail!("a column name cannot be empty");
        }
        if col.len() != self.nrows {
            bail!("column '{name}' has {} values for {} rows", col.len(), self.nrows);
        }
        let mut f = self.clone();
        match self.names.iter().position(|n| n == name) {
            Some(i) => f.cols[i] = col,
            None => {
                f.names.push(name.to_string());
                f.cols.push(col);
            }
        }
        Ok(f)
    }

    /// A column computed from others: `price * qty`, `(a + b) / 2`, `age > 30`.
    pub fn compute(&self, name: &str, expression: &str) -> Result<Frame> {
        let e = expr::parse(self, expression)?;
        self.with_col(name, e.column(self))
    }

    /// A number column from values (one per row).
    pub fn set_column(&self, name: &str, values: &[f64]) -> Result<Frame> {
        if values.len() != self.nrows {
            bail!("{} values for {} rows", values.len(), self.nrows);
        }
        self.with_col(name, Col::Num(values.to_vec()))
    }

    // ------------------------------------------------------------ plain values (for tensors)

    /// The values of one number column.
    pub fn column_values(&self, name: &str) -> Result<Vec<f64>> {
        match self.col(name)? {
            Col::Num(v) => Ok(v.clone()),
            Col::Text(_) => bail!("column '{name}' is text; encode it first (label encoding or get_dummies)"),
        }
    }

    /// Number columns (all of them when none are named) as a matrix: the number of
    /// columns and the values row by row (`rows * columns` of them).
    pub fn to_matrix(&self, cols: &[String]) -> Result<(usize, Vec<f64>)> {
        let idx = if cols.is_empty() {
            let all: Vec<usize> = (0..self.cols.len()).filter(|&i| matches!(self.cols[i], Col::Num(_))).collect();
            if all.is_empty() {
                bail!("the frame has no number columns");
            }
            all
        } else {
            self.indexes(cols)?
        };
        let mut data = vec![0f64; self.nrows * idx.len()];
        for (j, &c) in idx.iter().enumerate() {
            let Col::Num(v) = &self.cols[c] else {
                bail!("column '{}' is text; encode it first (label encoding or get_dummies)", self.names[c]);
            };
            for (r, &x) in v.iter().enumerate() {
                data[r * idx.len() + j] = x;
            }
        }
        Ok((idx.len(), data))
    }

    /// A frame of number columns from values of shape (rows, columns) or (rows), row by
    /// row; `names` has one name per column (none: col0, col1, ...).
    pub fn from_matrix(shape: &[usize], data: &[f64], names: &[String]) -> Result<Frame> {
        let (rows, ncols) = match shape {
            [n] => (*n, 1),
            [n, c] => (*n, *c),
            s => bail!("a frame needs values of 1 or 2 axes, not {}", s.len()),
        };
        if rows.checked_mul(ncols) != Some(data.len()) {
            bail!("{} values for {rows} rows of {ncols} columns", data.len());
        }
        let names: Vec<String> = if names.is_empty() { (0..ncols).map(|i| format!("col{i}")).collect() } else { names.to_vec() };
        if names.len() != ncols {
            bail!("{} column names for {ncols} columns", names.len());
        }
        let cols = (0..ncols).map(|j| Col::Num((0..rows).map(|r| data[r * ncols + j]).collect())).collect();
        let mut f = Frame::new(names, cols)?;
        f.nrows = rows;
        Ok(f)
    }

    /// Text columns (all when none are named) as 0/1 columns `column_value`, like `pd.get_dummies`.
    /// The other columns stay first. A missing value gives zeros.
    pub fn get_dummies(&self, cols: &[String], drop_first: bool) -> Result<Frame> {
        let idx = if cols.is_empty() {
            (0..self.cols.len()).filter(|&i| matches!(self.cols[i], Col::Text(_))).collect()
        } else {
            self.indexes(cols)?
        };
        let mut names = Vec::new();
        let mut out = Vec::new();
        for (i, (n, c)) in self.names.iter().zip(&self.cols).enumerate() {
            if !idx.contains(&i) {
                names.push(n.clone());
                out.push(c.clone());
            }
        }
        for &i in &idx {
            let c = &self.cols[i];
            let mut classes = self.unique(&self.names[i])?;
            classes.sort();
            for class in classes.iter().skip(usize::from(drop_first)) {
                names.push(format!("{}_{}", self.names[i], class));
                out.push(Col::Num((0..self.nrows).map(|r| f64::from(c.text_at(r).as_deref() == Some(class.as_str()))).collect()));
            }
        }
        let mut f = Frame::new(names, out)?;
        f.nrows = self.nrows;
        f.labels = self.labels.clone();
        Ok(f)
    }

    /// Replaces a text column by the number of its class (0, 1, 2, ... in sorted order);
    /// returns the class names too. Missing stays missing.
    pub fn label_encode(&self, col: &str) -> Result<(Frame, Vec<String>)> {
        let i = self.index_of(col)?;
        let Col::Text(v) = &self.cols[i] else { bail!("column '{col}' is already numbers") };
        let mut classes = self.unique(col)?;
        classes.sort();
        let code: HashMap<&str, f64> = classes.iter().enumerate().map(|(k, s)| (s.as_str(), k as f64)).collect();
        let codes = v.iter().map(|a| a.as_deref().map_or(f64::NAN, |s| code[s])).collect();
        let mut f = self.clone();
        f.cols[i] = Col::Num(codes);
        Ok((f, classes))
    }

    // ------------------------------------------------------------ cells

    fn cell(&self, row: i64, col: &str) -> Result<(usize, usize)> {
        let c = self.index_of(col)?;
        if row < 0 || row as usize >= self.nrows {
            bail!("row {row} is outside 0 to {}", self.nrows as i64 - 1);
        }
        Ok((row as usize, c))
    }

    /// A number cell (NaN when missing).
    pub fn get_num(&self, row: i64, col: &str) -> Result<f64> {
        let (r, c) = self.cell(row, col)?;
        match &self.cols[c] {
            Col::Num(v) => Ok(v[r]),
            Col::Text(_) => bail!("column '{col}' is text; use the text getter"),
        }
    }

    /// A cell as text (numbers formatted, missing as an empty text).
    pub fn get_text(&self, row: i64, col: &str) -> Result<String> {
        let (r, c) = self.cell(row, col)?;
        Ok(self.cols[c].text_at(r).unwrap_or_default())
    }

    pub fn is_na(&self, row: i64, col: &str) -> Result<bool> {
        let (r, c) = self.cell(row, col)?;
        Ok(self.cols[c].is_missing(r))
    }

    /// Changes one number cell in place (NaN makes it missing).
    pub fn set_num(&mut self, row: i64, col: &str, v: f64) -> Result<()> {
        let (r, c) = self.cell(row, col)?;
        match &mut self.cols[c] {
            Col::Num(x) => x[r] = v,
            Col::Text(_) => bail!("column '{col}' is text; set text, or convert it with astype"),
        }
        Ok(())
    }

    /// Changes one text cell in place (an empty text makes it missing).
    pub fn set_text(&mut self, row: i64, col: &str, v: &str) -> Result<()> {
        let (r, c) = self.cell(row, col)?;
        match &mut self.cols[c] {
            Col::Text(x) => x[r] = (!v.is_empty()).then(|| v.to_string()),
            Col::Num(_) => bail!("column '{col}' holds numbers; set a number, or convert it with astype"),
        }
        Ok(())
    }
}
