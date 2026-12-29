//! DECLARE LIBRARY: the address of a function, found at its first call.

use super::*;

pub(super) fn xty(t: crate::bytecode::XTy) -> qb_ffi::Ty {
    use crate::bytecode::XTy as T;
    match t {
        T::Void => qb_ffi::Ty::Void,
        T::I8 => qb_ffi::Ty::I8,
        T::U8 => qb_ffi::Ty::U8,
        T::I16 => qb_ffi::Ty::I16,
        T::U16 => qb_ffi::Ty::U16,
        T::I32 => qb_ffi::Ty::I32,
        T::U32 => qb_ffi::Ty::U32,
        T::I64 => qb_ffi::Ty::I64,
        T::U64 => qb_ffi::Ty::U64,
        T::F32 => qb_ffi::Ty::F32,
        T::F64 => qb_ffi::Ty::F64,
        T::F80 => qb_ffi::Ty::F80,
        T::Ptr | T::Str => qb_ffi::Ty::Ptr,
    }
}

impl Vm<'_, '_> {
    /// Address of DECLARE LIBRARY function `i`: the runner's own qb-ext symbols,
    /// then the named library or the default system libraries. 453 = not found.
    pub(super) fn xresolve(&mut self, i: usize) -> Result<usize, i32> {
        if self.xptrs[i] != 0 {
            return Ok(self.xptrs[i]);
        }
        let xf = &self.m.xfns[i];
        if xf.gl {
            // `_gl*`: only inside SUB _GL (error 270 outside it, as in QB64)
            #[cfg(not(target_arch = "wasm32"))]
            {
                if !qb_runtime::gl::in_frame() {
                    return Err(270);
                }
                let p = qb_runtime::gl::proc_address(&xf.name) as usize;
                if p == 0 {
                    return Err(453);
                }
                self.xptrs[i] = p;
                return Ok(p);
            }
            #[cfg(target_arch = "wasm32")]
            return Err(270);
        }
        let mut p = crate::ext_symbol(&xf.name).map(|p| p as usize);
        if p.is_some() {
            // the library reads file names (zip) as OPEN does, pending writes flushed first
            qb_ext::ffi::set_user_path(qb_runtime::gfs::user_path);
        }
        let mut lib = None;
        if p.is_none() && !xf.lib.is_empty() {
            // a library is opened once per run (a failed open too), not at every lookup
            let k = match self.xlibs.iter().position(|(n, _)| *n == xf.lib) {
                Some(k) => k,
                None => {
                    let l = qb_ffi::Library::open_dynamic(&xf.lib, None).map(OpenLibrary::new).map_err(|e| Some(e.to_string()));
                    self.xlibs.push((xf.lib.clone(), l));
                    self.xlibs.len() - 1
                }
            };
            p = self.xlibs[k].1.as_ref().ok().and_then(|l| l.symbol(&xf.name)).map(|p| p as usize);
            lib = Some(k);
        }
        if p.is_none() {
            p = qb_ffi::find_default_symbol(&xf.name).map(|p| p as usize);
        }
        let Some(p) = p else {
            // error 453 alone did not say why: the library's own reason (the files
            // tried, the system's message: a missing DLL it needs, a 32-bit DLL), once
            if let Some(Err(why)) = lib.map(|k| &mut self.xlibs[k].1)
                && let Some(why) = why.take()
            {
                eprintln!("qb-exec: {why}");
            }
            return Err(453);
        };
        self.xptrs[i] = p;
        Ok(p)
    }
}
