//! Which BYREF parameters must alias their argument (register mode).
//!
//! In register mode a BYREF scalar or array element is copied into the
//! callee's register at the call and copied back at the return: the callee
//! then works on registers, which is what makes calls cheap and lets numeric
//! callees run as native code. A copy can only be told apart from the
//! argument itself when the same storage is reached another way while the
//! call runs:
//!
//! 1. the callee, or anything it calls, uses the argument's module-level
//!    variable (DIM SHARED, a variable of the main module, a STATIC) by name,
//!    and one of the two sides writes it;
//! 2. two arguments of the same call share storage (`CALL p(x, x)`, `a(i)`
//!    and `a(j)`, `a(i)` and `a()`), and the callee writes one of them.
//!
//! A string is not copied but moved into the callee (a copy would cost its
//! length on every call), so the argument is empty while the call runs. For a
//! string parameter, reaching the same storage another way is therefore
//! visible even when nobody writes: reading the SHARED variable gives `""`,
//! and the second of two aliased arguments receives `""` (and its write-back
//! empties the variable). String parameters become references on any such
//! aliasing, written or not.
//!
//! Such a parameter becomes a reference ([`crate::bytecode::Slot::R`]): its
//! loads and stores go to the argument's storage. Whole arrays are always
//! shared with the callee (`Vm::call`), and ON ERROR / event handlers and
//! `SUB _GL`, which run while procedures are suspended, see the copies
//! written back first (`Vm::sync_frames`); neither needs this analysis.
//!
//! The analysis is conservative (a variable passed on BYREF counts as
//! written, a parameter's possible arguments are those of every call site),
//! so a parameter may become a reference that never needed to be one; that
//! costs speed, never correctness.

use std::collections::{HashMap, HashSet};

use qb_ir::{self as ir, Inst, VarKind};

/// Fixed-size set of module-level storage ids.
#[derive(Clone, PartialEq)]
struct Bits(Vec<u64>);

impl Bits {
    fn new(n: usize) -> Bits {
        Bits(vec![0; n.div_ceil(64)])
    }
    fn set(&mut self, i: u32) {
        self.0[i as usize / 64] |= 1 << (i % 64);
    }
    fn get(&self, i: u32) -> bool {
        self.0[i as usize / 64] & (1 << (i % 64)) != 0
    }
    /// `self |= o`; true when something was added.
    fn or(&mut self, o: &Bits) -> bool {
        let mut changed = false;
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            let n = *a | *b;
            changed |= n != *a;
            *a = n;
        }
        changed
    }
}

/// What a variable name means inside one function.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Res {
    /// a BYREF scalar or array parameter (index)
    Param(usize),
    /// storage: module-level ids are `< n_module`, locals come after
    Key(u32),
}

struct Site {
    callee: usize,
    /// per argument: the variable whose address is passed, if any
    args: Vec<Option<Res>>,
}

struct FnInfo {
    /// module-level storage used by name (read or written)
    touch: Bits,
    /// module-level storage possibly written by name
    written: Bits,
    /// per parameter: written (stored, or passed on BYREF / by address)
    pwritten: Vec<bool>,
    sites: Vec<Site>,
}

/// `(function, parameter)` pairs (lowered function order: `order[k]` is the
/// index in `src.funcs`) whose BYREF parameter must refer to its argument.
pub(crate) fn reference_params(src: &ir::Module, order: &[usize]) -> HashSet<(usize, usize)> {
    let funcs: Vec<&ir::Func> = order.iter().map(|&i| &src.funcs[i]).collect();
    let mut a = Analysis::new(src, &funcs);
    a.add_callees_use();
    let alias = a.aliases(&funcs);
    let mut out = HashSet::new();
    a.reached_by_name(&funcs, &alias, &mut out);
    a.sharing_arguments(&funcs, &alias, &mut out);
    out
}

/// A scalar or array element passed BYREF.
fn is_byref_scalar(p: &ir::VarDecl) -> bool {
    !p.array && matches!(p.kind, VarKind::Param { byref: true })
}

/// Per function and parameter: the storage it may stand for.
type Aliases = Vec<Vec<HashSet<u32>>>;

/// Names of module-level storage: `(usize::MAX, name)` for a global, `(function, name)`
/// for a static.
type ModuleIds<'a> = HashMap<(usize, &'a str), u32>;

struct Analysis {
    /// storage ids below this are module-level
    n_module: u32,
    infos: Vec<FnInfo>,
}

impl Analysis {
    fn new(src: &ir::Module, funcs: &[&ir::Func]) -> Analysis {
        // module-level storage: globals, then every function's statics
        let mut module: ModuleIds = HashMap::new();
        for g in &src.globals {
            let id = module.len() as u32;
            module.entry((usize::MAX, g.name.as_str())).or_insert(id);
        }
        for (k, f) in funcs.iter().enumerate() {
            for l in f.locals.iter().filter(|l| l.kind == VarKind::Static) {
                let id = module.len() as u32;
                module.entry((k, l.name.as_str())).or_insert(id);
            }
        }
        let n_module = module.len() as u32;
        let index: HashMap<&str, usize> = funcs.iter().enumerate().map(|(k, f)| (f.name.as_str(), k)).collect();
        let mut next_local = n_module;
        let infos = funcs
            .iter()
            .enumerate()
            .map(|(k, f)| {
                let own = own_names(k, f, &module, &mut next_local);
                let resolve = |n: &str| own.get(n).copied().or_else(|| module.get(&(usize::MAX, n)).map(|&g| Res::Key(g)));
                fn_info(f, n_module, resolve, &index)
            })
            .collect();
        Analysis { n_module, infos }
    }

    /// Adds what each function uses through its callees to its own use.
    fn add_callees_use(&mut self) {
        let infos = &mut self.infos;
        loop {
            let mut changed = false;
            for k in 0..infos.len() {
                let callees: Vec<usize> = infos[k].sites.iter().map(|s| s.callee).filter(|&g| g != k).collect();
                for g in callees {
                    let (t, w) = (infos[g].touch.clone(), infos[g].written.clone());
                    changed |= infos[k].touch.or(&t);
                    changed |= infos[k].written.or(&w);
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Storage each BYREF parameter may stand for, over all call sites.
    fn aliases(&self, funcs: &[&ir::Func]) -> Aliases {
        let mut alias: Aliases = funcs.iter().map(|f| vec![HashSet::new(); f.params.len()]).collect();
        loop {
            let mut changed = false;
            for (c, info) in self.infos.iter().enumerate() {
                for s in &info.sites {
                    for (j, r) in s.args.iter().enumerate().filter_map(|(j, a)| Some((j, (*a)?))) {
                        let keys = keys_of(&alias, c, r);
                        let Some(of_param) = alias[s.callee].get_mut(j) else { continue };
                        for key in keys {
                            changed |= of_param.insert(key);
                        }
                    }
                }
            }
            if !changed {
                return alias;
            }
        }
    }

    /// Rule 1: the callee reaches the argument by its module-level name (a moved string is
    /// seen as empty even when only read).
    fn reached_by_name(&self, funcs: &[&ir::Func], alias: &Aliases, out: &mut HashSet<(usize, usize)>) {
        for (f, info) in self.infos.iter().enumerate() {
            for (j, p) in funcs[f].params.iter().enumerate().filter(|(_, p)| is_byref_scalar(p)) {
                let seen = is_string(p) || info.pwritten[j];
                if alias[f][j].iter().any(|&g| g < self.n_module && info.touch.get(g) && (seen || info.written.get(g))) {
                    out.insert((f, j));
                }
            }
        }
    }

    /// Rule 2: arguments of one call that share storage.
    fn sharing_arguments(&self, funcs: &[&ir::Func], alias: &Aliases, out: &mut HashSet<(usize, usize)>) {
        for (c, s) in self.infos.iter().enumerate().flat_map(|(c, info)| info.sites.iter().map(move |s| (c, s))) {
            let keys: Vec<HashSet<u32>> = s.args.iter().map(|a| a.map(|r| keys_of(alias, c, r)).unwrap_or_default()).collect();
            let params = &funcs[s.callee].params;
            // a moved string matters as much as a write: the other argument gets ""
            let written = |j: usize| {
                self.infos[s.callee].pwritten.get(j).copied().unwrap_or(false) || params.get(j).is_some_and(is_string)
            };
            for i in 0..keys.len() {
                for j in i + 1..keys.len() {
                    if keys[i].is_disjoint(&keys[j]) || !(written(i) || written(j)) {
                        continue;
                    }
                    out.extend([i, j].into_iter().filter(|&x| params.get(x).is_some_and(is_byref_scalar)).map(|x| (s.callee, x)));
                }
            }
        }
    }
}

/// What the parameters and locals of `f` (function `k`) stand for.
fn own_names<'a>(k: usize, f: &'a ir::Func, module: &ModuleIds, next_local: &mut u32) -> HashMap<&'a str, Res> {
    let mut local = || {
        *next_local += 1;
        Res::Key(*next_local - 1)
    };
    let mut own = HashMap::new();
    for (j, p) in f.params.iter().enumerate() {
        let byref = matches!(p.kind, VarKind::Param { byref: true }) || p.array;
        own.insert(p.name.as_str(), if byref { Res::Param(j) } else { local() });
    }
    for l in &f.locals {
        let r = if l.kind == VarKind::Static { Res::Key(module[&(k, l.name.as_str())]) } else { local() };
        own.insert(l.name.as_str(), r);
    }
    own
}

/// What `f` itself uses and calls.
fn fn_info(f: &ir::Func, n_module: u32, resolve: impl Fn(&str) -> Option<Res>, index: &HashMap<&str, usize>) -> FnInfo {
    let mut info = FnInfo { touch: Bits::new(n_module as usize), written: Bits::new(n_module as usize), pwritten: vec![false; f.params.len()], sites: Vec::new() };
    // register -> variable whose address it holds (addr / aref / aaddr)
    let mut addr_of: HashMap<u32, Res> = HashMap::new();
    for i in &f.body {
        let (var, write) = match i {
            Inst::Load { var, .. } | Inst::LBound { var, .. } | Inst::UBound { var, .. } => (Some(var), false),
            Inst::Store { var, .. } | Inst::Dim { var, .. } | Inst::Erase { var } => (Some(var), true),
            Inst::Addr { var, .. } | Inst::ARef { var, .. } | Inst::AAddr { var, .. } => (Some(var), true),
            _ => (None, false),
        };
        let place = var.and_then(|v| resolve(v));
        match place {
            Some(Res::Key(g)) if g < n_module => {
                info.touch.set(g);
                if write {
                    info.written.set(g);
                }
            }
            Some(Res::Param(j)) if write => info.pwritten[j] = true,
            _ => {}
        }
        if let Inst::Call { func, args, .. } = i
            && let Some(&callee) = index.get(func.as_str())
        {
            info.sites.push(Site { callee, args: args.iter().map(|a| addr_of.get(a).copied()).collect() });
        }
        if let Inst::Addr { dst, .. } | Inst::ARef { dst, .. } | Inst::AAddr { dst, .. } = i {
            if let Some(r) = place {
                addr_of.insert(*dst, r);
            }
        } else if let Some(d) = def_reg(i) {
            // a register redefined by anything else no longer holds that address
            addr_of.remove(&d);
        }
    }
    info
}

/// A scalar string parameter (variable-length or `STRING * n`), which a call
/// moves into the callee instead of copying.
fn is_string(p: &ir::VarDecl) -> bool {
    !p.array && p.ty.reg_ty() == Some(ir::Ty::Str)
}

/// Storage a variable of function `c` stands for.
fn keys_of(alias: &[Vec<HashSet<u32>>], c: usize, r: Res) -> HashSet<u32> {
    match r {
        Res::Key(k) => HashSet::from([k]),
        Res::Param(j) => alias[c].get(j).cloned().unwrap_or_default(),
    }
}

/// Register an instruction defines.
fn def_reg(i: &Inst) -> Option<u32> {
    use Inst::*;
    match i {
        Const { dst, .. }
        | Mov { dst, .. }
        | Cvt { dst, .. }
        | Trunc { dst, .. }
        | Bin { dst, .. }
        | Cmp { dst, .. }
        | Concat { dst, .. }
        | Un { dst, .. }
        | Load { dst, .. }
        | Addr { dst, .. }
        | ARef { dst, .. }
        | AAddr { dst, .. }
        | Ld { dst, .. }
        | LdFs { dst, .. }
        | PAdd { dst, .. }
        | LBound { dst, .. }
        | UBound { dst, .. }
        | Read { dst, .. } => Some(*dst),
        Call { dst, .. } | Rt { dst, .. } => *dst,
        FnAddr { dst, .. } => Some(*dst),
        _ => None,
    }
}
