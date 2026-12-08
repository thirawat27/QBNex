//! groupby, merge (join) and concat.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use super::{Col, Frame, mean_of, num_key, percentile, split_list, std_of};
use crate::{Result, bail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AggFn {
    Sum,
    Mean,
    Count,
    Size,
    Min,
    Max,
    Std,
    Median,
    First,
    NUnique,
}

impl AggFn {
    fn parse(s: &str) -> Result<AggFn> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "sum" => AggFn::Sum,
            "mean" | "avg" => AggFn::Mean,
            "count" => AggFn::Count,
            "size" => AggFn::Size,
            "min" => AggFn::Min,
            "max" => AggFn::Max,
            "std" => AggFn::Std,
            "median" => AggFn::Median,
            "first" => AggFn::First,
            "nunique" => AggFn::NUnique,
            _ => bail!("unknown aggregation '{s}' (sum, mean, count, size, min, max, std, median, first, nunique)"),
        })
    }

    fn name(self) -> &'static str {
        match self {
            AggFn::Sum => "sum",
            AggFn::Mean => "mean",
            AggFn::Count => "count",
            AggFn::Size => "size",
            AggFn::Min => "min",
            AggFn::Max => "max",
            AggFn::Std => "std",
            AggFn::Median => "median",
            AggFn::First => "first",
            AggFn::NUnique => "nunique",
        }
    }
}

/// One aggregation: a column, a function, and the name of the result column.
#[derive(Clone, Debug)]
pub struct Agg {
    pub col: String,
    pub func: AggFn,
    pub name: String,
}

/// `price:sum, qty:mean as avg_qty` (the result column is `price_sum` unless `as` names it).
pub fn parse_aggs(spec: &str) -> Result<Vec<Agg>> {
    let mut out = Vec::new();
    for item in split_list(spec) {
        let (body, alias) = match item.to_ascii_lowercase().find(" as ") {
            Some(p) => (item[..p].trim().to_string(), Some(item[p + 4..].trim().to_string())),
            None => (item.clone(), None),
        };
        let Some((col, f)) = body.rsplit_once(':') else {
            bail!("aggregation '{item}' should look like column:function (for example price:sum)");
        };
        let func = AggFn::parse(f.trim())?;
        let col = col.trim().to_string();
        let name = alias.filter(|a| !a.is_empty()).unwrap_or_else(|| format!("{col}_{}", func.name()));
        out.push(Agg { col, func, name });
    }
    Ok(out)
}

#[derive(PartialEq, Eq, Hash, Clone, Copy)]
enum KeyPart<'a> {
    N(u64),
    T(&'a str),
}

fn key_at(c: &Col, i: usize) -> Option<KeyPart<'_>> {
    match c {
        Col::Num(v) => (!v[i].is_nan()).then(|| KeyPart::N(num_key(v[i]))),
        Col::Text(v) => v[i].as_deref().map(KeyPart::T),
    }
}

fn row_key<'a>(cols: &[&'a Col], r: usize) -> Option<Vec<KeyPart<'a>>> {
    cols.iter().map(|c| key_at(c, r)).collect()
}

/// The result of one aggregate: a number, or text for min, max and first of a text column.
enum Cell {
    Num(f64),
    Text(Option<String>),
}

fn aggregate(col: &Col, func: AggFn, rows: &[usize]) -> Cell {
    if func == AggFn::Size {
        return Cell::Num(rows.len() as f64);
    }
    match col {
        Col::Num(v) => {
            let vals: Vec<f64> = rows.iter().map(|&r| v[r]).filter(|x| !x.is_nan()).collect();
            Cell::Num(match func {
                AggFn::Sum => vals.iter().sum(),
                AggFn::Mean => mean_of(&vals),
                AggFn::Count => vals.len() as f64,
                AggFn::Min => vals.iter().copied().fold(f64::NAN, f64::min),
                AggFn::Max => vals.iter().copied().fold(f64::NAN, f64::max),
                AggFn::Std => std_of(&vals),
                AggFn::Median => {
                    let mut s = vals;
                    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
                    percentile(&s, 0.5)
                }
                AggFn::First => vals.first().copied().unwrap_or(f64::NAN),
                AggFn::NUnique => vals.iter().map(|&x| num_key(x)).collect::<HashSet<_>>().len() as f64,
                AggFn::Size => 0.0,
            })
        }
        Col::Text(v) => {
            let vals: Vec<&str> = rows.iter().filter_map(|&r| v[r].as_deref()).collect();
            match func {
                AggFn::Count => Cell::Num(vals.len() as f64),
                AggFn::NUnique => Cell::Num(vals.iter().collect::<HashSet<_>>().len() as f64),
                AggFn::Min => Cell::Text(vals.iter().min().map(|s| s.to_string())),
                AggFn::Max => Cell::Text(vals.iter().max().map(|s| s.to_string())),
                AggFn::First => Cell::Text(vals.first().map(|s| s.to_string())),
                _ => Cell::Num(f64::NAN),
            }
        }
    }
}

impl Frame {
    /// Groups rows by the key columns (rows with a missing key are left out; groups come out
    /// sorted by key) and computes the aggregations. With none, the result has the group sizes.
    pub fn group_by(&self, keys: &[String], aggs: &[Agg]) -> Result<Frame> {
        if keys.is_empty() {
            bail!("groupby needs at least one key column");
        }
        let key_cols: Vec<&Col> = keys.iter().map(|k| self.col(k)).collect::<Result<_>>()?;
        let default = [Agg { col: keys[0].clone(), func: AggFn::Size, name: "size".to_string() }];
        let aggs = if aggs.is_empty() { &default[..] } else { aggs };
        for a in aggs {
            let c = self.col(&a.col)?;
            if matches!(c, Col::Text(_)) && matches!(a.func, AggFn::Sum | AggFn::Mean | AggFn::Std | AggFn::Median) {
                bail!("cannot take {} of the text column '{}'", a.func.name(), a.col);
            }
        }
        let mut ids: HashMap<Vec<KeyPart>, usize> = HashMap::new();
        let mut members: Vec<Vec<usize>> = Vec::new();
        for r in 0..self.nrows {
            let Some(k) = row_key(&key_cols, r) else { continue };
            let g = *ids.entry(k).or_insert_with(|| {
                members.push(Vec::new());
                members.len() - 1
            });
            members[g].push(r);
        }
        let mut order: Vec<usize> = (0..members.len()).collect();
        order.sort_by(|&a, &b| {
            for c in &key_cols {
                let o = c.cmp_rows(members[a][0], members[b][0], false);
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
        let reps: Vec<usize> = order.iter().map(|&g| members[g][0]).collect();
        let mut names: Vec<String> = keys.to_vec();
        let mut cols: Vec<Col> = key_cols.iter().map(|c| c.take(&reps)).collect();
        for a in aggs {
            let src = self.col(&a.col)?;
            let cells: Vec<Cell> = order.iter().map(|&g| aggregate(src, a.func, &members[g])).collect();
            let text = matches!(src, Col::Text(_)) && matches!(a.func, AggFn::Min | AggFn::Max | AggFn::First);
            cols.push(if text {
                Col::Text(cells.into_iter().map(|c| if let Cell::Text(t) = c { t } else { None }).collect())
            } else {
                Col::Num(cells.into_iter().map(|c| if let Cell::Num(v) = c { v } else { f64::NAN }).collect())
            });
            names.push(a.name.clone());
        }
        let mut f = Frame::new(names, cols)?;
        f.nrows = order.len();
        Ok(f)
    }

    /// Joins two frames on key columns. `how` is `inner`, `left` or `outer`. Columns of `self`
    /// come first (key columns hold the key, also for rows only `other` has), then the other
    /// columns of `other`; a name in both gets `_x` / `_y`. Missing keys never match.
    /// Inner and left keep the order of `self`; outer sorts by the keys.
    pub fn merge(&self, other: &Frame, on: &[String], how: &str) -> Result<Frame> {
        if on.is_empty() {
            bail!("merge needs at least one key column");
        }
        let how = how.to_ascii_lowercase();
        if !matches!(how.as_str(), "inner" | "left" | "outer") {
            bail!("unknown join '{how}' (inner, left, outer)");
        }
        let ak: Vec<usize> = on.iter().map(|k| self.index_of(k)).collect::<Result<_>>()?;
        let bk: Vec<usize> = on.iter().map(|k| other.index_of(k)).collect::<Result<_>>()?;
        for (k, (&i, &j)) in on.iter().zip(ak.iter().zip(&bk)) {
            if self.cols[i].kind() != other.cols[j].kind() {
                bail!("key '{k}' is {} in the left frame and {} in the right one", self.cols[i].kind(), other.cols[j].kind());
            }
        }
        let a_keys: Vec<&Col> = ak.iter().map(|&i| &self.cols[i]).collect();
        let b_keys: Vec<&Col> = bk.iter().map(|&j| &other.cols[j]).collect();
        let mut index: HashMap<Vec<KeyPart>, Vec<usize>> = HashMap::new();
        for r in 0..other.nrows {
            if let Some(k) = row_key(&b_keys, r) {
                index.entry(k).or_default().push(r);
            }
        }
        let mut pairs: Vec<(Option<usize>, Option<usize>)> = Vec::new();
        let mut used = vec![false; other.nrows];
        for r in 0..self.nrows {
            match row_key(&a_keys, r).and_then(|k| index.get(&k)) {
                Some(rows) => {
                    for &s in rows {
                        used[s] = true;
                        pairs.push((Some(r), Some(s)));
                    }
                }
                None if how != "inner" => pairs.push((Some(r), None)),
                None => {}
            }
        }
        if how == "outer" {
            pairs.extend((0..other.nrows).filter(|&s| !used[s]).map(|s| (None, Some(s))));
        }
        let left: Vec<Option<usize>> = pairs.iter().map(|p| p.0).collect();
        let right: Vec<Option<usize>> = pairs.iter().map(|p| p.1).collect();
        let b_other: Vec<usize> = (0..other.cols.len()).filter(|j| !bk.contains(j)).collect();
        let a_other: Vec<usize> = (0..self.cols.len()).filter(|i| !ak.contains(i)).collect();
        let clash = |n: &str, side: &Frame, mine: &[usize]| mine.iter().any(|&i| side.names[i] == n);
        let mut names = Vec::new();
        let mut cols = Vec::new();
        for (i, c) in self.cols.iter().enumerate() {
            let mut col = c.take_opt(&left);
            if let Some(p) = ak.iter().position(|&k| k == i) {
                // a row that only the right frame has takes its key from there
                col = merge_key(&col, &other.cols[bk[p]].take_opt(&right), &left);
                names.push(self.names[i].clone());
            } else if clash(&self.names[i], other, &b_other) {
                names.push(format!("{}_x", self.names[i]));
            } else {
                names.push(self.names[i].clone());
            }
            cols.push(col);
        }
        for &j in &b_other {
            names.push(if clash(&other.names[j], self, &a_other) { format!("{}_y", other.names[j]) } else { other.names[j].clone() });
            cols.push(other.cols[j].take_opt(&right));
        }
        let mut f = Frame::new(names, cols)?;
        f.nrows = pairs.len();
        if how == "outer" {
            let sort: Vec<(String, bool)> = on.iter().map(|k| (k.clone(), false)).collect();
            f = f.sort(&sort)?.reset_index(false)?;
        }
        Ok(f)
    }

    /// `self` with the rows of `other` below. Both need the same columns (any order) of the same kinds.
    pub fn concat(&self, other: &Frame) -> Result<Frame> {
        if self.cols.len() != other.cols.len() {
            bail!("concat needs the same columns: {} has {}, the other {}", self.names.join(", "), self.cols.len(), other.cols.len());
        }
        let mut cols = Vec::new();
        for (n, c) in self.names.iter().zip(&self.cols) {
            let o = other.col(n)?;
            cols.push(match (c, o) {
                (Col::Num(a), Col::Num(b)) => Col::Num(a.iter().chain(b).copied().collect()),
                (Col::Text(a), Col::Text(b)) => Col::Text(a.iter().chain(b).cloned().collect()),
                _ => bail!("column '{n}' is {} in one frame and {} in the other (convert one with astype)", c.kind(), o.kind()),
            });
        }
        let mut f = Frame::new(self.names.clone(), cols)?;
        f.nrows = self.nrows + other.nrows;
        Ok(f)
    }
}

/// Key values of the left frame where it has the row, those of the right frame elsewhere.
fn merge_key(left: &Col, right: &Col, from: &[Option<usize>]) -> Col {
    match (left, right) {
        (Col::Num(a), Col::Num(b)) => Col::Num(a.iter().zip(b).zip(from).map(|((x, y), f)| if f.is_some() { *x } else { *y }).collect()),
        (Col::Text(a), Col::Text(b)) => Col::Text(a.iter().zip(b).zip(from).map(|((x, y), f)| if f.is_some() { x.clone() } else { y.clone() }).collect()),
        _ => left.clone(),
    }
}
