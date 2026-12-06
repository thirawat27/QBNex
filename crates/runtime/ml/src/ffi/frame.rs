//! `qb_ml_df_*` exports for `compiler/stdlib/dataframe.bas`.
//! Tables of named columns (numbers or text), like a pandas DataFrame.
//!
//! A frame is a handle (a LONG from 1) into a store of this thread. Every call
//! that works on a frame makes a new one and leaves its input alone, except the
//! cell setters. Errors and text results use the same buffers as the tensor
//! calls (`qb_ml_error_*`, `qb_ml_result_*`); a failed call returns 0 (or -1).
//! Lists of columns are text such as `a, b, c`.

use std::cell::RefCell;

use super::{BAD_HANDLE, put, run, text, user_path};
use crate::frame::{Fill, Frame, Kind, delimiter, parse_aggs, parse_sort, split_list};
use crate::{MlError, Result, bail};

thread_local! {
    static FRAMES: RefCell<Vec<Option<Frame>>> = const { RefCell::new(Vec::new()) };
}

fn lookup(v: &[Option<Frame>], h: i32) -> Result<&Frame> {
    if h <= 0 {
        // the same wording rule as tensors: a 0 handle comes from a call that failed before
        bail!("{BAD_HANDLE}{h} is not a frame (the call that should have made it failed)");
    }
    v.get(h as usize - 1).and_then(Option::as_ref).ok_or_else(|| MlError(format!("frame handle {h} is not a frame (freed already?)")))
}

/// Runs `f` on the frame `h`.
fn with<T>(h: i32, f: impl FnOnce(&Frame) -> Result<T>) -> Result<T> {
    FRAMES.with(|v| f(lookup(&v.borrow(), h)?))
}

fn with2<T>(a: i32, b: i32, f: impl FnOnce(&Frame, &Frame) -> Result<T>) -> Result<T> {
    FRAMES.with(|v| {
        let v = v.borrow();
        f(lookup(&v, a)?, lookup(&v, b)?)
    })
}

fn store(f: Frame) -> i32 {
    FRAMES.with(|v| put(&mut v.borrow_mut(), f))
}

/// Runs a frame-to-frame operation and stores the result.
fn make(h: i32, f: impl FnOnce(&Frame) -> Result<Frame>) -> i32 {
    run(0, |_| Ok(store(with(h, f)?)))
}

fn delim_of(dp: *const u8, dl: i64) -> Result<char> {
    delimiter(unsafe { text(dp, dl) }.trim_matches(|c| c == '"' || c == '\''))
}

// ------------------------------------------------------------ files and text

/// Reads a CSV file (header row when `header` is not 0). 0 on failure.
///
/// # Safety
/// `p` readable for `l` bytes, `dp` for `dl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_read_csv(p: *const u8, l: i64, dp: *const u8, dl: i64, header: i32) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |_| Ok(store(Frame::read_csv_file(&path, delim_of(dp, dl)?, header != 0)?)))
}

/// Reads CSV text held in a string.
///
/// # Safety
/// `p` readable for `l` bytes, `dp` for `dl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_from_csv_text(p: *const u8, l: i64, dp: *const u8, dl: i64, header: i32) -> i32 {
    let src = unsafe { text(p, l) };
    run(0, |_| Ok(store(Frame::read_csv(&src, delim_of(dp, dl)?, header != 0)?)))
}

/// Writes the frame as a CSV file; 1 when done.
///
/// # Safety
/// `p` readable for `l` bytes, `dp` for `dl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_save_csv(df: i32, p: *const u8, l: i64, dp: *const u8, dl: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |_| {
        let d = delim_of(dp, dl)?;
        with(df, |f| f.save_csv(&path, d))?;
        Ok(1)
    })
}

/// The frame as CSV text (result buffer); its length, or -1.
///
/// # Safety
/// `dp` readable for `dl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_csv_text(df: i32, dp: *const u8, dl: i64) -> i64 {
    run(-1, |st| {
        let d = delim_of(dp, dl)?;
        let s = with(df, |f| Ok(f.to_csv(d)))?;
        Ok(st.text_result(s))
    })
}

/// The table as text (result buffer); `rows` > 0 limits the rows shown.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_str(df: i32, rows: i32) -> i64 {
    run(-1, |st| {
        let s = with(df, |f| Ok(f.to_table(rows.max(0) as usize)))?;
        Ok(st.text_result(s))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_free(df: i32) {
    if df <= 0 {
        return;
    }
    FRAMES.with(|v| {
        if let Some(slot) = v.borrow_mut().get_mut(df as usize - 1) {
            *slot = None;
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_clone(df: i32) -> i32 {
    make(df, |f| Ok(f.clone()))
}

// ------------------------------------------------------------ shape and names

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_rows(df: i32) -> i64 {
    run(-1, |_| with(df, |f| Ok(f.nrows() as i64)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_cols(df: i32) -> i64 {
    run(-1, |_| with(df, |f| Ok(f.ncols() as i64)))
}

/// The column names as `a, b, c` (result buffer); a name with a comma is in backticks.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_names(df: i32) -> i64 {
    run(-1, |st| {
        let s = with(df, |f| Ok(f.names().iter().map(|n| crate::frame::quote_name(n)).collect::<Vec<_>>().join(", ")))?;
        Ok(st.text_result(s))
    })
}

/// The name of column `i` (from 0) in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_name(df: i32, i: i32) -> i64 {
    run(-1, |st| {
        let s = with(df, |f| match f.names().get(i.max(0) as usize) {
            Some(n) if i >= 0 => Ok(n.clone()),
            _ => bail!("column {i} is outside 0 to {}", f.ncols() as i64 - 1),
        })?;
        Ok(st.text_result(s))
    })
}

/// "number" or "text" for a column (result buffer).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_type_of(df: i32, p: *const u8, l: i64) -> i64 {
    let name = unsafe { text(p, l) };
    run(-1, |st| {
        let s = with(df, |f| Ok(f.col(&name)?.kind().to_string()))?;
        Ok(st.text_result(s))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_head(df: i32, n: i64) -> i32 {
    make(df, |f| Ok(f.head(n)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_tail(df: i32, n: i64) -> i32 {
    make(df, |f| Ok(f.tail(n)))
}

/// Row labels become a column `index` (`keep` not 0) or start again at 0.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_reset_index(df: i32, keep: i32) -> i32 {
    make(df, |f| f.reset_index(keep != 0))
}

// ------------------------------------------------------------ columns and rows

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_select(df: i32, p: *const u8, l: i64) -> i32 {
    let names = split_list(&unsafe { text(p, l) });
    make(df, |f| f.select(&names))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_drop(df: i32, p: *const u8, l: i64) -> i32 {
    let names = split_list(&unsafe { text(p, l) });
    make(df, |f| f.drop_cols(&names))
}

/// # Safety
/// `op` readable for `ol` bytes, `np` for `nl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_rename(df: i32, op: *const u8, ol: i64, np: *const u8, nl: i64) -> i32 {
    let (old, new) = unsafe { (text(op, ol), text(np, nl)) };
    make(df, |f| f.rename(old.trim(), new.trim()))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_filter(df: i32, p: *const u8, l: i64) -> i32 {
    let e = unsafe { text(p, l) };
    make(df, |f| f.filter(&e))
}

/// Rows where the tensor (one value per row) is not 0.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_where(df: i32, mask: i32) -> i32 {
    run(0, |st| {
        let m: Vec<bool> = st.t(mask)?.data().iter().map(|&x| x != 0.0).collect();
        Ok(store(with(df, |f| f.where_mask(&m))?))
    })
}

/// Sorts by `a, b desc`; `descending` not 0 makes columns without asc/desc descending.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_sort(df: i32, p: *const u8, l: i64, descending: i32) -> i32 {
    let keys = parse_sort(&unsafe { text(p, l) }, descending != 0);
    make(df, |f| f.sort(&keys))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_drop_duplicates(df: i32, p: *const u8, l: i64) -> i32 {
    let cols = split_list(&unsafe { text(p, l) });
    make(df, |f| f.drop_duplicates(&cols))
}

// ------------------------------------------------------------ statistics

/// # Safety
/// `kp` readable for `kl` bytes, `ap` for `al` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_group_by(df: i32, kp: *const u8, kl: i64, ap: *const u8, al: i64) -> i32 {
    let keys = split_list(&unsafe { text(kp, kl) });
    let spec = unsafe { text(ap, al) };
    run(0, |_| {
        let aggs = parse_aggs(&spec)?;
        Ok(store(with(df, |f| f.group_by(&keys, &aggs))?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_describe(df: i32) -> i32 {
    make(df, |f| f.describe())
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_value_counts(df: i32, p: *const u8, l: i64) -> i32 {
    let c = unsafe { text(p, l) };
    make(df, |f| f.value_counts(c.trim()))
}

/// The different values of a column, one per line (result buffer).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_unique(df: i32, p: *const u8, l: i64) -> i64 {
    let c = unsafe { text(p, l) };
    run(-1, |st| {
        let s = with(df, |f| Ok(f.unique(c.trim())?.join("\n")))?;
        Ok(st.text_result(s))
    })
}

// ------------------------------------------------------------ missing values and types

/// `how` is mean, median, mode, `value:x` or the value itself.
///
/// # Safety
/// `hp` readable for `hl` bytes, `cp` for `cl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_fillna(df: i32, hp: *const u8, hl: i64, cp: *const u8, cl: i64) -> i32 {
    let how = unsafe { text(hp, hl) };
    let cols = split_list(&unsafe { text(cp, cl) });
    let fill = match how.trim().to_ascii_lowercase().as_str() {
        "mean" => Fill::Mean,
        "median" => Fill::Median,
        "mode" => Fill::Mode,
        _ => Fill::Value(how.trim().strip_prefix("value:").unwrap_or(how.trim()).to_string()),
    };
    make(df, |f| f.fillna(&fill, &cols))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_dropna(df: i32, p: *const u8, l: i64) -> i32 {
    let cols = split_list(&unsafe { text(p, l) });
    make(df, |f| f.dropna(&cols))
}

/// `kind` is number, text or coerce.
///
/// # Safety
/// `cp` readable for `cl` bytes, `kp` for `kl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_astype(df: i32, cp: *const u8, cl: i64, kp: *const u8, kl: i64) -> i32 {
    let (col, kind) = unsafe { (text(cp, cl), text(kp, kl)) };
    run(0, |_| {
        let k = match kind.trim().to_ascii_lowercase().as_str() {
            "number" | "numeric" | "float" | "int" => Kind::Number,
            "text" | "string" | "str" => Kind::Text,
            "coerce" => Kind::Coerce,
            other => bail!("unknown type '{other}' (number, text, coerce)"),
        };
        Ok(store(with(df, |f| f.astype(col.trim(), k))?))
    })
}

// ------------------------------------------------------------ new columns and tensors

/// # Safety
/// `np` readable for `nl` bytes, `ep` for `el` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_compute(df: i32, np: *const u8, nl: i64, ep: *const u8, el: i64) -> i32 {
    let (name, e) = unsafe { (text(np, nl), text(ep, el)) };
    make(df, |f| f.compute(name.trim(), &e))
}

/// Adds or replaces a number column from a tensor with one value per row.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_set_column(df: i32, p: *const u8, l: i64, t: i32) -> i32 {
    let name = unsafe { text(p, l) };
    run(0, |st| {
        let t = st.t(t)?;
        Ok(store(with(df, |f| f.set_column(name.trim(), t))?))
    })
}

/// A number column as a tensor (rows).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_column(df: i32, p: *const u8, l: i64) -> i32 {
    let name = unsafe { text(p, l) };
    run(0, |st| {
        let t = with(df, |f| f.column_tensor(name.trim()))?;
        Ok(st.new_t(t))
    })
}

/// Number columns (all when the list is empty) as a tensor (rows, columns).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_to_tensor(df: i32, p: *const u8, l: i64) -> i32 {
    let cols = split_list(&unsafe { text(p, l) });
    run(0, |st| {
        let t = with(df, |f| f.to_tensor(&cols))?;
        Ok(st.new_t(t))
    })
}

/// A frame from a tensor (rows, columns) and the column names.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_from_tensor(t: i32, p: *const u8, l: i64) -> i32 {
    let names = split_list(&unsafe { text(p, l) });
    run(0, |st| Ok(store(Frame::from_tensor(st.t(t)?, &names)?)))
}

/// One-hot columns for text columns (all when the list is empty).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_get_dummies(df: i32, p: *const u8, l: i64, drop_first: i32) -> i32 {
    let cols = split_list(&unsafe { text(p, l) });
    make(df, |f| f.get_dummies(&cols, drop_first != 0))
}

/// Replaces a text column by class numbers; the class names, one per line, are left in the
/// result buffer (read them with `qb_ml_result_copy`).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_label_encode(df: i32, p: *const u8, l: i64) -> i32 {
    let name = unsafe { text(p, l) };
    run(0, |st| {
        let (out, classes) = with(df, |f| f.label_encode(name.trim()))?;
        st.text_result(classes.join("\n"));
        Ok(store(out))
    })
}

// ------------------------------------------------------------ combining

/// Joins two frames: `how` is inner, left or outer (empty means inner).
///
/// # Safety
/// `p` readable for `l` bytes, `hp` for `hl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_merge(a: i32, b: i32, p: *const u8, l: i64, hp: *const u8, hl: i64) -> i32 {
    let on = split_list(&unsafe { text(p, l) });
    let how = unsafe { text(hp, hl) };
    let how = if how.trim().is_empty() { "inner".to_string() } else { how.trim().to_string() };
    run(0, |_| Ok(store(with2(a, b, |x, y| x.merge(y, &on, &how))?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_df_concat(a: i32, b: i32) -> i32 {
    run(0, |_| Ok(store(with2(a, b, |x, y| x.concat(y))?)))
}

// ------------------------------------------------------------ cells

/// A number cell (NaN when missing; also NaN, with an error, on failure).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_get_num(df: i32, row: i64, p: *const u8, l: i64) -> f64 {
    let c = unsafe { text(p, l) };
    run(f64::NAN, |_| with(df, |f| f.get_num(row, c.trim())))
}

/// A cell as text (result buffer); numbers formatted, missing is empty.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_get_text(df: i32, row: i64, p: *const u8, l: i64) -> i64 {
    let c = unsafe { text(p, l) };
    run(-1, |st| {
        let s = with(df, |f| f.get_text(row, c.trim()))?;
        Ok(st.text_result(s))
    })
}

/// 1 when the cell is missing, 0 when not, -1 on failure.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_is_na(df: i32, row: i64, p: *const u8, l: i64) -> i32 {
    let c = unsafe { text(p, l) };
    run(-1, |_| with(df, |f| f.is_na(row, c.trim())).map(i32::from))
}

fn with_mut<T>(h: i32, f: impl FnOnce(&mut Frame) -> Result<T>) -> Result<T> {
    FRAMES.with(|v| {
        let mut v = v.borrow_mut();
        lookup(&v, h)?;
        match v.get_mut(h as usize - 1).and_then(Option::as_mut) {
            Some(fr) => f(fr),
            None => bail!("frame handle {h} is not a frame"),
        }
    })
}

/// Sets a number cell in place; 1 when done.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_set_num(df: i32, row: i64, p: *const u8, l: i64, v: f64) -> i32 {
    let c = unsafe { text(p, l) };
    run(0, |_| with_mut(df, |f| f.set_num(row, c.trim(), v)).map(|()| 1))
}

/// Sets a text cell in place (an empty text makes it missing); 1 when done.
///
/// # Safety
/// `p` readable for `l` bytes, `vp` for `vl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_df_set_text(df: i32, row: i64, p: *const u8, l: i64, vp: *const u8, vl: i64) -> i32 {
    let (c, v) = unsafe { (text(p, l), text(vp, vl)) };
    run(0, |_| with_mut(df, |f| f.set_text(row, c.trim(), &v)).map(|()| 1))
}
