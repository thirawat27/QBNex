//! Events (ON TIMER, ON KEY, ON PLAY, ON STRIG, SUB _GL) at the safe points.

use super::*;

pub(super) struct EvShared {
    pub(super) pending: AtomicU32,
}

/// Lets other threads (timer, keyboard, ...) raise events. Event 0 is TIMER.
#[derive(Clone)]
pub struct EventHandle(pub(super) Arc<EvShared>);

impl EventHandle {
    pub fn raise(&self, id: u32) {
        if id < 32 {
            self.0.pending.fetch_or(1 << id, Ordering::Release);
        }
    }
}

/// Event bit native code leaves for, to read the arrays again: one was made by its
/// first use. There is nothing to run.
pub(super) const ARRAYS_EV: u32 = 29;

/// State of `SUB _GL` calls at display frames (a window program; the browser runner has none).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(super) struct GlFrames {
    /// a frame's SUB _GL is running (no nested frame from its safe points)
    pub(super) busy: bool,
}

/// `Gs::ev` of an ON KEY(i) handler: `KEY_EV - i` (timers use their slot >= 0, -1 = plain GOSUB).
pub(super) const KEY_EV: i32 = -2;

/// `Gs::ev` of the ON PLAY handler (below every ON KEY value).
pub(super) const PLAY_EV: i32 = -1000;

/// `Gs::ev` of an ON STRIG handler.
pub(super) const STRIG_EV: i32 = -2000;

impl Vm<'_, '_> {
    /// The handler of event `ev` (`Gs::ev`) has returned: its trap may fire again.
    pub(super) fn handler_done(ev: i32) {
        if ev >= 0 {
            qb_runtime::events::timers().done(ev);
        } else if ev == PLAY_EV {
            qb_runtime::events::play_trap().done();
        } else if ev == STRIG_EV {
            // SAFETY: program thread only.
            unsafe { qb_runtime::events::onstrig_inprogress = 0 };
        } else if ev <= KEY_EV {
            // SAFETY: program thread only.
            unsafe { qb_runtime::events::onkey_inprogress = 0 };
        }
    }

    /// One display frame drawn by `SUB _GL` (the GL display callback): the
    /// software screen goes behind, the program's SUB runs to completion with
    /// the context current, then the frame is swapped. Returns the pc to go on
    /// at (`pc`, or `u32::MAX` when the program ended inside the SUB).
    #[cfg(not(target_arch = "wasm32"))]
    #[cold]
    pub(super) fn gl_frame(&mut self, pc: u32) -> u32 {
        let Some((f, desc)) = self.m.gl_sub else { return pc };
        // with _AUTODISPLAY off, the screen is the one the last _DISPLAY showed
        let manual = self.rt.display.autodisplay == 0;
        let soft = if manual { self.rt.display.shown.take() } else { crate::rt::window_pixels(&self.rt.display) };
        if let Err(e) = qb_runtime::gl::begin_frame(soft.as_ref().map(|(p, w, h)| (p.as_slice(), *w, *h))) {
            eprintln!("qb-exec: SUB _GL is not run: no OpenGL context ({e})");
            // (no OpenGL context could be made: frames are presented in software)
            self.rt.display.gl = false;
            match soft {
                Some((px, w, h)) if manual => crate::rt::window_present_pixels(&px, w, h),
                _ => crate::rt::window_present(&self.rt.display),
            }
            return pc;
        }
        if manual {
            self.rt.display.shown = soft;
        }
        self.gl.busy = true;
        self.handler_enter();
        let depth = self.frames.len();
        let saved = self.stop_depth;
        let r = match self.call(f, desc, pc) {
            Ok(entry) => {
                self.stop_depth = depth;
                let r = self.exec_impl::<false>(entry);
                self.stop_depth = saved;
                r
            }
            Err(c) => Err((c, pc)),
        };
        qb_runtime::gl::end_frame();
        self.gl.busy = false;
        self.handler_leave();
        if qb_runtime::gl::offscreen() && !self.rt.display.screen_hide {
            // no visible OpenGL window (headless): the frame read back goes to the window layer
            if let Some((px, w, h)) = qb_runtime::gl::read_pixels() {
                crate::rt::window_present_pixels(&px, w, h);
            }
        }
        match r {
            Ok(u32::MAX) => u32::MAX,
            Ok(_) => pc,
            Err((code, at)) => {
                // an error inside SUB _GL ends the program (it runs outside the main flow)
                self.rt.flush();
                eprintln!("Unhandled error #{code} on line {} (in SUB _GL)", self.line_of(at));
                self.exit_code = 1;
                u32::MAX
            }
        }
    }

    /// Safe point with pending events: discard events that are OFF, run the
    /// handler of one that is ON as an implicit GOSUB at module level.
    #[cold]
    pub(super) fn dispatch_events(&mut self, pc: u32) -> Option<u32> {
        let bits = self.ev.pending.swap(0, Ordering::AcqRel);
        if bits & (1 << PROFILE_EV) != 0 {
            let at = (self.func_index(pc), self.prof_loc(pc));
            // the line each frame is executing: the caller's is the CALL before its return pc
            let mut stack: Vec<(u32, u32)> = Vec::new();
            let mut cur = pc;
            for (k, fr) in self.frames.iter().enumerate().rev() {
                let f = self.func_index(cur);
                for key in [(f, self.prof_loc(cur)), (f, u32::MAX)] {
                    if !stack.contains(&key) {
                        stack.push(key);
                    }
                }
                if k == 0 {
                    break;
                }
                cur = fr.ret.saturating_sub(1);
            }
            if let Some(p) = self.profile.as_deref_mut() {
                *p.counts.entry(at).or_default() += 1;
                for key in stack {
                    *p.incl.entry(key).or_default() += 1;
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.rt.window {
            if crate::rt::window_closed() {
                // the close box ends the program (unless it reads close requests with `_EXIT`)
                self.exit_code = 0;
                return Some(u32::MAX);
            }
            if bits & (1 << crate::rt::PRESENT_EVENT) != 0 {
                // (the first frames can come before the window is made: a context asked for
                // then is one without a window, which a program with a window cannot have)
                if self.rt.display.gl && !self.gl.busy && qb_runtime::window::qb_window_exists() != 0 {
                    // SUB _GL draws this frame; the register file may move: reload at `pc`
                    return Some(self.gl_frame(pc));
                }
                if self.rt.display.autodisplay != 0 {
                    crate::rt::window_present(&self.rt.display);
                }
            }
        }
        let _ = bits;
        // no new handlers while an ON ERROR handler runs
        if self.in_handler.is_some() {
            return None;
        }
        let mut t = qb_runtime::events::timers();
        for i in 0..t.count() {
            if let Some((id, _)) = t.take(i) {
                drop(t);
                // the handler runs as a GOSUB at module level and returns here
                self.gosub.push(Gs { ev: i, ret: pc, depth: self.frames.len(), view: self.view });
                self.handler_enter();
                if self.view != 0 {
                    self.set_view(0);
                }
                return Some(id - 1);
            }
        }
        drop(t);
        if self.play_poll {
            let notes = qb_audio::ffi::qb_snd_play_notes();
            let due = qb_runtime::events::play_trap().poll(notes);
            if let Some(id) = due {
                self.gosub.push(Gs { ev: PLAY_EV, ret: pc, depth: self.frames.len(), view: self.view });
                self.handler_enter();
                if self.view != 0 {
                    self.set_view(0);
                }
                return Some(id - 1);
            }
        }
        if self.key_poll {
            // ON KEY: keys pressed since the last safe point
            let rt = &mut self.rt;
            rt.input.pump(&mut rt.cmem);
            // SAFETY: program thread only.
            if unsafe { qb_runtime::events::onkey_inprogress } == 0 {
                let hit = qb_runtime::events::with_onkeys(|keys| {
                    keys.iter_mut().enumerate().find(|(_, k)| k.id != 0 && k.active == 1 && k.state > 0).map(|(i, k)| {
                        k.state -= 1;
                        (i, k.id)
                    })
                });
                if let Some((i, id)) = hit {
                    // SAFETY: as above.
                    unsafe { qb_runtime::events::onkey_inprogress = 1 };
                    self.gosub.push(Gs { ev: KEY_EV - i as i32, ret: pc, depth: self.frames.len(), view: self.view });
                    self.handler_enter();
                    if self.view != 0 {
                        self.set_view(0);
                    }
                    return Some(id - 1);
                }
            }
        }
        if !self.strig_slots.is_empty() {
            // ON STRIG: joystick buttons pressed since the last safe point
            let rt = &mut self.rt;
            rt.input.pump(&mut rt.cmem);
            // SAFETY: program thread only.
            if unsafe { qb_runtime::events::onstrig_inprogress } == 0 {
                let hit = qb_runtime::events::with_onstrigs(|slots| {
                    self.strig_slots.iter().find_map(|&s| {
                        let k = &mut slots[s];
                        (k.id != 0 && k.active == 1 && k.state > 0).then(|| {
                            k.state -= 1;
                            k.id
                        })
                    })
                });
                if let Some(id) = hit {
                    // SAFETY: as above.
                    unsafe { qb_runtime::events::onstrig_inprogress = 1 };
                    self.gosub.push(Gs { ev: STRIG_EV, ret: pc, depth: self.frames.len(), view: self.view });
                    self.handler_enter();
                    if self.view != 0 {
                        self.set_view(0);
                    }
                    return Some(id - 1);
                }
            }
        }
        None
    }

    /// ON KEY: safe points look at the keys.
    pub(super) fn start_key_poll(&mut self) {
        if self.key_poll {
            return;
        }
        self.key_poll = true;
        self.start_poll_thread();
    }

    /// ON PLAY: safe points compare the music queue with the trap.
    pub(super) fn start_play_poll(&mut self) {
        self.play_poll = true;
        self.start_poll_thread();
    }

    /// A thread raises event 0 every 10 ms so the VM looks at keys and the music queue.
    pub(super) fn start_poll_thread(&mut self) {
        if self.poll_thread {
            return;
        }
        self.poll_thread = true;
        let ev = self.events();
        std::thread::spawn(move || loop {
            ev.raise(0);
            qb_runtime::systime::sleep_ms(10);
        });
    }

    pub(super) fn start_timer_thread(&mut self) {
        if self.timer_thread {
            return;
        }
        self.timer_thread = true;
        let ev = self.events();
        std::thread::spawn(move || loop {
            let now = qb_runtime::systime::ticks() as f64 * 0.001;
            if qb_runtime::events::timers().tick(now) {
                ev.raise(0);
            }
            qb_runtime::systime::sleep_ms(1);
        });
    }
}
