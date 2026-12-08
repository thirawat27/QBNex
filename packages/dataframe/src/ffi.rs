//! `qb_df_*` exports for `bas/dataframe.bas` (`DECLARE DYNAMIC LIBRARY "qb_dataframe"`).
//! Tables of named columns (numbers or text), like a pandas DataFrame.
//!
//! Conventions (the same as qb-ml's):
//! - Text comes in as (pointer, length): BASIC passes `_OFFSET(s$)`, `LEN(s$)`.
//! - A frame is a handle (a LONG from 1) into a store of this thread. Every call
//!   that works on a frame makes a new one and leaves its input alone, except the
//!   cell setters.
//! - A call that fails returns 0 (or -1 for counts and text) and leaves a message
//!   read with [`qb_df_error_len`] / [`qb_df_error_copy`]; a call that works clears it.
//! - Text results go to a result buffer ([`qb_df_result_len`] / [`qb_df_result_copy`]).
//! - Lists of columns are text such as `a, b, c`.
//! - Numbers for tensors travel as text in the form of [`crate::values`].

use std::cell::RefCell;
use std::path::PathBuf;

use crate::frame::{Fill, Frame, Kind, delimiter, parse_aggs, parse_sort, split_list};
use crate::{DfError, Result, bail, values};

// ------------------------------------------------------------ plumbing

#[derive(Default)]
struct State {
    result: Vec<u8>,
    error: Vec<u8>,
}

impl State {
    fn text_result(&mut self, s: String) -> i64 {
        self.result = s.into_bytes();
        self.result.len() as i64
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static FRAMES: RefCell<Vec<Option<Frame>>> = const { RefCell::new(Vec::new()) };
}

const BAD_HANDLE: &str = "frame handle ";

/// Runs `f` on the state; an error becomes the message and `fail` is returned.
fn run<T>(fail: T, f: impl FnOnce(&mut State) -> Result<T>) -> T {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match f(&mut s) {
            Ok(v) => {
                s.error.clear();
                v
            }
            Err(e) => {
                // a 0 handle comes from a call that failed before: keep that call's message,
                // which says what went wrong, instead of "frame handle 0 is not a frame"
                if !(e.0.starts_with(BAD_HANDLE) && !s.error.is_empty()) {
                    s.error = e.0.into_bytes();
                }
                fail
            }
        }
    })
}

/// # Safety
/// `p` readable for `len` bytes when `len > 0`.
unsafe fn text(p: *const u8, len: i64) -> String {
    if len <= 0 || p.is_null() {
        return String::new();
    }
    // SAFETY: caller contract.
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p, len as usize) }).into_owned()
}

/// A file name as OPEN reads one: this system's separators.
fn user_path(s: &str) -> PathBuf {
    let fixed: String = s.chars().map(|c| if cfg!(windows) && c == '/' { '\\' } else if !cfg!(windows) && c == '\\' { '/' } else { c }).collect();
    PathBuf::from(fixed)
}

fn copy_out(src: &[u8], dst: *mut u8, cap: i64) -> i64 {
    let n = src.len().min(cap.max(0) as usize);
    if n > 0 && !dst.is_null() {
        // SAFETY: caller passes a buffer of at least `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), dst, n) };
    }
    n as i64
}

fn put<T>(v: &mut Vec<Option<T>>, x: T) -> i32 {
    if let Some(i) = v.iter().position(Option::is_none) {
        v[i] = Some(x);
        i as i32 + 1
    } else {
        v.push(Some(x));
        v.len() as i32
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_result_len() -> i64 {
    STATE.with(|s| s.borrow().result.len() as i64)
}

/// # Safety
/// `dst` writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_result_copy(dst: *mut u8, cap: i64) -> i64 {
    STATE.with(|s| copy_out(&s.borrow().result, dst, cap))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_error_len() -> i64 {
    STATE.with(|s| s.borrow().error.len() as i64)
}

/// # Safety
/// `dst` writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_error_copy(dst: *mut u8, cap: i64) -> i64 {
    STATE.with(|s| copy_out(&s.borrow().error, dst, cap))
}

// ------------------------------------------------------------ frames

fn lookup(v: &[Option<Frame>], h: i32) -> Result<&Frame> {
    if h <= 0 {
        // a 0 handle comes from a call that failed before; `run` keeps that call's message
        bail!("{BAD_HANDLE}{h} is not a frame (the call that should have made it failed)");
    }
    v.get(h as usize - 1).and_then(Option::as_ref).ok_or_else(|| DfError(format!("frame handle {h} is not a frame (freed already?)")))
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
pub unsafe extern "C" fn qb_df_read_csv(p: *const u8, l: i64, dp: *const u8, dl: i64, header: i32) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |_| Ok(store(Frame::read_csv_file(&path, delim_of(dp, dl)?, header != 0)?)))
}

/// Reads CSV text held in a string.
///
/// # Safety
/// `p` readable for `l` bytes, `dp` for `dl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_from_csv_text(p: *const u8, l: i64, dp: *const u8, dl: i64, header: i32) -> i32 {
    let src = unsafe { text(p, l) };
    run(0, |_| Ok(store(Frame::read_csv(&src, delim_of(dp, dl)?, header != 0)?)))
}

/// Writes the frame as a CSV file; 1 when done.
///
/// # Safety
/// `p` readable for `l` bytes, `dp` for `dl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_save_csv(df: i32, p: *const u8, l: i64, dp: *const u8, dl: i64) -> i32 {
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
pub unsafe extern "C" fn qb_df_csv_text(df: i32, dp: *const u8, dl: i64) -> i64 {
    run(-1, |st| {
        let d = delim_of(dp, dl)?;
        let s = with(df, |f| Ok(f.to_csv(d)))?;
        Ok(st.text_result(s))
    })
}

/// The table as text (result buffer); `rows` > 0 limits the rows shown.
#[unsafe(no_mangle)]
pub extern "C" fn qb_df_str(df: i32, rows: i32) -> i64 {
    run(-1, |st| {
        let s = with(df, |f| Ok(f.to_table(rows.max(0) as usize)))?;
        Ok(st.text_result(s))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_free(df: i32) {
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
pub extern "C" fn qb_df_clone(df: i32) -> i32 {
    make(df, |f| Ok(f.clone()))
}

// ------------------------------------------------------------ shape and names

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_rows(df: i32) -> i64 {
    run(-1, |_| with(df, |f| Ok(f.nrows() as i64)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_cols(df: i32) -> i64 {
    run(-1, |_| with(df, |f| Ok(f.ncols() as i64)))
}

/// The column names as `a, b, c` (result buffer); a name with a comma is in backticks.
#[unsafe(no_mangle)]
pub extern "C" fn qb_df_names(df: i32) -> i64 {
    run(-1, |st| {
        let s = with(df, |f| Ok(f.names().iter().map(|n| crate::frame::quote_name(n)).collect::<Vec<_>>().join(", ")))?;
        Ok(st.text_result(s))
    })
}

/// The name of column `i` (from 0) in the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_df_name(df: i32, i: i32) -> i64 {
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
pub unsafe extern "C" fn qb_df_type_of(df: i32, p: *const u8, l: i64) -> i64 {
    let name = unsafe { text(p, l) };
    run(-1, |st| {
        let s = with(df, |f| Ok(f.col(&name)?.kind().to_string()))?;
        Ok(st.text_result(s))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_head(df: i32, n: i64) -> i32 {
    make(df, |f| Ok(f.head(n)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_tail(df: i32, n: i64) -> i32 {
    make(df, |f| Ok(f.tail(n)))
}

/// Row labels become a column `index` (`keep` not 0) or start again at 0.
#[unsafe(no_mangle)]
pub extern "C" fn qb_df_reset_index(df: i32, keep: i32) -> i32 {
    make(df, |f| f.reset_index(keep != 0))
}

// ------------------------------------------------------------ columns and rows

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_select(df: i32, p: *const u8, l: i64) -> i32 {
    let names = split_list(&unsafe { text(p, l) });
    make(df, |f| f.select(&names))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_drop(df: i32, p: *const u8, l: i64) -> i32 {
    let names = split_list(&unsafe { text(p, l) });
    make(df, |f| f.drop_cols(&names))
}

/// # Safety
/// `op` readable for `ol` bytes, `np` for `nl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_rename(df: i32, op: *const u8, ol: i64, np: *const u8, nl: i64) -> i32 {
    let (old, new) = unsafe { (text(op, ol), text(np, nl)) };
    make(df, |f| f.rename(old.trim(), new.trim()))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_filter(df: i32, p: *const u8, l: i64) -> i32 {
    let e = unsafe { text(p, l) };
    make(df, |f| f.filter(&e))
}

/// Rows where the mask (numbers as text, one value per row) is not 0.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_where_values(df: i32, p: *const u8, l: i64) -> i32 {
    let src = unsafe { text(p, l) };
    run(0, |_| {
        let (_, v) = values::read(&src)?;
        let m: Vec<bool> = v.iter().map(|&x| x != 0.0).collect();
        Ok(store(with(df, |f| f.where_mask(&m))?))
    })
}

/// Sorts by `a, b desc`; `descending` not 0 makes columns without asc/desc descending.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_sort(df: i32, p: *const u8, l: i64, descending: i32) -> i32 {
    let keys = parse_sort(&unsafe { text(p, l) }, descending != 0);
    make(df, |f| f.sort(&keys))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_drop_duplicates(df: i32, p: *const u8, l: i64) -> i32 {
    let cols = split_list(&unsafe { text(p, l) });
    make(df, |f| f.drop_duplicates(&cols))
}

// ------------------------------------------------------------ statistics

/// # Safety
/// `kp` readable for `kl` bytes, `ap` for `al` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_group_by(df: i32, kp: *const u8, kl: i64, ap: *const u8, al: i64) -> i32 {
    let keys = split_list(&unsafe { text(kp, kl) });
    let spec = unsafe { text(ap, al) };
    run(0, |_| {
        let aggs = parse_aggs(&spec)?;
        Ok(store(with(df, |f| f.group_by(&keys, &aggs))?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_describe(df: i32) -> i32 {
    make(df, |f| f.describe())
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_value_counts(df: i32, p: *const u8, l: i64) -> i32 {
    let c = unsafe { text(p, l) };
    make(df, |f| f.value_counts(c.trim()))
}

/// The different values of a column, one per line (result buffer).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_unique(df: i32, p: *const u8, l: i64) -> i64 {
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
pub unsafe extern "C" fn qb_df_fillna(df: i32, hp: *const u8, hl: i64, cp: *const u8, cl: i64) -> i32 {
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
pub unsafe extern "C" fn qb_df_dropna(df: i32, p: *const u8, l: i64) -> i32 {
    let cols = split_list(&unsafe { text(p, l) });
    make(df, |f| f.dropna(&cols))
}

/// `kind` is number, text or coerce.
///
/// # Safety
/// `cp` readable for `cl` bytes, `kp` for `kl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_astype(df: i32, cp: *const u8, cl: i64, kp: *const u8, kl: i64) -> i32 {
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

// ------------------------------------------------------------ new columns, and numbers for tensors

/// # Safety
/// `np` readable for `nl` bytes, `ep` for `el` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_compute(df: i32, np: *const u8, nl: i64, ep: *const u8, el: i64) -> i32 {
    let (name, e) = unsafe { (text(np, nl), text(ep, el)) };
    make(df, |f| f.compute(name.trim(), &e))
}

/// Adds or replaces a number column from numbers as text (any shape, one value per row).
///
/// # Safety
/// `p` readable for `l` bytes, `vp` for `vl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_set_column_values(df: i32, p: *const u8, l: i64, vp: *const u8, vl: i64) -> i32 {
    let (name, src) = unsafe { (text(p, l), text(vp, vl)) };
    run(0, |_| {
        let (_, v) = values::read(&src)?;
        Ok(store(with(df, |f| f.set_column(name.trim(), &v))?))
    })
}

/// A number column as numbers in text of shape (rows) (result buffer); its length, or -1.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_column_values(df: i32, p: *const u8, l: i64) -> i64 {
    let name = unsafe { text(p, l) };
    run(-1, |st| {
        let v = with(df, |f| f.column_values(name.trim()))?;
        Ok(st.text_result(values::write(&[v.len()], &v)))
    })
}

/// Number columns (all when the list is empty) as numbers in text of shape (rows, columns)
/// (result buffer); its length, or -1.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_values(df: i32, p: *const u8, l: i64) -> i64 {
    let cols = split_list(&unsafe { text(p, l) });
    run(-1, |st| {
        let (rows, ncols, v) = with(df, |f| f.to_matrix(&cols).map(|(c, v)| (f.nrows(), c, v)))?;
        Ok(st.text_result(values::write(&[rows, ncols], &v)))
    })
}

/// A frame of number columns from numbers as text of shape (rows, columns) or (rows), and
/// the column names (none: col0, col1, ...).
///
/// # Safety
/// `p` readable for `l` bytes, `np` for `nl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_from_values(p: *const u8, l: i64, np: *const u8, nl: i64) -> i32 {
    let (src, names) = unsafe { (text(p, l), split_list(&text(np, nl))) };
    run(0, |_| {
        let (shape, v) = values::read(&src)?;
        Ok(store(Frame::from_matrix(&shape, &v, &names)?))
    })
}

/// One-hot columns for text columns (all when the list is empty).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_get_dummies(df: i32, p: *const u8, l: i64, drop_first: i32) -> i32 {
    let cols = split_list(&unsafe { text(p, l) });
    make(df, |f| f.get_dummies(&cols, drop_first != 0))
}

/// Replaces a text column by class numbers; the class names, one per line, are left in the
/// result buffer (read them with `qb_df_result_copy`).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_label_encode(df: i32, p: *const u8, l: i64) -> i32 {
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
pub unsafe extern "C" fn qb_df_merge(a: i32, b: i32, p: *const u8, l: i64, hp: *const u8, hl: i64) -> i32 {
    let on = split_list(&unsafe { text(p, l) });
    let how = unsafe { text(hp, hl) };
    let how = if how.trim().is_empty() { "inner".to_string() } else { how.trim().to_string() };
    run(0, |_| Ok(store(with2(a, b, |x, y| x.merge(y, &on, &how))?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_df_concat(a: i32, b: i32) -> i32 {
    run(0, |_| Ok(store(with2(a, b, |x, y| x.concat(y))?)))
}

// ------------------------------------------------------------ cells

/// A number cell (NaN when missing; also NaN, with an error, on failure).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_get_num(df: i32, row: i64, p: *const u8, l: i64) -> f64 {
    let c = unsafe { text(p, l) };
    run(f64::NAN, |_| with(df, |f| f.get_num(row, c.trim())))
}

/// A cell as text (result buffer); numbers formatted, missing is empty.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_get_text(df: i32, row: i64, p: *const u8, l: i64) -> i64 {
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
pub unsafe extern "C" fn qb_df_is_na(df: i32, row: i64, p: *const u8, l: i64) -> i32 {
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
pub unsafe extern "C" fn qb_df_set_num(df: i32, row: i64, p: *const u8, l: i64, v: f64) -> i32 {
    let c = unsafe { text(p, l) };
    run(0, |_| with_mut(df, |f| f.set_num(row, c.trim(), v)).map(|()| 1))
}

/// Sets a text cell in place (an empty text makes it missing); 1 when done.
///
/// # Safety
/// `p` readable for `l` bytes, `vp` for `vl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_df_set_text(df: i32, row: i64, p: *const u8, l: i64, vp: *const u8, vl: i64) -> i32 {
    let (c, v) = unsafe { (text(p, l), text(vp, vl)) };
    run(0, |_| with_mut(df, |f| f.set_text(row, c.trim(), &v)).map(|()| 1))
}
