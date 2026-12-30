//! Picks one version of every package a request needs: the highest that satisfies every
//! range asking for it, fits this QBNex (its `qbnex` range and abi) and has a zip for this
//! platform (or is installed already). A preferred version (from qbnex.lock) is kept while
//! it still fits.
//!
//! The picks are made again from the ranges of the current picks until nothing changes,
//! so a dependency dropped by a newer version stops counting. There is no backtracking: a
//! request no single choice per package satisfies is an error that names the ranges.

use std::collections::BTreeMap;

use semver::Version;

use crate::manifest::check_compat;
use crate::range::{Range, precedence};
use crate::registry::FileEntry;

#[derive(Clone, Debug)]
pub struct Candidate {
    pub version: Version,
    pub dependencies: BTreeMap<String, Range>,
    pub qbnex: Option<Range>,
    pub abi: i64,
    pub yanked: bool,
    pub installed: bool,
    /// The zip for this platform in the registry, when it lists this version.
    pub file: Option<FileEntry>,
}

/// One "needs": `name` within `range`, asked for by `by` (a package and version, or the
/// project, or the command line).
#[derive(Clone, Debug)]
pub struct Req {
    pub name: String,
    pub range: Range,
    pub by: String,
}

pub struct Env<'a> {
    pub qbnex: &'a Version,
    pub platform: &'a str,
    pub prefer: &'a BTreeMap<String, Version>,
    /// With `--offline` no candidate has a file: said in the error.
    pub offline: bool,
}

/// The error for a version that would have to be downloaded with `--offline`.
pub fn not_downloaded(name: &str, v: &Version) -> String {
    format!("{name} {v} is not installed, and --offline downloads nothing")
}

/// Why `c` cannot be used here, if it cannot.
fn unusable(name: &str, c: &Candidate, env: &Env) -> Option<String> {
    if let Err(e) = check_compat(name, &c.version, c.qbnex.as_ref(), c.abi, env.qbnex) {
        return Some(e);
    }
    if !c.installed && c.file.is_none() {
        if env.offline {
            return Some(not_downloaded(name, &c.version));
        }
        return Some(format!("{name} {} has no download for {}", c.version, env.platform));
    }
    None
}

fn conflict(name: &str, reqs: &[(Range, String)], cands: &[Candidate]) -> String {
    let wants: Vec<String> = reqs.iter().map(|(r, by)| format!("{r} (needed by {by})")).collect();
    let have: Vec<String> = cands.iter().filter(|c| !c.yanked).take(8).map(|c| c.version.to_string()).collect();
    let have = if have.is_empty() { "none".to_string() } else { have.join(", ") };
    if wants.len() == 1 {
        format!("no version of {name} matches {}; available: {have}", wants[0])
    } else {
        format!("no version of {name} matches every requirement: {}; available: {have}", wants.join(" and "))
    }
}

/// The version of `name` to use for the requirements `reqs`, from `cands` (highest first).
fn pick(name: &str, reqs: &[(Range, String)], cands: &[Candidate], env: &Env) -> Result<Candidate, String> {
    if cands.is_empty() {
        let by: Vec<&str> = reqs.iter().map(|(_, b)| b.as_str()).collect();
        return Err(format!("there is no package {name} (needed by {}) in the registry or the store", by.join(", ")));
    }
    let prefer = env.prefer.get(name);
    let is_preferred = |c: &Candidate| prefer.is_some_and(|p| precedence(p, &c.version).is_eq());
    // a yanked version is used where the lock pins it, and an installed one only when
    // no version that is not yanked fits: being installed does not keep it chosen
    let fits = |c: &&Candidate| reqs.iter().all(|(r, _)| r.matches(&c.version));
    let mut matching: Vec<&Candidate> = cands.iter().filter(|c| fits(c) && (!c.yanked || is_preferred(c))).collect();
    if matching.is_empty() {
        matching = cands.iter().filter(|c| fits(c) && c.installed).collect();
    }
    let Some(first) = matching.first() else { return Err(conflict(name, reqs, cands)) };
    let usable: Vec<&Candidate> = matching.iter().copied().filter(|c| unusable(name, c, env).is_none()).collect();
    match usable.iter().find(|c| is_preferred(c)).or(usable.first()) {
        Some(best) => Ok((*best).clone()),
        None => Err(unusable(name, first, env).unwrap_or_default()),
    }
}

/// Resolves `roots`; `candidates(name)` lists the versions of a package (any order).
pub fn resolve(roots: &[Req], env: &Env, candidates: &mut dyn FnMut(&str) -> Result<Vec<Candidate>, String>) -> Result<BTreeMap<String, Candidate>, String> {
    let mut known: BTreeMap<String, Vec<Candidate>> = BTreeMap::new();
    let mut picks: BTreeMap<String, Candidate> = BTreeMap::new();
    let mut failed = None;
    for _ in 0..200 {
        let mut reqs: BTreeMap<String, Vec<(Range, String)>> = BTreeMap::new();
        for r in roots {
            reqs.entry(r.name.clone()).or_default().push((r.range.clone(), r.by.clone()));
        }
        for (name, c) in &picks {
            for (dep, range) in &c.dependencies {
                reqs.entry(dep.clone()).or_default().push((range.clone(), format!("{name} {}", c.version)));
            }
        }
        let mut next = BTreeMap::new();
        failed = None;
        for (name, rs) in &reqs {
            if !known.contains_key(name) {
                let mut list = candidates(name)?;
                list.sort_by(|a, b| precedence(&b.version, &a.version));
                known.insert(name.clone(), list);
            }
            match pick(name, rs, &known[name], env) {
                Ok(c) => {
                    next.insert(name.clone(), c);
                }
                // One of the requirements can be of a version this round replaces: only a
                // conflict that is still there once the other picks settle counts.
                Err(e) => failed = failed.or(Some(e)),
            }
        }
        let same = next.len() == picks.len() && next.iter().all(|(n, c)| picks.get(n).is_some_and(|p| precedence(&p.version, &c.version).is_eq()));
        picks = next;
        if same {
            return failed.map_or(Ok(picks), Err);
        }
    }
    Err(failed.unwrap_or_else(|| "the versions of the packages do not settle (their dependencies keep changing the choice); pin versions in qbnex.toml".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Location;

    fn cand(v: &str, deps: &[(&str, &str)]) -> Candidate {
        Candidate {
            version: Version::parse(v).unwrap(),
            dependencies: deps.iter().map(|(n, r)| (n.to_string(), Range::parse(r).unwrap())).collect(),
            qbnex: None,
            abi: 1,
            yanked: false,
            installed: false,
            file: Some(FileEntry { location: Location::Https("https://x/z.zip".into()), sha256: String::new(), size: 1 }),
        }
    }

    fn universe() -> BTreeMap<&'static str, Vec<Candidate>> {
        let mut u = BTreeMap::new();
        u.insert("app", vec![cand("1.0.0", &[("left", "^1"), ("right", "^1")])]);
        u.insert("left", vec![cand("1.0.0", &[("base", "^1.0")]), cand("1.1.0", &[("base", "^1.2")])]);
        u.insert("right", vec![cand("1.0.0", &[("base", "~1.2.0")])]);
        u.insert("base", vec![cand("1.0.0", &[]), cand("1.2.0", &[]), cand("1.2.5", &[]), cand("1.3.0", &[]), cand("2.0.0", &[])]);
        // right2 brings left2 down to 1.0.0, which wants the base right2 wants
        u.insert("app2", vec![cand("1.0.0", &[("left2", "^1"), ("right2", "^1")])]);
        u.insert("left2", vec![cand("1.0.0", &[("base", "^1")]), cand("1.1.0", &[("base", "^2")])]);
        u.insert("right2", vec![cand("1.0.0", &[("left2", "~1.0.0"), ("base", "^1")])]);
        u.insert("old", vec![cand("1.0.0", &[("base", "^2")])]);
        let mut gated = cand("2.0.0", &[]);
        gated.qbnex = Some(Range::parse(">=9.0.0").unwrap());
        let mut abi = cand("3.0.0", &[]);
        abi.abi = 2;
        u.insert("gated", vec![cand("1.0.0", &[]), gated, abi]);
        let mut y = cand("1.1.0", &[]);
        y.yanked = true;
        u.insert("yank", vec![cand("1.0.0", &[]), y]);
        u
    }

    fn run(roots: &[(&str, &str)], prefer: &[(&str, &str)]) -> Result<BTreeMap<String, String>, String> {
        let u = universe();
        let qb = Version::new(2, 2, 0);
        let prefer: BTreeMap<String, Version> = prefer.iter().map(|(n, v)| (n.to_string(), Version::parse(v).unwrap())).collect();
        let env = Env { qbnex: &qb, platform: "linux-x64", prefer: &prefer, offline: false };
        let roots: Vec<Req> = roots.iter().map(|(n, r)| Req { name: n.to_string(), range: Range::parse(r).unwrap(), by: "the command line".into() }).collect();
        let picks = resolve(&roots, &env, &mut |n| Ok(u.get(n).cloned().unwrap_or_default()))?;
        Ok(picks.into_iter().map(|(n, c)| (n, c.version.to_string())).collect())
    }

    #[test]
    fn a_diamond_takes_the_highest_version_both_sides_accept() {
        let p = run(&[("app", "*")], &[]).unwrap();
        assert_eq!(p["left"], "1.1.0");
        assert_eq!(p["base"], "1.2.5", "^1.2 and ~1.2.0 together");
        assert_eq!(p.len(), 4);
    }

    #[test]
    fn a_requirement_of_a_version_that_is_replaced_is_no_conflict() {
        let p = run(&[("app2", "*")], &[]).unwrap();
        assert_eq!((p["left2"].as_str(), p["base"].as_str()), ("1.0.0", "1.3.0"));
    }

    #[test]
    fn a_conflict_names_both_ranges() {
        let e = run(&[("app", "*"), ("old", "*")], &[]).unwrap_err();
        assert!(e.contains("no version of base matches every requirement"), "{e}");
        assert!(e.contains("^2 (needed by old 1.0.0)"), "{e}");
        assert!(e.contains("~1.2.0 (needed by right 1.0.0)"), "{e}");
    }

    #[test]
    fn qbnex_and_abi_rule_out_versions() {
        assert_eq!(run(&[("gated", "*")], &[]).unwrap()["gated"], "1.0.0");
        let e = run(&[("gated", "^2")], &[]).unwrap_err();
        assert!(e.contains("needs QBNex >=9.0.0; this is QBNex 2.2.0"), "{e}");
        let e = run(&[("gated", "^3")], &[]).unwrap_err();
        assert!(e.contains("abi 2"), "{e}");
    }

    #[test]
    fn preferred_versions_stay_and_yanked_ones_are_skipped() {
        assert_eq!(run(&[("base", "^1")], &[("base", "1.2.0")]).unwrap()["base"], "1.2.0");
        assert_eq!(run(&[("base", "^1")], &[("base", "2.0.0")]).unwrap()["base"], "1.3.0");
        assert_eq!(run(&[("yank", "*")], &[]).unwrap()["yank"], "1.0.0");
        assert_eq!(run(&[("yank", "*")], &[("yank", "1.1.0")]).unwrap()["yank"], "1.1.0");
    }

    #[test]
    fn an_installed_yanked_version_gives_way_to_one_that_is_not() {
        let mut u = universe();
        for c in u.get_mut("yank").unwrap() {
            c.installed = c.yanked;
        }
        let qb = Version::new(2, 2, 0);
        let none = BTreeMap::new();
        let env = Env { qbnex: &qb, platform: "linux-x64", prefer: &none, offline: false };
        let pick = |range: &str| {
            let roots = [Req { name: "yank".into(), range: Range::parse(range).unwrap(), by: "the command line".into() }];
            resolve(&roots, &env, &mut |n| Ok(u.get(n).cloned().unwrap_or_default())).map(|p| p["yank"].version.to_string())
        };
        assert_eq!(pick("*").unwrap(), "1.0.0");
        assert_eq!(pick("=1.1.0").unwrap(), "1.1.0", "kept when nothing else fits");
    }

    #[test]
    fn a_missing_package_is_named() {
        let e = run(&[("nothing", "*")], &[]).unwrap_err();
        assert!(e.contains("no package nothing"), "{e}");
    }
}
