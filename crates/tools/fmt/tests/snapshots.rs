//! The formatter's exact output for a few programs, kept as insta snapshots in
//! tests/snapshots. corpus.rs checks that formatting keeps the program; these
//! catch any change in how it looks. After an intended change, review the new
//! output with `cargo insta review` (or rerun with INSTA_UPDATE=always and read
//! the diff) before committing it.

use qb_fmt::{KeywordCase, Options, format};

/// Untidy source: mixed case, uneven indentation and spacing, nested blocks,
/// line labels, comments, a TYPE (named with a word that is not a keyword: with
/// `TYPE point` the parser sees the POINT function and no block), a SELECT CASE
/// and a single-line IF.
const MESSY: &str = r#"' bouncing totals
dim shared total as long
type vec2
  x as single
y as single
end type
declare sub report(n%)
  dim p as vec2
p.x=1.5:p.y=-2
for i%=1 to 3
if i% mod 2=0 then
print "even";i%
  else
print "odd";i%
end if
next i%
select case total
case 0:print "zero"
case 1 to 9
   print "small"
case else
print "big"
end select
do while total<10
total=total+1
loop
if total>5 then print "done" else print "not yet"
gosub tail
end
tail:
   rem the end
return
sub report(n%)
for j%=1 to n%:print j%;:next
print
end sub
function twice&(v&)
twice&=v&*2
end function
"#;

fn opts(keyword_case: KeywordCase) -> Options {
    Options { keyword_case, ..Options::default() }
}

#[test]
fn messy_program_upper() {
    insta::assert_snapshot!(format(MESSY, &opts(KeywordCase::Upper)));
}

#[test]
fn messy_program_lower() {
    insta::assert_snapshot!(format(MESSY, &opts(KeywordCase::Lower)));
}

#[test]
fn messy_program_tabs() {
    let o = Options { indent: "\t".into(), ..Options::default() };
    insta::assert_snapshot!(format(MESSY, &o));
}

#[test]
fn bench_programs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine/exec/benches/bas");
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
    names.sort();
    for path in names {
        let text = std::fs::read_to_string(&path).unwrap();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        insta::assert_snapshot!(format!("bench_{name}"), format(&text, &Options::default()));
    }
}
