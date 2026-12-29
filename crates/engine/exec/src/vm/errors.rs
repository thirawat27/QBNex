//! Errors: the line they happened on, ON ERROR, RESUME and TRY.

use super::*;

/// A TRY body being executed.
#[derive(Debug, Clone, Copy)]
pub(super) struct TryBody {
    /// number of the TRY statement
    pub(super) id: u32,
    /// frames, waiting GOSUBs and the current view when it was entered
    pub(super) depth: usize,
    pub(super) gosubs: usize,
    pub(super) view: usize,
    /// the ON ERROR handler that was set before it
    pub(super) handler: Option<u32>,
}

impl Vm<'_, '_> {
    /// Ends the TRY bodies of procedure calls deeper than `depth` (EXIT SUB inside a
    /// TRY, or a handler that left the procedure): the handler set before the first
    /// of them is in force again.
    pub(super) fn try_unwind(&mut self, depth: usize) {
        while let Some(e) = self.try_stack.pop_if(|e| e.depth > depth) {
            self.on_error = e.handler;
        }
    }

    pub(super) fn func_of(&self, pc: u32) -> &Func {
        let fs = &self.m.funcs;
        let i = fs.partition_point(|f| f.entry <= pc).saturating_sub(1);
        &fs[i]
    }

    pub(super) fn func_index(&self, pc: u32) -> u32 {
        self.m.funcs.partition_point(|f| f.entry <= pc).saturating_sub(1) as u32
    }

    /// Index in `stmts` of the statement containing `pc`: none before the
    /// function's first `line` (the previous statement is another function's).
    pub(super) fn stmt_of(&self, pc: u32) -> Option<usize> {
        let s = &self.m.stmts;
        let i = s.partition_point(|x| x.0 <= pc).checked_sub(1)?;
        (s[i].0 >= self.func_of(pc).entry).then_some(i)
    }

    pub(super) fn line_of(&self, pc: u32) -> u32 {
        self.stmt_of(pc).map_or(0, |i| self.m.stmts[i].1)
    }

    /// (line in the file, index into `srcfiles`) when the statement at `pc` is inside an
    /// `$INCLUDE` file
    pub(super) fn incl_of(&self, pc: u32) -> Option<(u32, u32)> {
        let i = self.stmt_of(pc)? as u32;
        let k = self.m.incls.binary_search_by_key(&i, |x| x.0).ok()?;
        let (_, line, file) = self.m.incls[k];
        Some((line, file))
    }

    pub(super) fn stmt_start(&self, pc: u32) -> u32 {
        let f = self.func_of(pc);
        let s = &self.m.stmts;
        let i = s.partition_point(|x| x.0 <= pc);
        if i > 0 && s[i - 1].0 >= f.entry {
            s[i - 1].0
        } else {
            f.entry
        }
    }

    pub(super) fn next_stmt(&self, pc: u32) -> u32 {
        let f = self.func_of(pc);
        let start = self.stmt_start(pc);
        let s = &self.m.stmts;
        let i = s.partition_point(|x| x.0 <= start);
        match s.get(i) {
            Some(&(p, _)) if p < f.end => p,
            _ => f.end - 1,
        }
    }

    /// Error dispatch: jump to the ON ERROR handler (module-level view, SUB
    /// frames kept so RESUME can return into them) or stop the program.
    pub(super) fn raise(&mut self, code: i32, at: u32) -> Result<u32, RunError> {
        let unhandled = !matches!((self.on_error, self.in_handler), (Some(_), None));
        if unhandled && self.continue_unhandled {
            // unhandled error: with QBNEX_NO_ERROR_DIALOG or redirected output the
            // dialog becomes one stderr line and the program ends with exit code 1; otherwise
            // (headless, nobody answers the dialog) a non-critical error continues after the statement
            // COMMAND$(0): std::env::args() panicked on a program path that is not Unicode
            let cmd0 = crate::rt::builtins::program_args().first().cloned().unwrap_or_default();
            let (incl, file) = match self.incl_of(at) {
                Some((l, f)) => (l, self.m.srcfiles.get(f as usize).map(Vec::as_slice)),
                None => (0, None),
            };
            let d = qb_runtime::error::error_dialog(code as u32, self.line_of(at), incl, file, &cmd0);
            let nd = qb_runtime::error::no_dialog_now();
            // what the program printed comes before the report on stderr
            self.rt.flush();
            if nd || d.critical {
                let line = qb_runtime::error::report_line(&d.title, &d.body);
                use std::io::Write;
                let mut e = std::io::stderr().lock();
                let _ = e.write_all(&line);
                let _ = e.write_all(b"\n");
                return Err(RunError { code, line: self.line_of(at), msg: "reported".into() });
            }
            eprintln!("{}: {}", String::from_utf8_lossy(&d.title), String::from_utf8_lossy(&d.body));
            return Ok(self.next_stmt(at));
        }
        match (self.on_error, self.in_handler) {
            (Some(h), None) => {
                self.err = code;
                self.errline = self.line_of(at);
                self.inclerr = self.incl_of(at);
                self.erl = self.last_line;
                self.in_handler = Some((at, self.view));
                self.handler_enter();
                self.set_view(0);
                Ok(h)
            }
            _ => Err(RunError { code, line: self.line_of(at), msg: format!("error {code}") }),
        }
    }

    pub(super) fn resume(&mut self, k: ResumeK, t: u32) -> Result<u32, i32> {
        let (at, view) = self.in_handler.take().ok_or(20)?; // RESUME without error
        Ok(match k {
            ResumeK::Same => {
                self.set_view(view);
                self.handler_leave();
                self.stmt_start(at)
            }
            ResumeK::Next => {
                self.set_view(view);
                self.handler_leave();
                let at = if std::mem::take(&mut self.try_caught) { self.leave_to_try(at) } else { at };
                self.next_stmt(at)
            }
            ResumeK::Label => {
                // RESUME label unwinds to the main module
                self.unwind_to_main();
                t
            }
        })
    }

    /// An error in a procedure or GOSUB routine called from a TRY body ends the calls: the
    /// frames and GOSUBs made since the TRY began are dropped. Returns the pc in the TRY
    /// body the error counts for: `at` itself, or the call.
    pub(super) fn leave_to_try(&mut self, at: u32) -> u32 {
        let Some(&t) = self.try_stack.last() else { return at };
        // an event handler that interrupted the body goes on: what it interrupted, and the
        // trap it holds, are not the TRY's to end. A callback's frames belong to the
        // library that called it.
        if self.stop_depth != usize::MAX || self.gosub.get(t.gosubs..).is_none_or(|g| g.iter().any(|g| g.ev != -1)) {
            return at;
        }
        let at = match (self.gosub.get(t.gosubs), self.frames.get(t.depth)) {
            (Some(g), _) if g.depth == t.depth => g.ret - 1,
            (_, Some(f)) => f.ret - 1,
            _ => at,
        };
        self.drop_frames(t.depth);
        self.gosub.truncate(t.gosubs);
        self.set_view(t.view);
        at
    }

    /// Drops the frames above the first `depth`, innermost first: each procedure's BYREF
    /// copies go back to its caller as at RET, so nothing it changed is lost. The view follows to the last caller.
    pub(crate) fn drop_frames(&mut self, depth: usize) {
        while self.frames.len() > depth {
            let fr = self.frames.pop().unwrap();
            let cx = self.ctx(fr.caller_view);
            self.unbind_args(&fr, cx, usize::MAX);
            self.drop_window(&fr);
            self.set_view(fr.caller_view);
        }
    }

    /// Leaves every procedure: the main module's frame is the only one left and the
    /// current one (RESUME label, RETURN label out of an event handler).
    pub(super) fn unwind_to_main(&mut self) {
        // the copies of procedures under a handler first take what the handler
        // left in their arguments; then, innermost first, each procedure's copies
        // go back to its caller as at RET, so nothing the procedures changed is lost
        if let Some(&top) = self.byref_sync.last() {
            self.sync_frames(1, top, false);
        }
        self.byref_sync.clear();
        self.drop_frames(1);
        while let Some(g) = self.gosub.pop_if(|g| g.depth > 1) {
            // an event handler that is left has ended: its trap may fire again
            if g.ev != -1 {
                Self::handler_done(g.ev);
            }
        }
        // as RET does: the TRY bodies of the procedures left end with them, or the next
        // TRY of the main module would take back a dead procedure's handler
        self.try_unwind(1);
        self.set_view(0);
    }
}
