//! The `QB_PROFILE` sampler: where a program spends its time.

use super::*;

/// Event bit of the `QB_PROFILE` sampler.
pub(super) const PROFILE_EV: u32 = 31;

pub(super) struct Profile {
    pub(super) path: std::path::PathBuf,
    pub(super) counts: std::collections::HashMap<(u32, u32), u32>,
    /// inclusive samples: every (function, line) on the call stack, once per sample;
    /// line `u32::MAX` counts the function as a whole
    pub(super) incl: std::collections::HashMap<(u32, u32), u32>,
    /// calls per function (exact, not sampled)
    pub(super) calls: Vec<u64>,
    /// calls per (caller, callee)
    pub(super) edges: std::collections::HashMap<(u32, u32), u64>,
}

impl Vm<'_, '_> {
    /// `QB_PROFILE=<file>`: a thread asks for a sample every millisecond; the next safe
    /// point (loop back-edge, CALL) counts its function and source line. Native code
    /// leaves to the VM at each sample, so profile with `QB_JIT=off`.
    pub(super) fn start_profile(&mut self) {
        let Some(path) = std::env::var_os("QB_PROFILE").filter(|p| !p.is_empty()) else { return };
        self.profile = Some(Box::new(Profile {
            path: path.into(),
            counts: std::collections::HashMap::new(),
            incl: std::collections::HashMap::new(),
            calls: vec![0; self.m.funcs.len()],
            edges: std::collections::HashMap::new(),
        }));
        let ev = self.events();
        std::thread::spawn(move || loop {
            ev.raise(PROFILE_EV);
            std::thread::sleep(std::time::Duration::from_millis(1));
        });
    }

    /// Writes the profile: samples, function and source line, hottest first.
    pub(super) fn write_profile(&mut self) {
        let Some(p) = self.profile.take() else { return };
        let mut v: Vec<_> = p.counts.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        let total: u64 = v.iter().map(|x| u64::from(x.1)).sum();
        let mut out = format!("{total} samples\n");
        for ((f, loc), n) in v.iter().take(400) {
            let name = self.m.funcs.get(*f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:8} {name} {}\n", self.prof_loc_text(*loc)));
        }
        // inclusive: time spent in a function or a line, callees included
        let mut v: Vec<_> = p.incl.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        out.push_str("\ninclusive (functions)\n");
        for ((f, _), n) in v.iter().filter(|x| x.0 .1 == u32::MAX).take(150) {
            let name = self.m.funcs.get(*f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:8} {name}\n"));
        }
        let mut c: Vec<(usize, u64)> = p.calls.iter().copied().enumerate().filter(|x| x.1 > 0).collect();
        c.sort_by_key(|x| std::cmp::Reverse(x.1));
        out.push_str("\ncalls\n");
        for (f, n) in c.iter().take(150) {
            let name = self.m.funcs.get(*f).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:10} {name}\n"));
        }
        let mut e: Vec<_> = p.edges.into_iter().collect();
        e.sort_by_key(|x| std::cmp::Reverse(x.1));
        out.push_str("\ncalls (caller -> callee)\n");
        for ((a, b), n) in e.iter().take(200) {
            let name = |f: u32| self.m.funcs.get(f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:10} {} -> {}\n", name(*a), name(*b)));
        }
        out.push_str("\ninclusive (lines)\n");
        for ((f, loc), n) in v.iter().filter(|x| x.0 .1 != u32::MAX).take(600) {
            let name = self.m.funcs.get(*f as usize).map_or("?", |x| x.name.as_str());
            out.push_str(&format!("{n:8} {name} {}\n", self.prof_loc_text(*loc)));
        }
        let _ = std::fs::write(&p.path, out);
    }

    /// Source place of `pc` for the profile: the line in the main file, or for a statement
    /// of an `$INCLUDE` file (index below 254) the file index + 1 in the top 8 bits and the
    /// line in that file below them (`u32::MAX` stays free: it marks a whole function).
    pub(super) fn prof_loc(&self, pc: u32) -> u32 {
        match self.incl_of(pc) {
            Some((line, file)) if file < 254 && line < 1 << 24 => ((file + 1) << 24) | line,
            _ => self.line_of(pc),
        }
    }

    /// `line N` or `<include file> line N` for a place from [`Self::prof_loc`].
    pub(super) fn prof_loc_text(&self, loc: u32) -> String {
        let (file, line) = (loc >> 24, loc & 0xFF_FFFF);
        match file.checked_sub(1).and_then(|k| self.m.srcfiles.get(k as usize)) {
            Some(name) => format!("{} line {line}", String::from_utf8_lossy(name)),
            None => format!("line {loc}"),
        }
    }
}
