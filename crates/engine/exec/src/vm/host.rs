//! What the builtins (`rt`) may ask of the VM.

use super::*;
use qb_runtime::mem::MemLock;

impl<'o> Host<'o> for Vm<'_, 'o> {
    fn rt(&mut self) -> &mut RtState<'o> {
        &mut self.rt
    }
    fn err(&self) -> i32 {
        self.err
    }
    fn erl(&self) -> u32 {
        self.erl
    }
    fn errline(&self) -> u32 {
        self.errline
    }
    fn inclerr(&self) -> (u32, Vec<u8>) {
        match self.inclerr {
            Some((l, f)) => (l, self.m.srcfiles.get(f as usize).cloned().unwrap_or_default()),
            None => (0, Vec::new()),
        }
    }
    fn set_last_line(&mut self, n: u32) {
        self.last_line = n;
    }
    fn set_end_code(&mut self, code: i32) {
        self.end_code = code;
    }
    fn try_enter(&mut self, id: u32) {
        let depth = self.frames.len();
        self.try_unwind(depth);
        // The same TRY of the same procedure call is still listed: its body was left
        // by a jump (GOTO, EXIT of a loop around it). It and what was inside it end here.
        if let Some(k) = self.try_stack.iter().rposition(|e| e.id == id && e.depth == depth) {
            self.on_error = self.try_stack[k].handler;
            self.try_stack.truncate(k);
        }
        self.try_stack.push(TryBody { id, depth, gosubs: self.gosub.len(), view: self.view, handler: self.on_error });
    }
    fn try_leave(&mut self) {
        let depth = self.frames.len();
        self.try_unwind(depth);
        if let Some(e) = self.try_stack.pop_if(|e| e.depth == depth) {
            self.on_error = e.handler;
        }
    }
    fn try_catch(&mut self) {
        self.try_caught = true;
    }
    fn bytes(&mut self, p: u64, len: usize) -> crate::rt::R<&mut [u8]> {
        self.mem.bytes(p, len).map_err(Stop::Err)
    }
    fn array_extent(&mut self, p: u64) -> crate::rt::R<(u64, u64)> {
        self.mem.array_extent(p).map_err(Stop::Err)
    }
    fn array_dims(&mut self, p: u64) -> crate::rt::R<(Vec<(i64, i64)>, bool)> {
        self.mem.dims(p).map_err(Stop::Err)
    }
    fn array_redim(&mut self, p: u64, dims: Vec<(i64, i64)>) -> crate::rt::R<()> {
        self.change_array(p, false, |m| m.dim(p, crate::bytecode::DimMode::Redim, dims)).map_err(Stop::Err)
    }
    fn str_data(&mut self, p: u64) -> crate::rt::R<u64> {
        self.mem.str_data(p).map_err(Stop::Err)
    }
    fn var_lock(&mut self, p: u64) -> Option<*mut MemLock> {
        self.mem.lock_at(p)
    }
    fn str_lock(&mut self, p: u64) -> crate::rt::R<Option<*mut MemLock>> {
        self.mem.str_lock(p).map_err(Stop::Err)
    }
    fn load_str(&mut self, p: u64) -> crate::rt::R<Vec<u8>> {
        self.mem.ld_str(p).map(|s| s.to_vec()).map_err(Stop::Err)
    }
    fn objects(&mut self) -> &mut crate::mem::Mem {
        &mut self.mem
    }
    fn store_str(&mut self, p: u64, s: &[u8]) -> crate::rt::R<()> {
        rt::str_store_hook(&mut self.rt, p, s.len());
        self.mem.st_str(p, s).map_err(Stop::Err)
    }
}
