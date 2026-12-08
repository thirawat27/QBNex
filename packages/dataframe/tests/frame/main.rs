//! Data frame tests: results compared with pandas 2.3 (expected/ is made by gen_expected.py
//! from data.csv, depts.csv and iris.csv in this folder), plus the exports called directly.

use std::path::PathBuf;

use qb_dataframe::frame::{Col, Fill, Frame, Kind, parse_aggs, parse_sort, split_list};

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("frame").join(name)
}

fn load(name: &str) -> Frame {
    Frame::read_csv_file(&path(name), ',', true).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn expected(name: &str) -> Frame {
    load(&format!("expected/{name}"))
}

fn expected_text(name: &str) -> String {
    std::fs::read_to_string(path(&format!("expected/{name}"))).unwrap().replace("\r\n", "\n")
}

fn near(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Same names, kinds and values (numbers within 1e-9, NaN equal NaN).
fn same(got: &Frame, want: &Frame, what: &str) {
    assert_eq!(got.names(), want.names(), "{what}: column names");
    assert_eq!(got.nrows(), want.nrows(), "{what}: rows");
    for (n, (g, w)) in got.names().iter().zip(got.columns().iter().zip(want.columns())) {
        match (g, w) {
            (Col::Num(a), Col::Num(b)) => {
                for (i, (x, y)) in a.iter().zip(b).enumerate() {
                    assert!(near(*x, *y), "{what}: column {n} row {i}: got {x}, pandas {y}");
                }
            }
            (Col::Text(a), Col::Text(b)) => assert_eq!(a, b, "{what}: column {n}"),
            _ => panic!("{what}: column {n} is {} here and {} in pandas", g.kind(), w.kind()),
        }
    }
}

fn list(s: &str) -> Vec<String> {
    split_list(s)
}

#[test]
fn reads_quotes_commas_line_breaks_and_missing_values() {
    let d = load("data.csv");
    assert_eq!((d.nrows(), d.ncols()), (20, 9));
    assert_eq!(d.get_text(0, "name").unwrap(), "Smith, John");
    assert_eq!(d.get_text(0, "note").unwrap(), "said \"hi\"");
    assert_eq!(d.get_text(2, "note").unwrap(), "line one\nline two");
    assert_eq!(d.get_text(10, "name").unwrap(), "Kim \"KJ\" Lee");
    assert!(d.is_na(3, "age").unwrap(), "NA is missing");
    assert!(d.is_na(4, "salary").unwrap(), "null is missing");
    assert!(d.is_na(4, "city").unwrap(), "an empty field is missing");
    assert!(d.is_na(3, "note").unwrap());
    assert_eq!(d.col("age").unwrap().kind(), "number");
    assert_eq!(d.col("joined").unwrap().kind(), "text");
    assert_eq!(d.get_num(0, "salary").unwrap(), 55000.5);
    same(&d, &expected("read.csv"), "read_csv");
}

#[test]
fn csv_text_details() {
    let f = Frame::read_csv("a;b;c\r\n1;\"x;y\";2\r\n\r\n3;z;NaN\r\n", ';', true).unwrap();
    assert_eq!((f.nrows(), f.ncols()), (2, 3));
    assert_eq!(f.get_text(0, "b").unwrap(), "x;y");
    assert!(f.is_na(1, "c").unwrap());
    let g = Frame::read_csv("1,2\n3,4\n", ',', false).unwrap();
    assert_eq!(g.names(), ["col0", "col1"]);
    let dup = Frame::read_csv("x,x,\n1,2,3\n", ',', true).unwrap();
    assert_eq!(dup.names(), ["x", "x.1", "Unnamed: 2"]);
    assert!(Frame::read_csv("a,b\n\"open,1\n", ',', true).is_err(), "an open quote is an error");
    assert!(Frame::read_csv("a,b\n1,2,3\n", ',', true).is_err(), "too many fields is an error");
    // a short row is padded with missing values, a BOM is dropped
    let h = Frame::read_csv("\u{feff}a,b\n1\n", ',', true).unwrap();
    assert_eq!(h.names(), ["a", "b"]);
    assert!(h.is_na(0, "b").unwrap());
}

#[test]
fn csv_round_trip() {
    let d = load("data.csv");
    let text = d.to_csv(',');
    let back = Frame::read_csv(&text, ',', true).unwrap();
    same(&back, &d, "round trip");
    let tab = Frame::read_csv(&d.to_csv('\t'), '\t', true).unwrap();
    same(&tab, &d, "round trip with tabs");
}

#[test]
fn describe_matches_pandas() {
    let d = load("data.csv").describe().unwrap().reset_index(true).unwrap();
    same(&d, &expected("describe_data.csv"), "describe data");
    let i = load("iris.csv").describe().unwrap().reset_index(true).unwrap();
    same(&i, &expected("describe_iris.csv"), "describe iris");
}

#[test]
fn groupby_matches_pandas() {
    let d = load("data.csv");
    let aggs = parse_aggs(
        "age:mean, salary:sum, salary:mean, score:std, age:count, salary:median, age:min, age:max, city:nunique, name:first, note:first, id:size as size",
    )
    .unwrap();
    same(&d.group_by(&list("dept"), &aggs).unwrap(), &expected("groupby_dept.csv"), "groupby dept");
    let aggs = parse_aggs("salary:sum, id:count").unwrap();
    same(&d.group_by(&list("dept, city"), &aggs).unwrap(), &expected("groupby_two.csv"), "groupby two keys");
    let iris = load("iris.csv");
    let spec: Vec<String> = ["sepal_length", "sepal_width", "petal_length", "petal_width"].iter().flat_map(|c| [format!("{c}:mean"), format!("{c}:std")]).collect();
    same(&iris.group_by(&list("species"), &parse_aggs(&spec.join(", ")).unwrap()).unwrap(), &expected("groupby_iris.csv"), "groupby iris");
}

#[test]
fn groupby_errors_and_defaults() {
    let d = load("data.csv");
    assert!(d.group_by(&list("dept"), &parse_aggs("city:sum").unwrap()).is_err(), "no sum of text");
    assert!(parse_aggs("age:average").is_err());
    assert!(parse_aggs("age").is_err());
    let sizes = d.group_by(&list("dept"), &[]).unwrap();
    assert_eq!(sizes.names(), ["dept", "size"]);
    assert_eq!(sizes.get_num(0, "size").unwrap(), 7.0);
    let named = d.group_by(&list("dept"), &parse_aggs("age:max as oldest").unwrap()).unwrap();
    assert_eq!(named.names(), ["dept", "oldest"]);
}

#[test]
fn sort_matches_pandas() {
    let d = load("data.csv");
    same(&d.sort(&parse_sort("dept, age desc", false)).unwrap(), &expected("sort_multi.csv"), "sort dept, age desc");
    same(&d.sort(&parse_sort("age", false)).unwrap(), &expected("sort_age.csv"), "sort age");
    same(&d.sort(&parse_sort("salary", true)).unwrap(), &expected("sort_salary_desc.csv"), "sort salary descending");
    same(&d.sort(&parse_sort("city", false)).unwrap(), &expected("sort_city.csv"), "sort text");
}

#[test]
fn filter_matches_pandas() {
    let d = load("data.csv");
    same(&d.filter("age > 30 and city = 'Bangkok'").unwrap(), &expected("filter_a.csv"), "filter a");
    same(&d.filter("not (dept = \"HR\" or isna(salary))").unwrap(), &expected("filter_b.csv"), "filter b");
    same(&d.filter("city in ('Bangkok', 'Phuket') AND score >= 8").unwrap(), &expected("filter_c.csv"), "filter c");
    same(&d.filter("age != 34").unwrap(), &expected("filter_d.csv"), "filter d (missing is not equal)");
    same(&d.filter("salary / 1000 > 50").unwrap(), &expected("filter_e.csv"), "filter e");
}

#[test]
fn filter_keeps_labels_and_reports_mistakes() {
    let d = load("data.csv");
    let f = d.filter("dept = 'Mgmt'").unwrap();
    assert_eq!(f.label(0), "12");
    assert_eq!(f.label(1), "15");
    assert!(f.to_table(0).starts_with("    id"), "{}", f.to_table(0));
    let e = |s: &str| d.filter(s).err().map(|e| e.0).unwrap_or_default();
    assert!(e("nope > 3").contains("no column 'nope'"));
    assert!(e("age > 'x'").contains("cannot compare"));
    assert!(e("age + 1").contains("condition"));
    assert!(e("age > ").contains("end of the expression"));
    assert!(e("city = 'Bangkok").contains("closing quote"));
    assert!(e("dept = 'a' and age").contains("and"));
    assert!(e("").contains("empty"));
    assert!(e("age > 3 3").contains("unexpected"));
    // names with spaces go between backticks; the mask form takes the same rows
    let r = d.rename("salary", "monthly pay").unwrap();
    assert_eq!(r.filter("`monthly pay` > 100000").unwrap().nrows(), 2);
    let mask: Vec<bool> = (0..d.nrows()).map(|i| i % 2 == 0).collect();
    assert_eq!(d.where_mask(&mask).unwrap().nrows(), 10);
    assert!(d.where_mask(&[true]).is_err());
}

#[test]
fn deep_expressions_are_an_error_not_a_stack_overflow() {
    let d = load("data.csv");
    let n = 100_000;
    for deep in [format!("{}age > 1{}", "(".repeat(n), ")".repeat(n)), "not ".repeat(n) + "age > 1", format!("age > {}1", "-".repeat(n)),
        format!("age > {}1{}", "abs(".repeat(n), ")".repeat(n)),
    ] {
        assert!(d.filter(&deep).unwrap_err().0.contains("nested"), "{}", &deep[..20]);
    }
    let shallow = format!("{}age > 30{}", "(".repeat(20), ")".repeat(20));
    assert_eq!(shallow.len(), 48);
    assert!(d.filter(&shallow).is_ok());
}

#[test]
fn merge_matches_pandas() {
    let d = load("data.csv");
    let depts = load("depts.csv");
    let left = d.select(&list("id, name, dept")).unwrap();
    for how in ["inner", "left", "outer"] {
        let m = left.merge(&depts, &list("dept"), how).unwrap();
        same(&m, &expected(&format!("merge_{how}.csv")), &format!("merge {how}"));
    }
    assert!(left.merge(&depts, &list("dept"), "cross").is_err());
    assert!(left.merge(&depts, &list("id"), "inner").is_err(), "id is not in the other frame");
}

#[test]
fn merge_suffixes_and_two_keys() {
    let a = Frame::read_csv("k,j,v\n1,x,10\n2,y,20\n", ',', true).unwrap();
    let b = Frame::read_csv("k,j,v,w\n1,x,1,5\n2,z,2,6\n", ',', true).unwrap();
    let m = a.merge(&b, &list("k, j"), "inner").unwrap();
    assert_eq!(m.names(), ["k", "j", "v_x", "v_y", "w"]);
    assert_eq!(m.nrows(), 1);
    let o = a.merge(&b, &list("k, j"), "outer").unwrap();
    assert_eq!(o.nrows(), 3);
    assert_eq!(o.get_text(2, "j").unwrap(), "z");
}

#[test]
fn dummies_and_labels_match_pandas() {
    let d = load("data.csv");
    let sub = d.select(&list("age, dept, city")).unwrap();
    same(&sub.get_dummies(&list("dept, city"), false).unwrap(), &expected("dummies.csv"), "get_dummies");
    let all_text = sub.get_dummies(&[], false).unwrap();
    assert_eq!(all_text.ncols(), 1 + 4 + 3);
    assert_eq!(sub.get_dummies(&[], true).unwrap().ncols(), 1 + 3 + 2);
    let (enc, classes) = d.select(&list("dept")).unwrap().label_encode("dept").unwrap();
    same(&enc, &expected("label_dept.csv"), "label encode");
    assert_eq!(classes.join("\n"), expected_text("label_dept_classes.txt"));
    assert!(d.label_encode("age").is_err());
}

#[test]
fn fill_and_drop_match_pandas() {
    let d = load("data.csv");
    let nums = d.select(&list("age, salary, score")).unwrap();
    same(&nums.fillna(&Fill::Mean, &[]).unwrap(), &expected("fill_mean.csv"), "fill mean");
    same(&nums.fillna(&Fill::Median, &[]).unwrap(), &expected("fill_median.csv"), "fill median");
    let c = d.select(&list("city, dept")).unwrap();
    same(&c.fillna(&Fill::Mode, &list("city")).unwrap(), &expected("fill_mode.csv"), "fill mode");
    same(&d.dropna(&list("age, salary")).unwrap(), &expected("dropna_subset.csv"), "dropna subset");
    assert_eq!(d.dropna(&[]).unwrap().nrows(), 3, "only rows 1, 3 and 6 have every field");
}

#[test]
fn fill_values() {
    let d = load("data.csv");
    let f = d.fillna(&Fill::Value("0".into()), &[]).unwrap();
    assert_eq!(f.get_num(3, "age").unwrap(), 0.0);
    assert!(f.is_na(4, "city").unwrap(), "a number does not fill a text column unless asked");
    let g = d.fillna(&Fill::Value("Unknown".into()), &[]).unwrap();
    assert_eq!(g.get_text(4, "city").unwrap(), "Unknown");
    assert!(g.is_na(3, "age").unwrap(), "text does not fill a number column");
    assert!(d.fillna(&Fill::Value("Unknown".into()), &list("age")).is_err());
    assert!(d.fillna(&Fill::Mean, &list("city")).is_err());
    let h = d.fillna(&Fill::Value("0".into()), &list("city")).unwrap();
    assert_eq!(h.get_text(4, "city").unwrap(), "0");
    let m = d.fillna(&Fill::Mode, &list("age")).unwrap();
    assert_eq!(m.get_num(3, "age").unwrap(), 34.0, "34 occurs three times");
}

#[test]
fn compute_matches_pandas() {
    let d = load("data.csv").select(&list("id, age, salary, score")).unwrap();
    let c = d
        .compute("mix", "(age + score) / 2")
        .unwrap()
        .compute("bonus", "salary * 0.1 + 100")
        .unwrap()
        .compute("rounded", "round(salary / 7, 2)")
        .unwrap()
        .compute("power", "-score ^ 2 + age % 5")
        .unwrap()
        .compute("flag", "age > 30 and score < 8")
        .unwrap();
    same(&c, &expected("compute.csv"), "compute");
    let r = c.compute("age", "age * 2").unwrap();
    assert_eq!(r.ncols(), c.ncols(), "an existing name is replaced");
    assert_eq!(r.get_num(0, "age").unwrap(), 68.0);
    let t = d.compute("label", "'row'").unwrap();
    assert_eq!(t.get_text(0, "label").unwrap(), "row");
    assert_eq!(d.compute("m", "min(age, 30)").unwrap().get_num(0, "m").unwrap(), 30.0);
    assert!(d.compute("x", "age + 'a'").is_err());
    assert!(d.compute("x", "foo(age)").is_err());
}

#[test]
fn counts_and_unique_match_pandas() {
    let d = load("data.csv");
    same(&d.value_counts("city").unwrap(), &expected("value_counts_city.csv"), "value_counts city");
    same(&d.value_counts("dept").unwrap(), &expected("value_counts_dept.csv"), "value_counts dept");
    assert_eq!(d.unique("city").unwrap().join("\n"), expected_text("unique_city.txt"));
    assert_eq!(load("iris.csv").unique("species").unwrap(), ["setosa", "versicolor", "virginica"]);
    let nu = d.unique("age").unwrap();
    assert!(nu.contains(&"34".to_string()) && !nu.iter().any(String::is_empty));
}

#[test]
fn table_text_matches_pandas() {
    let iris = load("iris.csv");
    assert_eq!(iris.head(6).to_table(0), expected_text("table_iris_head.txt"));
    assert_eq!(iris.to_table(10), expected_text("table_iris_long.txt"));
    let d = load("data.csv").select(&list("id, age, city, salary, score")).unwrap();
    assert_eq!(d.head(8).to_table(0), expected_text("table_data.txt"));
}

#[test]
fn shape_helpers() {
    let d = load("data.csv");
    assert_eq!(d.head(3).nrows(), 3);
    assert_eq!(d.head(-18).nrows(), 2);
    assert_eq!(d.head(100).nrows(), 20);
    assert_eq!(d.tail(2).label(0), "18");
    assert_eq!(d.tail(-18).nrows(), 2);
    assert_eq!(d.tail(2).reset_index(false).unwrap().label(0), "0");
    let kept = d.tail(2).reset_index(true).unwrap();
    assert_eq!(kept.get_text(0, "index").unwrap(), "18");
    let s = d.select(&list("name, id")).unwrap();
    assert_eq!(s.names(), ["name", "id"]);
    assert_eq!(d.drop_cols(&list("name, note, joined")).unwrap().ncols(), 6);
    assert!(d.select(&list("id, id")).is_err());
    assert!(d.drop_cols(&list("zzz")).is_err());
    let r = d.rename("id", "key").unwrap();
    assert_eq!(r.names()[0], "key");
    assert!(d.rename("id", "age").is_err());
    assert!(d.rename("nope", "x").is_err());
    let dd = Frame::read_csv("a,b\n1,x\n1,x\n2,x\n1,y\n", ',', true).unwrap();
    assert_eq!(dd.drop_duplicates(&[]).unwrap().nrows(), 3);
    assert_eq!(dd.drop_duplicates(&list("b")).unwrap().nrows(), 2);
    assert_eq!(Frame::read_csv("a,b\n", ',', true).unwrap().to_table(0), "Empty DataFrame\nColumns: [a, b]\nIndex: []");
    assert_eq!(list("a, `b, c` , d"), ["a", "b, c", "d"]);
}

#[test]
fn concat_and_astype() {
    let d = load("data.csv");
    let both = d.head(2).concat(&d.tail(3)).unwrap();
    assert_eq!(both.nrows(), 5);
    assert_eq!(both.get_text(2, "name").unwrap(), "Lek");
    let reordered = d.tail(1).select(&d.names().iter().rev().cloned().collect::<Vec<_>>()).unwrap();
    assert_eq!(d.head(1).concat(&reordered).unwrap().nrows(), 2, "column order does not matter");
    assert!(d.head(1).concat(&d.select(&list("id")).unwrap()).is_err());
    let text = d.astype("age", Kind::Text).unwrap();
    assert_eq!(text.col("age").unwrap().kind(), "text");
    assert_eq!(text.get_text(0, "age").unwrap(), "34");
    assert!(text.is_na(3, "age").unwrap());
    assert!(text.head(1).concat(&d.head(1)).is_err(), "text and number do not mix");
    let back = text.astype("age", Kind::Number).unwrap();
    assert_eq!(back.get_num(0, "age").unwrap(), 34.0);
    assert!(d.astype("name", Kind::Number).is_err());
    let coerced = d.astype("name", Kind::Coerce).unwrap();
    assert!(coerced.is_na(0, "name").unwrap());
}

#[test]
fn cells_and_plain_values() {
    let mut d = load("data.csv").select(&list("id, name, age")).unwrap();
    d.set_num(1, "age", 99.0).unwrap();
    d.set_text(1, "name", "Zed").unwrap();
    assert_eq!(d.get_num(1, "age").unwrap(), 99.0);
    assert_eq!(d.get_text(1, "name").unwrap(), "Zed");
    d.set_text(1, "name", "").unwrap();
    assert!(d.is_na(1, "name").unwrap());
    assert!(d.set_num(1, "name", 1.0).is_err());
    assert!(d.set_text(1, "age", "x").is_err());
    assert!(d.get_num(20, "age").is_err());
    assert!(d.get_num(-1, "age").is_err());
    assert!(d.get_num(0, "name").is_err());
    assert_eq!(d.get_text(0, "age").unwrap(), "34");

    let (ncols, t) = d.to_matrix(&list("id, age")).unwrap();
    assert_eq!((ncols, t.len()), (2, 40));
    assert_eq!(&t[0..4], &[1.0, 34.0, 2.0, 99.0]);
    assert!(t[7].is_nan(), "a missing value is NaN in the matrix");
    assert_eq!(d.to_matrix(&[]).unwrap().0, 2, "all number columns");
    assert!(d.to_matrix(&list("name")).is_err());
    let col = d.column_values("age").unwrap();
    assert_eq!(col.len(), 20);
    assert!(d.column_values("name").is_err());

    let back = d.set_column("age2", &(0..20).map(f64::from).collect::<Vec<_>>()).unwrap();
    assert_eq!(back.get_num(5, "age2").unwrap(), 5.0);
    assert!(d.set_column("x", &[0.0; 3]).is_err());

    let m = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let f = Frame::from_matrix(&[2, 3], &m, &list("a, b, c")).unwrap();
    assert_eq!((f.nrows(), f.ncols()), (2, 3));
    assert_eq!(f.get_num(1, "b").unwrap(), 5.0);
    assert_eq!(Frame::from_matrix(&[2, 3], &m, &[]).unwrap().names(), ["col0", "col1", "col2"]);
    assert!(Frame::from_matrix(&[2, 3], &m, &list("a, b")).is_err());
    assert!(Frame::from_matrix(&[2, 2], &m, &[]).is_err());
    assert!(Frame::from_matrix(&[1, 2, 3], &m, &[]).is_err());
    let v = Frame::from_matrix(&[2], &[1.0, 2.0], &list("only")).unwrap();
    assert_eq!(v.nrows(), 2);
}

#[test]
fn doc_example() {
    let nl = "\n";
    let text = format!("name,age,city,salary{nl}Ann,34,Bangkok,50000{nl}Bob,28,Phuket,42000{nl}Cat,,Bangkok,61000.5{nl}Dan,45,Bangkok,{nl}");
    let df = Frame::read_csv(&text, ',', true).unwrap();
    let mut out = vec![df.to_table(10)];
    out.push(df.filter("age > 30 and city = 'Bangkok'").unwrap().to_table(10));
    out.push(df.group_by(&list("city"), &parse_aggs("salary:mean, name:count").unwrap()).unwrap().to_table(10));
    let filled = df.fillna(&Fill::Median, &list("age")).unwrap().fillna(&Fill::Mean, &list("salary")).unwrap();
    out.push(filled.to_table(10));
    out.push(df.describe().unwrap().to_table(10));
    // the same text is in the dataframe section of the standard library manual
    let want = "  name   age     city   salary
0  Ann  34.0  Bangkok  50000.0
1  Bob  28.0   Phuket  42000.0
2  Cat   NaN  Bangkok  61000.5
3  Dan  45.0  Bangkok      NaN
--
  name  age     city   salary
0  Ann   34  Bangkok  50000.0
3  Dan   45  Bangkok      NaN
--
      city  salary_mean  name_count
0  Bangkok     55500.25           3
1   Phuket     42000.00           1
--
  name  age     city        salary
0  Ann   34  Bangkok  50000.000000
1  Bob   28   Phuket  42000.000000
2  Cat   34  Bangkok  61000.500000
3  Dan   45  Bangkok  51000.166667
--
             age        salary
count   3.000000      3.000000
mean   35.666667  51000.166667
std     8.621678   9539.654086
min    28.000000  42000.000000
25%    31.000000  46000.000000
50%    34.000000  50000.000000
75%    39.500000  55500.250000
max    45.000000  61000.500000";
    assert_eq!(out.join("\n--\n"), want);
}

// ------------------------------------------------------------ the exports

mod exports {
    use super::*;
    use qb_dataframe::ffi::*;

    fn result() -> String {
        let n = qb_df_result_len();
        let mut buf = vec![0u8; n as usize];
        unsafe { qb_df_result_copy(buf.as_mut_ptr(), n) };
        String::from_utf8(buf).unwrap()
    }

    fn error() -> String {
        let n = qb_df_error_len();
        let mut buf = vec![0u8; n as usize];
        unsafe { qb_df_error_copy(buf.as_mut_ptr(), n) };
        String::from_utf8(buf).unwrap()
    }

    fn csv(name: &str) -> i32 {
        let p = path(name).to_string_lossy().into_owned();
        unsafe { qb_df_read_csv(p.as_ptr(), p.len() as i64, std::ptr::null(), 0, 1) }
    }

    fn on(f: unsafe extern "C" fn(i32, *const u8, i64) -> i32, df: i32, s: &str) -> i32 {
        unsafe { f(df, s.as_ptr(), s.len() as i64) }
    }

    fn text_of(f: unsafe extern "C" fn(i32, *const u8, i64) -> i64, df: i32, s: &str) -> String {
        let n = unsafe { f(df, s.as_ptr(), s.len() as i64) };
        assert!(n >= 0, "{}", error());
        result()
    }

    #[test]
    fn a_whole_session() {
        let df = csv("data.csv");
        assert!(df > 0);
        assert_eq!((qb_df_rows(df), qb_df_cols(df)), (20, 9));
        assert!(qb_df_names(df) > 0);
        assert_eq!(result(), "id, name, age, city, dept, salary, score, joined, note");
        assert!(qb_df_name(df, 2) > 0);
        assert_eq!(result(), "age");
        assert!(qb_df_name(df, 99) < 0 && error().contains("outside"));
        assert_eq!(text_of(qb_df_type_of, df, "city"), "text");
        assert_eq!(text_of(qb_df_type_of, df, "age"), "number");

        let adults = on(qb_df_filter, df, "age > 30 and city = 'Bangkok'");
        assert_eq!(qb_df_rows(adults), 5);
        let sorted = unsafe { qb_df_sort(adults, b"salary".as_ptr(), 6, 1) };
        assert!(sorted > 0);
        let n = qb_df_str(sorted, 0);
        assert!(n > 0);
        assert!(result().contains("Bangkok"));
        assert_eq!(unsafe { qb_df_get_num(sorted, 0, b"id".as_ptr(), 2) }, 13.0);

        let g = unsafe { qb_df_group_by(df, b"dept".as_ptr(), 4, b"salary:mean, id:size".as_ptr(), 20) };
        assert!(g > 0, "{}", error());
        assert_eq!(qb_df_rows(g), 4);
        assert_eq!(text_of(qb_df_unique, g, "dept"), "Eng\nHR\nMgmt\nSales");

        let nums = on(qb_df_select, df, "age, salary, score");
        let filled = unsafe { qb_df_fillna(nums, b"mean".as_ptr(), 4, std::ptr::null(), 0) };
        let vals = text_of(qb_df_values, filled, "");
        assert!(vals.starts_with("20, 3\n"), "{vals}");
        let names = "age, salary, score";
        let back = unsafe { qb_df_from_values(vals.as_ptr(), vals.len() as i64, names.as_ptr(), names.len() as i64) };
        assert!(back > 0, "{}", error());
        assert_eq!(qb_df_rows(back), 20);

        let enc = on(qb_df_label_encode, df, "dept");
        assert!(enc > 0);
        assert_eq!(result(), "Eng\nHR\nMgmt\nSales");
        assert_eq!(unsafe { qb_df_get_num(enc, 1, b"dept".as_ptr(), 4) }, 1.0);

        assert_eq!(unsafe { qb_df_set_num(df, 0, b"age".as_ptr(), 3, 40.0) }, 1);
        assert_eq!(unsafe { qb_df_get_num(df, 0, b"age".as_ptr(), 3) }, 40.0);
        assert_eq!(unsafe { qb_df_is_na(df, 3, b"age".as_ptr(), 3) }, 1);
        assert_eq!(unsafe { qb_df_set_text(df, 0, b"name".as_ptr(), 4, b"Zed".as_ptr(), 3) }, 1);
        assert!(unsafe { qb_df_get_text(df, 0, b"name".as_ptr(), 4) } > 0);
        assert_eq!(result(), "Zed");
        assert!(unsafe { qb_df_set_num(df, 0, b"name".as_ptr(), 4, 1.0) } == 0 && error().contains("text"));

        let depts = csv("depts.csv");
        let m = unsafe { qb_df_merge(df, depts, b"dept".as_ptr(), 4, b"left".as_ptr(), 4) };
        assert!(m > 0, "{}", error());
        assert_eq!(qb_df_cols(m), 11);
        let both = qb_df_concat(df, df);
        assert_eq!(qb_df_rows(both), 40);
        let d = unsafe { qb_df_get_dummies(df, b"dept".as_ptr(), 4, 0) };
        assert_eq!(qb_df_cols(d), 9 - 1 + 4);
        let ds = qb_df_describe(df);
        assert!(ds > 0 && qb_df_str(ds, 0) > 0);
        assert!(result().starts_with("       "));
        assert!(result().contains("25%"));
        let vc = on(qb_df_value_counts, df, "dept");
        assert_eq!(unsafe { qb_df_get_num(vc, 0, b"count".as_ptr(), 5) }, 7.0);

        assert!(unsafe { qb_df_csv_text(df, std::ptr::null(), 0) } > 0);
        assert!(result().starts_with("id,name,age"));
        let again = unsafe { qb_df_from_csv_text(result().as_ptr(), result().len() as i64, std::ptr::null(), 0, 1) };
        assert_eq!(qb_df_rows(again), 20);

        for h in [df, adults, sorted, g, nums, filled, back, enc, depts, m, both, d, ds, vc, again] {
            qb_df_free(h);
        }
        assert_eq!(qb_df_rows(df), -1);
        assert!(error().contains("not a frame"));
    }

    #[test]
    fn mistakes_come_back_as_messages() {
        let df = csv("data.csv");
        assert_eq!(on(qb_df_filter, df, "bogus > 1"), 0);
        assert!(error().contains("no column 'bogus'"), "{}", error());
        // a call that gets the 0 of a failed call keeps the message that explains it
        assert_eq!(on(qb_df_select, 0, "id"), 0);
        assert!(error().contains("no column 'bogus'"), "{}", error());
        assert_eq!(csv("missing-file.csv"), 0);
        assert!(error().contains("cannot read"), "{}", error());
        assert_eq!(unsafe { qb_df_astype(df, b"age".as_ptr(), 3, b"date".as_ptr(), 4) }, 0);
        assert!(error().contains("unknown type"));
        let t = qb_df_head(df, 3);
        assert_eq!(qb_df_rows(t), 3);
        assert_eq!(qb_df_rows(qb_df_tail(df, 4)), 4);
        assert!(error().is_empty(), "a call that works clears the message");
        let semi = unsafe { qb_df_from_csv_text(b"a;b\n1;2\n".as_ptr(), 8, b";".as_ptr(), 1, 1) };
        assert_eq!(qb_df_cols(semi), 2);
        let tab = unsafe { qb_df_from_csv_text(b"a\tb\n1\t2\n".as_ptr(), 8, b"tab".as_ptr(), 3, 1) };
        assert_eq!(qb_df_cols(tab), 2);
        assert_eq!(unsafe { qb_df_from_csv_text(b"a,b\n1,2\n".as_ptr(), 8, b"ab".as_ptr(), 2, 1) }, 0);
    }

    #[test]
    fn save_and_read_a_file() {
        let df = csv("data.csv");
        let file = std::env::temp_dir().join(format!("qb-df-{}.csv", std::process::id()));
        let p = file.to_string_lossy().into_owned();
        assert_eq!(unsafe { qb_df_save_csv(df, p.as_ptr(), p.len() as i64, std::ptr::null(), 0) }, 1);
        let back = unsafe { qb_df_read_csv(p.as_ptr(), p.len() as i64, std::ptr::null(), 0, 1) };
        assert_eq!(qb_df_rows(back), 20);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn the_mask_form_and_columns() {
        let df = csv("data.csv");
        let age = text_of(qb_df_column_values, df, "age");
        assert!(age.starts_with("20\n"), "{age}");
        let m = unsafe { qb_df_compute(df, b"old".as_ptr(), 3, b"age > 40".as_ptr(), 8) };
        let mask = text_of(qb_df_column_values, m, "old");
        let rows = on(qb_df_where_values, df, &mask);
        assert_eq!(qb_df_rows(rows), 5);
        let w = unsafe { qb_df_set_column_values(df, b"age_copy".as_ptr(), 8, age.as_ptr(), age.len() as i64) };
        assert_eq!(qb_df_cols(w), 10);
        assert_eq!(unsafe { qb_df_get_num(w, 0, b"age_copy".as_ptr(), 8) }, unsafe { qb_df_get_num(df, 0, b"age".as_ptr(), 3) });
        // a mask of the wrong length is an error, not a panic
        assert_eq!(on(qb_df_where_values, df, "2\n1, 0\n"), 0);
        assert!(error().contains("mask"), "{}", error());
        assert_eq!(on(qb_df_where_values, df, "bad text"), 0);
        assert!(qb_dataframe::qb_dataframe_abi() == 1);
    }
}
