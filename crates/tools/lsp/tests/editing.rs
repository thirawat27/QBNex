//! Signature help, rename, highlights, folding and workspace symbols.

use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request, RequestId};
use lsp_types::Position;
use qb_lsp::{Server, path_to_uri, uri_to_path};
use serde_json::{Value, json};

/// A workspace folder with files, removed at the end.
struct Workspace {
    dir: PathBuf,
    server: Server,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Workspace {
    fn new(name: &str, files: &[(&str, &str)]) -> Workspace {
        let dir = std::env::temp_dir().join(format!("qb-lsp-editing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in files {
            let p = dir.join(file);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let mut server = Server::new();
        server.set_roots(vec![dir.clone()]);
        Workspace { dir, server }
    }

    fn uri(&self, file: &str) -> String {
        path_to_uri(&self.dir.join(file))
    }

    fn text(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.join(file)).unwrap()
    }

    /// The position of the `n`th (0-based) `what` in a file.
    fn find(&self, file: &str, what: &str, n: usize) -> Position {
        find(&self.text(file), what, n)
    }

    /// Every file after renaming the name at the `n`th `what`, or the reason against it.
    fn rename(&self, (file, what, n): (&str, &str, usize), new: &str) -> Result<Vec<(String, String)>, String> {
        let edit = self.server.rename(&self.uri(file), self.find(file, what, n), new)?;
        let mut out = Vec::new();
        for (uri, edits) in edit["changes"].as_object().unwrap() {
            let path = uri_to_path(uri).unwrap();
            let name = path.strip_prefix(&self.dir).unwrap_or(Path::new("?")).to_string_lossy().replace('\\', "/");
            out.push((name.clone(), apply(&self.text(&name), edits)));
        }
        out.sort();
        Ok(out)
    }

    fn error(&self, at: (&str, &str, usize), new: &str) -> String {
        match self.rename(at, new) {
            Ok(v) => panic!("{at:?} to {new} was not refused: {v:?}"),
            Err(e) => e,
        }
    }
}

fn find(text: &str, what: &str, n: usize) -> Position {
    let (at, _) = text.match_indices(what).nth(n).unwrap_or_else(|| panic!("no {what:?} {n}"));
    let line = text[..at].matches('\n').count();
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    Position { line: line as u32, character: text[start..at].encode_utf16().count() as u32 }
}

/// Applies text edits (all on lines of ASCII text before the edit).
fn apply(text: &str, edits: &Value) -> String {
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    let mut edits: Vec<&Value> = edits.as_array().unwrap().iter().collect();
    edits.sort_by_key(|e| std::cmp::Reverse((e["range"]["start"]["line"].as_u64(), e["range"]["start"]["character"].as_u64())));
    for e in edits {
        let at = |p: &str, k: &str| e["range"][p][k].as_u64().unwrap() as usize;
        assert_eq!(at("start", "line"), at("end", "line"));
        lines[at("start", "line")].replace_range(at("start", "character")..at("end", "character"), e["newText"].as_str().unwrap());
    }
    lines.join("\n")
}

/// Renames in a program of one file.
fn one(text: &str, at: (&str, usize), new: &str) -> Result<String, String> {
    let name = format!("one-{:?}-{}", std::thread::current().id(), text.len()).replace(['(', ')'], "");
    let w = Workspace::new(&name, &[("a.bas", text)]);
    w.rename(("a.bas", at.0, at.1), new).map(|v| v.into_iter().next().map_or_else(|| text.to_string(), |(_, t)| t))
}

#[test]
fn renames_only_what_means_the_same() {
    // the parameter, not the variable of the main module; comments and strings stay
    let src = "count = 1 ' count\nPRINT \"count\"; count\nSUB s (count AS LONG)\nPRINT count\nEND SUB\ns count\n";
    let want = "count = 1 ' count\nPRINT \"count\"; count\nSUB s (total AS LONG)\nPRINT total\nEND SUB\ns count\n";
    assert_eq!(one(src, ("count", 5), "total").unwrap(), want);
    let want = "total = 1 ' count\nPRINT \"count\"; total\nSUB s (count AS LONG)\nPRINT count\nEND SUB\ns total\n";
    assert_eq!(one(src, ("count", 0), "total").unwrap(), want);
    // every occurrence keeps its own type suffix, also when the new name is given with one
    let src = "DIM a$\na$ = \"x\"\nPRINT a$\n";
    assert_eq!(one(src, ("a$", 1), "b").unwrap(), "DIM b$\nb$ = \"x\"\nPRINT b$\n");
    assert_eq!(one(src, ("a$", 1), "b$").unwrap(), "DIM b$\nb$ = \"x\"\nPRINT b$\n");
    // a FUNCTION with its result, and its DECLARE
    let src = "DECLARE FUNCTION Twice% (n)\nPRINT Twice%(2)\nFUNCTION Twice% (n)\nTwice% = n * 2\nEND FUNCTION\n";
    assert_eq!(one(src, ("Twice", 1), "Double2").unwrap(), src.replace("Twice", "Double2"));
    // a shared variable in the procedures too, a label with its jumps
    let src = "DIM SHARED hits AS LONG\nagain:\nGOSUB again\nSUB s\nhits = hits + 1\nEND SUB\n";
    assert_eq!(one(src, ("hits", 0), "score").unwrap(), src.replace("hits", "score"));
    assert_eq!(one(src, ("again", 1), "retry").unwrap(), src.replace("again", "retry"));
    // only the letter case
    assert_eq!(one(src, ("hits", 1), "Hits").unwrap(), src.replace("hits", "Hits"));
}

#[test]
fn renames_members_and_methods() {
    let src = "TYPE Box\nwide AS LONG\nEND TYPE\nTYPE Car\nwide AS LONG\nEND TYPE\nDIM b AS Box, c AS Car, q(3) AS Box\nb.wide = 1\nc.wide = 2\nq(1).wide = 3\nb.Show\nBox_Show b\nSUB Box_Show (x AS Box)\nPRINT x.wide\nEND SUB\n";
    let got = one(src, ("wide", 2), "breadth").unwrap();
    assert_eq!(got.matches("breadth").count(), 4, "{got}");
    assert!(got.contains("c.wide = 2") && got.contains("q(1).breadth") && got.contains("x.breadth"), "{got}");
    // a procedure and what method syntax calls it, from either side
    let want = src.replace("Box_Show", "Box_Print2").replace("b.Show", "b.Print2");
    assert_eq!(one(src, ("Box_Show", 0), "Box_Print2").unwrap(), want);
    assert_eq!(one(src, ("Show", 0), "Print2").unwrap(), want);
    // with a type suffix
    let typed = "TYPE Box\nwide AS LONG\nEND TYPE\nDIM b AS Box\nPRINT b.Size&(1); b.Size(2); b.wide&\nFUNCTION Box_Size& (x AS Box, n)\nBox_Size& = x.wide& * n\nEND FUNCTION\n";
    assert_eq!(one(typed, ("Size&", 0), "Area").unwrap(), typed.replace("Size", "Area"));
    let w = Workspace::new("typed", &[("a.bas", typed)]);
    assert_eq!(w.server.definition(&w.uri("a.bas"), w.find("a.bas", "Size&", 0)).len(), 1);
    assert!(w.server.hover(&w.uri("a.bas"), w.find("a.bas", "Size&", 0)).is_some());
    assert_eq!(one(typed, ("wide", 0), "w2").unwrap(), typed.replace("wide", "w2"));
    let e = one(src, ("Box_Show", 0), "ShowBox").unwrap_err();
    assert!(e.contains("must start with BOX_"), "{e}");
    let e = one(src, ("Box", 0), "Crate").unwrap_err();
    assert!(e.contains("through the name of the TYPE"), "{e}");
    let e = one(src, ("Box", 0), "List").unwrap_err();
    assert!(e.contains("standard library"), "{e}");
    let e = one(src, ("wide", 0), "Show").unwrap_err();
    assert!(e.contains("BOX_SHOW"), "{e}");
    // a TYPE without methods
    let plain = src.replace("b.Show\n", "");
    let got = one(&plain, ("Box", 0), "Crate").unwrap();
    assert!(got.contains("TYPE Crate") && got.contains("q(3) AS Crate") && got.contains("(x AS Crate)") && got.contains("SUB Box_Show"), "{got}");
}

#[test]
fn renames_in_classes() {
    let src = "CLASS Animal\nage AS LONG\nMETHOD Speak ()\nPRINT ME.age\nEND METHOD\nEND CLASS\nCLASS Dog EXTENDS Animal\ntail AS LONG\nEND CLASS\nDIM d AS Dog\nd.age = 3\nd.Speak\n";
    assert_eq!(one(src, ("age", 0), "years").unwrap(), src.replace("age", "years"));
    assert_eq!(one(src, ("Speak", 1), "Talk").unwrap(), src.replace("Speak", "Talk"));
    // a member of the class that extends it
    assert!(one(src, ("age", 0), "tail").unwrap_err().contains("has a member"));
    assert!(one(src, ("ME", 2), "it").is_err());
    // a method that the other class has again
    let both = src.replace("tail AS LONG\n", "tail AS LONG\nMETHOD Speak ()\nEND METHOD\n");
    assert!(one(&both, ("Speak", 0), "Talk").unwrap_err().contains("by hand"));
}

#[test]
fn refuses_names_that_change_the_program() {
    let src = "DIM SHARED total AS LONG\nFOR i = 1 TO 3\nPRINT total; LEFT$(\"a\", 1); Path_Join$(\"a\", \"b\")\nNEXT\nSUB s\nPRINT sum\nEND SUB\n10 GOTO 10\n";
    for bad in ["", "1a", "a b", "a.b", "a_", "_a", "x%", "END", "print", "é", "QBNexLib_x"] {
        assert!(one(src, ("total", 0), bad).is_err(), "{bad:?}");
    }
    // used already: in the main module, by a SUB, and in a SUB that would then see it
    for taken in ["i", "I", "s", "sum"] {
        let e = one(src, ("total", 0), taken).unwrap_err();
        assert!(e.contains("is used already (a.bas, line"), "{taken}: {e}");
    }
    // a name of the main module alone does not reach the SUB
    assert_eq!(one(src, ("i =", 0), "sum").unwrap(), src.replace("i = 1", "sum = 1"));
    assert!(one(src, ("i =", 0), "Path_Join").unwrap_err().contains("standard library"));
    for (at, why) in [("LEFT$", "word of the language"), ("PRINT", "word of the language"), ("Path_Join", "standard library"), ("10 GOTO", "line number")] {
        let e = one(src, (at, 0), "other").unwrap_err();
        assert!(e.contains(why), "{at}: {e}");
    }
    // `left` can be a variable, `left$` cannot
    assert!(one("a$ = \"x\"\n", ("a$", 0), "left").unwrap_err().contains("word of the language"));
    assert!(one("a% = 1\n", ("a%", 0), "left").is_ok());
    // a name of the compiler that the editor's table lacks
    assert!(one("_DEFINE A-C AS LONG\n", ("_DEFINE", 0), "x").unwrap_err().contains("belongs to the language"));
    // names in an external library belong to it
    let lib = "DECLARE LIBRARY\nSUB puts (s AS STRING)\nEND DECLARE\nputs \"x\"\n";
    assert!(one(lib, ("puts", 1), "say").unwrap_err().contains("external library"));
    // the first letter gives the type
    assert!(one("_DEFINE A-C AS LONG\na = 1\n", ("a =", 0), "x").unwrap_err().contains("DEFINT"));
    let def = "DEFINT I-K\nDEFSTR S\ni = 1\nPRINT i\nDIM k AS LONG\nk = 1\n";
    assert!(one(def, ("i =", 0), "n").unwrap_err().contains("DEFINT"));
    assert_eq!(one(def, ("i =", 0), "j").unwrap(), def.replace("\ni =", "\nj =").replace("PRINT i", "PRINT j"));
    assert_eq!(one(def, ("k AS", 0), "s2").unwrap(), def.replace("k AS", "s2 AS").replace("\nk =", "\ns2 ="));
}

/// Words that the language has in one place only, next to a variable of the same name.
#[test]
fn leaves_the_words_of_a_statement_alone() {
    let src = "bf = 1\nLINE (1, 2)-(bf, 4), bf, BF\nDIM list AS List\nlist.Add \"x\"\nOPEN \"f\" FOR INPUT AS bf\n";
    assert_eq!(one(src, ("bf", 0), "edge").unwrap(), src.replace("bf", "edge"));
    assert_eq!(one(src, ("list", 0), "names").unwrap(), src.replace("list", "names"));
    assert!(one(src, ("BF", 0), "edge").unwrap_err().contains("word of the language here"));
    assert!(one(src, ("List", 0), "Names").unwrap_err().contains("type List is not declared"));
    // a statement or function that the tools do not know
    let src = "run = 1\nPRINT run\n";
    assert!(one(src, ("run", 0), "go").is_ok());
    assert!(one(&format!("{src}RUN \"x\"\n"), ("run", 0), "go").unwrap_err().contains("used as a statement (a.bas, line 3)"));
    assert!(one("a = VARPTR(b)\n", ("VARPTR", 0), "x").unwrap_err().contains("not declared"));
    // an array that is not declared, the fields of one, and a type of the program
    let src = "q(1) = 2\nPRINT q(1)\n";
    assert_eq!(one(src, ("q", 1), "w").unwrap(), src.replace('q', "w"));
    let src = "TYPE Pt\nx AS LONG\nEND TYPE\nDIM pt AS Pt\npt.x = 1\n";
    let got = one(src, ("Pt", 1), "Dot").unwrap();
    assert!(got.starts_with("TYPE Dot") && got.contains("AS Dot"), "{got}");
}

#[test]
fn renames_what_procedures_share() {
    // REDIM in a procedure is the shared array, or one of its own
    let src = "REDIM SHARED vals(1) AS LONG\nFUNCTION Grow (n)\nREDIM _PRESERVE vals(1 TO n) AS LONG\nGrow = UBOUND(vals)\nEND FUNCTION\nPRINT vals(1)\n";
    for n in 0..4 {
        assert_eq!(one(src, ("vals", n), "items").unwrap(), src.replace("vals", "items"), "{n}");
    }
    let own = src.replace("REDIM SHARED", "REDIM");
    let got = one(&own, ("vals", 0), "items").unwrap();
    assert_eq!((got.matches("items").count(), got.matches("vals").count()), (2, 2), "{got}");
    // so are DIM and STATIC of an array, but not of a variable
    let src = "DIM SHARED a(3), n\nn = a(1)\nSUB s\nDIM a(5)\nDIM n\nn = a(1)\nEND SUB\nSUB t\nSTATIC a(5)\nEND SUB\n";
    for n in 0..5 {
        assert_eq!(one(src, ("a(", n), "items").unwrap(), src.replace("a(", "items("), "{n}");
    }
    assert_eq!(one(src, ("n = a", 1), "count").unwrap(), src.replace("DIM n\nn = ", "DIM count\ncount = "));
    // a comment shares nothing
    let src = "DIM c(3) 'not shared\nc(1) = 1\nSUB s\nDIM c(5)\nc(1) = 2\nEND SUB\n";
    let got = one(src, ("c(", 0), "cells").unwrap();
    assert_eq!(got.matches("cells(").count(), 2, "{got}");
    // DIM SHARED in a procedure is for the whole program
    let src = "c(2) = 7\nSUB s\nDIM SHARED c(5)\nEND SUB\nSUB t\nPRINT c(1)\nEND SUB\n";
    for n in 0..3 {
        assert_eq!(one(src, ("c(", n), "cells").unwrap(), src.replace("c(", "cells("), "{n}");
    }
}

#[test]
fn renames_in_interpolated_strings() {
    let src = "TYPE rec\nname AS STRING\nEND TYPE\nDIM r AS rec, a(2) AS rec\nPRINT $\"é {r.name} {{r}} {a(1).name + \"r\"} r\"\n";
    let w = Workspace::new("interpolated", &[("a.bas", src)]);
    let edit = |what: &str, n| w.server.rename(&w.uri("a.bas"), w.find("a.bas", what, n), "zed").unwrap()["changes"].as_object().unwrap().values().next().unwrap().as_array().unwrap().len();
    assert_eq!(edit("r AS", 0), 2);
    assert_eq!(edit("rec", 0), 3);
    // a field with the name of a word of the language
    let src = "TYPE rec\nname AS STRING\nEND TYPE\nDIM r AS rec, a(2) AS rec\nr.name = a(1).name\nPRINT $\"{r.name}\"\n";
    let got = one(src, ("name", 1), "title").unwrap();
    assert_eq!(got, src.replace("name", "title"));
}

#[test]
fn renames_a_class_with_its_constructor() {
    let src = "CLASS Dog\nage AS LONG\nCONSTRUCTOR (n AS LONG)\nME.age = n\nEND CONSTRUCTOR\nMETHOD Bark ()\nPRINT 1\nEND METHOD\nEND CLASS\nDIM d AS Dog\n__QBNEX_Dog_CTOR d, 3\nCALL __qbnex_dog_ctor(d, 4)\nd.Bark\n";
    for n in 0..2 {
        assert_eq!(one(src, ("Dog", n), "Hound").unwrap(), src.replace("Dog", "Hound").replace("dog", "Hound"), "{n}");
    }
    assert_eq!(one(src, ("Bark", 0), "Woof").unwrap(), src.replace("Bark", "Woof"));
    // a variable with the name of its class
    let same = "CLASS Dog\nage AS LONG\nEND CLASS\nDIM dog AS Dog\n__QBNEX_Dog_CTOR dog\ndog.age = 1\n";
    assert_eq!(one(same, ("dog AS", 0), "rex").unwrap(), same.replace("dog", "rex"));
    assert_eq!(one(same, ("Dog", 0), "Hound").unwrap(), same.replace("Dog", "Hound"));
    let typed = "TYPE Ball\nx AS LONG\nEND TYPE\nDIM ball AS Ball\nball.x = 3\n";
    assert_eq!(one(typed, ("ball AS", 0), "globe").unwrap(), typed.replace("ball", "globe"));
    assert_eq!(one(typed, ("Ball", 1), "Globe").unwrap(), typed.replace("Ball", "Globe"));
    // the compiler's name of a method
    let full = format!("{src}__QBNEX_Dog_Bark d\n");
    for (what, new) in [("Dog", "Hound"), ("Bark", "Woof")] {
        let e = one(&full, (what, 0), new).unwrap_err();
        assert!(e.contains("__QBNEX_Dog_Bark has the name in it"), "{e}");
    }
    assert!(one(src, ("__QBNEX_Dog_CTOR", 0), "Make").is_err());
}

#[test]
fn renames_members_in_each_branch() {
    let src = "$IF WIN THEN\nTYPE h\nid AS LONG\nEND TYPE\n$ELSE\nTYPE h\nid AS _OFFSET\nmore AS LONG\nEND TYPE\n$END IF\nDIM a AS h\na.id = 1: a.more = 2\n";
    for n in 0..3 {
        assert_eq!(one(src, ("id ", n), "handle").unwrap(), src.replace("id ", "handle "), "{n}");
    }
    assert_eq!(one(src, ("more", 1), "rest").unwrap(), src.replace("more", "rest"));
    let e = one(src, ("id ", 0), "more").unwrap_err();
    assert!(e.contains("has a member more already"), "{e}");
}

#[test]
fn words_without_their_prefix_are_not_renamed() {
    let src = "PRINT LEN(CWD$); place$\n";
    assert_eq!(one(src, ("CWD", 0), "folder").unwrap(), src.replace("CWD", "folder"));
    assert_eq!(one(src, ("place", 0), "cwd").unwrap_err(), "cwd is used already (a.bas, line 1)");
    let src = "$NOPREFIX\nPRINT LEN(CWD$); place$\n";
    assert_eq!(one(src, ("CWD", 0), "folder").unwrap_err(), "CWD$ is a word of the language in a program with $NOPREFIX");
    let src = "$NOPREFIX\nplace$ = \"x\"\n";
    assert_eq!(one(src, ("place", 0), "cwd").unwrap_err(), "cwd$ is a word of the language in a program with $NOPREFIX");
    assert_eq!(one(src, ("place", 0), "spot").unwrap(), src.replace("place", "spot"));
}

const LIB: &str = "SUB Sketch (x)\nPRINT x\nEND SUB\n";

#[test]
fn renames_across_the_programs_of_the_workspace() {
    let files = [
        ("lib/draw.bi", LIB),
        ("one.bas", "'$INCLUDE: 'lib/draw.bi'\nSketch 1\n"),
        ("games/two.bas", "'$INCLUDE: '../lib/draw.bi'\nSketch 2\nx = 5\n"),
        ("alone.bas", "SUB Sketch\nEND SUB\nSketch\n"),
        (".git/old.bas", "'$INCLUDE: '../lib/draw.bi'\nSketch 3\n"),
    ];
    let w = Workspace::new("programs", &files);
    let want = vec![
        ("games/two.bas".to_string(), files[2].1.replace("Sketch", "Paint2")),
        ("lib/draw.bi".to_string(), LIB.replace("Sketch", "Paint2")),
        ("one.bas".to_string(), files[1].1.replace("Sketch", "Paint2")),
    ];
    // from the include, and from one of the programs
    assert_eq!(w.rename(("lib/draw.bi", "Sketch", 0), "Paint2").unwrap(), want);
    assert_eq!(w.rename(("one.bas", "Sketch", 0), "Paint2").unwrap(), want);
    // the find of references sees them too
    assert_eq!(w.server.references(&w.uri("lib/draw.bi"), w.find("lib/draw.bi", "Sketch", 0), true).len(), 3);
    // a parameter is of its file only; `x` of two.bas is another one
    assert_eq!(w.rename(("lib/draw.bi", "x", 0), "wide").unwrap(), vec![("lib/draw.bi".to_string(), LIB.replace('x', "wide"))]);
    // taken in only one of the programs
    assert!(w.error(("one.bas", "Sketch", 0), "x").contains("used already (draw.bi"));
}

#[test]
fn a_shared_include_that_means_two_things() {
    let files = [("use.bm", "SUB u\nPRINT best\nEND SUB\n"), ("a.bas", "DIM SHARED best AS LONG\n'$INCLUDE: 'use.bm'\n"), ("b.bas", "best = 1\n'$INCLUDE: 'use.bm'\n")];
    let w = Workspace::new("two-things", &files);
    let e = w.error(("a.bas", "best", 0), "top");
    assert!(e.contains("something else in the program b.bas"), "{e}");
    // asked in the include, it is the shared variable of the program
    std::fs::remove_file(w.dir.join("b.bas")).unwrap();
    let w = Workspace::new("one-thing", &files[..2]);
    let got = w.rename(("use.bm", "best", 0), "top").unwrap();
    assert_eq!(got.len(), 2, "{got:?}");
}

#[test]
fn does_not_touch_a_file_the_editor_would_damage() {
    let w = Workspace::new("cp437", &[("a.bas", "'$INCLUDE: 'old.bi'\nSketch 1\n")]);
    std::fs::write(w.dir.join("old.bi"), b"SUB Sketch (x)\nPRINT \"\xdb\xdb\"\nEND SUB\n").unwrap();
    assert!(w.error(("a.bas", "Sketch", 0), "Paint2").contains("not UTF-8"));
}

#[test]
fn prepare_gives_the_name_without_its_suffix() {
    let w = Workspace::new("prepare", &[("a.bas", "total$ = \"x\"\nPRINT total$\n")]);
    let r = serde_json::to_value(w.server.prepare_rename(&w.uri("a.bas"), w.find("a.bas", "total$", 1)).unwrap()).unwrap();
    assert_eq!(r, json!({"range": {"start": {"line": 1, "character": 6}, "end": {"line": 1, "character": 11}}, "placeholder": "total"}));
    assert!(w.server.prepare_rename(&w.uri("a.bas"), Position { line: 1, character: 0 }).is_err());
}

/// The label of the shown signature and the parameter in it, at the `|` of `text`.
fn help(text: &str) -> Option<(String, String)> {
    let at = find(text, "|", 0);
    let mut server = Server::new();
    let doc = json!({"textDocument": {"uri": "untitled:a", "languageId": "qbasic", "version": 1, "text": text.replacen('|', "", 1)}});
    server.notification(Notification::new("textDocument/didOpen".into(), doc));
    let h = server.signature_help("untitled:a", at)?;
    let s = &h.signatures[h.active_signature.unwrap() as usize];
    let params = s.parameters.as_ref().unwrap();
    let shown = params.get(h.active_parameter.unwrap() as usize).map_or(String::new(), |p| {
        let lsp_types::ParameterLabel::LabelOffsets([a, b]) = p.label else { panic!("offsets") };
        s.label.encode_utf16().skip(a as usize).take((b - a) as usize).map(|c| char::from_u32(c.into()).unwrap()).collect()
    });
    Some((s.label.clone(), shown))
}

#[test]
fn signature_help_follows_the_argument() {
    let param = |t: &str| help(t).map(|(_, p)| p);
    let sub = "SUB Sketch (x AS LONG, _\n  y AS LONG, OPTIONAL t AS STRING = \"(,\") ' note\nEND SUB\nDIM a(5)\n";
    assert_eq!(help(&format!("{sub}Sketch 1, |")).unwrap(), ("SUB Sketch (x AS LONG, y AS LONG, OPTIONAL t AS STRING = \"(,\")".to_string(), "y AS LONG".to_string()));
    assert_eq!(param(&format!("{sub}Sketch |")).as_deref(), Some("x AS LONG"));
    assert_eq!(param(&format!("{sub}CALL Sketch(1, 2, |")).as_deref(), Some("OPTIONAL t AS STRING = \"(,\""));
    // an index and a group are one argument, and a call inside has its own help
    assert_eq!(param(&format!("{sub}Sketch a(1, |), 2")).as_deref(), Some("x AS LONG"));
    assert_eq!(param(&format!("{sub}Sketch (1 + 2), a(1, 2), |")).as_deref(), Some("OPTIONAL t AS STRING = \"(,\""));
    assert_eq!(param(&format!("{sub}Sketch 1, LEN(|")).as_deref(), Some("literalTextOrVariable$"));
    assert_eq!(param(&format!("{sub}Sketch 1, _\n  |")).as_deref(), Some("y AS LONG"));
    assert_eq!(param(&format!("{sub}IF x THEN Sketch 1, |")).as_deref(), Some("y AS LONG"));
    assert_eq!(param(&format!("{sub}x = 1: Sketch 1, |")).as_deref(), Some("y AS LONG"));
    // built-ins, the library, method syntax (the object is the first argument)
    assert_eq!(param("x$ = MID$(\"a,b\", |").as_deref(), Some("startPosition%"));
    assert_eq!(param("PSET (1, 2), |").as_deref(), Some("colorAttribute"));
    assert_eq!(param("PSET (1, |").as_deref(), Some("[STEP](column%, row%)"));
    assert_eq!(param("DIM l AS List\nl.Add |").as_deref(), param("List_Add l, |").as_deref());
    assert_eq!(param("TYPE T\nx AS LONG\nEND TYPE\nDIM t AS T\nPRINT t.Size&(|\nFUNCTION T_Size& (x AS T, n AS LONG)\nEND FUNCTION\n").as_deref(), Some("n AS LONG"));
    assert!(param("DIM l(2) AS List\nl(1).Add |").is_some());
    let class = "CLASS C\nMETHOD Go (far AS LONG, fast AS LONG)\nEND METHOD\nEND CLASS\nDIM c AS C\n";
    assert_eq!(param(&format!("{class}c.Go 1, |")).as_deref(), Some("fast AS LONG"));
    // nothing to say
    for none in ["|", "x = 1, |", "PRINT 1, |", "' MID$(|", "PRINT \"MID$(|", "DIM a(1, |", "nothing 1, |", "DATA MID$(|", "Sketch|"] {
        assert_eq!(help(&format!("{sub}{none}")), None, "{none}");
    }
    assert_eq!(help(&format!("{sub}Sketch 1, 2, 3, 4, |")), None);
}

#[test]
fn highlights_the_name_in_this_file() {
    let w = Workspace::new("highlight", &[("a.bas", "'$INCLUDE: 'b.bi'\nx = 1\nPRINT x ' x\nSUB s\nx = 2\nEND SUB\nSketch 1\n"), ("b.bi", LIB)]);
    let at = |what: &str, n| w.server.highlights(&w.uri("a.bas"), w.find("a.bas", what, n));
    assert_eq!(at("x", 0).unwrap().iter().map(|h| h.range.start.line).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(at("Sketch", 0).unwrap().len(), 1);
    assert!(at("PRINT", 0).is_none());
}

#[test]
fn folds_blocks_comments_and_regions() {
    let src = "' one\n' two\n'$INCLUDE: 'a'\n'$INCLUDE: 'b'\nSUB s\nIF a THEN\nx = 1\nELSE\nx = 2\ny = 3\nEND IF\nEND SUB\n\n'#region part\nx = 1 + _\n2\n'#endregion\nSELECT CASE x\nCASE 1\na = 1\nCASE 2\na = 2\nEND SELECT\n$IF WIN THEN\nx = 1\n$ELSE\nx = 2\n$END IF\nIF a THEN x = 1\nDO\nopen = 1\n";
    let w = Workspace::new("fold", &[("a.bas", src)]);
    let got: Vec<(u32, u32, Option<Value>)> = w.server.folding(&w.uri("a.bas")).into_iter().map(|f| (f.start_line, f.end_line, f.kind.map(|k| serde_json::to_value(k).unwrap()))).collect();
    let kind = |k: &str| Some(json!(k));
    assert_eq!(
        got,
        [
            (0, 1, kind("comment")),
            (2, 3, kind("imports")),
            (4, 10, None),
            (5, 6, None),
            (7, 9, None),
            (13, 16, kind("region")),
            (14, 15, None),
            (17, 21, None),
            (18, 19, None),
            (20, 21, None),
            (23, 24, None),
            (25, 26, None),
            (29, 30, None),
        ]
    );
}

#[test]
fn finds_symbols_of_the_whole_workspace() {
    let files = [("a.bas", "CONST MAXN = 1\nDIM draw2\nSUB DrawBox\nEND SUB\n"), ("lib/b.bi", "TYPE Drawing\nx AS LONG\nEND TYPE\nCLASS Pen\nMETHOD Draw ()\nEND METHOD\nEND CLASS\n"), ("node_modules/c.bas", "SUB DrawNot\nEND SUB\n"), ("notes.txt", "SUB DrawNot\nEND SUB\n")];
    let mut w = Workspace::new("symbols", &files);
    let find = |w: &Workspace, q: &str| w.server.workspace_symbols(q).into_iter().map(|s| (s.name, s.container_name.unwrap())).collect::<Vec<_>>();
    let is = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(find(&w, "draw"), is(&[("DrawBox", "a.bas"), ("Drawing", "b.bi"), ("Draw", "Pen")]));
    assert_eq!(find(&w, "DBX"), is(&[("DrawBox", "a.bas")]));
    assert_eq!(find(&w, "").len(), 5);
    assert!(find(&w, "nothing").is_empty());
    // an open document is searched as it is in the editor
    let doc = json!({"textDocument": {"uri": w.uri("a.bas"), "languageId": "qbasic", "version": 1, "text": "SUB Redraw\nEND SUB\n"}});
    w.server.notification(Notification::new("textDocument/didOpen".into(), doc));
    assert_eq!(find(&w, "draw"), is(&[("Redraw", "a.bas"), ("Drawing", "b.bi"), ("Draw", "Pen")]));
}

/// Broken text at every position: an answer or a refusal, never a panic.
#[test]
fn broken_text_is_answered() {
    let text = "\u{0}\"\u{1a}SUB\n_ _\n$\nEND SUB END SUB ((((\n#é\na(1).b(, ).c. = ((,\nCLASS\nMETHOD (\nTYPE \nDEFINT -A,-\nx.\n.x\nSUB _\n\n'#endregion\n$END IF\n$ELSE\nNEXT j, i\nELSE\n)";
    let mut server = Server::new();
    let uri = "untitled:broken";
    server.notification(Notification::new("textDocument/didOpen".into(), json!({"textDocument": {"uri": uri, "languageId": "qbasic", "version": 1, "text": text}})));
    let mut id = 0;
    let mut ask = |method: &str, params: Value| {
        id += 1;
        server.request(Request { id: RequestId::from(id), method: method.into(), params })
    };
    for line in 0..22 {
        for character in 0..24 {
            let p = json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}, "newName": "fresh"});
            for m in ["signatureHelp", "documentHighlight", "prepareRename", "rename"] {
                ask(&format!("textDocument/{m}"), p.clone());
            }
        }
    }
    ask("textDocument/foldingRange", json!({"textDocument": {"uri": uri}}));
    ask("workspace/symbol", json!({"query": "x"}));
}
