//! CSV text to frames and back (RFC 4180: quoted fields, doubled quotes, line breaks inside quotes).

use super::{Col, Frame, fmt_num, parse_number};
use crate::{DfError, Result, bail};

/// The delimiter named by `spec`: empty is a comma; `tab` or `\t` is a tab; otherwise one character.
pub fn delimiter(spec: &str) -> Result<char> {
    match spec {
        "" => Ok(','),
        "tab" | "\\t" | "\t" => Ok('\t'),
        s if s.chars().count() == 1 => Ok(s.chars().next().unwrap_or(',')),
        s => bail!("the delimiter must be one character (or \"tab\"), not '{s}'"),
    }
}

/// Texts that mean "no value" in a data file (the same list pandas uses).
fn is_missing_token(s: &str) -> bool {
    matches!(
        s,
        "" | "NA" | "NaN" | "nan" | "null" | "NULL" | "N/A" | "n/a" | "#N/A" | "#NA" | "#N/A N/A" | "<NA>" | "None" | "-NaN" | "-nan" | "1.#IND" | "-1.#IND" | "1.#QNAN" | "-1.#QNAN"
    )
}

/// Splits CSV text into records of fields; blank lines are skipped.
fn records(text: &str, delim: char) -> Result<Vec<Vec<String>>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quote = false;
    // a record that has had a quote or a delimiter is not a blank line
    let mut touched = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quote {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quote = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => {
                in_quote = true;
                touched = true;
            }
            c if c == delim => {
                row.push(std::mem::take(&mut field));
                touched = true;
            }
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                if touched || !field.is_empty() {
                    row.push(std::mem::take(&mut field));
                    out.push(std::mem::take(&mut row));
                }
                touched = false;
            }
            c => field.push(c),
        }
    }
    if in_quote {
        bail!("the CSV text ends inside a quoted field (a quote is not closed)");
    }
    if touched || !field.is_empty() {
        row.push(field);
        out.push(row);
    }
    Ok(out)
}

/// Reads CSV text. Columns where every value is a number (or missing) become number columns,
/// the others text; an empty field and the texts NA, NaN, null, N/A, None are missing.
pub fn parse(text: &str, delim: char, header: bool) -> Result<Frame> {
    let mut recs = records(text, delim)?;
    if recs.is_empty() {
        bail!("the CSV text is empty");
    }
    let width = recs.iter().map(Vec::len).max().unwrap_or(0);
    let mut names: Vec<String> = if header {
        let h = recs.remove(0);
        if recs.iter().any(|r| r.len() > h.len()) {
            let bad = recs.iter().position(|r| r.len() > h.len()).unwrap_or(0);
            bail!("data row {} has {} fields but the header has {}", bad + 1, recs[bad].len(), h.len());
        }
        h
    } else {
        (0..width).map(|i| format!("col{i}")).collect()
    };
    for (i, n) in names.iter_mut().enumerate() {
        if n.is_empty() {
            *n = format!("Unnamed: {i}");
        }
    }
    // repeated names get .1, .2 like pandas
    for i in 1..names.len() {
        if names[..i].contains(&names[i]) {
            let base = names[i].clone();
            let mut k = 1;
            while names.contains(&format!("{base}.{k}")) {
                k += 1;
            }
            names[i] = format!("{base}.{k}");
        }
    }
    let rows = recs.len();
    let mut cols = Vec::with_capacity(names.len());
    for j in 0..names.len() {
        let cell = |r: usize| recs[r].get(j).map(String::as_str).unwrap_or("");
        let numeric = (0..rows).all(|r| {
            let s = cell(r);
            is_missing_token(s) || parse_number(s).is_some()
        });
        cols.push(if numeric {
            Col::Num((0..rows).map(|r| if is_missing_token(cell(r)) { f64::NAN } else { parse_number(cell(r)).unwrap_or(f64::NAN) }).collect())
        } else {
            Col::Text((0..rows).map(|r| (!is_missing_token(cell(r))).then(|| cell(r).to_string())).collect())
        });
    }
    let mut f = Frame::new(names, cols)?;
    f.nrows = rows;
    Ok(f)
}

fn quote(s: &str, delim: char, out: &mut String) {
    if s.contains(delim) || s.contains(['"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        out.push('"');
        out.push_str(&s.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(s);
    }
}

impl Frame {
    /// The frame as CSV text with a header row (missing values are empty fields).
    pub fn to_csv(&self, delim: char) -> String {
        let mut out = String::new();
        for (i, n) in self.names.iter().enumerate() {
            if i > 0 {
                out.push(delim);
            }
            quote(n, delim, &mut out);
        }
        out.push('\n');
        for r in 0..self.nrows {
            for (j, c) in self.cols.iter().enumerate() {
                if j > 0 {
                    out.push(delim);
                }
                match c {
                    Col::Num(v) => out.push_str(&fmt_num(v[r])),
                    Col::Text(v) => {
                        if let Some(s) = &v[r] {
                            quote(s, delim, &mut out);
                        }
                    }
                }
            }
            out.push('\n');
        }
        out
    }

    pub fn read_csv(text: &str, delim: char, header: bool) -> Result<Frame> {
        parse(text, delim, header)
    }

    pub fn read_csv_file(path: &std::path::Path, delim: char, header: bool) -> Result<Frame> {
        let bytes = std::fs::read(path).map_err(|e| DfError(format!("cannot read {}: {e}", path.display())))?;
        parse(&String::from_utf8_lossy(&bytes), delim, header)
    }

    pub fn save_csv(&self, path: &std::path::Path, delim: char) -> Result<()> {
        std::fs::write(path, self.to_csv(delim)).map_err(|e| DfError(format!("cannot write {}: {e}", path.display())))
    }
}
