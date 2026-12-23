//! Command line of `qb web`.

use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
usage: qb web <prog.bas> [options]

Compiles the program to QIR and writes a page that runs it in a browser.

  qb web game.bas                folder game_web/ next to the source
  qb web game.bas -s             one HTML file, game.html
  qb web game.bas -r             build, serve on localhost, open the browser
  qb web game.bas -r -p 9000     same, on port 9000
  qb web game.bas -d levels      add the folder levels/ to the program's files

options:
  -s, --single             one HTML file with the scripts, the wasm and the program
                           inside (it opens from a file) instead of a folder
  -r, --run                serve the output on http://127.0.0.1:<port>/ with the
                           headers the page needs, and open the default browser;
                           Ctrl+C stops it
  -p, --port <n>           port for -r (default 8080; the next free one if taken)
  -d, --data <dir>         add the files of a folder to the program's virtual file
                           system (repeatable). The folder name is kept as a path
                           prefix, so -d levels gives levels/<file>; `.` and the
                           folder the program is in add the files at the top.
                           Names that start with . (.git, .env) are left out.
                           Without -d nothing is added
  -t, --title <text>       page title (default: the program's file name)
  -o, --out <path>         output folder; a name ending in .html means -s
  --no-persist             files the program writes last only until the page closes
  -h, --help               show this help

Short switches combine: -sr is -s -r. The runtime files are looked up in
<install>/web/ next to qb, then in a checkout (crates/web/www and
target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm).

Exit code: 0 done, 1 an error, 2 a bad command line.";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub program: PathBuf,
    pub output: Option<PathBuf>,
    pub single_file: bool,
    /// `-r`: serve the output and open the browser.
    pub run: bool,
    pub port: Option<u16>,
    pub data: Vec<PathBuf>,
    pub title: Option<String>,
    pub no_persist: bool,
    /// Another `qb` than the one next to this tool (hidden; for tests and odd installs).
    pub qb: Option<PathBuf>,
    /// A folder that holds the runtime files directly (hidden; for tests).
    pub runtime: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Help,
    Run(Options),
}

pub const DEFAULT_PORT: u16 = 8080;

type Args = std::iter::Peekable<std::vec::IntoIter<OsString>>;

fn value(it: &mut Args, inline: Option<String>, flag: &str, what: &str) -> Result<OsString, String> {
    if let Some(v) = inline {
        return Ok(OsString::from(v));
    }
    it.next().ok_or_else(|| format!("{flag} needs {what}"))
}

fn port(v: &OsString) -> Result<u16, String> {
    let s = v.to_string_lossy();
    s.parse::<u16>().map_err(|_| format!("{s} is not a port number"))
}

pub fn parse(args: Vec<OsString>) -> Result<Parsed, String> {
    let mut args = args;
    // qb.cmd / qbnex.cmd pass "web" on (see the tools in qb.exe)
    if std::env::var("QBNEX_SUBCOMMAND").is_ok_and(|s| s.eq_ignore_ascii_case("web"))
        && args.first().is_some_and(|a| a.eq_ignore_ascii_case("web"))
    {
        args.remove(0);
    }
    let mut o = Options::default();
    let mut program: Option<PathBuf> = None;
    let mut it: Args = args.into_iter().peekable();
    while let Some(arg) = it.next() {
        let text = arg.to_string_lossy().into_owned();
        if let Some(long) = text.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let flag = format!("--{name}");
            match name {
                "help" => return Ok(Parsed::Help),
                "single" => o.single_file = true,
                "run" => o.run = true,
                "no-persist" => o.no_persist = true,
                "port" => o.port = Some(port(&value(&mut it, inline, &flag, "a port number")?)?),
                "data" => o.data.push(PathBuf::from(value(&mut it, inline, &flag, "a folder")?)),
                "title" => o.title = Some(value(&mut it, inline, &flag, "a text")?.to_string_lossy().into_owned()),
                "out" => o.output = Some(PathBuf::from(value(&mut it, inline, &flag, "an output name")?)),
                "qb" => o.qb = Some(PathBuf::from(value(&mut it, inline, &flag, "a path")?)),
                "runtime" => o.runtime = Some(PathBuf::from(value(&mut it, inline, &flag, "a folder")?)),
                _ => return Err(format!("unknown option {flag}")),
            }
        } else if text.starts_with('-') && text.len() > 1 {
            // a cluster of short switches; a switch with a value takes the rest of the
            // cluster (-p9000) or else the next argument
            let chars: Vec<char> = text[1..].chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let c = chars[i];
                let rest: String = chars[i + 1..].iter().collect();
                let inline = (!rest.is_empty()).then_some(rest);
                let flag = format!("-{c}");
                match c {
                    'h' => return Ok(Parsed::Help),
                    's' => o.single_file = true,
                    'r' => o.run = true,
                    'p' | 'd' | 't' | 'o' => {
                        let what = match c {
                            'p' => "a port number",
                            'd' => "a folder",
                            't' => "a text",
                            _ => "an output name",
                        };
                        let v = value(&mut it, inline, &flag, what)?;
                        match c {
                            'p' => o.port = Some(port(&v)?),
                            'd' => o.data.push(PathBuf::from(v)),
                            't' => o.title = Some(v.to_string_lossy().into_owned()),
                            _ => o.output = Some(PathBuf::from(v)),
                        }
                        break;
                    }
                    _ => return Err(format!("unknown option {flag}")),
                }
                i += 1;
            }
        } else {
            if program.is_some() {
                return Err(format!("only one program can be packed (extra argument {text})"));
            }
            program = Some(PathBuf::from(arg));
        }
    }
    if o.port.is_some() && !o.run {
        return Err("-p is the port of -r (use -r -p <port>)".into());
    }
    o.program = program.ok_or("no program given")?;
    Ok(Parsed::Run(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Parsed, String> {
        parse(a.iter().map(OsString::from).collect())
    }
    fn opts(a: &[&str]) -> Options {
        match p(a).unwrap() {
            Parsed::Run(o) => o,
            Parsed::Help => panic!("help"),
        }
    }

    #[test]
    fn plain_program() {
        let o = opts(&["game.bas"]);
        assert_eq!(o.program, PathBuf::from("game.bas"));
        assert!(!o.single_file && !o.run && o.port.is_none() && o.data.is_empty() && !o.no_persist);
    }

    #[test]
    fn short_switches() {
        let o = opts(&["-d", "a", "g.bas", "-o", "out", "-s", "-d", "b", "-t", "T x", "--no-persist", "-r", "-p", "9000"]);
        assert_eq!(o.data, vec![PathBuf::from("a"), PathBuf::from("b")]);
        assert_eq!(o.output, Some(PathBuf::from("out")));
        assert!(o.single_file && o.no_persist && o.run);
        assert_eq!(o.title.as_deref(), Some("T x"));
        assert_eq!(o.port, Some(9000));
    }

    #[test]
    fn long_forms() {
        let o = opts(&["g.bas", "--single", "--run", "--port=81", "--data=x", "--title", "T", "--out", "o"]);
        assert!(o.single_file && o.run);
        assert_eq!(o.port, Some(81));
        assert_eq!(o.data, vec![PathBuf::from("x")]);
        assert_eq!(o.output, Some(PathBuf::from("o")));
    }

    #[test]
    fn clusters() {
        let o = opts(&["g.bas", "-sr"]);
        assert!(o.single_file && o.run);
        let o = opts(&["g.bas", "-rp", "9000"]);
        assert!(o.run);
        assert_eq!(o.port, Some(9000));
        let o = opts(&["g.bas", "-srp9001", "-dlevels"]);
        assert_eq!(o.port, Some(9001));
        assert_eq!(o.data, vec![PathBuf::from("levels")]);
    }

    #[test]
    fn errors() {
        assert!(p(&[]).is_err());
        assert!(p(&["a.bas", "b.bas"]).is_err());
        assert!(p(&["a.bas", "--nope"]).is_err());
        assert!(p(&["a.bas", "-x"]).is_err());
        assert!(p(&["a.bas", "-o"]).is_err());
        assert!(p(&["a.bas", "-p", "9000"]).is_err(), "-p needs -r");
        assert!(p(&["a.bas", "-r", "-p", "x"]).is_err());
        assert!(p(&["a.bas", "--single-file"]).is_err());
        assert!(p(&["a.bas", "--serve"]).is_err());
        assert_eq!(p(&["--help"]), Ok(Parsed::Help));
        assert_eq!(p(&["-h"]), Ok(Parsed::Help));
    }
}
