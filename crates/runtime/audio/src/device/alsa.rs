//! Audio output through ALSA on Linux and the BSDs, with libasound loaded at run
//! time rather than linked: a machine without it (a container, a server) gets the
//! silent device instead of a program that does not start.
//!
//! The default PCM is opened with ALSA's own conversion on (`soft_resample`), so
//! the mix is handed over at the engine's rate as interleaved stereo 16-bit.

use super::native::Health;
use super::RenderFn;
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::sync::{mpsc, Arc, OnceLock};

/// libasound's names, the versioned one first (the unversioned link comes with the -dev package only).
const LIBRARY: &[&str] = &["libasound.so.2", "libasound.so"];

const STREAM_PLAYBACK: c_int = 0;
const ACCESS_RW_INTERLEAVED: c_int = 3;
#[cfg(target_endian = "little")]
const FORMAT_S16: c_int = 2;
#[cfg(target_endian = "big")]
const FORMAT_S16: c_int = 3;

/// The mix rate when the caller asks for none; ALSA converts it to the card's.
pub(super) const DEFAULT_RATE: u32 = 48_000;
/// How much audio ALSA holds ahead of the card.
const LATENCY_US: c_uint = 50_000;
/// How long one wait for room in the buffer may take before the stop request is looked at again.
const WAIT_MS: c_int = 100;

type Pcm = c_void;

/// libasound's per-thread error handler (`snd_local_error_handler_t`); the last
/// argument is a `va_list`, which the handler here never reads.
type LocalHandler = unsafe extern "C" fn(*const c_char, c_int, *const c_char, c_int, *const c_char, *mut c_void);

/// Takes libasound's error messages and drops them. Without it a machine with no
/// sound card (WSL, a server, a container) prints eight lines of "ALSA lib ..." to
/// the program's terminal; such a machine simply gets the silent device.
unsafe extern "C" fn quiet(_file: *const c_char, _line: c_int, _function: *const c_char, _err: c_int, _fmt: *const c_char, _args: *mut c_void) {}

/// The libasound functions the output uses, with the library they come from.
struct Api {
    /// `snd_lib_error_set_local` (libasound 1.1.6 and later; None before).
    set_local_error: Option<unsafe extern "C" fn(Option<LocalHandler>) -> Option<LocalHandler>>,
    open: unsafe extern "C" fn(*mut *mut Pcm, *const c_char, c_int, c_int) -> c_int,
    set_params: unsafe extern "C" fn(*mut Pcm, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int,
    get_params: unsafe extern "C" fn(*mut Pcm, *mut c_ulong, *mut c_ulong) -> c_int,
    wait: unsafe extern "C" fn(*mut Pcm, c_int) -> c_int,
    avail_update: unsafe extern "C" fn(*mut Pcm) -> c_long,
    writei: unsafe extern "C" fn(*mut Pcm, *const c_void, c_ulong) -> c_long,
    recover: unsafe extern "C" fn(*mut Pcm, c_int, c_int) -> c_int,
    drop: unsafe extern "C" fn(*mut Pcm) -> c_int,
    close: unsafe extern "C" fn(*mut Pcm) -> c_int,
    _lib: libloading::Library,
}

impl Api {
    /// The first of `names` that loads and has every function; None otherwise.
    fn load(names: &[&str]) -> Option<Api> {
        // SAFETY: loading libasound runs only its own initialisers.
        let lib = names.iter().find_map(|n| unsafe { libloading::Library::new(*n) }.ok())?;
        // SAFETY: each symbol is the libasound function of that name, whose C
        // signature is the one declared for it in `Api`; the pointers are used only
        // while `_lib` keeps the library loaded.
        unsafe {
            let open = *lib.get(b"snd_pcm_open\0").ok()?;
            let set_params = *lib.get(b"snd_pcm_set_params\0").ok()?;
            let get_params = *lib.get(b"snd_pcm_get_params\0").ok()?;
            let wait = *lib.get(b"snd_pcm_wait\0").ok()?;
            let avail_update = *lib.get(b"snd_pcm_avail_update\0").ok()?;
            let writei = *lib.get(b"snd_pcm_writei\0").ok()?;
            let recover = *lib.get(b"snd_pcm_recover\0").ok()?;
            let drop = *lib.get(b"snd_pcm_drop\0").ok()?;
            let close = *lib.get(b"snd_pcm_close\0").ok()?;
            let set_local_error = lib.get(b"snd_lib_error_set_local\0").ok().map(|f| *f);
            Some(Api { set_local_error, open, set_params, get_params, wait, avail_update, writei, recover, drop, close, _lib: lib })
        }
    }
}

/// libasound, loaded once; None on a machine without it.
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| Api::load(LIBRARY)).as_ref()
}

/// An open playback PCM, stopped and closed on drop.
struct Output {
    api: &'static Api,
    pcm: *mut Pcm,
}

impl Output {
    /// The default PCM taking interleaved stereo 16-bit at `rate`.
    fn open(api: &'static Api, rate: u32) -> Option<Output> {
        let mut pcm = std::ptr::null_mut();
        // SAFETY: a NUL-terminated name and an out pointer; blocking mode.
        if unsafe { (api.open)(&mut pcm, c"default".as_ptr(), STREAM_PLAYBACK, 0) } < 0 || pcm.is_null() {
            return None;
        }
        let out = Output { api, pcm };
        // SAFETY: `pcm` is open.
        let r = unsafe { (api.set_params)(pcm, FORMAT_S16, ACCESS_RW_INTERLEAVED, 2, rate, 1, LATENCY_US) };
        (r >= 0).then_some(out)
    }

    /// Frames to render per write: ALSA's period, within sensible bounds.
    fn chunk(&self) -> usize {
        let (mut buffer, mut period): (c_ulong, c_ulong) = (0, 0);
        // SAFETY: `pcm` is open; two out pointers.
        let r = unsafe { (self.api.get_params)(self.pcm, &mut buffer, &mut period) };
        if r < 0 || period == 0 { 1024 } else { (period as usize).clamp(64, 8192) }
    }

    /// Puts the PCM back to work after an underrun or a suspend; false when it cannot be.
    fn recover(&self, err: c_long) -> bool {
        let Ok(err) = c_int::try_from(err) else { return false };
        // SAFETY: `pcm` is open; silent recovery.
        unsafe { (self.api.recover)(self.pcm, err, 1) >= 0 }
    }

    /// Feeds the PCM from `render` until `stop` says so (or its sender goes away).
    /// An error ALSA cannot recover from marks the device failed; the thread then
    /// waits for the stop all the same, so closing never waits on the card.
    fn feed(&self, render: &RenderFn, health: &Health, stop: &mpsc::Receiver<()>) {
        let chunk = self.chunk();
        let mut stereo: Vec<f32> = Vec::with_capacity(chunk * 2);
        let mut pcm16: Vec<i16> = Vec::with_capacity(chunk * 2);
        'run: loop {
            if !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                return;
            }
            // SAFETY: `pcm` is open.
            let r = unsafe { (self.api.wait)(self.pcm, WAIT_MS) };
            if r < 0 {
                if self.recover(c_long::from(r)) {
                    continue;
                }
                break;
            }
            if r == 0 {
                // no room within WAIT_MS: a card that stopped playing stops the heartbeat
                continue;
            }
            // SAFETY: `pcm` is open.
            let avail = unsafe { (self.api.avail_update)(self.pcm) };
            if avail < 0 {
                if self.recover(avail) {
                    continue;
                }
                break;
            }
            let frames = (avail as usize).min(chunk);
            if frames == 0 {
                continue;
            }
            health.beat();
            stereo.resize(frames * 2, 0.0);
            render(&mut stereo);
            pcm16.clear();
            pcm16.extend(stereo.iter().map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
            let mut done = 0;
            while done < frames {
                // SAFETY: `pcm` is open; the buffer holds (frames - done) stereo frames from `done` on.
                let w = unsafe { (self.api.writei)(self.pcm, pcm16[done * 2..].as_ptr().cast(), (frames - done) as c_ulong) };
                if w < 0 {
                    if self.recover(w) {
                        continue;
                    }
                    break 'run;
                }
                if w == 0 {
                    break;
                }
                done += w as usize;
            }
        }
        health.fail();
        let _ = stop.recv();
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: `pcm` is open and closed here once.
        unsafe {
            (self.api.drop)(self.pcm);
            (self.api.close)(self.pcm);
        }
    }
}

/// Opens the default PCM for a mix at `mix_rate` (else [`DEFAULT_RATE`]), sends
/// `ready` the rate or None (no libasound, no device), then plays until `stop`.
pub(super) fn run(render: RenderFn, mix_rate: Option<u32>, health: Arc<Health>, ready: mpsc::Sender<Option<u32>>, stop: mpsc::Receiver<()>) {
    let rate = mix_rate.unwrap_or(DEFAULT_RATE).max(1);
    let api = api();
    if let Some(set_local) = api.and_then(|a| a.set_local_error) {
        // SAFETY: `quiet` has the handler's C signature; the setting belongs to this
        // thread, which opens and feeds the PCM.
        unsafe { set_local(Some(quiet)) };
    }
    let Some(out) = api.and_then(|api| Output::open(api, rate)) else {
        let _ = ready.send(None);
        return;
    };
    let _ = ready.send(Some(rate));
    out.feed(&render, &health, &stop);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine without libasound is no error: there is simply no device.
    #[test]
    fn a_missing_library_is_no_device() {
        assert!(Api::load(&["libasound-that-does-not-exist.so.2"]).is_none());
    }

    /// Opening the device prints nothing of libasound's own, also on a machine
    /// without a sound card. The test runs itself as a child process so that the
    /// child's stderr can be read.
    #[test]
    fn opening_prints_no_alsa_messages() {
        if std::env::var_os("QB_ALSA_OPEN_CHILD").is_some() {
            let (ready_tx, ready_rx) = mpsc::channel();
            let (stop_tx, stop_rx) = mpsc::channel();
            let render: RenderFn = Arc::new(|buf: &mut [f32]| buf.fill(0.0));
            let player = std::thread::spawn(move || run(render, None, Health::new(), ready_tx, stop_rx));
            let _ = ready_rx.recv();
            let _ = stop_tx.send(());
            let _ = player.join();
            return;
        }
        if api().is_none() {
            return; // no libasound: nothing to print
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "device::alsa::tests::opening_prints_no_alsa_messages", "--nocapture", "--test-threads", "1"])
            .env("QB_ALSA_OPEN_CHILD", "1")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        assert!(!err.contains("ALSA lib"), "libasound printed: {err}");
    }

    /// Where libasound is installed every function the output uses is found.
    #[test]
    fn libasound_has_every_function_when_installed() {
        // SAFETY: as in Api::load.
        if LIBRARY.iter().any(|n| unsafe { libloading::Library::new(*n) }.is_ok()) {
            assert!(api().is_some(), "libasound is installed but a function is missing");
        }
    }
}
