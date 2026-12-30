//! Sound file decoding for `_SNDOPEN` (legacy: miniaudio + dr_wav, dr_flac,
//! dr_mp3, stb_vorbis, libxmp-lite, tinysoundfont, RADv2).
//!
//! - WAV / FLAC / MP3 / Ogg Vorbis: symphonia (pure Rust).
//! - MOD / XM / S3M / IT: xmrs + xmrsplayer (pure Rust), rendered once to
//!   16-bit stereo (song played to its end, loops not repeated, capped at 30 minutes).
//! - MIDI (tinysoundfont + AWE32 ROM) and Reality AdLib Tracker (RADv2) are
//!   dropped: `_SNDOPEN` returns -1 for them (documented deviation).
//!
//! Like the legacy resource manager, data is converted to the device sample
//! rate at load time and kept in the decoder's native sample format so
//! `_MEMSOUND` sees the same element type: WAV keeps its integer format
//! (u8/s16/s24/s32) or f32, everything else is f32 (tracker modules s16).
//! Resampling is linear interpolation (legacy used miniaudio's linear
//! resampler with a 4th-order low-pass filter; output differs slightly when
//! the file rate differs from the device rate), done packet by packet as the
//! file is decoded. A sound decoded into memory is limited to
//! [`MAX_DECODED_SECONDS`] and [`MAX_DECODED_BYTES`]; a streamed one
//! ([`crate::stream`]) is decoded while it plays and has no limit.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::file;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    U8,
    S16,
    S24,
    S32,
    F32,
}

impl SampleFormat {
    pub fn bytes(self) -> usize {
        match self {
            SampleFormat::U8 => 1,
            SampleFormat::S16 => 2,
            SampleFormat::S24 => 3,
            SampleFormat::S32 | SampleFormat::F32 => 4,
        }
    }
}

/// The sample bytes of a decoded sound. `_MEMSOUND` hands the program their
/// address and `_MEMPUT` may write there while the mixer reads the same bytes on
/// the device thread, through an `Arc` that other copies of the sound share.
/// Plain bytes behind a shared reference must never change, so each byte is an
/// atomic: memory that may be changed behind a shared reference, read here with
/// relaxed loads (plain loads on every target) that never tear a byte.
pub struct SampleBytes(Box<[AtomicU8]>);

impl SampleBytes {
    pub fn new(v: Vec<u8>) -> Self {
        let raw = Box::into_raw(v.into_boxed_slice()) as *mut [AtomicU8];
        // SAFETY: AtomicU8 has the size, alignment and bit validity of u8, and the
        // box is rebuilt with the length and allocation it came from.
        SampleBytes(unsafe { Box::from_raw(raw) })
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Byte `i` as it is now.
    pub fn get(&self, i: usize) -> u8 {
        self.0[i].load(Ordering::Relaxed)
    }

    /// The address of the first byte, for `_MEMSOUND`: writes through it are allowed.
    pub fn as_mut_ptr(&self) -> *mut u8 {
        self.0.as_ptr() as *mut u8
    }

    pub fn to_vec(&self) -> Vec<u8> {
        self.0.iter().map(|b| b.load(Ordering::Relaxed)).collect()
    }
}

/// Writes `src` to `dst` byte by byte with relaxed atomic stores: the way
/// `_MEMPUT`, `_MEMFILL` and `_MEMCOPY` must write into a `_MEMSOUND` block,
/// whose bytes the mixer reads at the same time (a plain copy there is a data
/// race). Usable for any memory; just slower than a plain copy.
///
/// # Safety
/// `dst` must be valid for writes of `src.len()` bytes for the whole call, and
/// any other thread that accesses those bytes meanwhile must do so atomically
/// (as [`SampleBytes`] does). `src` must not overlap `dst`.
pub unsafe fn store_relaxed(dst: *mut u8, src: &[u8]) {
    for (k, &b) in src.iter().enumerate() {
        // SAFETY: the caller keeps dst..dst + src.len() valid and accessed only
        // atomically; AtomicU8 has the size and alignment of u8.
        unsafe { AtomicU8::from_ptr(dst.add(k)) }.store(b, Ordering::Relaxed);
    }
}

/// Reads `dst.len()` bytes at `src` with relaxed atomic loads (`_MEMGET` and
/// the source side of `_MEMCOPY` on a `_MEMSOUND` block).
///
/// # Safety
/// As [`store_relaxed`], for reads of `dst.len()` bytes at `src`.
pub unsafe fn load_relaxed(src: *const u8, dst: &mut [u8]) {
    for (k, d) in dst.iter_mut().enumerate() {
        // SAFETY: as in store_relaxed; the byte is only loaded.
        *d = unsafe { AtomicU8::from_ptr(src.add(k) as *mut u8) }.load(Ordering::Relaxed);
    }
}

/// Copies `len` bytes from `src` to `dst` with relaxed atomic loads and
/// stores, as `memmove` (the ranges may overlap): `_MEMCOPY` where either
/// side is a `_MEMSOUND` block.
///
/// # Safety
/// `src` valid for reads and `dst` for writes of `len` bytes, other threads
/// accessing them only atomically meanwhile.
pub unsafe fn copy_relaxed(src: *const u8, dst: *mut u8, len: usize) {
    let step = |k: usize| {
        // SAFETY: k < len; see the function's contract.
        let b = unsafe { AtomicU8::from_ptr(src.add(k) as *mut u8) }.load(Ordering::Relaxed);
        // SAFETY: as above.
        unsafe { AtomicU8::from_ptr(dst.add(k)) }.store(b, Ordering::Relaxed);
    };
    if (dst as usize) > (src as usize) {
        (0..len).rev().for_each(step);
    } else {
        (0..len).for_each(step);
    }
}

impl std::fmt::Debug for SampleBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SampleBytes({} bytes)", self.len())
    }
}

/// Decoded PCM: interleaved, native sample format, at the device rate.
#[derive(Debug)]
pub struct Pcm {
    pub format: SampleFormat,
    pub channels: u16,
    pub frames: usize,
    pub data: SampleBytes,
}

impl Pcm {
    pub fn new(format: SampleFormat, channels: u16, frames: usize, data: Vec<u8>) -> Pcm {
        Pcm { format, channels, frames, data: SampleBytes::new(data) }
    }

    pub fn from_f32(format: SampleFormat, channels: u16, samples: &[f32]) -> Pcm {
        let mut data = Vec::with_capacity(samples.len() * format.bytes());
        encode_samples(format, samples, &mut data);
        Pcm::new(format, channels, samples.len() / channels.max(1) as usize, data)
    }

    pub fn sample(&self, index: usize) -> f32 {
        let n = self.format.bytes();
        let mut b = [0u8; 4];
        for (k, x) in b[..n].iter_mut().enumerate() {
            *x = self.data.get(index * n + k);
        }
        sample_at(self.format, &b[..n], 0)
    }

    /// Frame `i` as stereo (mono is duplicated, extra channels are dropped).
    pub fn stereo(&self, i: usize) -> (f32, f32) {
        let ch = self.channels as usize;
        if ch == 1 {
            let s = self.sample(i);
            (s, s)
        } else {
            (self.sample(i * ch), self.sample(i * ch + 1))
        }
    }

    pub fn bytes_per_frame(&self) -> usize {
        self.format.bytes() * self.channels as usize
    }
}

/// Appends `samples` to `data` in `format` (the conversion of [`Pcm::from_f32`]).
fn encode_samples(format: SampleFormat, samples: &[f32], data: &mut Vec<u8>) {
    for &s in samples {
        let mut b = [0u8; 4];
        let n = encode_one(format, s, &mut b);
        data.extend_from_slice(&b[..n]);
    }
}

/// One sample in `format`, into `b`; returns the number of bytes it takes.
fn encode_one(format: SampleFormat, s: f32, b: &mut [u8; 4]) -> usize {
    let c = s.clamp(-1.0, 1.0);
    let (bytes, n) = match format {
        SampleFormat::U8 => ([((c * 127.0).round() as i32 + 128).clamp(0, 255) as u8, 0, 0, 0], 1),
        SampleFormat::S16 => {
            let [x, y] = ((c * 32767.0).round() as i16).to_le_bytes();
            ([x, y, 0, 0], 2)
        }
        SampleFormat::S24 => {
            let [x, y, z, _] = ((c as f64 * 8388607.0).round() as i32).to_le_bytes();
            ([x, y, z, 0], 3)
        }
        SampleFormat::S32 => (((c as f64 * 2147483647.0).round() as i32).to_le_bytes(), 4),
        SampleFormat::F32 => (s.to_le_bytes(), 4),
    };
    *b = bytes;
    n
}

/// Sample `index` of interleaved `format` data, as f32 in -1..1.
fn sample_at(format: SampleFormat, b: &[u8], index: usize) -> f32 {
    match format {
        SampleFormat::U8 => (b[index] as f32 - 128.0) / 128.0,
        SampleFormat::S16 => i16::from_le_bytes([b[2 * index], b[2 * index + 1]]) as f32 / 32768.0,
        SampleFormat::S24 => {
            let i = 3 * index;
            let v = i32::from_le_bytes([0, b[i], b[i + 1], b[i + 2]]) >> 8;
            v as f32 / 8388608.0
        }
        SampleFormat::S32 => i32::from_le_bytes(le4(&b[4 * index..])) as f32 / 2147483648.0,
        SampleFormat::F32 => f32::from_le_bytes(le4(&b[4 * index..])),
    }
}

/// A sample as it plays once stored in `format`: what a sound decoded into
/// memory holds, so a streamed sound sounds the same.
pub(crate) fn stored(format: SampleFormat, s: f32) -> f32 {
    if format == SampleFormat::F32 {
        return s;
    }
    // on the stack: a streamed sound calls this for every sample it plays
    let mut b = [0u8; 4];
    let n = encode_one(format, s, &mut b);
    sample_at(format, &b[..n], 0)
}

/// Appends the samples of interleaved `format` bytes to `out` as f32.
pub(crate) fn native_to_f32(format: SampleFormat, b: &[u8], out: &mut Vec<f32>) {
    let n = b.len() / format.bytes();
    out.extend((0..n).map(|i| sample_at(format, b, i)));
}

/// Sample rates accepted for resampling; a file claiming a rate outside this
/// range is rejected (a rate of 1 would ask for a buffer of hundreds of GB).
const RESAMPLE_RATES: core::ops::RangeInclusive<u32> = 1000..=768_000;

/// Longest sound decoded into memory (`_SNDOPEN` without "STREAM"), in
/// seconds at the device rate: a longer file fails to open (-1). Streamed
/// sounds ("STREAM", `_SNDPLAYFILE`) have no limit.
pub const MAX_DECODED_SECONDS: u64 = 4 * 60 * 60;
/// Most bytes of samples a sound decoded into memory may hold (a file with
/// many channels reaches it before [`MAX_DECODED_SECONDS`]).
pub const MAX_DECODED_BYTES: u64 = 4 << 30;

/// Linear-interpolation resampler for interleaved f32 that takes its input
/// in pieces: output frame `o` is input position `o * from / to`, between
/// the two input frames around it, exactly as when the whole input is
/// resampled at once (`floor(frames * to / from)` frames in all). Only the
/// input frames still needed are kept.
pub struct Resampler {
    ch: usize,
    from: u64,
    to: u64,
    step: f64,
    /// Input frames from frame `base` on.
    buf: Vec<f32>,
    base: u64,
    /// Input frames pushed so far (counted from 0, also after `restart`).
    total: u64,
    /// The next output frame.
    next: u64,
}

impl Resampler {
    /// None when a rate is outside [`RESAMPLE_RATES`].
    pub fn new(channels: usize, from: u32, to: u32) -> Option<Self> {
        if channels == 0 || !RESAMPLE_RATES.contains(&from) || !RESAMPLE_RATES.contains(&to) {
            return None;
        }
        Some(Resampler { ch: channels, from: from.into(), to: to.into(), step: from as f64 / to as f64, buf: Vec::new(), base: 0, total: 0, next: 0 })
    }

    /// Output frames for `n` input frames.
    pub fn frames_out(&self, n: u64) -> u64 {
        n.saturating_mul(self.to) / self.from
    }

    /// Takes the next input frames and appends the output frames they complete.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.buf.extend_from_slice(input);
        self.total += (input.len() / self.ch) as u64;
        // (no more frames than the input so far has: the count only grows)
        let limit = self.frames_out(self.total);
        while self.next < limit {
            let pos = self.next as f64 * self.step;
            let i0 = pos as u64;
            if i0 + 1 >= self.total {
                break;
            }
            self.emit(pos, i0, i0 + 1, out);
            self.next += 1;
        }
        let keep = ((self.next as f64 * self.step) as u64).min(self.total.saturating_sub(1));
        if keep > self.base {
            let n = ((keep - self.base) as usize * self.ch).min(self.buf.len());
            self.buf.drain(..n);
            self.base = keep;
        }
    }

    /// The input has ended: appends the last output frames (the final input
    /// frame repeats past the end).
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if self.total > self.base {
            let last = self.total - 1;
            let limit = self.frames_out(self.total);
            while self.next < limit {
                let pos = self.next as f64 * self.step;
                let i0 = (pos as u64).min(last);
                self.emit(pos, i0, (i0 + 1).min(last), out);
                self.next += 1;
            }
        }
        self.buf.clear();
        self.base = self.total;
    }

    /// Continues with output frame `at` (a seek): returns the input frame the
    /// next input must start at.
    pub fn restart(&mut self, at: u64) -> u64 {
        let i = (at as f64 * self.step) as u64;
        self.next = at;
        self.base = i;
        self.total = i;
        self.buf.clear();
        i
    }

    fn emit(&self, pos: f64, i0: u64, i1: u64, out: &mut Vec<f32>) {
        let frac = (pos - i0 as f64) as f32;
        let a = (i0 - self.base) as usize * self.ch;
        let b = (i1 - self.base) as usize * self.ch;
        for c in 0..self.ch {
            let (x, y) = (self.buf[a + c], self.buf[b + c]);
            out.push(x + (y - x) * frac);
        }
    }
}

/// The samples of a sound decoded into memory, growing up to its limit
/// ([`MAX_DECODED_SECONDS`], [`MAX_DECODED_BYTES`]) with fallible
/// allocations: a file too long or too large for memory fails to open
/// instead of aborting the program.
struct Collector {
    format: SampleFormat,
    data: Vec<u8>,
    max_bytes: u64,
}

impl Collector {
    fn new(format: SampleFormat, channels: u16, rate: u32) -> Self {
        let frame = (format.bytes() * channels.max(1) as usize) as u64;
        let max_bytes = (MAX_DECODED_SECONDS * u64::from(rate)).saturating_mul(frame).min(MAX_DECODED_BYTES);
        Collector { format, data: Vec::new(), max_bytes }
    }

    fn room(&mut self, add: usize) -> Option<()> {
        if (self.data.len() + add) as u64 > self.max_bytes {
            return None;
        }
        self.data.try_reserve(add).ok()
    }

    fn push_native(&mut self, b: &[u8]) -> Option<()> {
        self.room(b.len())?;
        self.data.extend_from_slice(b);
        Some(())
    }

    fn push_f32(&mut self, s: &[f32]) -> Option<()> {
        self.room(s.len() * self.format.bytes())?;
        encode_samples(self.format, s, &mut self.data);
        Some(())
    }
}

/// A symphonia reader and decoder for one file, packet by packet. The sample
/// format, channels and rate are those of the first decoded packet.
pub(crate) struct SymDecoder {
    reader: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track_id: u32,
    is_pcm: bool,
    pub format: Option<SampleFormat>,
    pub channels: u16,
    pub rate: u32,
    /// Frames of the track when the container says (file rate).
    pub num_frames: Option<u64>,
    /// The last decoded packet, interleaved, in `format`.
    pub pkt: Vec<u8>,
    /// Frames of the next packets to drop (an accurate seek lands before its target).
    skip: u64,
    /// Time base of the track's timestamps (numerator, denominator), if not 1 / rate.
    time_base: Option<(u64, u64)>,
    /// Kept from packet to packet so decoding does not allocate per packet.
    scratch: Scratch,
}

#[derive(Default)]
struct Scratch {
    i16: Vec<i16>,
    i32: Vec<i32>,
    f32: Vec<f32>,
}

/// Appends the samples of `buf`, interleaved and converted to `S` through
/// `scratch`, to `out` (cleared first) as bytes `put` writes for each.
fn interleave<S>(buf: &GenericAudioBufferRef<'_>, scratch: &mut Vec<S>, out: &mut Vec<u8>, put: impl Fn(&mut Vec<u8>, S))
where
    S: symphonia::core::audio::conv::ConvertibleSample + Copy,
{
    buf.copy_to_vec_interleaved(scratch);
    out.clear();
    out.reserve(scratch.len() * size_of::<S>());
    for &x in scratch.iter() {
        put(out, x);
    }
}

/// Timestamp units of `tb` (seconds per unit) to frames at `rate`, and back.
fn ts_to_frames(tb: Option<(u64, u64)>, ts: u64, rate: u32) -> u64 {
    match tb {
        Some((n, d)) => (u128::from(ts) * u128::from(n) * u128::from(rate) / u128::from(d)).min(u128::from(u64::MAX)) as u64,
        None => ts,
    }
}
fn frames_to_ts(tb: Option<(u64, u64)>, frames: u64, rate: u32) -> u64 {
    match tb {
        Some((n, d)) if rate > 0 => (u128::from(frames) * u128::from(d) / (u128::from(n) * u128::from(rate))).min(u128::from(u64::MAX)) as u64,
        _ => frames,
    }
}

fn track_time_base(track: &symphonia::core::formats::Track, rate: u32) -> Option<(u64, u64)> {
    let tb = track.time_base?;
    let (n, d) = (u64::from(tb.numer.get()), u64::from(tb.denom.get()));
    (!(n == 1 && d == u64::from(rate))).then_some((n, d))
}

fn probe(path: &Path) -> Option<Box<dyn symphonia::core::formats::FormatReader>> {
    let (file, _) = file::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .ok()
}

impl SymDecoder {
    pub fn open(path: &Path) -> Option<Self> {
        let reader = probe(path)?;
        let track = reader.default_track(TrackType::Audio)?;
        let track_id = track.id;
        let num_frames = track.num_frames;
        let params = track.codec_params.as_ref()?.audio()?.clone();
        let time_base = track_time_base(track, params.sample_rate.unwrap_or(0));
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .ok()?;
        let is_pcm = symphonia::default::get_codecs()
            .get_audio_decoder(params.codec)
            .map(|d| d.codec.info.short_name.starts_with("pcm"))
            .unwrap_or(false);
        Some(SymDecoder { reader, decoder, track_id, is_pcm, format: None, channels: 0, rate: params.sample_rate.unwrap_or(0), num_frames, pkt: Vec::new(), skip: 0, time_base, scratch: Scratch::default() })
    }

    /// Decodes the next packet into `pkt`. False at the end of the track, at
    /// an error that ends it, or when the channel count changes.
    pub fn next(&mut self) -> bool {
        loop {
            let Ok(Some(packet)) = self.reader.next_packet() else { return false };
            if packet.track_id != self.track_id {
                continue;
            }
            let buf = match self.decoder.decode(&packet) {
                Ok(b) => b,
                Err(SymError::DecodeError(_)) => continue,
                Err(_) => return false,
            };
            let spec = buf.spec().clone();
            if self.format.is_none() {
                self.channels = spec.channels().count() as u16;
                self.rate = spec.rate();
                self.format = Some(if self.is_pcm {
                    match &buf {
                        GenericAudioBufferRef::U8(_) => SampleFormat::U8,
                        GenericAudioBufferRef::S16(_) => SampleFormat::S16,
                        GenericAudioBufferRef::S24(_) => SampleFormat::S24,
                        GenericAudioBufferRef::S32(_) => SampleFormat::S32,
                        _ => SampleFormat::F32,
                    }
                } else {
                    SampleFormat::F32
                });
            }
            if spec.channels().count() as u16 != self.channels {
                return false;
            }
            let Some(fmt) = self.format else { return false };
            let s = &mut self.scratch;
            match fmt {
                // u8 samples are their own bytes
                SampleFormat::U8 => buf.copy_to_vec_interleaved(&mut self.pkt),
                SampleFormat::S16 => interleave(&buf, &mut s.i16, &mut self.pkt, |o, x| o.extend_from_slice(&x.to_le_bytes())),
                SampleFormat::S24 => interleave(&buf, &mut s.i32, &mut self.pkt, |o, x| o.extend_from_slice(&x.to_le_bytes()[1..4])),
                SampleFormat::S32 => interleave(&buf, &mut s.i32, &mut self.pkt, |o, x| o.extend_from_slice(&x.to_le_bytes())),
                SampleFormat::F32 => interleave(&buf, &mut s.f32, &mut self.pkt, |o, x| o.extend_from_slice(&x.to_le_bytes())),
            }
            if self.skip > 0 {
                let frame = fmt.bytes() * self.channels.max(1) as usize;
                let drop = (self.skip as usize).min(self.pkt.len() / frame);
                self.pkt.drain(..drop * frame);
                self.skip -= drop as u64;
                if self.pkt.is_empty() {
                    continue;
                }
            }
            return true;
        }
    }

    /// Drops the next `n` decoded frames.
    pub fn skip_frames(&mut self, n: u64) {
        self.skip = n;
    }

    /// Goes to file frame `frame` (the next packets start there). False when
    /// the file cannot seek: the caller decodes from the start and skips.
    pub fn seek(&mut self, frame: u64) -> bool {
        use symphonia::core::formats::{SeekMode, SeekTo};
        use symphonia::core::units::Timestamp;
        let Ok(ts) = i64::try_from(frames_to_ts(self.time_base, frame, self.rate)) else { return false };
        let to = SeekTo::Timestamp { ts: Timestamp::new(ts), track_id: self.track_id };
        match self.reader.seek(SeekMode::Accurate, to) {
            Ok(at) => {
                self.decoder.reset();
                let behind = at.required_ts.get().saturating_sub(at.actual_ts.get()).max(0) as u64;
                self.skip = ts_to_frames(self.time_base, behind, self.rate);
                true
            }
            Err(_) => false,
        }
    }

    /// Frames of the track (file rate): the container's count, else the
    /// durations of its packets (read without decoding them).
    pub fn length(path: &Path) -> Option<u64> {
        let mut reader = probe(path)?;
        let track = reader.default_track(TrackType::Audio)?;
        if let Some(n) = track.num_frames {
            return Some(n);
        }
        let id = track.id;
        let rate = track.codec_params.as_ref()?.audio()?.sample_rate.unwrap_or(0);
        let tb = track_time_base(track, rate);
        let mut n = 0u64;
        while let Ok(Some(p)) = reader.next_packet() {
            if p.track_id == id {
                n = n.saturating_add(p.dur.get());
            }
        }
        Some(ts_to_frames(tb, n, rate))
    }
}

fn decode_symphonia(path: &Path, device_rate: u32) -> Option<Pcm> {
    let mut d = SymDecoder::open(path)?;
    let mut col: Option<Collector> = None;
    let mut rs: Option<Resampler> = None;
    let mut any = false;
    let (mut f, mut out) = (Vec::new(), Vec::new());
    // Decoded packet by packet: resampled as it comes (no copies of the whole sound)
    // and stored in the file's sample format.
    while d.next() {
        let fmt = d.format?;
        let c = col.get_or_insert_with(|| Collector::new(fmt, d.channels, device_rate));
        any |= !d.pkt.is_empty();
        if d.rate == device_rate {
            c.push_native(&d.pkt)?;
            continue;
        }
        if rs.is_none() {
            rs = Some(Resampler::new(d.channels as usize, d.rate, device_rate)?);
        }
        let r = rs.as_mut()?;
        f.clear();
        native_to_f32(fmt, &d.pkt, &mut f);
        out.clear();
        r.push(&f, &mut out);
        c.push_f32(&out)?;
    }
    let format = d.format?;
    let mut c = col?;
    if d.channels == 0 || !any {
        return None;
    }
    if let Some(r) = rs.as_mut() {
        out.clear();
        r.finish(&mut out);
        c.push_f32(&out)?;
    }
    let channels = d.channels;
    Some(Pcm::new(format, channels, c.data.len() / (format.bytes() * channels as usize), c.data))
}

const MODULE_EXTENSIONS: [&str; 4] = ["mod", "xm", "s3m", "it"];
const MODULE_MAX_SECONDS: usize = 30 * 60;
/// The largest tracker module file read: the biggest real ones are a few tens of
/// MB, and the whole file is held in memory while it is rendered.
const MODULE_MAX_FILE_BYTES: u64 = 128 << 20;

/// The bytes of `path` when it holds at most `max` of them, read with a fallible
/// allocation: a huge file fails to open instead of aborting the program.
fn read_at_most(path: &Path, max: u64) -> Option<Vec<u8>> {
    let (f, len) = file::open(path)?;
    if len > max {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(usize::try_from(len).ok()?).ok()?;
    // the file may grow after the size was read: never past the limit
    f.take(max + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

/// Rows a module's patterns may have in all, and patterns of a ScreamTracker module (64
/// rows each). More than hours of music; the importer makes room for every channel of
/// every row before it reads a note.
const MODULE_MAX_ROWS: usize = 1 << 16;
const S3M_MAX_PATTERNS: usize = MODULE_MAX_ROWS / 64;

/// False for a module (Impulse Tracker, ScreamTracker) whose headers ask for more sound or
/// more pattern rows than a module of its size can hold. xmrs makes room for what a header
/// says, once for every entry of the tables, also when many entries point at the same data:
/// a file of 2 KB could ask for 8 GB, which ends the program instead of failing `_SNDOPEN`.
/// True for every other file (xmrs limits XM itself; MOD has 31 samples of 128 KB at most).
fn module_fits(bytes: &[u8]) -> bool {
    /// Samples a byte of the file can hold at most (compressed: one bit each).
    const SAMPLES_PER_BYTE: usize = 8;
    let room = bytes.len().saturating_mul(SAMPLES_PER_BYTE);
    let fits = if bytes.starts_with(b"IMPM") {
        it_fits(bytes, room)
    } else if bytes.get(0x2C..0x30) == Some(b"SCRM") {
        s3m_fits(bytes, room)
    } else {
        Some(true)
    };
    // (a header cut short: xmrs would refuse the file too)
    fits.unwrap_or(false)
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    bytes.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes(le4(b)) as usize)
}

/// Entries of the tables of a module: orders, instruments, samples, patterns (IT) or
/// orders, instruments, patterns (S3M), from the counts at 0x20.
fn module_count(bytes: &[u8], k: usize) -> Option<usize> {
    u16_at(bytes, 0x20 + 2 * k).map(usize::from)
}

/// [`module_fits`] for Impulse Tracker; `None` when the header is cut short.
fn it_fits(bytes: &[u8], room: usize) -> Option<bool> {
    const HEADER_SIZE: usize = 0xC0;
    const SAMPLE_LENGTH: usize = 0x30;
    const PATTERN_ROWS: usize = 2;
    let count = |k| module_count(bytes, k);
    let (orders, instruments, samples, patterns) = (count(0)?, count(1)?, count(2)?, count(3)?);
    let sample_table = HEADER_SIZE + orders + 4 * instruments;
    let pattern_table = sample_table + 4 * samples;
    // (an entry that points outside the file counts nothing; xmrs refuses the file)
    let lengths = (0..samples).filter_map(|k| u32_at(bytes, u32_at(bytes, sample_table + 4 * k)?.checked_add(SAMPLE_LENGTH)?));
    let rows = (0..patterns).filter_map(|k| match u32_at(bytes, pattern_table + 4 * k)? {
        0 => None,
        at => u16_at(bytes, at.checked_add(PATTERN_ROWS)?),
    });
    // a row count is signed: a negative one is no row
    let rows: usize = rows.filter_map(|n| usize::try_from(n.cast_signed()).ok()).sum();
    Some(lengths.fold(0, usize::saturating_add) <= room && rows <= MODULE_MAX_ROWS)
}

/// [`module_fits`] for ScreamTracker 3; `None` when the header is cut short.
fn s3m_fits(bytes: &[u8], room: usize) -> Option<bool> {
    const HEADER_SIZE: usize = 0x60;
    const SAMPLE_LENGTH: usize = 0x10;
    let (orders, instruments, patterns) = (module_count(bytes, 0)?, module_count(bytes, 1)?, module_count(bytes, 2)?);
    let table = HEADER_SIZE + orders;
    let lengths = (0..instruments).filter_map(|k| {
        // offsets count in 16 bytes; type 1 is a sample, the others have no sound
        let at = usize::from(u16_at(bytes, table + 2 * k)?) * 16;
        (at != 0 && bytes.get(at) == Some(&1)).then(|| u32_at(bytes, at + SAMPLE_LENGTH)).flatten()
    });
    // the importer cuts a sample at the end of the file
    let total = lengths.map(|n| n.min(bytes.len())).fold(0, usize::saturating_add);
    Some(total <= room && patterns <= S3M_MAX_PATTERNS)
}

fn decode_module(path: &Path, device_rate: u32) -> Option<Pcm> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !MODULE_EXTENSIONS.contains(&ext.as_str()) || device_rate == 0 {
        return None;
    }
    let bytes = read_at_most(path, MODULE_MAX_FILE_BYTES)?;
    if !module_fits(&bytes) {
        return None;
    }
    let module = xmrs::prelude::Module::load(&bytes).ok()?;
    drop(bytes);
    let mut player = xmrsplayer::prelude::XmrsPlayer::new(&module, device_rate, 0);
    player.set_max_loop_count(1);
    let cap = MODULE_MAX_SECONDS * device_rate as usize * 2;
    // up to 30 minutes at the device rate is hundreds of MB: grown with fallible
    // allocations, so a machine short of memory gets -1 from _SNDOPEN, not an abort
    let mut c = Collector::new(SampleFormat::S16, 2, device_rate);
    let mut block = Vec::with_capacity(1 << 16);
    let mut samples = player.by_ref().take(cap).peekable();
    while samples.peek().is_some() {
        block.clear();
        for s in samples.by_ref().take(1 << 15) {
            block.extend_from_slice(&s.to_le_bytes());
        }
        c.push_native(&block)?;
    }
    let mut data = c.data;
    if data.len() < 4 {
        return None;
    }
    let frames = data.len() / 4;
    data.truncate(frames * 4);
    Some(Pcm::new(SampleFormat::S16, 2, frames, data))
}

/// Loads a sound file and converts it to `device_rate`. None = unsupported or unreadable.
pub fn load_file(path: &Path, device_rate: u32) -> Option<Pcm> {
    decode_symphonia(path, device_rate).or_else(|| decode_module(path, device_rate))
}

/// First 4 bytes of `b` (callers index inside the sample buffer).
fn le4(b: &[u8]) -> [u8; 4] {
    [b[0], b[1], b[2], b[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, bits: u16, samples: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        let block = channels * bits / 8;
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * block as u32).to_le_bytes());
        v.extend_from_slice(&block.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        v.extend_from_slice(samples);
        v
    }

    fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("qb_audio_{}_{}", std::process::id(), name));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn wav_s16_kept_native_at_same_rate() {
        let samples: Vec<u8> = [0i16, 1000, -1000, 32767].iter().flat_map(|s| s.to_le_bytes()).collect();
        let p = tmp("s16.wav", &wav(8000, 2, 16, &samples));
        let pcm = load_file(&p, 8000).expect("decode");
        assert_eq!(pcm.format, SampleFormat::S16);
        assert_eq!(pcm.channels, 2);
        assert_eq!(pcm.frames, 2);
        assert_eq!(pcm.data.to_vec(), samples);
        assert_eq!(pcm.stereo(1), (-1000.0 / 32768.0, 32767.0 / 32768.0));
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn wav_u8_mono_resampled() {
        let p = tmp("u8.wav", &wav(4000, 1, 8, &[128, 255, 0, 128]));
        let pcm = load_file(&p, 8000).expect("decode");
        assert_eq!(pcm.format, SampleFormat::U8);
        assert_eq!(pcm.channels, 1);
        assert_eq!(pcm.frames, 8);
        assert_eq!(pcm.stereo(0).0, pcm.stereo(0).1);
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn module_files_are_read_up_to_a_limit() {
        let p = tmp("big.xm", &[7u8; 100]);
        assert_eq!(read_at_most(&p, 100).unwrap().len(), 100);
        assert!(read_at_most(&p, 99).is_none());
        std::fs::remove_file(p).ok();
        assert!(read_at_most(Path::new("definitely_missing_qb_runtime.xm"), 100).is_none());
    }

    /// `_MEMPUT` / `_MEMGET` / `_MEMCOPY` on a sound's bytes while the mixer
    /// reads them on another thread: every access atomic, so no data race.
    #[test]
    fn sample_bytes_change_through_the_memsound_address() {
        let pcm = Pcm::new(SampleFormat::S16, 1, 4, vec![0; 8]);
        let shared = std::sync::Arc::new(pcm);
        let reader = shared.clone();
        let at = shared.data.as_mut_ptr() as usize;
        let writer = std::thread::spawn(move || {
            for _ in 0..1000 {
                // SAFETY: `at` is the start of 8 live sample bytes, kept alive by
                // `shared`, which the reader only loads atomically.
                unsafe { store_relaxed((at + 2) as *mut u8, &0x4000i16.to_le_bytes()) };
            }
            // SAFETY: as above; the ranges are inside the 8 bytes.
            unsafe { copy_relaxed((at + 2) as *const u8, (at + 4) as *mut u8, 4) };
            drop(shared);
        });
        while !writer.is_finished() {
            let s = reader.sample(1);
            assert!(s == 0.0 || s == 0.5);
        }
        writer.join().unwrap();
        assert_eq!(reader.sample(1), 0.5);
        assert_eq!(reader.data.to_vec(), [0, 0, 0, 0x40, 0, 0x40, 0, 0]);
        let mut got = [0u8; 4];
        // SAFETY: 4 live bytes inside the sound, accessed atomically elsewhere.
        unsafe { load_relaxed(reader.data.as_mut_ptr().add(2) as *const u8, &mut got) };
        assert_eq!(got, [0, 0x40, 0, 0x40]);
        // overlapping copies behave as memmove both ways
        let mut v = *b"abcdef";
        // SAFETY: inside `v`.
        unsafe { copy_relaxed(v.as_ptr(), v.as_mut_ptr().add(1), 4) };
        assert_eq!(&v, b"aabcdf");
        // SAFETY: inside `v`.
        unsafe { copy_relaxed(v.as_ptr().add(2), v.as_mut_ptr(), 4) };
        assert_eq!(&v, b"bcdfdf");
    }

    #[test]
    fn missing_and_garbage_files_fail() {
        assert!(load_file(Path::new("definitely_missing_qb_runtime.wav"), 48000).is_none());
        let p = tmp("junk.wav", b"not a sound file at all");
        assert!(load_file(&p, 48000).is_none());
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn decoded_size_is_capped() {
        let c = Collector::new(SampleFormat::S16, 2, 48000);
        assert_eq!(c.max_bytes, MAX_DECODED_SECONDS * 48000 * 4);
        assert_eq!(Collector::new(SampleFormat::F32, 64, 768_000).max_bytes, MAX_DECODED_BYTES);
        let mut c = Collector { format: SampleFormat::S16, data: Vec::new(), max_bytes: 6 };
        assert!(c.push_native(&[1, 2, 3, 4]).is_some());
        assert!(c.push_f32(&[0.5]).is_some());
        assert!(c.push_f32(&[0.5]).is_none());
        assert_eq!(c.data.len(), 6);
    }

    /// `input` resampled at once; None for a rate or channel count that is refused.
    fn resample(input: &[f32], channels: usize, from: u32, to: u32) -> Option<Vec<f32>> {
        let mut r = Resampler::new(channels, from, to)?;
        let mut out = Vec::new();
        r.push(input, &mut out);
        r.finish(&mut out);
        Some(out)
    }

    /// Resampling in pieces gives what resampling at once gives.
    #[test]
    fn resampler_in_pieces() {
        let input: Vec<f32> = (0..2 * 1001).map(|i| (i as f32 * 0.37).sin()).collect();
        for (from, to) in [(8000, 44100), (44100, 8000), (22050, 48000)] {
            let whole = resample(&input, 2, from, to).unwrap();
            let mut r = Resampler::new(2, from, to).unwrap();
            let mut out = Vec::new();
            for piece in input.chunks(2 * 37) {
                r.push(piece, &mut out);
            }
            r.finish(&mut out);
            assert_eq!(out, whole, "{from} {to}");
        }
    }

    #[test]
    fn linear_resample() {
        assert_eq!(resample(&[0.0, 1.0], 1, 1000, 2000), Some(vec![0.0, 0.5, 1.0, 1.0]));
        assert_eq!(resample(&[0.0, 1.0, 2.0, 3.0], 1, 2000, 1000), Some(vec![0.0, 2.0]));
    }

    #[test]
    fn implausible_rates_are_rejected() {
        // rate 1 used to size the output as in_frames * device_rate
        assert_eq!(resample(&[0.0; 8], 1, 1, 48000), None);
        assert_eq!(resample(&[0.0; 8], 2, 48000, 0), None);
        assert_eq!(resample(&[0.0; 8], 1, 1000, 768_001), None);
        let p = tmp("rate1.wav", &wav(1, 1, 8, &[128, 255, 0, 128]));
        assert!(load_file(&p, 48000).is_none());
        std::fs::remove_file(p).ok();
        // the same data at a real rate still loads
        let p = tmp("rate1000.wav", &wav(1000, 1, 8, &[128, 255, 0, 128]));
        assert_eq!(load_file(&p, 48000).expect("decode").frames, 192);
        std::fs::remove_file(p).ok();
    }

    /// A small ProTracker module: one 32-byte sample played once by one pattern.
    fn tiny_mod() -> Vec<u8> {
        let mut v = b"qbnex test".to_vec();
        v.resize(20, 0);
        for s in 0..31 {
            let mut h = [0u8; 30];
            if s == 0 {
                h[22..24].copy_from_slice(&16u16.to_be_bytes()); // length in words
                h[25] = 64; // volume
                h[28..30].copy_from_slice(&1u16.to_be_bytes()); // a loop of one word: none
            }
            v.extend(h);
        }
        v.extend([1, 127]); // song length, restart
        v.extend([0u8; 128]); // the order: pattern 0
        v.extend(b"M.K.");
        let mut pattern = [0u8; 64 * 4 * 4];
        // row 0, channel 0: sample 1 at period 428 (C-2)
        pattern[..4].copy_from_slice(&[0x01, 0xAC, 0x10, 0x00]);
        v.extend(pattern);
        v.extend((0..32u8).map(|i| (i * 8) ^ 0x80));
        v
    }

    /// A small FastTracker 2 module: one instrument with one 32-byte sample, one pattern
    /// of four rows on two channels.
    fn tiny_xm() -> Vec<u8> {
        let mut v = b"Extended Module: ".to_vec();
        v.extend(format!("{:<20}", "qbnex test").as_bytes());
        v.push(0x1A);
        v.extend(format!("{:<20}", "qbnex").as_bytes());
        v.extend(0x0104u16.to_le_bytes());
        v.extend(276u32.to_le_bytes()); // header size, counted from this field
        // song length, restart, channels, patterns, instruments, flags (linear), tempo, bpm
        for x in [1u16, 0, 2, 1, 1, 1, 6, 125] {
            v.extend(x.to_le_bytes());
        }
        v.extend([0u8; 256]); // the order: pattern 0
        // pattern 0: C-4 with instrument 1 in the first cell, the other 7 cells empty
        let mut cells = vec![49u8, 1, 0, 0, 0];
        cells.extend([0x80u8; 7]);
        v.extend(9u32.to_le_bytes());
        v.push(0);
        v.extend(4u16.to_le_bytes());
        v.extend((cells.len() as u16).to_le_bytes());
        v.extend(cells);
        // instrument 1
        v.extend(263u32.to_le_bytes());
        v.extend([0u8; 22]);
        v.push(0);
        v.extend(1u16.to_le_bytes());
        v.extend(40u32.to_le_bytes());
        v.extend([0u8; 96 + 48 + 48 + 14 + 2 + 22]); // key map, envelopes, settings, fade-out, reserved
        // its sample: 32 bytes, no loop, full volume, centred, 8-bit, delta coded
        for x in [32u32, 0, 0] {
            v.extend(x.to_le_bytes());
        }
        v.extend([64, 0, 0, 128, 0, 0]);
        v.extend([0u8; 22]);
        v.extend([0x80u8].into_iter().chain(std::iter::repeat_n(8, 31)));
        v
    }

    /// Valid modules load, and damaged copies of them (which get past the header into
    /// the patterns, instruments and samples) are refused or played, never a panic.
    #[test]
    fn tracker_modules_load_and_damaged_ones_never_panic() {
        let mut seed: u64 = 0x5EED_0000_0D01_0001;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let runs = if cfg!(debug_assertions) { 150 } else { 600 };
        let mut bad = Vec::new();
        for (ext, module) in [("mod", tiny_mod()), ("xm", tiny_xm())] {
            let p = tmp(&format!("tiny.{ext}"), &module);
            let pcm = load_file(&p, 8000);
            std::fs::remove_file(&p).ok();
            assert!(pcm.is_some_and(|pcm| pcm.frames > 0), "the {ext} module did not load");
            for k in 0..runs {
                let mut v = module.clone();
                for _ in 0..1 + next() % 3 {
                    let i = (next() % v.len() as u64) as usize;
                    match next() % 5 {
                        0 => v[i] ^= 1 << (next() % 8),
                        1 => v[i] = [0, 0xFF, 0x7F, 0x80, 0x01][(next() % 5) as usize],
                        2 if next() % 4 == 0 => v.truncate(i.max(1)),
                        _ if i + 4 <= v.len() => v[i..i + 4].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x7F]),
                        _ => {}
                    }
                }
                let p = tmp(&format!("modfuzz{k}.{ext}"), &v);
                let r = std::panic::catch_unwind(|| {
                    let _ = load_file(&p, 8000);
                });
                std::fs::remove_file(&p).ok();
                if r.is_err() {
                    bad.push(format!("{ext} {k}"));
                }
            }
        }
        assert!(bad.is_empty(), "{} panics: {:?}", bad.len(), &bad[..bad.len().min(10)]);
    }

    /// A small module whose sample claims 4 GB: refused before room is made for it.
    #[test]
    fn it_module_with_a_huge_sample_length_is_refused() {
        // one order, no instrument, one sample whose header follows its offset
        let it = |length: u32, flags: u8, convert: u8| {
            let mut v = vec![0u8; 0xC0 + 1 + 4];
            v[..4].copy_from_slice(b"IMPM");
            (v[0x20], v[0x24]) = (1, 1);
            let header = v.len() as u32;
            v[0xC1..0xC5].copy_from_slice(&header.to_le_bytes());
            let mut sample = vec![0u8; 80];
            sample[..4].copy_from_slice(b"IMPS");
            (sample[0x12], sample[0x2E]) = (flags, convert);
            sample[0x30..0x34].copy_from_slice(&length.to_le_bytes());
            sample[0x48..0x4C].copy_from_slice(&(header + 80).to_le_bytes());
            v.extend(sample);
            v.extend([0u8; 64]);
            v
        };
        assert!(module_fits(&it(64, 1, 1)));
        assert!(module_fits(b"some other file"));
        for (flags, convert) in [(1, 0xFF), (1 | 8, 1)] {
            let v = it(u32::MAX, flags, convert);
            assert!(!module_fits(&v));
            let p = tmp(&format!("huge{convert}.it"), &v);
            assert!(load_file(&p, 8000).is_none());
            std::fs::remove_file(&p).ok();
        }
        // cut anywhere: no panic
        let v = it(64, 1, 1);
        for n in 0..v.len() {
            module_fits(&v[..n]);
        }
    }

    /// Small modules whose many table entries point at the same data: each entry gets its
    /// own copy, so the sum counts.
    #[test]
    fn module_tables_that_share_one_big_entry_are_refused() {
        // 200 patterns at one header without data that claims `rows` rows
        let it = |rows: u16| {
            let mut v = vec![0u8; 0xC0];
            v[..4].copy_from_slice(b"IMPM");
            v[0x26] = 200;
            let pattern = (v.len() + 4 * 200) as u32;
            v.extend(std::iter::repeat_n(pattern.to_le_bytes(), 200).flatten());
            v.extend([0, 0]);
            v.extend(rows.to_le_bytes());
            v.extend([0u8; 4]);
            v
        };
        assert!(module_fits(&it(200)));
        assert!(!module_fits(&it(32767)));
        // `samples` instruments at one 8-bit sample that claims 4 GB, `patterns` at one empty pattern
        let s3m = |samples: u16, patterns: u16| {
            let mut v = vec![0u8; 0x60];
            v[0x1D] = 0x10;
            v[0x22..0x24].copy_from_slice(&samples.to_le_bytes());
            v[0x24..0x26].copy_from_slice(&patterns.to_le_bytes());
            v[0x2C..0x30].copy_from_slice(b"SCRM");
            let end = (v.len() + 2 * usize::from(samples) + 2 * usize::from(patterns)).next_multiple_of(16);
            v.extend(std::iter::repeat_n(((end / 16) as u16).to_le_bytes(), usize::from(samples)).flatten());
            v.extend(std::iter::repeat_n(((end / 16 + 5) as u16).to_le_bytes(), usize::from(patterns)).flatten());
            v.resize(end + 80 + 80, 0);
            v[end] = 1;
            v[end + 0x10..end + 0x14].copy_from_slice(&u32::MAX.to_le_bytes());
            v[end + 0x4C..end + 0x50].copy_from_slice(b"SCRS");
            v
        };
        assert!(module_fits(&s3m(3, 100)));
        assert!(!module_fits(&s3m(20_000, 1)));
        assert!(!module_fits(&s3m(1, 20_000)));
        for (name, v) in [("rows.it", it(32767)), ("samples.s3m", s3m(20_000, 1)), ("patterns.s3m", s3m(1, 20_000))] {
            let p = tmp(name, &v);
            assert!(load_file(&p, 8000).is_none(), "{name}");
            std::fs::remove_file(&p).ok();
        }
        // cut anywhere: no panic
        for v in [it(64), s3m(3, 3)] {
            for n in 0..v.len() {
                module_fits(&v[..n]);
            }
        }
    }

    /// `_SNDOPEN` of a damaged or foreign file must fail (handle 0), never panic: a
    /// panic aborts the program instead of letting it go on without the sound.
    #[test]
    fn damaged_sound_files_never_panic() {
        let mut seed: u64 = 0x5EED_AD10_0000_0001;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let samples: Vec<u8> = (0..400u32).map(|i| (i * 37 % 256) as u8).collect();
        let bases = [wav(22050, 1, 8, &samples), wav(44100, 2, 16, &samples), wav(8000, 1, 16, &samples[..2])];
        let runs = if cfg!(debug_assertions) { 60 } else { 300 };
        let mut bad = Vec::new();
        for k in 0..runs {
            let mut v = bases[k % bases.len()].clone();
            for _ in 0..1 + next() % 4 {
                let i = (next() % v.len() as u64) as usize;
                match next() % 4 {
                    0 => v[i] ^= 1 << (next() % 8),
                    1 => v[i] = [0, 0xFF, 0x7F, 0x80][(next() % 4) as usize],
                    2 => v.truncate(i),
                    _ if i + 4 <= v.len() => v[i..i + 4].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x7F]),
                    _ => {}
                }
                if v.is_empty() {
                    break;
                }
            }
            // the same bytes as a sound file and as a tracker module (other decoder)
            for ext in ["wav", "mod", "xm", "s3m"] {
                let p = tmp(&format!("fuzz{k}.{ext}"), &v);
                let r = std::panic::catch_unwind(|| {
                    let _ = load_file(&p, 48000);
                });
                std::fs::remove_file(&p).ok();
                if r.is_err() {
                    bad.push(format!("{k}.{ext} len {}", v.len()));
                }
            }
        }
        for k in 0..runs {
            let n = (next() % 64) as usize;
            let input: Vec<f32> = (0..n).map(|_| f32::from_bits(next() as u32)).collect();
            let ch = (next() % 9) as usize;
            let (from, to) = ((next() % 200_000) as u32, (next() % 200_000) as u32);
            if std::panic::catch_unwind(|| resample(&input, ch, from, to)).is_err() {
                bad.push(format!("resample {k}: {n} samples, {ch} channels, {from} -> {to}"));
            }
        }
        assert!(bad.is_empty(), "{} panics: {:?}", bad.len(), &bad[..bad.len().min(10)]);
    }
}
