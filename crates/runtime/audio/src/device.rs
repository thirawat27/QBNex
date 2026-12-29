//! Audio output: cpal on Windows and macOS, ALSA (libasound loaded at run time,
//! src/device/alsa.rs) on Linux and the BSDs.
//!
//! The output is created, played and dropped on a dedicated thread
//! because cpal streams are not `Send` on every platform. The callback renders
//! stereo f32 through a caller-supplied function (the engine mixer, which
//! takes the engine lock) and maps it to the device's channel count and
//! sample format.
//!
//! Without a usable output device, [`Device::open_null`] runs the same mix
//! against the wall clock and discards it (a silent device), so sound timing
//! and the music queue behave as they do with speakers.

pub type RenderFn = std::sync::Arc<dyn Fn(&mut [f32]) + Send + Sync>;

#[cfg(target_arch = "wasm32")]
pub use web::{web_active, web_render, Device, WEB_RATE};

/// Browser build: no device thread. The page pulls stereo f32
/// from the mixer ([`web_render`]) and plays it through WebAudio.
#[cfg(target_arch = "wasm32")]
mod web {
    use super::RenderFn;
    use std::sync::Mutex;

    /// Mixer rate in the browser (WebAudio resamples to the device).
    pub const WEB_RATE: u32 = 44_100;

    static RENDER: Mutex<Option<RenderFn>> = Mutex::new(None);

    pub struct Device {
        pub rate: u32,
    }

    impl Device {
        pub fn open(render: RenderFn) -> Option<Device> {
            *RENDER.lock().unwrap_or_else(|e| e.into_inner()) = Some(render);
            Some(Device { rate: WEB_RATE })
        }

        /// The page pulls the mix in any case, so the silent clock is the same device.
        pub fn open_null(render: RenderFn) -> Option<Device> {
            Device::open(render)
        }

        /// The page always pulls at [`WEB_RATE`]: there is no other device to switch to.
        pub fn open_at(render: RenderFn, _rate: u32) -> Option<Device> {
            Device::open(render)
        }

        pub fn open_null_at(render: RenderFn, _rate: u32) -> Option<Device> {
            Device::open(render)
        }

        /// The page's WebAudio output does not go away under the program.
        pub fn alive(&self) -> bool {
            true
        }

        pub fn close(self) {
            *RENDER.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    /// A program has started sound (the mixer has something to render).
    pub fn web_active() -> bool {
        RENDER.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Fills `out` (interleaved stereo) with the next frames of the mix;
    /// false (and silence) while no sound has been started.
    pub fn web_render(out: &mut [f32]) -> bool {
        let r = RENDER.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match r {
            Some(f) => {
                f(out);
                true
            }
            None => {
                out.fill(0.0);
                false
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{Device, RateConverter, NULL_RATE, STALL_MS};

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod alsa;

#[cfg(not(target_arch = "wasm32"))]
mod native {
use super::RenderFn;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Mix rate of the silent device ([`Device::open_null`]).
pub const NULL_RATE: u32 = 44_100;

/// A device whose callback has not run for this long is taken for dead (one
/// that was unplugged without reporting an error): [`Device::alive`] turns false.
pub const STALL_MS: u64 = 2000;

#[cfg(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
use cpal::{FromSample, SizedSample};

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
use super::alsa::run;

/// What the device thread and its callbacks report back: an error that ended
/// the stream, and when the callback last asked for frames.
pub(super) struct Health {
    failed: AtomicBool,
    start: Instant,
    /// Milliseconds after `start` of the last callback.
    last_ms: AtomicU64,
}

impl Health {
    pub(super) fn new() -> Arc<Health> {
        Arc::new(Health { failed: AtomicBool::new(false), start: Instant::now(), last_ms: AtomicU64::new(0) })
    }

    pub(super) fn beat(&self) {
        self.last_ms.store(self.start.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    pub(super) fn fail(&self) {
        self.failed.store(true, Ordering::Relaxed);
    }

    fn alive(&self) -> bool {
        let quiet = (self.start.elapsed().as_millis() as u64).saturating_sub(self.last_ms.load(Ordering::Relaxed));
        !self.failed.load(Ordering::Relaxed) && quiet < STALL_MS
    }
}

pub struct Device {
    /// The rate the mix is rendered at (the engine's rate).
    pub rate: u32,
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
    health: Arc<Health>,
}

impl Device {
    /// Opens the default output device at its own rate. None if there is no usable device.
    pub fn open(render: RenderFn) -> Option<Device> {
        Device::open_device(render, None)
    }

    /// Opens the default output device for a mix rendered at `rate`: at that
    /// rate when the device takes it, otherwise at the device's rate with the
    /// mix converted on the way. Used to replace a device that went away
    /// without changing the rate the engine (and everything queued) runs at.
    pub fn open_at(render: RenderFn, rate: u32) -> Option<Device> {
        Device::open_device(render, Some(rate))
    }

    fn open_device(render: RenderFn, mix_rate: Option<u32>) -> Option<Device> {
        let (ready_tx, ready_rx) = mpsc::channel::<Option<u32>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let health = Health::new();
        let h = health.clone();
        let thread = std::thread::Builder::new()
            .name("qb-audio".into())
            .spawn(move || run(render, mix_rate, h, ready_tx, stop_rx))
            .ok()?;
        match ready_rx.recv() {
            Ok(Some(rate)) => {
                health.beat();
                Some(Device { rate, stop: stop_tx, thread: Some(thread), health })
            }
            _ => {
                let _ = thread.join();
                None
            }
        }
    }

    /// The silent device used when no output device can be opened: a thread
    /// pulls the mix at [`NULL_RATE`] frames per second of wall-clock time and
    /// discards it, so queued SOUND/PLAY notes, `PLAY(n)`, `ON PLAY(n)` and
    /// `_SNDPLAYING` advance exactly as with a real device. A lag of more than
    /// half a second (a suspended machine) is dropped, as a device would.
    pub fn open_null(render: RenderFn) -> Option<Device> {
        Device::open_null_at(render, NULL_RATE)
    }

    /// The silent device at `rate` (see [`Device::open_null`]).
    pub fn open_null_at(render: RenderFn, rate: u32) -> Option<Device> {
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let rate = rate.max(1);
        let health = Health::new();
        let h = health.clone();
        let thread = std::thread::Builder::new()
            .name("qb-audio-null".into())
            .spawn(move || {
                let start = Instant::now();
                let mut done: u64 = 0;
                let mut buf: Vec<f32> = Vec::new();
                loop {
                    match stop_rx.recv_timeout(Duration::from_millis(10)) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        _ => return,
                    }
                    h.beat();
                    let due = (start.elapsed().as_secs_f64() * f64::from(rate)) as u64;
                    done = done.max(due.saturating_sub(u64::from(rate / 2)));
                    while done < due {
                        let n = (due - done).min(1024) as usize;
                        buf.resize(n * 2, 0.0);
                        render(&mut buf);
                        done += n as u64;
                    }
                }
            })
            .ok()?;
        health.beat();
        Some(Device { rate, stop: stop_tx, thread: Some(thread), health })
    }

    /// False once the device reported an error that ended its stream (an
    /// unplugged or invalidated device) or its callback stopped running for
    /// [`STALL_MS`]: the caller closes it and opens another
    /// ([`Device::open_at`], else [`Device::open_null_at`] at the same rate).
    pub fn alive(&self) -> bool {
        self.health.alive()
    }

    /// Marks the device as failed, as its error callback does (tests).
    pub fn simulate_failure(&self) {
        self.health.fail();
    }

    /// Stops the stream and waits for the audio thread (must not hold the engine lock).
    pub fn close(mut self) {
        let _ = self.stop.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Opens the default device for a mix at `mix_rate` (else at the device's rate),
/// sends `ready` the rate or None, then plays until `stop`.
#[cfg(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
fn run(render: RenderFn, mix_rate: Option<u32>, health: Arc<Health>, ready: mpsc::Sender<Option<u32>>, stop: mpsc::Receiver<()>) {
    let Some((stream, rate)) = build(render, mix_rate, health) else {
        let _ = ready.send(None);
        return;
    };
    let _ = ready.send(Some(rate));
    let _ = stop.recv();
    drop(stream);
}

/// The default device's stream: at `mix_rate` when one of its configurations
/// (same sample format and channels as its default) takes that rate, else at
/// its default rate. Returns the stream and the rate the mix is rendered at.
#[cfg(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
fn build(render: RenderFn, mix_rate: Option<u32>, health: Arc<Health>) -> Option<(cpal::Stream, u32)> {
    // Windows' sound service loads it by name
    #[cfg(windows)]
    qb_ffi::keep_system_libraries(&["audioses.dll"]);
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let default = device.default_output_config().ok()?;
    let supported = match mix_rate {
        Some(rate) if rate != default.sample_rate() => device
            .supported_output_configs()
            .ok()
            .and_then(|mut all| {
                all.find(|c| c.sample_format() == default.sample_format() && c.channels() == default.channels())
                    .and_then(|c| c.try_with_sample_rate(rate))
            })
            .unwrap_or(default),
        _ => default,
    };
    let config: cpal::StreamConfig = supported.config();
    let device_rate = config.sample_rate;
    let rate = mix_rate.unwrap_or(device_rate);
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => stream::<f32>(&device, &config, rate, render, health),
        cpal::SampleFormat::I16 => stream::<i16>(&device, &config, rate, render, health),
        cpal::SampleFormat::U16 => stream::<u16>(&device, &config, rate, render, health),
        cpal::SampleFormat::I32 => stream::<i32>(&device, &config, rate, render, health),
        cpal::SampleFormat::U8 => stream::<u8>(&device, &config, rate, render, health),
        cpal::SampleFormat::F64 => stream::<f64>(&device, &config, rate, render, health),
        _ => None,
    }?;
    stream.play().ok()?;
    Some((stream, rate))
}

/// Errors after which the stream still plays; any other ends it.
#[cfg(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
fn stream_survives(e: &cpal::Error) -> bool {
    matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied)
}

#[cfg(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
fn stream<T>(device: &cpal::Device, config: &cpal::StreamConfig, mix_rate: u32, render: RenderFn, health: Arc<Health>) -> Option<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    if channels == 0 || mix_rate == 0 || config.sample_rate == 0 {
        // chunks_exact_mut(0) would panic in the callback.
        return None;
    }
    let mut conv = RateConverter::new(mix_rate, config.sample_rate);
    let mut stereo: Vec<f32> = Vec::new();
    let beat = health.clone();
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                beat.beat();
                let frames = data.len() / channels.max(1);
                conv.fill(&*render, frames, &mut stereo);
                for (f, out) in data.chunks_exact_mut(channels).enumerate() {
                    let (l, r) = (stereo[2 * f], stereo[2 * f + 1]);
                    if channels == 1 {
                        out[0] = T::from_sample((l + r) * 0.5);
                    } else {
                        out[0] = T::from_sample(l);
                        out[1] = T::from_sample(r);
                        for x in &mut out[2..] {
                            *x = T::from_sample(0.0f32);
                        }
                    }
                }
            },
            move |e: cpal::Error| {
                if !stream_survives(&e) {
                    health.fail();
                }
            },
            None,
        )
        .ok()
}

/// Feeds a device running at another rate than the mix: stereo frames are
/// rendered at the mix rate and converted by linear interpolation, carrying
/// the fractional position and the last frame from one callback to the next.
/// At equal rates the mix is rendered straight into the output.
pub struct RateConverter {
    /// Mix frames per device frame.
    step: f64,
    /// Position of the next output frame in `src` (in frames).
    pos: f64,
    /// Rendered mix frames not used up yet (stereo), starting with the frame before `pos`.
    src: Vec<f32>,
    tmp: Vec<f32>,
}

impl RateConverter {
    pub fn new(mix_rate: u32, device_rate: u32) -> Self {
        RateConverter { step: f64::from(mix_rate) / f64::from(device_rate.max(1)), pos: 0.0, src: vec![0.0, 0.0], tmp: Vec::new() }
    }

    /// Writes `frames` stereo device frames to `out` (resized to fit).
    pub fn fill(&mut self, render: &(dyn Fn(&mut [f32]) + Send + Sync), frames: usize, out: &mut Vec<f32>) {
        out.resize(frames * 2, 0.0);
        if self.step == 1.0 {
            render(out);
            return;
        }
        if frames == 0 {
            return;
        }
        // frames of `src` the last output frame reads: floor(position) and the one after
        let need = (self.pos + (frames - 1) as f64 * self.step) as usize + 2;
        let have = self.src.len() / 2;
        if need > have {
            self.tmp.resize((need - have) * 2, 0.0);
            render(&mut self.tmp);
            self.src.extend_from_slice(&self.tmp);
        }
        for (k, o) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let p = self.pos + k as f64 * self.step;
            let i = p as usize;
            let t = (p - i as f64) as f32;
            for c in 0..2 {
                let (a, b) = (self.src[2 * i + c], self.src[2 * i + 2 + c]);
                o[c] = a + (b - a) * t;
            }
        }
        self.pos += frames as f64 * self.step;
        let used = (self.pos as usize).min(self.src.len() / 2 - 1);
        self.src.drain(..used * 2);
        self.pos -= used as f64;
    }
}
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    /// The silent device pulls frames at its rate of wall-clock time.
    #[test]
    fn null_device_pulls_frames_in_real_time() {
        let frames = Arc::new(AtomicU64::new(0));
        let f = frames.clone();
        let t = std::time::Instant::now();
        let dev = Device::open_null(Arc::new(move |buf: &mut [f32]| {
            f.fetch_add(buf.len() as u64 / 2, Ordering::Relaxed);
        }))
        .expect("null device");
        assert_eq!(dev.rate, NULL_RATE);
        let mut before = 0;
        // (its thread can run late on a busy computer: one 0.3 s in time is enough)
        let in_time = (0..30).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let n = frames.load(Ordering::Relaxed);
            let elapsed = t.elapsed().as_secs_f64();
            // pulled up to the last 10 ms tick, never ahead of the clock
            assert!((n as f64) <= elapsed * f64::from(NULL_RATE), "{n} frames in {elapsed} s");
            let pulled = n - std::mem::replace(&mut before, n);
            pulled as f64 >= 0.2 * f64::from(NULL_RATE)
        });
        dev.close();
        assert!(in_time, "{before} frames in {:?}", t.elapsed());
    }

    /// The default output, where the machine has one, pulls the mix and closes
    /// without waiting on the card (a machine without one has nothing to check).
    #[test]
    fn an_opened_device_pulls_the_mix_and_closes() {
        let frames = Arc::new(AtomicU64::new(0));
        let f = frames.clone();
        let Some(dev) = Device::open(Arc::new(move |buf: &mut [f32]| {
            buf.fill(0.0);
            f.fetch_add(buf.len() as u64 / 2, Ordering::Relaxed);
        })) else {
            return;
        };
        assert!(dev.rate > 0);
        // the first callback of a card can take a while on a busy computer
        let t = std::time::Instant::now();
        while frames.load(Ordering::Relaxed) == 0 && t.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let t = std::time::Instant::now();
        dev.close();
        assert!(t.elapsed() < std::time::Duration::from_secs(1), "close waited {:?}", t.elapsed());
        assert!(frames.load(Ordering::Relaxed) > 0, "the device pulled no frames");
    }

    /// A device that reported a fatal error (unplugged) is no longer alive; a
    /// device whose callback stopped running goes the same way after STALL_MS.
    #[test]
    fn failed_device_is_not_alive() {
        let dev = Device::open_null_at(Arc::new(|_: &mut [f32]| {}), 22_050).expect("null device");
        assert_eq!(dev.rate, 22_050);
        assert!(dev.alive());
        dev.simulate_failure();
        assert!(!dev.alive());
        dev.close();
    }

    /// Converting the mix to another device rate keeps the signal continuous
    /// across callbacks of any size and renders the mix frames the time takes.
    #[test]
    fn rate_converter_is_continuous() {
        for (mix, dev) in [(48_000u32, 44_100u32), (22_050, 48_000), (44_100, 44_100)] {
            let mut c = RateConverter::new(mix, dev);
            let mut out = Vec::new();
            let mut got = Vec::new();
            // the mix is a ramp: frame k is k (both channels)
            let next = std::sync::Mutex::new(0u32);
            let r = |buf: &mut [f32]| {
                let mut n = next.lock().unwrap();
                for f in buf.as_chunks_mut::<2>().0 {
                    *f = [*n as f32; 2];
                    *n += 1;
                }
            };
            for size in [1usize, 7, 480, 3, 1024, 2] {
                c.fill(&r, size, &mut out);
                assert_eq!(out.len(), 2 * size);
                got.extend(out.chunks(2).map(|f| f[0]));
            }
            let step = f64::from(mix) / f64::from(dev);
            // linear interpolation of a ramp gives the ramp; a converting one is a
            // frame late (it starts from a silent frame before the mix)
            let late = if mix == dev { 0.0 } else { 1.0 };
            for (k, &v) in got.iter().enumerate() {
                let want = (k as f64 * step - late).max(0.0);
                assert!((f64::from(v) - want).abs() < 1e-2, "{mix}->{dev} frame {k}: {v} vs {want}");
            }
        }
    }
}
