//! Sound handles and the mixer, with the behaviour of QB64's `_SND*`
//! functions and the parts of miniaudio's `ma_sound` they relied on:
//! play/stop/loop/seek, volume, pan, stop time, at-end.
//!
//! All state lives in one [`Engine`] behind one mutex (see [`crate::ffi`]):
//! the BASIC thread and the device callback ([`Engine::render`]) both lock
//! it, so there is no data race between `_SND*` calls and playback.

use std::sync::Arc;

use crate::decode::{Pcm, SampleFormat};
use crate::mml::{Sink, Synth};
use crate::queue::RawQueue;
use crate::stream::Stream;
use crate::synth::{NoteGen, VOICE_COUNT};

pub const INVALID_SOUND_HANDLE: i32 = -1;
pub const QB_TRUE: i32 = -1;
pub const QB_FALSE: i32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundKind {
    None,
    Static,
    Raw,
}

/// miniaudio flags that legacy stored per handle and that change behaviour.
pub const FLAG_STREAM: u32 = 1;
pub const FLAG_DECODE: u32 = 2;

/// A playing instance of decoded data (`ma_sound`), or of a file decoded
/// while it plays (`stream`; `data` is then empty).
pub struct Playback {
    pub data: Arc<Pcm>,
    pub stream: Option<Box<Stream>>,
    /// The frames the mixer reads from `stream`.
    scratch: Vec<f32>,
    pub cursor: usize,
    pub playing: bool,
    pub looping: bool,
    pub at_end: bool,
    pub volume: f32,
    pub pan: f32,
    /// `Some(x, y, z)` when `_SNDBAL` set a 3-D position.
    pub position: Option<[f32; 3]>,
    /// Frames the sound plays before it stops (`_SNDLIMIT`), counted from
    /// its start by `played`.
    pub limit: Option<u64>,
    pub played: u64,
}

impl Playback {
    fn new(data: Arc<Pcm>) -> Self {
        Playback { data, stream: None, scratch: Vec::new(), cursor: 0, playing: false, looping: false, at_end: false, volume: 1.0, pan: 0.0, position: None, limit: None, played: 0 }
    }

    fn streamed(stream: Stream) -> Self {
        let empty = Pcm::new(SampleFormat::F32, 2, 0, Vec::new());
        let mut p = Playback::new(Arc::new(empty));
        p.stream = Some(Box::new(stream));
        p
    }

    /// Length in frames (of a streamed file: as its headers tell, 0 when unknown).
    pub fn frames(&self) -> usize {
        match &self.stream {
            Some(s) => s.frames(),
            None => self.data.frames,
        }
    }

    /// The `_SNDLIMIT` was reached: the sound stops where it is (`_SNDPLAY`
    /// goes on from there) and the limit is used up, as miniaudio's stop time.
    fn stop_at_limit(&mut self) {
        self.playing = false;
        self.limit = None;
        self.played = 0;
    }

    fn set_looping(&mut self, on: bool) {
        self.looping = on;
        if let Some(st) = &self.stream {
            st.set_looping(on);
        }
    }

    /// `_SNDPLAY` and `_SNDLOOP`: a sound that starts over (not one resumed
    /// after `_SNDPAUSE`) counts its `_SNDLIMIT` from here.
    fn begin(&mut self, looping: bool) {
        if self.playing && (!self.looping || self.at_end) {
            self.seek(0);
        }
        if self.playing || self.at_end || self.cursor == 0 {
            self.played = 0;
        }
        self.start();
        self.set_looping(looping);
    }

    /// `ma_sound_start`: a sound at its end restarts from the beginning.
    fn start(&mut self) {
        if self.at_end {
            self.seek(0);
        }
        self.playing = true;
    }

    fn seek(&mut self, frame: usize) {
        match &self.stream {
            Some(st) => {
                // (a file whose length is unknown is not clamped)
                self.cursor = if self.frames() > 0 { frame.min(self.frames()) } else { frame };
                st.seek(self.cursor as u64);
            }
            None => self.cursor = frame.min(self.data.frames),
        }
        self.at_end = false;
    }
}

pub struct Handle {
    pub used: bool,
    pub kind: SoundKind,
    pub auto_kill: bool,
    pub flags: u32,
    pub sound: Option<Playback>,
    pub raw: Option<RawQueue>,
    /// `(lock_offset, lock_id)` of the `_MEM` lock created by `_MEMSOUND`.
    pub mem_lock: Option<(usize, i64)>,
}

impl Handle {
    fn new() -> Self {
        Handle { used: false, kind: SoundKind::None, auto_kill: false, flags: 0, sound: None, raw: None, mem_lock: None }
    }
}

/// Result of `_MEMSOUND` before the caller attaches a `_MEM` lock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MemSound {
    pub offset: usize,
    pub size: usize,
    pub element_size: usize,
    pub mem_type: i32,
    pub lock: Option<(usize, i64)>,
}

pub struct Engine {
    pub initialized: bool,
    pub init_failed: bool,
    pub rate: u32,
    pub synth: Synth,
    pub voices: Vec<RawQueue>,
    pub handles: Vec<Handle>,
    lowest_free: usize,
    snd_internal: i32,
    snd_internal_raw: i32,
    /// `_MEM` locks released by freed handles, for the caller to free (`free_mem_lock`).
    pub released_locks: Vec<usize>,
}

struct VoiceSink<'a>(&'a mut [RawQueue]);
impl Sink for VoiceSink<'_> {
    fn send(&mut self, voice: usize, frames: &[i16]) {
        if let Some(q) = self.0.get_mut(voice) {
            q.push_i16(frames);
        }
    }
    fn note_ends(&mut self, voice: usize, ends: &[usize]) {
        if let Some(q) = self.0.get_mut(voice) {
            q.mark_note_ends(ends);
        }
    }
    fn send_vec(&mut self, voice: usize, frames: Vec<i16>) {
        if let Some(q) = self.0.get_mut(voice) {
            q.push_i16_vec(frames);
        }
    }
    fn held_frames(&self, voice: usize) -> usize {
        self.0.get(voice).map_or(0, RawQueue::held_frames)
    }
    fn send_note(&mut self, voice: usize, note: NoteGen) {
        if let Some(q) = self.0.get_mut(voice) {
            q.push_note(note);
        }
    }
}

/// What SOUND or PLAY rendered from a copy of the synth state, without the
/// engine lock (the device callback needs it), for [`Engine::queue_rendered`].
#[derive(Default)]
pub struct Rendered {
    parts: Vec<RenderedPart>,
    /// Frames each voice held queued when the job was taken, plus those sent since.
    held: [usize; VOICE_COUNT],
}

impl Rendered {
    /// Rendering for voices that hold `held` frames queued ([`Engine::held_frames`]).
    pub fn after(held: [usize; VOICE_COUNT]) -> Self {
        Rendered { parts: Vec::new(), held }
    }

    fn add_held(&mut self, voice: usize, frames: usize) {
        if let Some(h) = self.held.get_mut(voice) {
            *h = h.saturating_add(frames);
        }
    }
}

enum RenderedPart {
    Frames(usize, Vec<i16>),
    Ends(usize, Vec<usize>),
    Note(usize, NoteGen),
}

impl Sink for Rendered {
    fn send(&mut self, voice: usize, frames: &[i16]) {
        self.send_vec(voice, frames.to_vec());
    }
    fn send_vec(&mut self, voice: usize, frames: Vec<i16>) {
        self.add_held(voice, frames.len() / 2);
        self.parts.push(RenderedPart::Frames(voice, frames));
    }
    fn held_frames(&self, voice: usize) -> usize {
        self.held.get(voice).copied().unwrap_or(0)
    }
    fn note_ends(&mut self, voice: usize, ends: &[usize]) {
        self.parts.push(RenderedPart::Ends(voice, ends.to_vec()));
    }
    fn send_note(&mut self, voice: usize, note: NoteGen) {
        self.parts.push(RenderedPart::Note(voice, note));
    }
}

/// miniaudio `ma_pan_mode_pan` on a stereo frame.
fn apply_pan(pan: f32, l: f32, r: f32) -> (f32, f32) {
    let pan = pan.clamp(-1.0, 1.0);
    if pan > 0.0 {
        (l * (1.0 - pan), r + l * pan)
    } else if pan < 0.0 {
        (l + r * -pan, r * (1.0 + pan))
    } else {
        (l, r)
    }
}

/// 3-D position to (gain, pan): inverse distance (min 1, rolloff 1) and the
/// x direction as stereo pan. Approximates miniaudio's spatializer.
fn spatial(pos: [f32; 3]) -> (f32, f32) {
    let d = (pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2]).sqrt();
    let gain = if d > 1.0 { 1.0 / d } else { 1.0 };
    let pan = if d > 0.0 { pos[0] / d } else { 0.0 };
    (gain, pan)
}

impl Default for Engine {
    fn default() -> Self {
        Engine {
            initialized: false,
            init_failed: false,
            rate: 0,
            synth: Synth::default(),
            voices: Vec::new(),
            handles: Vec::new(),
            lowest_free: 0,
            snd_internal: INVALID_SOUND_HANDLE,
            snd_internal_raw: INVALID_SOUND_HANDLE,
            released_locks: Vec::new(),
        }
    }
}

impl Engine {
    /// Brings the engine up at `rate` (the device rate, or any rate offline).
    pub fn start(&mut self, rate: u32) {
        self.rate = rate;
        self.initialized = true;
        self.voices = (0..VOICE_COUNT).map(|_| RawQueue::new(rate)).collect();
        // Reserve handle 0 so user-visible handles stay strictly positive.
        self.snd_internal = self.allocate();
        self.synth.current_voice = 0;
        self.synth.next_voice = 0;
        self.synth.voice_pinned = false;
    }

    /// `snd_un_init`: frees every handle; synth settings are kept, as in legacy.
    pub fn stop(&mut self) {
        if !self.initialized {
            return;
        }
        self.voices.clear();
        for v in self.synth.voices.iter_mut() {
            v.custom_wave = Vec::new();
        }
        for h in 0..self.handles.len() {
            self.free(h as i32);
        }
        self.handles.clear();
        self.lowest_free = 0;
        self.snd_internal = INVALID_SOUND_HANDLE;
        self.snd_internal_raw = INVALID_SOUND_HANDLE;
        self.initialized = false;
    }

    // ---- handle table (AllocateSoundHandle / FreeSoundHandle) --------------

    fn allocate(&mut self) -> i32 {
        if !self.initialized {
            return INVALID_SOUND_HANDLE;
        }
        let n = self.handles.len();
        let mut h = (self.lowest_free..n).find(|&h| !self.handles[h].used).unwrap_or(n);
        if h >= n {
            h = (0..n).find(|&h| !self.handles[h].used).unwrap_or(n);
        }
        if h >= n {
            self.handles.push(Handle::new());
            h = self.handles.len() - 1;
        }
        let hd = &mut self.handles[h];
        *hd = Handle::new();
        hd.used = true;
        self.lowest_free = h + 1;
        h as i32
    }

    fn free(&mut self, handle: i32) {
        if !self.initialized || handle < 0 || handle as usize >= self.handles.len() || !self.handles[handle as usize].used {
            return;
        }
        let h = &mut self.handles[handle as usize];
        h.sound = None;
        h.raw = None;
        if let Some((off, _)) = h.mem_lock.take() {
            self.released_locks.push(off);
        }
        h.used = false;
        h.kind = SoundKind::None;
        if (handle as usize) < self.lowest_free {
            self.lowest_free = handle as usize;
        }
    }

    /// IS_SOUND_HANDLE_VALID
    fn valid(&self, h: i32) -> bool {
        h > 0 && (h as usize) < self.handles.len() && self.handles[h as usize].used && !self.handles[h as usize].auto_kill
    }

    fn valid_kind(&self, h: i32, kind: SoundKind) -> bool {
        self.initialized && self.valid(h) && self.handles[h as usize].kind == kind
    }

    fn sound_mut(&mut self, h: i32) -> Option<&mut Playback> {
        if self.valid_kind(h, SoundKind::Static) {
            self.handles[h as usize].sound.as_mut()
        } else {
            None
        }
    }

    // ---- synth -------------------------------------------------------------

    pub fn sound(&mut self, frequency: f64, ticks: f64) -> Result<(), i32> {
        if self.sound_stop(frequency, ticks) {
            return Ok(());
        }
        let (rate, init) = (self.rate, self.initialized);
        let mut sink = VoiceSink(&mut self.voices);
        self.synth.sound(rate, init, frequency, ticks, &mut sink)
    }

    /// `SOUND f, 0`: what SOUND and PLAY queued stops (QBasic); volume and
    /// pan stay. False for any other SOUND.
    pub fn sound_stop(&mut self, frequency: f64, ticks: f64) -> bool {
        let rate = self.rate;
        if !(self.initialized && ticks == 0.0 && (frequency == 0.0 || (37.0..=32767.0).contains(&frequency))) {
            return false;
        }
        for q in &mut self.voices {
            let (volume, pan) = (q.volume, q.pan);
            *q = RawQueue::new(rate);
            q.volume = volume;
            q.pan = pan;
        }
        true
    }

    /// The synth state, device rate and whether the engine is up, to render
    /// SOUND or PLAY without the lock.
    pub fn synth_job(&self) -> (Synth, u32, bool) {
        (self.synth.clone(), self.rate, self.initialized)
    }

    /// Frames each synth voice holds queued (what a PLAY rendered without the
    /// lock adds to, see [`Rendered::after`]).
    pub fn held_frames(&self) -> [usize; VOICE_COUNT] {
        std::array::from_fn(|v| self.voices.get(v).map_or(0, RawQueue::held_frames))
    }

    /// Takes back the synth state of [`Self::synth_job`] and queues what it rendered.
    pub fn queue_rendered(&mut self, synth: Synth, out: Rendered) {
        self.synth = synth;
        let mut sink = VoiceSink(&mut self.voices);
        for part in out.parts {
            match part {
                RenderedPart::Frames(v, f) => sink.send_vec(v, f),
                RenderedPart::Ends(v, e) => sink.note_ends(v, &e),
                RenderedPart::Note(v, n) => sink.send_note(v, n),
            }
        }
    }

    pub fn play(&mut self, s: &[u8], vars: &dyn crate::mml::VarReader) -> Result<(), i32> {
        let (rate, init) = (self.rate, self.initialized);
        let mut sink = VoiceSink(&mut self.voices);
        self.synth.play(rate, init, s, vars, &mut sink)
    }

    /// `PLAY(n)`: frames left to play on the busiest voice.
    pub fn play_remaining(&mut self) -> i32 {
        if !self.initialized {
            return 0;
        }
        let mut m = 0i32;
        for q in &mut self.voices {
            q.force_last();
            m = m.max(q.frames_remaining() as i32);
        }
        m
    }

    /// PLAY notes queued and not fully played on the busiest voice (`ON PLAY(n)`).
    pub fn play_notes_remaining(&mut self) -> i32 {
        if !self.initialized {
            return 0;
        }
        self.voices.iter_mut().map(|q| q.notes_remaining() as i32).max().unwrap_or(0)
    }

    // ---- static sounds -----------------------------------------------------

    /// `_SNDOPEN` once the file has been decoded (decoding happens outside the lock).
    pub fn open_decoded(&mut self, pcm: Option<Pcm>, flags: u32) -> i32 {
        // a file that did not decode takes no handle
        let Some(p) = pcm else { return INVALID_SOUND_HANDLE };
        self.open_static(Playback::new(Arc::new(p)), flags)
    }

    /// `_SNDOPEN(f$, "STREAM")` and `_SNDPLAYFILE` of a file decoded while it plays.
    pub fn open_stream(&mut self, stream: Stream, flags: u32) -> i32 {
        self.open_static(Playback::streamed(stream), flags)
    }

    /// A new handle of a static (file) sound playing `sound`.
    fn open_static(&mut self, sound: Playback, flags: u32) -> i32 {
        if !self.initialized {
            return INVALID_SOUND_HANDLE;
        }
        let h = self.allocate();
        if h < 1 {
            return INVALID_SOUND_HANDLE;
        }
        let hd = &mut self.handles[h as usize];
        hd.kind = SoundKind::Static;
        hd.flags = flags;
        hd.sound = Some(sound);
        h
    }

    /// `_SNDCLOSE`: the sound is freed once it has finished; a looping one
    /// finishes the pass it plays (it used to loop on, unreachable, forever).
    pub fn close(&mut self, h: i32) {
        if self.initialized && self.valid(h) {
            self.raw_done(h, true);
            let hd = &mut self.handles[h as usize];
            if let Some(s) = hd.sound.as_mut() {
                s.set_looping(false);
            }
            hd.auto_kill = true;
        }
    }

    pub fn copy(&mut self, src: i32) -> i32 {
        if !self.valid_kind(src, SoundKind::Static) {
            return INVALID_SOUND_HANDLE;
        }
        let flags = self.handles[src as usize].flags;
        let data = self.handles[src as usize].sound.as_ref().map(|s| s.data.clone());
        let dst = self.allocate();
        if dst < 1 {
            return INVALID_SOUND_HANDLE;
        }
        // ma_sound_init_copy cannot copy streamed sounds
        match data {
            Some(d) if flags & FLAG_STREAM == 0 => {
                let hd = &mut self.handles[dst as usize];
                hd.kind = SoundKind::Static;
                hd.flags = flags;
                hd.sound = Some(Playback::new(d));
                dst
            }
            _ => {
                self.handles[dst as usize].used = false;
                INVALID_SOUND_HANDLE
            }
        }
    }

    pub fn play_sound(&mut self, h: i32) {
        if let Some(s) = self.sound_mut(h) {
            s.begin(false);
        }
    }

    pub fn loop_sound(&mut self, h: i32) {
        if let Some(s) = self.sound_mut(h) {
            s.begin(true);
        }
    }

    pub fn play_copy(&mut self, src: i32, volume: f64, passed: i32) {
        let dst = self.copy(src);
        if dst > 0 {
            if passed != 0
                && let Some(s) = self.handles[dst as usize].sound.as_mut() {
                    s.volume = volume as f32;
                }
            self.play_sound(dst);
            self.handles[dst as usize].auto_kill = true;
        }
    }

    /// `_SNDPLAYFILE` after `open_decoded(.., FLAG_STREAM)`.
    pub fn play_file(&mut self, h: i32, volume: f64, passed: i32) {
        if h > 0 {
            if passed & 2 != 0
                && let Some(s) = self.handles[h as usize].sound.as_mut() {
                    s.volume = volume as f32;
                }
            self.play_sound(h);
            self.handles[h as usize].auto_kill = true;
        }
    }

    pub fn pause(&mut self, h: i32) {
        if let Some(s) = self.sound_mut(h) {
            s.playing = false;
        }
    }

    pub fn playing(&mut self, h: i32) -> i32 {
        match self.sound_mut(h) {
            Some(s) if s.playing => QB_TRUE,
            _ => QB_FALSE,
        }
    }

    pub fn paused(&mut self, h: i32) -> i32 {
        match self.sound_mut(h) {
            Some(s) if !s.playing && (s.looping || !s.at_end) => QB_TRUE,
            _ => QB_FALSE,
        }
    }

    pub fn set_volume(&mut self, h: i32, v: f32) {
        if self.initialized && self.valid(h) {
            let hd = &mut self.handles[h as usize];
            match hd.kind {
                SoundKind::Static => {
                    if let Some(s) = hd.sound.as_mut() {
                        s.volume = v;
                    }
                }
                SoundKind::Raw => {
                    if let Some(q) = hd.raw.as_mut() {
                        q.volume = v;
                    }
                }
                SoundKind::None => {}
            }
        }
    }

    /// `_SNDBAL h, x, y, z, channel`; passed: 1 = x, 2 = y, 4 = z.
    pub fn balance(&mut self, h: i32, x: f64, y: f64, z: f64, passed: i32) {
        if !(self.initialized && self.valid(h)) {
            return;
        }
        let hd = &mut self.handles[h as usize];
        let spatial_req = passed & 2 != 0 || passed & 4 != 0;
        match hd.kind {
            SoundKind::Static => {
                let Some(s) = hd.sound.as_mut() else { return };
                if spatial_req {
                    let cur = s.position.unwrap_or([0.0; 3]);
                    let nx = if passed & 1 != 0 { x as f32 } else { cur[0] };
                    let ny = if passed & 2 != 0 { y as f32 } else { cur[1] };
                    let nz = if passed & 4 != 0 { z as f32 } else { cur[2] };
                    s.position = Some([nx, ny, nz]);
                } else {
                    s.position = None;
                    s.pan = x as f32;
                }
            }
            SoundKind::Raw => {
                // Raw streams keep only stereo pan (3-D positions map to their pan).
                if let Some(q) = hd.raw.as_mut() {
                    q.pan = if spatial_req { spatial([x as f32, y as f32, z as f32]).1 } else { x as f32 };
                }
            }
            SoundKind::None => {}
        }
    }

    /// `_SNDLEN` in seconds (single precision, as legacy).
    pub fn length(&mut self, h: i32) -> f64 {
        let rate = self.rate;
        match self.sound_mut(h) {
            Some(s) if rate > 0 => (s.frames() as f32 / rate as f32) as f64,
            _ => 0.0,
        }
    }

    pub fn get_pos(&mut self, h: i32) -> f64 {
        let rate = self.rate;
        match self.sound_mut(h) {
            Some(s) if rate > 0 => (s.cursor as f32 / rate as f32) as f64,
            _ => 0.0,
        }
    }

    pub fn set_pos(&mut self, h: i32, seconds: f64) {
        let rate = self.rate;
        if let Some(s) = self.sound_mut(h) {
            if rate == 0 {
                return;
            }
            let frames = s.frames();
            // a stream of unknown length (0 frames) has no end to pass; it seeks
            if frames > 0 && seconds > frames as f64 / f64::from(rate) {
                s.playing = false;
                return;
            }
            s.seek((seconds * f64::from(rate)) as usize);
        }
    }

    /// `_SNDLIMIT`: the sound plays at most `seconds` from its start
    /// (`_SNDPLAY`/`_SNDLOOP`), as QB64 documents it. Legacy handed miniaudio
    /// an absolute engine time, so the limit counted from when the audio
    /// engine started and a sound played late in a program stopped at once.
    pub fn limit(&mut self, h: i32, seconds: f64) {
        let rate = self.rate as u64;
        if let Some(s) = self.sound_mut(h) {
            let ms = (seconds * 1000.0) as u64;
            s.limit = Some((u128::from(ms) * u128::from(rate) / 1000).min(u128::from(u64::MAX)) as u64);
        }
    }

    pub fn stop_sound(&mut self, h: i32) {
        if let Some(s) = self.sound_mut(h) {
            s.playing = false;
            s.seek(0);
        }
    }

    // ---- raw streams -------------------------------------------------------

    pub fn open_raw(&mut self) -> i32 {
        if !self.initialized {
            return INVALID_SOUND_HANDLE;
        }
        let h = self.allocate();
        if h < 1 {
            return INVALID_SOUND_HANDLE;
        }
        let rate = self.rate;
        let hd = &mut self.handles[h as usize];
        hd.kind = SoundKind::Raw;
        hd.raw = Some(RawQueue::new(rate));
        h
    }

    /// `_SNDRAW l, r, h`; passed: 1 = right, 2 = handle.
    pub fn raw(&mut self, left: f32, mut right: f32, mut h: i32, passed: i32) {
        if passed & 2 == 0 {
            if self.snd_internal_raw < 1 {
                self.snd_internal_raw = self.open_raw();
            }
            h = self.snd_internal_raw;
        }
        if self.valid_kind(h, SoundKind::Raw) {
            if passed & 1 == 0 {
                right = left;
            }
            if let Some(q) = self.handles[h as usize].raw.as_mut() {
                q.push(left, right);
            }
        }
    }

    pub fn raw_done(&mut self, mut h: i32, passed: bool) {
        if !passed {
            h = self.snd_internal_raw;
        }
        if self.valid_kind(h, SoundKind::Raw)
            && let Some(q) = self.handles[h as usize].raw.as_mut() {
                q.force_last();
            }
    }

    pub fn raw_len(&mut self, mut h: i32, passed: bool) -> f64 {
        if !passed {
            h = self.snd_internal_raw;
        }
        let rate = self.rate;
        if self.valid_kind(h, SoundKind::Raw)
            && let Some(q) = self.handles[h as usize].raw.as_mut() {
                if q.block_count() > 1 {
                    q.force_last();
                }
                let f = q.frames_remaining();
                return if f == 0 || rate == 0 { 0.0 } else { f as f64 / rate as f64 };
            }
        0.0
    }

    // ---- _MEMSOUND ---------------------------------------------------------

    /// None = error (the caller returns an empty _MEM). `target_channel` must be 0 or 1.
    pub fn mem_sound(&mut self, h: i32, target_channel: i32) -> Option<MemSound> {
        if !self.valid_kind(h, SoundKind::Static) {
            return None;
        }
        let hd = &self.handles[h as usize];
        if hd.flags & FLAG_STREAM != 0 || hd.flags & FLAG_DECODE == 0 {
            return None;
        }
        if target_channel != 0 && target_channel != 1 {
            return None;
        }
        let s = hd.sound.as_ref()?;
        let pcm = &s.data;
        let mut mem_type = if pcm.format == crate::decode::SampleFormat::F32 { 4 } else { 1 };
        if pcm.format == crate::decode::SampleFormat::U8 {
            mem_type |= 2;
        }
        Some(MemSound {
            // the program may write here (_MEMPUT): the bytes allow changes behind the shared Arc
            offset: pcm.data.as_mut_ptr() as usize,
            size: pcm.frames * pcm.bytes_per_frame(),
            element_size: pcm.bytes_per_frame(),
            mem_type,
            lock: hd.mem_lock,
        })
    }

    pub fn set_mem_lock(&mut self, h: i32, offset: usize, id: i64) {
        if h > 0 && (h as usize) < self.handles.len() && self.handles[h as usize].used {
            self.handles[h as usize].mem_lock = Some((offset, id));
        }
    }

    // ---- main loop and mixer -----------------------------------------------

    /// `snd_mainloop`: disposes auto-kill handles that finished.
    pub fn housekeeping(&mut self) {
        if !self.initialized {
            return;
        }
        for h in 0..self.handles.len() {
            let hd = &self.handles[h];
            if !hd.used || !hd.auto_kill {
                continue;
            }
            let done = match hd.kind {
                SoundKind::Static => !hd.sound.as_ref().map(|s| s.playing).unwrap_or(false),
                SoundKind::Raw => hd.raw.as_ref().map(|q| q.frames_remaining() == 0).unwrap_or(true),
                SoundKind::None => false,
            };
            if done {
                self.free(h as i32);
            }
        }
    }

    /// Mixes `out.len() / 2` stereo frames (device callback or offline).
    pub fn render(&mut self, out: &mut [f32]) {
        for x in out.iter_mut() {
            *x = 0.0;
        }
        if !self.initialized {
            return;
        }
        for q in self.voices.iter_mut() {
            mix_queue(q, out);
        }
        for h in self.handles.iter_mut() {
            if !h.used {
                continue;
            }
            if let Some(q) = h.raw.as_mut() {
                mix_queue(q, out);
            }
            if let Some(s) = h.sound.as_mut() {
                mix_sound(s, out);
            }
        }
        for x in out.iter_mut() {
            *x = x.clamp(-1.0, 1.0);
        }
    }
}

/// Adds one source's frame. A NaN or infinite contribution (`_SNDVOL` or
/// `_SNDRAW` given NaN/infinity) is dropped instead of turning the whole mix
/// into NaN, which reached f32 output devices.
fn add_finite(f: &mut [f32; 2], l: f32, r: f32) {
    if l.is_finite() {
        f[0] += l;
    }
    if r.is_finite() {
        f[1] += r;
    }
}

fn mix_queue(q: &mut RawQueue, out: &mut [f32]) {
    let (vol, pan) = (q.volume, q.pan);
    for f in out.as_chunks_mut::<2>().0 {
        match q.next_frame() {
            Some((l, r)) => {
                let (l, r) = apply_pan(pan, l * vol, r * vol);
                add_finite(f, l, r);
            }
            None => break,
        }
    }
}

/// Frames `s` may still play before its `_SNDLIMIT`; at the limit it stops.
fn frames_before_limit(s: &mut Playback, want: usize) -> usize {
    match s.limit {
        Some(l) if s.played >= l => {
            s.stop_at_limit();
            0
        }
        Some(l) => want.min(usize::try_from(l - s.played).unwrap_or(usize::MAX)),
        None => want,
    }
}

fn mix_stream(s: &mut Playback, out: &mut [f32], vol: f32, pan: f32) {
    let want = frames_before_limit(s, out.len() / 2);
    if want == 0 {
        return;
    }
    if s.scratch.len() < want * 2 {
        s.scratch.resize(want * 2, 0.0);
    }
    let Some(st) = s.stream.as_ref() else { return };
    let r = st.read(&mut s.scratch[..want * 2]);
    for (f, x) in out.as_chunks_mut::<2>().0.iter_mut().zip(s.scratch[..r.frames * 2].as_chunks::<2>().0) {
        let (l, r) = apply_pan(pan, x[0] * vol, x[1] * vol);
        add_finite(f, l, r);
    }
    s.played += r.frames as u64;
    if let Some(p) = r.pos {
        s.cursor = usize::try_from(p).unwrap_or(usize::MAX);
    }
    if r.ended {
        s.playing = false;
        s.at_end = true;
    } else {
        frames_before_limit(s, 1);
    }
}

fn mix_sound(s: &mut Playback, out: &mut [f32]) {
    if !s.playing {
        return;
    }
    let (gain, pan) = match s.position {
        Some(p) => spatial(p),
        None => (1.0, s.pan),
    };
    let vol = s.volume * gain;
    if s.stream.is_some() {
        mix_stream(s, out, vol, pan);
        return;
    }
    for f in out.as_chunks_mut::<2>().0.iter_mut() {
        if let Some(l) = s.limit
            && s.played >= l {
                s.stop_at_limit();
                return;
            }
        if s.cursor >= s.data.frames {
            if s.looping && s.data.frames > 0 {
                s.cursor = 0;
            } else {
                s.playing = false;
                s.at_end = true;
                return;
            }
        }
        let (l, r) = s.data.stereo(s.cursor);
        let (l, r) = apply_pan(pan, l * vol, r * vol);
        add_finite(f, l, r);
        s.cursor += 1;
        s.played += 1;
    }
    if s.cursor >= s.data.frames && !s.looping {
        s.playing = false;
        s.at_end = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::SampleFormat;

    fn engine() -> Engine {
        let mut e = Engine::default();
        e.start(1000);
        e
    }

    fn pcm(frames: usize) -> Pcm {
        let s: Vec<f32> = (0..frames).map(|i| i as f32 / 100.0).collect();
        Pcm::from_f32(SampleFormat::F32, 1, &s)
    }

    #[test]
    fn handles_start_at_one_and_recycle() {
        let mut e = engine();
        let a = e.open_decoded(Some(pcm(10)), FLAG_DECODE);
        let b = e.open_decoded(Some(pcm(10)), FLAG_DECODE);
        assert_eq!((a, b), (1, 2));
        assert_eq!(e.open_decoded(None, FLAG_DECODE), INVALID_SOUND_HANDLE);
        e.close(a);
        assert_eq!(e.playing(a), QB_FALSE);
        e.housekeeping();
        assert_eq!(e.open_raw(), 1);
        assert_eq!(e.open_decoded(Some(pcm(1)), 0), 3);
    }

    #[test]
    fn uninitialised_engine_rejects_everything() {
        let mut e = Engine::default();
        assert_eq!(e.open_decoded(Some(pcm(4)), 0), INVALID_SOUND_HANDLE);
        assert_eq!(e.open_raw(), INVALID_SOUND_HANDLE);
        assert_eq!(e.length(1), 0.0);
        assert_eq!(e.play_remaining(), 0);
        assert_eq!(e.sound(440.0, 1.0), Ok(()));
    }

    #[test]
    fn play_render_end_and_restart() {
        let mut e = engine();
        let h = e.open_decoded(Some(pcm(5)), FLAG_DECODE);
        assert_eq!(e.length(h), 0.005f32 as f64);
        e.play_sound(h);
        assert_eq!(e.playing(h), QB_TRUE);
        let mut out = vec![0.0f32; 16];
        e.render(&mut out);
        assert_eq!(out[2], 0.01);
        assert_eq!(out[3], 0.01);
        assert_eq!(out[10], 0.0);
        assert_eq!(e.playing(h), QB_FALSE);
        assert_eq!(e.paused(h), QB_FALSE); // at end
        e.play_sound(h);
        assert_eq!(e.get_pos(h), 0.0);
    }

    #[test]
    fn loop_pause_stop_and_positions() {
        let mut e = engine();
        let h = e.open_decoded(Some(pcm(4)), FLAG_DECODE);
        e.loop_sound(h);
        let mut out = vec![0.0f32; 20];
        e.render(&mut out);
        assert_eq!(out[8], 0.0); // wrapped to frame 0
        assert_eq!(out[10], 0.01);
        assert_eq!(e.playing(h), QB_TRUE);
        e.pause(h);
        assert_eq!(e.paused(h), QB_TRUE);
        e.stop_sound(h);
        assert_eq!(e.get_pos(h), 0.0);
        e.set_pos(h, 0.0025);
        assert_eq!(e.get_pos(h), 0.002f32 as f64);
        e.play_sound(h);
        e.set_pos(h, 1.0); // beyond the end stops
        assert_eq!(e.playing(h), QB_FALSE);
    }

    #[test]
    fn volume_pan_and_limit() {
        let mut e = engine();
        let h = e.open_decoded(Some(pcm(100)), FLAG_DECODE);
        e.set_volume(h, 0.5);
        e.balance(h, 1.0, 0.0, 0.0, 1);
        e.limit(h, 0.003); // stop at engine frame 3
        e.play_sound(h);
        let mut out = vec![0.0f32; 12];
        e.render(&mut out);
        assert_eq!(&out[0..6], &[0.0, 0.0, 0.0, 0.01, 0.0, 0.02]);
        assert_eq!(&out[6..], &[0.0; 6]);
        assert_eq!(e.playing(h), QB_FALSE);
    }

    /// `_SNDLIMIT` counts from the sound's start, not from the engine's.
    #[test]
    fn limit_counts_from_the_start_of_the_sound() {
        let mut e = engine();
        let h = e.open_decoded(Some(pcm(100)), FLAG_DECODE);
        let mut out = vec![0.0f32; 2 * 50];
        e.render(&mut out); // the engine is 50 frames on
        e.limit(h, 0.01);
        e.play_sound(h);
        e.render(&mut out);
        assert_eq!(out[2 * 9], 0.09);
        assert_eq!(out[2 * 10], 0.0);
        assert_eq!(e.playing(h), QB_FALSE);
        // a sound resumed after _SNDPAUSE goes on counting
        e.limit(h, 0.01);
        e.play_sound(h);
        e.render(&mut out[..2 * 4]);
        e.pause(h);
        e.play_sound(h);
        e.render(&mut out);
        assert_eq!(out[2 * 5], 0.19);
        assert_eq!(out[2 * 6], 0.0);
    }

    /// `_SNDLOOP h: _SNDCLOSE h` finishes the pass and frees the handle.
    #[test]
    fn closing_a_looping_sound_ends_it() {
        let mut e = engine();
        let h = e.open_decoded(Some(pcm(10)), FLAG_DECODE);
        e.loop_sound(h);
        let mut out = vec![0.0f32; 2 * 4];
        e.render(&mut out);
        e.close(h);
        e.render(&mut out);
        e.render(&mut out);
        e.housekeeping();
        assert!(!e.handles[h as usize].used);
    }

    /// SOUND rendered outside the engine (Rendered) queues what rendering
    /// into the voices does, and a long note is not rendered ahead.
    #[test]
    fn rendered_sound_and_long_notes() {
        let mut a = engine();
        let mut b = engine();
        a.sound(440.0, 9.1).unwrap();
        let (mut synth, rate, init) = b.synth_job();
        let mut out = Rendered::default();
        synth.sound(rate, init, 440.0, 9.1, &mut out).unwrap();
        b.queue_rendered(synth, out);
        assert_eq!(a.play_remaining(), b.play_remaining());
        let (mut x, mut y) = (vec![0f32; 2 * 600], vec![0f32; 2 * 600]);
        a.render(&mut x);
        b.render(&mut y);
        assert_eq!(x, y);
        // an hour of SOUND: queued as a note generated while it plays
        a.sound(440.0, 65535.0).unwrap();
        assert_eq!(a.play_remaining(), 3_600_824);
        a.render(&mut x);
        assert!(x.iter().any(|&v| v != 0.0));
    }

    #[test]
    fn copies_streams_and_memsound() {
        let mut e = engine();
        let s = e.open_decoded(Some(pcm(8)), FLAG_STREAM);
        assert_eq!(e.copy(s), INVALID_SOUND_HANDLE);
        assert_eq!(e.mem_sound(s, 0), None);
        let d = e.open_decoded(Some(pcm(8)), FLAG_DECODE);
        let c = e.copy(d);
        assert!(c > d);
        let m = e.mem_sound(d, 0).unwrap();
        assert_eq!((m.size, m.element_size, m.mem_type, m.lock), (32, 4, 4, None));
        assert_eq!(e.mem_sound(d, 2), None);
        e.set_mem_lock(d, 1234, 7);
        assert_eq!(e.mem_sound(d, 1).unwrap().lock, Some((1234, 7)));
        e.close(d);
        e.housekeeping();
        assert_eq!(e.released_locks, vec![1234]);
    }

    #[test]
    fn raw_stream_default_handle_and_length() {
        let mut e = engine(); // 1000 Hz: 62 frames per block
        for _ in 0..100 {
            e.raw(0.25, 0.0, 0, 0);
        }
        assert_eq!(e.raw_len(0, false), 0.1); // > 1 block: last block forced
        let mut out = vec![0.0f32; 300];
        e.render(&mut out);
        assert_eq!(out[0], 0.25);
        assert_eq!(out[1], 0.25);
        assert_eq!(e.raw_len(0, false), 0.0);
        let h = e.open_raw();
        e.raw(0.5, -0.5, h, 3);
        e.raw_done(h, true);
        e.close(h);
        e.render(&mut out);
        assert_eq!((out[0], out[1]), (0.5, -0.5));
        e.housekeeping();
        assert!(!e.handles[h as usize].used);
    }

    #[test]
    fn synth_voices_are_mixed_and_drain() {
        let mut e = engine();
        e.sound(440.0, 18.2).unwrap();
        assert_eq!(e.play_remaining(), 1000);
        let mut out = vec![0.0f32; 2000];
        e.render(&mut out);
        assert!(out.iter().any(|&x| x != 0.0));
        assert_eq!(e.play_remaining(), 0);
    }

    #[test]
    fn pan_law() {
        assert_eq!(apply_pan(0.5, 1.0, 1.0), (0.5, 1.5));
        assert_eq!(apply_pan(-1.0, 1.0, 1.0), (2.0, 0.0));
        assert_eq!(spatial([2.0, 0.0, 0.0]), (0.5, 1.0));
    }

    /// The BASIC thread and the device callback share the engine through
    /// one mutex. Hammer every handle operation from one thread while another
    /// renders; nothing may panic and the counters must stay consistent.
    #[test]
    fn concurrent_basic_thread_and_mixer() {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
        use std::sync::{Arc, Mutex};
        let shared = Arc::new(Mutex::new(engine()));
        let stop = Arc::new(AtomicBool::new(false));
        let renders = Arc::new(AtomicU64::new(0));
        let mixer = {
            let (shared, stop, renders) = (shared.clone(), stop.clone(), renders.clone());
            std::thread::spawn(move || {
                let mut buf = vec![0f32; 2 * 64];
                while !stop.load(Relaxed) {
                    shared.lock().unwrap_or_else(|e| e.into_inner()).render(&mut buf);
                    assert!(buf.iter().all(|x| x.is_finite()));
                    renders.fetch_add(1, Relaxed);
                }
            })
        };
        let mut seed: u64 = 0xC0FF_EE00_1234_5678;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut seen = 0;
        for i in 0..30_000 {
            // The lock is not fair: on a busy computer this thread was done before the
            // mixer had it once. The mixer gets a turn after every 1,000 calls.
            if i % 1_000 == 0 {
                while renders.load(Relaxed) == seen && !mixer.is_finished() {
                    std::thread::yield_now();
                }
                seen = renders.load(Relaxed);
            }
            let mut e = shared.lock().unwrap_or_else(|e| e.into_inner());
            let h = (next() % 12) as i32 - 2;
            let x = f64::from_bits(next());
            match next() % 18 {
                0 => {
                    let _ = e.open_decoded(Some(pcm((next() % 300) as usize)), [0, FLAG_DECODE][(next() % 2) as usize]);
                }
                1 => e.close(h),
                2 => {
                    let _ = e.copy(h);
                }
                3 => e.play_sound(h),
                4 => e.loop_sound(h),
                5 => e.pause(h),
                6 => e.set_volume(h, x as f32),
                7 => e.balance(h, x, (next() % 7) as f64 - 3.0, 0.0, (next() % 8) as i32),
                8 => e.set_pos(h, x),
                9 => e.limit(h, (next() % 5) as f64 * 0.01),
                10 => e.stop_sound(h),
                11 => {
                    let _ = e.open_raw();
                }
                12 => e.raw(x as f32, 0.25, h, (next() % 4) as i32),
                13 => e.raw_done(h, next() % 2 == 0),
                14 => assert!(e.raw_len(h, next() % 2 == 0) >= 0.0),
                15 => {
                    let _ = e.sound((next() % 2000) as f64 + 37.0, (next() % 3) as f64 * 0.1);
                    let _ = e.play(b"T255L64CDE", &crate::mml::tests::NoVars);
                }
                16 => {
                    let _ = (e.length(h), e.get_pos(h), e.playing(h), e.paused(h), e.mem_sound(h, (next() % 3) as i32));
                }
                _ => e.housekeeping(),
            }
        }
        stop.store(true, Relaxed);
        mixer.join().expect("mixer thread panicked");
        assert!(renders.load(Relaxed) >= 30);
    }}
