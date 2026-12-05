//! Best-effort scan of a program for `OPEN "name" ...` with a string literal, to warn when
//! the file is not in the bundle. It is not a parser: names built at run time are not seen.

/// One `OPEN` of a file by a literal name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRef {
    pub line: usize,
    pub name: String,
    /// The program expects the file to exist (INPUT, BINARY, RANDOM or no mode);
    /// OUTPUT and APPEND create it.
    pub needs_existing: bool,
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '.'
}

/// Reads a `"..."` literal that starts at `chars[i]` (a quote). Returns the text and the
/// index after the closing quote.
fn literal(chars: &[char], i: usize) -> (String, usize) {
    let mut j = i + 1;
    let mut s = String::new();
    while j < chars.len() && chars[j] != '"' {
        s.push(chars[j]);
        j += 1;
    }
    (s, (j + 1).min(chars.len() + 1))
}

fn skip_ws(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

/// The words of `rest` outside string literals and comments, upper case.
fn words(rest: &[char]) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while i < rest.len() {
        let c = rest[i];
        if c == '"' {
            i = literal(rest, i).1;
            continue;
        }
        if c == '\'' || c == ':' {
            break;
        }
        if is_word_char(c) {
            cur.push(c.to_ascii_uppercase());
        } else if !cur.is_empty() {
            v.push(std::mem::take(&mut cur));
        }
        i += 1;
    }
    if !cur.is_empty() {
        v.push(cur);
    }
    v
}

/// `OPEN` statements of one line.
fn scan_line(line: &str, lineno: usize, out: &mut Vec<OpenRef>) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut stmt_start = true;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => {
                i = literal(&chars, i).1;
                stmt_start = false;
                continue;
            }
            '\'' => return,
            ':' => {
                stmt_start = true;
                i += 1;
                continue;
            }
            _ => {}
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if is_word_char(c) {
            let start = i;
            while i < chars.len() && is_word_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect::<String>().to_ascii_uppercase();
            if word == "REM" && stmt_start {
                return;
            }
            // THEN / ELSE start a statement as well
            let begins = stmt_start || word == "THEN" || word == "ELSE";
            if word == "THEN" || word == "ELSE" {
                stmt_start = true;
                continue;
            }
            stmt_start = false;
            if word == "OPEN" && begins {
                let (found, next) = open_statement(&chars, i);
                if let Some((name, needs_existing)) = found {
                    out.push(OpenRef { line: lineno, name, needs_existing });
                }
                i = next;
            }
            continue;
        }
        stmt_start = false;
        i += 1;
    }
}

/// Reads what follows `OPEN`. Returns the literal name and whether the file must exist.
fn open_statement(chars: &[char], after_open: usize) -> (Option<(String, bool)>, usize) {
    let i = skip_ws(chars, after_open);
    if i >= chars.len() || chars[i] != '"' {
        return (None, i);
    }
    let (first, next) = literal(chars, i);
    let j = skip_ws(chars, next);
    if j < chars.len() && chars[j] == ',' {
        // OPEN "I", #1, "name": the first literal is the mode letter
        let mode = first.trim().to_ascii_uppercase();
        let mut k = j + 1;
        // skip the file number up to the next comma
        while k < chars.len() && chars[k] != ',' && chars[k] != '"' {
            k += 1;
        }
        if k < chars.len() && chars[k] == ',' {
            k = skip_ws(chars, k + 1);
            if k < chars.len() && chars[k] == '"' {
                let (name, end) = literal(chars, k);
                let needs = matches!(mode.as_str(), "I" | "R" | "B");
                return (Some((name, needs)), end);
            }
        }
        return (None, next);
    }
    // OPEN "name" FOR mode AS #n
    let w = words(&chars[next.min(chars.len())..]);
    let mut needs = true;
    if let Some(p) = w.iter().position(|x| x == "FOR") {
        needs = !matches!(w.get(p + 1).map(String::as_str), Some("OUTPUT" | "APPEND"));
    }
    (Some((first, needs)), next)
}

/// Every `OPEN` of a literal file name in the source text.
pub fn open_refs(source: &str) -> Vec<OpenRef> {
    let mut out = Vec::new();
    for (n, line) in source.lines().enumerate() {
        scan_line(line, n + 1, &mut out);
    }
    out
}

/// How a file name is compared: QBasic ignores case and accepts both slashes.
pub fn normalize(name: &str) -> String {
    let n = name.trim().replace('\\', "/").to_ascii_lowercase();
    let mut n = n.as_str();
    while let Some(r) = n.strip_prefix("./") {
        n = r;
    }
    n.to_string()
}

/// The opened files that must exist and are not in `bundle` (paths as in qbnex.json).
pub fn missing_files(source: &str, bundle: &[String]) -> Vec<OpenRef> {
    let have: std::collections::HashSet<String> = bundle.iter().map(|p| normalize(p)).collect();
    let mut seen = std::collections::HashSet::new();
    open_refs(source)
        .into_iter()
        .filter(|r| r.needs_existing && !have.contains(&normalize(&r.name)))
        .filter(|r| seen.insert(normalize(&r.name)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(src: &str) -> Vec<(String, bool)> {
        open_refs(src).into_iter().map(|r| (r.name, r.needs_existing)).collect()
    }

    #[test]
    fn modes() {
        assert_eq!(names("OPEN \"a.dat\" FOR INPUT AS #1"), vec![("a.dat".into(), true)]);
        assert_eq!(names("open \"b.dat\" for output as #2"), vec![("b.dat".into(), false)]);
        assert_eq!(names("OPEN \"c.log\" FOR APPEND AS 1"), vec![("c.log".into(), false)]);
        assert_eq!(names("OPEN \"d.bin\" FOR BINARY AS #1"), vec![("d.bin".into(), true)]);
        assert_eq!(names("OPEN \"e.rec\" AS #1 LEN = 20"), vec![("e.rec".into(), true)]);
    }

    #[test]
    fn old_syntax() {
        assert_eq!(names("OPEN \"I\", #1, \"old.txt\""), vec![("old.txt".into(), true)]);
        assert_eq!(names("OPEN \"O\", 1, \"new.txt\""), vec![("new.txt".into(), false)]);
    }

    #[test]
    fn not_seen() {
        assert!(names("OPEN f$ FOR INPUT AS #1").is_empty());
        assert!(names("' OPEN \"a\" FOR INPUT AS #1").is_empty());
        assert!(names("REM OPEN \"a\" FOR INPUT AS #1").is_empty());
        assert!(names("PRINT \"OPEN \"\"x\"\" FOR INPUT\"").is_empty());
        assert!(names("x = REOPEN").is_empty());
    }

    #[test]
    fn after_colon_and_then() {
        let r = names("PRINT 1: OPEN \"x.txt\" FOR INPUT AS #1");
        assert_eq!(r, vec![("x.txt".into(), true)]);
        let r = names("IF a THEN OPEN \"y.txt\" FOR INPUT AS #1 ELSE OPEN \"z.txt\" FOR OUTPUT AS #2");
        assert_eq!(r, vec![("y.txt".into(), true), ("z.txt".into(), false)]);
    }

    #[test]
    fn line_numbers() {
        let r = open_refs("CLS\n\nOPEN \"a\" FOR INPUT AS #1");
        assert_eq!(r[0].line, 3);
    }

    #[test]
    fn missing() {
        let src = "OPEN \"Data\\Level1.DAT\" FOR INPUT AS #1\nOPEN \"out.txt\" FOR OUTPUT AS #2\nOPEN \"gone.dat\" FOR INPUT AS #3\nOPEN \"gone.dat\" FOR INPUT AS #4";
        let have = vec!["data/level1.dat".to_string()];
        let m = missing_files(src, &have);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].name, "gone.dat");
    }
}
