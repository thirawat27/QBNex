//! The audio runtime's entry points, one per statement or function. The
//! caller raises BASIC errors and manages `_MEM` locks.
//!
//! Functions that can raise a BASIC error return the error number (0 = none).
//! Strings are byte slices and may contain NUL bytes.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use crate::decode::load_file;
use crate::device::Device;
use crate::engine::{Engine, Rendered, FLAG_DECODE, FLAG_STREAM, INVALID_SOUND_HANDLE};
use crate::stream::Stream;
use crate::mml::VarReader;

static ENGINE: LazyLock<Mutex<Engine>> = LazyLock::new(|| Mutex::new(Engine::default()));
static DEVICE: Mutex<Option<Device>> = Mutex::new(None);

fn engine() -> MutexGuard<'static, Engine> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner())
}


fn err(r: Result<(), i32>) -> i32 {
    r.err().unwrap_or(0)
}

/// Reads PLAY "=" + VARPTR$ variables from the program's DBLOCK (the 64K
/// data segment VARPTR$ offsets point into). Bytes past its end read as 0.
struct DBlock<'a>(&'a [u8]);
impl VarReader for DBlock<'_> {
    fn read(&self, offset: u16) -> [u8; 10] {
        let mut r = [0u8; 10];
        let at = usize::from(offset).min(self.0.len());
        let src = &self.0[at..self.0.len().min(at + 10)];
        r[..src.len()].copy_from_slice(src);
        r
    }
    fn read_bytes(&self, offset: u16, len: usize) -> Vec<u8> {
        let at = usize::from(offset).min(self.0.len());
        self.0[at..self.0.len().min(at + len)].to_vec()
    }
}

// ---- lifecycle ---------------------------------------------------------------

/// `snd_init`. Opens the default output device; without one, the silent
/// device ([`Device::open_null`]) plays the mix against the clock, so notes
/// take their real time. `QB_AUDIO_DEVICE=null` uses the silent device
/// directly; `QB_AUDIO_DEVICE=none` starts no engine at all (sound
/// statements do nothing and never wait: fast, deterministic test runs).
pub fn qb_snd_init() {
    {
        let e = engine();
        if e.initialized || e.init_failed {
            return;
        }
    }
    let choice = std::env::var("QB_AUDIO_DEVICE").unwrap_or_default();
    let render = mixer();
    let dev = if choice.eq_ignore_ascii_case("none") {
        None
    } else if choice.eq_ignore_ascii_case("null") {
        NULL_CHOSEN.store(true, Ordering::Relaxed);
        Device::open_null(render)
    } else {
        Device::open(render.clone()).or_else(|| Device::open_null(render))
    };
    match dev {
        Some(d) => {
            engine().start(d.rate);
            *DEVICE.lock().unwrap_or_else(|e| e.into_inner()) = Some(d);
        }
        None => engine().init_failed = true,
    }
}

/// The device callback: the engine's mix.
fn mixer() -> crate::device::RenderFn {
    Arc::new(|buf: &mut [f32]| engine().render(buf))
}

/// `QB_AUDIO_DEVICE=null` chose the silent device: a replacement is silent too.
static NULL_CHOSEN: AtomicBool = AtomicBool::new(false);

/// When the last replacement of a dead device was tried (at most one try per
/// [`crate::device::STALL_MS`], so a device that fails at once is not reopened
/// in a loop).
#[cfg(not(target_arch = "wasm32"))]
static LAST_REPLACEMENT: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Closes `dead` and opens the default output device for the same mix rate,
/// else the silent device at that rate. The engine keeps its rate, so the voice
/// queues and the open sounds play on unchanged (at the new device's rate they
/// are converted on the way).
#[cfg(not(target_arch = "wasm32"))]
fn replace_device(dead: Device, render: crate::device::RenderFn, null_only: bool) -> Option<Device> {
    let rate = dead.rate;
    dead.close();
    let real = if null_only { None } else { Device::open_at(render.clone(), rate) };
    real.or_else(|| Device::open_null_at(render, rate))
}

/// Replaces the output device when it has gone (headphones unplugged, the
/// device invalidated by the system, its callback no longer running): the next
/// sound statement, and any wait on the music queue, would otherwise stall
/// forever. Cheap while the device is alive. Must be called without the engine
/// lock (closing the device waits for its callback, which takes it). The
/// browser build has nothing to replace (the page pulls the mix).
pub fn qb_snd_check_device() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut slot = DEVICE.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_none_or(Device::alive) {
            return;
        }
        {
            let mut last = LAST_REPLACEMENT.lock().unwrap_or_else(|e| e.into_inner());
            let wait = std::time::Duration::from_millis(crate::device::STALL_MS);
            if last.is_some_and(|t| t.elapsed() < wait) {
                return;
            }
            *last = Some(std::time::Instant::now());
        }
        let Some(dead) = slot.take() else { return };
        *slot = replace_device(dead, mixer(), NULL_CHOSEN.load(Ordering::Relaxed));
    }
}

/// 1 while sound plays through a working device (or the silent one), 0 when
/// there is no engine or the device has gone and could not be replaced yet.
/// [`qb_snd_play_count`] and [`qb_snd_play_notes`] already replace a dead
/// device; a caller that waits for the queue to play down can use this to stop
/// waiting while 0.
pub fn qb_snd_device_alive() -> i32 {
    qb_snd_check_device();
    i32::from(DEVICE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(Device::alive))
}

/// `snd_un_init`: stops the device and the engine.
pub fn qb_snd_un_init() {
    // Stop the device first and without the engine lock: its callback takes it.
    let dev = DEVICE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(d) = dev {
        d.close();
    }
    engine().stop();
}

// ---- SOUND / BEEP / PLAY / synth ---------------------------------------------

// SOUND and PLAY render from a copy of the synth state without the engine
// lock, which the device callback takes for every buffer: a long PLAY string
// no longer makes the sounds already playing stutter.

pub fn qb_snd_sound(frequency: f64, ticks: f64) -> i32 {
    let (mut synth, rate, init) = {
        let mut e = engine();
        if e.sound_stop(frequency, ticks) {
            return 0;
        }
        e.synth_job()
    };
    let mut out = Rendered::default();
    let r = synth.sound(rate, init, frequency, ticks, &mut out);
    engine().queue_rendered(synth, out);
    err(r)
}

/// `PLAY s$`; `dblock` is the program's DBLOCK (for `"=" + VARPTR$(v)`). Returns the error
/// and the notes in the queue with the new ones, before any of them ends.
pub fn qb_snd_play(s: &[u8], dblock: &[u8]) -> (i32, i32) {
    let ((mut synth, rate, init), held) = {
        let e = engine();
        (e.synth_job(), e.held_frames())
    };
    let mut out = Rendered::after(held);
    let r = synth.play(rate, init, s, &DBlock(dblock), &mut out);
    let mut e = engine();
    e.queue_rendered(synth, out);
    (err(r), e.play_notes_remaining())
}

pub fn qb_snd_play_count() -> i32 {
    qb_snd_check_device();
    engine().play_remaining()
}

/// 1 while PLAY is in music-foreground mode (`MF`, the default): SOUND and
/// PLAY then wait until their notes have played. 0 after `PLAY "MB"` or
/// without an audio engine.
pub fn qb_snd_foreground() -> i32 {
    let e = engine();
    i32::from(e.initialized && e.synth.play.mb == 0.0)
}

/// Notes in the background music queue (the `ON PLAY(n)` event count).
pub fn qb_snd_play_notes() -> i32 {
    qb_snd_check_device();
    engine().play_notes_remaining()
}

pub fn qb_snd_voice(voice: i32) -> i32 {
    err(engine().synth.set_voice(voice))
}

pub fn qb_snd_adsr(attack: f64, decay: f64, sustain: f64, release: f64, voice: i32, passed: i32) -> i32 {
    err(engine().synth.adsr(attack, decay, sustain, release, voice, passed))
}

pub fn qb_snd_wave(spec: &[u8], voice: i32, passed: i32) -> i32 {
    err(engine().synth.wave(spec, voice, passed))
}

// ---- _SND* handles -----------------------------------------------------------

pub fn qb_snd_rate() -> i32 {
    engine().rate as i32
}

/// `path`: the program's file name as the runner reads one (`gfs::user_path`: this
/// system's separators and bytes, with the program's pending writes in the file).
fn open(path: &Path, flags: u32) -> i32 {
    let rate = {
        let e = engine();
        if !e.initialized {
            return INVALID_SOUND_HANDLE;
        }
        e.rate
    };
    if path.as_os_str().is_empty() {
        return INVALID_SOUND_HANDLE;
    }
    // Decode without holding the lock so playback continues meanwhile. A
    // streamed sound reads only the start of the file here, the rest while it
    // plays; one that cannot be streamed (a tracker module) is decoded whole.
    if flags & FLAG_STREAM != 0
        && let Some(st) = Stream::open(path, rate) {
            return engine().open_stream(st, flags);
        }
    let pcm = load_file(path, rate);
    engine().open_decoded(pcm, flags)
}

pub fn qb_snd_open(path: &Path, req: &[u8], passed: i32) -> i32 {
    let flags = if passed != 0 && !req.is_empty() {
        let up: Vec<u8> = req.to_ascii_uppercase();
        // VOL, SYNC, LEN, PAUSE ... are accepted as in QB64; only STREAM changes how
        // the sound is held (without it, decoded into memory: _MEMSOUND works)
        if up.windows(6).any(|w| w == b"STREAM") {
            FLAG_STREAM
        } else {
            FLAG_DECODE
        }
    } else {
        FLAG_DECODE
    };
    open(path, flags)
}

pub fn qb_snd_close(h: i32) {
    engine().close(h)
}

/// `_MEM` locks of `_MEMSOUND` blocks whose sound was freed since the last call;
/// the caller invalidates them, so `_MEMEXISTS` of such a block is false.
pub fn qb_snd_take_released_locks() -> Vec<usize> {
    // The runner calls this before every sound statement: the one place closed and
    // one-shot sounds that finished are freed (nothing else ran `housekeeping`).
    // It is also where a device that went away is replaced.
    qb_snd_check_device();
    let mut e = engine();
    e.housekeeping();
    std::mem::take(&mut e.released_locks)
}

pub fn qb_snd_copy(h: i32) -> i32 {
    engine().copy(h)
}

pub fn qb_snd_play_handle(h: i32) {
    engine().play_sound(h)
}

pub fn qb_snd_play_copy(h: i32, volume: f64, passed: i32) {
    engine().play_copy(h, volume, passed)
}

pub fn qb_snd_play_file(path: &Path, _sync: i32, volume: f64, passed: i32) {
    let h = open(path, FLAG_STREAM);
    engine().play_file(h, volume, passed)
}

pub fn qb_snd_pause(h: i32) {
    engine().pause(h)
}

pub fn qb_snd_playing(h: i32) -> i32 {
    engine().playing(h)
}

pub fn qb_snd_paused(h: i32) -> i32 {
    engine().paused(h)
}

pub fn qb_snd_vol(h: i32, volume: f32) {
    engine().set_volume(h, volume)
}

pub fn qb_snd_loop(h: i32) {
    engine().loop_sound(h)
}

pub fn qb_snd_bal(h: i32, x: f64, y: f64, z: f64, _channel: i32, passed: i32) {
    engine().balance(h, x, y, z, passed)
}

pub fn qb_snd_len(h: i32) -> f64 {
    engine().length(h)
}

pub fn qb_snd_getpos(h: i32) -> f64 {
    engine().get_pos(h)
}

pub fn qb_snd_setpos(h: i32, seconds: f64) {
    engine().set_pos(h, seconds)
}

pub fn qb_snd_limit(h: i32, seconds: f64) {
    engine().limit(h, seconds)
}

pub fn qb_snd_stop(h: i32) {
    engine().stop_sound(h)
}

pub fn qb_snd_open_raw() -> i32 {
    engine().open_raw()
}

pub fn qb_snd_raw(left: f32, right: f32, h: i32, passed: i32) {
    engine().raw(left, right, h, passed)
}

pub fn qb_snd_raw_done(h: i32, passed: i32) {
    engine().raw_done(h, passed != 0)
}

pub fn qb_snd_raw_len(h: i32, passed: i32) -> f64 {
    engine().raw_len(h, passed != 0)
}

/// `_MEMSOUND` description returned by [`qb_snd_memsound`].
pub struct QbMemSound {
    pub offset: usize,
    pub size: usize,
    pub element_size: usize,
    pub mem_type: i32,
    /// 0 when no lock exists yet: the caller creates one and calls `qb_snd_memsound_set_lock`.
    pub lock_offset: usize,
    pub lock_id: i64,
}

/// The sample buffer of sound `h` (channel `target_channel`), `None` on failure.
pub fn qb_snd_memsound(h: i32, target_channel: i32) -> Option<QbMemSound> {
    let m = engine().mem_sound(h, target_channel)?;
    let (lock_offset, lock_id) = m.lock.unwrap_or((0, 0));
    Some(QbMemSound { offset: m.offset, size: m.size, element_size: m.element_size, mem_type: m.mem_type, lock_offset, lock_id })
}

pub fn qb_snd_memsound_set_lock(h: i32, lock_offset: usize, lock_id: i64) {
    engine().set_mem_lock(h, lock_offset, lock_id)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    /// A device that went away is replaced by one at the same mix rate, which
    /// goes on pulling the mix (here the silent one: the test machine may have
    /// no speakers, and the result must not depend on it).
    #[test]
    fn dead_device_is_replaced_at_the_same_rate() {
        let frames = Arc::new(AtomicU64::new(0));
        let f = frames.clone();
        let render: crate::device::RenderFn = Arc::new(move |buf: &mut [f32]| {
            f.fetch_add(buf.len() as u64 / 2, Ordering::Relaxed);
        });
        let dev = Device::open_null_at(render.clone(), 32_000).expect("null device");
        dev.simulate_failure();
        assert!(!dev.alive());
        let new = replace_device(dev, render, true).expect("replacement");
        assert!(new.alive());
        assert_eq!(new.rate, 32_000);
        let before = frames.load(Ordering::Relaxed);
        // its thread can start late on a busy computer
        let t = std::time::Instant::now();
        while frames.load(Ordering::Relaxed) == before && t.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(frames.load(Ordering::Relaxed) > before, "the replacement pulls the mix");
        new.close();
    }
}