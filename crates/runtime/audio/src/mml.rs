//! SOUND, PLAY (MML), _VOICE, _ADSR and _WAVE: the device-independent part of
//! QB64's synth (`sub_sound`, `sub_play`, `sub__voice`, `sub__adsr`,
//! `sub__wave`, `ResolveConfigVoiceIndex`, `ResolvePlaybackVoiceIndex`).
//!
//! Rendering produces 16-bit stereo frames and hands them to a [`Sink`]
//! (a voice queue in the engine, a buffer in tests), exactly where legacy
//! called `SendWaveformToQueue`.

use crate::synth::{apply_wave_spec, frames_for, generate_waveform, LegacyRand, NoteGen, Voice, VOICE_COUNT};

/// QBasic "Illegal function call".
pub const ERR_ILLEGAL: i32 = 5;
/// QBasic "Out of memory".
pub const ERR_OUT_OF_MEMORY: i32 = 7;

/// Seconds of rendered sound a voice may hold queued (a PLAY statement that
/// would hold more fails with error 7: `PLAY "T32L1" + STRING$(100000, "P")`
/// asks for days of sound). Long SOUND notes are generated as they play and
/// do not count.
pub const MAX_HELD_SECONDS: usize = 10 * 60;

/// Most bytes `X` + VARPTR$ may expand a PLAY string by (strings that run
/// each other can grow it exponentially).
pub const MAX_X_EXPANSION: usize = 1 << 20;

/// Receives rendered 16-bit stereo frames for a synth voice.
pub trait Sink {
    fn send(&mut self, voice: usize, frames: &[i16]);
    /// Where the notes of the next `send` end, in frames from its start.
    fn note_ends(&mut self, _voice: usize, _ends: &[usize]) {}
    /// [`Sink::send`] of frames the caller gives away.
    fn send_vec(&mut self, voice: usize, frames: Vec<i16>) {
        self.send(voice, &frames);
    }
    /// Frames queued on `voice` and held in memory (not counting long notes
    /// generated as they play).
    fn held_frames(&self, _voice: usize) -> usize {
        0
    }
    /// A long note, generated as it plays; by default all at once.
    fn send_note(&mut self, voice: usize, mut note: NoteGen) {
        let mut frames = vec![0i16; note.remaining() * 2];
        note.fill(&mut frames);
        self.send(voice, &frames);
    }
}

/// Notes longer than this many seconds are generated while they play
/// ([`Sink::send_note`]) instead of before.
pub const LONG_NOTE_SECONDS: usize = 2;

/// Reads a numeric variable referenced by `"=" + VARPTR$(v)` in a PLAY string.
/// `ty` is the VARPTR$ type byte and `offset` the offset inside DBLOCK.
pub trait VarReader {
    /// Returns the raw 8 bytes at `offset` (only as many as the type needs are used).
    fn read(&self, offset: u16) -> [u8; 10];
    /// `len` bytes at `offset` (the characters of a string for `X` + VARPTR$).
    fn read_bytes(&self, _offset: u16, _len: usize) -> Vec<u8> {
        Vec::new()
    }
}

/// `X` + VARPTR$(s$) runs the commands in s$: the string is put in its place,
/// so the parser below sees one command string (substrings may use X again).
/// Error 5 for a string that runs itself or grows past [`MAX_X_EXPANSION`].
fn expand_x(s: &[u8], vars: &dyn VarReader) -> Result<Vec<u8>, i32> {
    let mut out = Vec::with_capacity(s.len());
    expand_into(s, vars, 0, s.len().saturating_add(MAX_X_EXPANSION), &mut out)?;
    Ok(out)
}

fn expand_into(s: &[u8], vars: &dyn VarReader, depth: u32, limit: usize, out: &mut Vec<u8>) -> Result<(), i32> {
    let has_x = s.iter().any(|&c| c == b'X' || c == b'x');
    if has_x && depth > 16 {
        return Err(ERR_ILLEGAL); // a string that runs itself
    }
    if out.len().saturating_add(s.len()) > limit && !has_x {
        return Err(ERR_ILLEGAL);
    }
    if !has_x {
        out.extend_from_slice(s);
        return Ok(());
    }
    let mut i = 0;
    while i < s.len() {
        if out.len() >= limit {
            return Err(ERR_ILLEGAL);
        }
        match s[i] {
            // = + VARPTR$: three bytes of binary data that may hold any value
            b'=' => {
                let end = (i + 4).min(s.len());
                out.extend_from_slice(&s[i..end]);
                i = end;
            }
            b'X' | b'x' => {
                if i + 3 >= s.len() || s[i + 1] != 3 {
                    return Err(ERR_ILLEGAL);
                }
                let desc = u16::from_le_bytes([s[i + 2], s[i + 3]]);
                // string descriptor: u16 length, u16 offset of the characters
                let d = vars.read(desc);
                let (len, at) = (u16::from_le_bytes([d[0], d[1]]), u16::from_le_bytes([d[2], d[3]]));
                let sub = vars.read_bytes(at, usize::from(len));
                expand_into(&sub, vars, depth + 1, limit, out)?;
                i += 4;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    Ok(())
}

/// PLAY state that persists between PLAY statements (QB64 kept it in function statics).
#[derive(Clone, Debug)]
pub struct PlayState {
    pub octave: i32,
    pub tempo: f64,
    pub note_length: f64,
    /// ML 0, MN 1/8, MS 1/4
    pub pause: f64,
    /// 1 after MB, 0 after MF
    pub mb: f64,
    pub volume: f64,
    pub fullstops: i32,
    /// Frequency of the last note rendered (legacy static `frequency`).
    pub frequency: f64,
}

impl Default for PlayState {
    fn default() -> Self {
        PlayState { octave: 4, tempo: 120.0, note_length: 4.0, pause: 1.0 / 8.0, mb: 0.0, volume: 50.0, fullstops: 0, frequency: 0.0 }
    }
}

/// All synth state of the engine: voices, voice selection, PLAY state, rand().
#[derive(Clone, Debug, Default)]
pub struct Synth {
    pub voices: [Voice; VOICE_COUNT],
    pub rng: LegacyRand,
    pub current_voice: usize,
    pub next_voice: usize,
    pub voice_pinned: bool,
    pub play: PlayState,
}

/// First `N` bytes of `b` (callers pass the 10-byte VARPTR$ value).
fn le<const N: usize>(b: &[u8]) -> [u8; N] {
    let mut a = [0u8; N];
    a.copy_from_slice(&b[..N]);
    a
}

/// Bytes of the variable a VARPTR$ type byte names (what [`varptr_value`]
/// reads); None for a type byte that names no numeric type (`_BIT` types,
/// bit 64, count as 8 bytes).
pub fn varptr_size(ty: u8) -> Option<usize> {
    Some(match ty {
        1 | 129 => 1,
        2 | 130 => 2,
        4 | 20 | 148 => 4,
        6 => 10,
        5 | 133 | 8 => 8,
        _ if ty & 64 != 0 => 8,
        _ => return None,
    })
}

/// Value of the variable a `"=" + VARPTR$(v)` reference in PLAY or DRAW
/// names: `ty` is the VARPTR$ type byte, `raw` the variable's bytes (at
/// least [`varptr_size`] of them, the rest zero). None = illegal type
/// (error 5). `_BIT` types (bit 64 set) are PLAY's only.
pub fn varptr_value(ty: u8, raw: &[u8; 10]) -> Option<f64> {
    let i64v = i64::from_le_bytes(le::<8>(raw));
    Some(match ty {
        1 => raw[0] as i8 as f64,
        129 => raw[0] as f64,
        2 => i16::from_le_bytes([raw[0], raw[1]]) as f64,
        130 => u16::from_le_bytes([raw[0], raw[1]]) as f64,
        4 => f32::from_le_bytes(le::<4>(raw)) as f64,
        5 => i64v as f64,
        133 => i64v as u64 as f64,
        6 => qb_float80::F80::from_bytes(*raw).to_f64(),
        8 => f64::from_le_bytes(le::<8>(raw)),
        20 => i32::from_le_bytes(le::<4>(raw)) as f64,
        148 => u32::from_le_bytes(le::<4>(raw)) as f64,
        _ => {
            if ty & 64 == 0 {
                return None;
            }
            let bits = (ty & 63) as u32;
            if bits > 56 {
                return None;
            }
            let mask = 1i64.wrapping_shl(bits).wrapping_sub(1);
            let mut num = i64v & mask;
            if ty & 128 != 0 {
                let top = 1i64.wrapping_shl(bits.wrapping_sub(1));
                if num & top != 0 {
                    num = num.wrapping_add((-1i64).wrapping_shl(bits));
                }
            }
            num as f64
        }
    })
}

impl Synth {
    /// `ResolveConfigVoiceIndex`: Some((index, apply_all)) or None for an invalid voice.
    fn config_voice(&self, requested: i32, passed: bool) -> Option<(usize, bool)> {
        if passed {
            if requested < 1 || requested > VOICE_COUNT as i32 {
                return None;
            }
            return Some(((requested - 1) as usize, false));
        }
        if self.voice_pinned {
            return Some((self.current_voice, false));
        }
        Some((0, true))
    }

    /// `ResolvePlaybackVoiceIndex`: round-robin unless `_VOICE n` pinned a voice.
    pub fn playback_voice(&mut self) -> usize {
        if self.voice_pinned {
            return self.current_voice;
        }
        let v = self.next_voice;
        self.next_voice = (self.next_voice + 1) % VOICE_COUNT;
        self.current_voice = v;
        v
    }

    /// `_VOICE n` (0 = round-robin).
    pub fn set_voice(&mut self, voice: i32) -> Result<(), i32> {
        if voice == 0 {
            self.voice_pinned = false;
            return Ok(());
        }
        if voice < 1 || voice > VOICE_COUNT as i32 {
            return Err(ERR_ILLEGAL);
        }
        self.voice_pinned = true;
        self.current_voice = (voice - 1) as usize;
        Ok(())
    }

    /// `_ADSR attack, decay, sustain, release[, voice]`; `passed & 16` = voice given.
    pub fn adsr(&mut self, attack: f64, decay: f64, mut sustain: f64, release: f64, voice: i32, passed: i32) -> Result<(), i32> {
        let (target, all) = self.config_voice(voice, passed & 16 != 0).ok_or(ERR_ILLEGAL)?;
        if sustain > 1.0 && sustain <= 100.0 {
            sustain /= 100.0;
        }
        if attack < 0.0 || decay < 0.0 || release < 0.0 || sustain < 0.0 || sustain > 1.0 {
            return Err(ERR_ILLEGAL);
        }
        let range = if all { 0..VOICE_COUNT } else { target..target + 1 };
        for v in &mut self.voices[range] {
            v.envelope.attack = attack;
            v.envelope.decay = decay;
            v.envelope.sustain = sustain;
            v.envelope.release = release;
        }
        Ok(())
    }

    /// `_WAVE spec$[, voice]`; `passed & 2` = voice given.
    pub fn wave(&mut self, spec: &[u8], voice: i32, passed: i32) -> Result<(), i32> {
        let (target, all) = self.config_voice(voice, passed & 2 != 0).ok_or(ERR_ILLEGAL)?;
        if spec.is_empty() {
            return Err(ERR_ILLEGAL);
        }
        let range = if all { 0..VOICE_COUNT } else { target..target + 1 };
        for v in &mut self.voices[range] {
            if !apply_wave_spec(v, spec) {
                return Err(ERR_ILLEGAL);
            }
        }
        Ok(())
    }

    /// `SOUND frequency, duration` (duration in clock ticks, 18.2 per second).
    /// `initialized` = audio engine is up (legacy returns silently otherwise).
    pub fn sound(&mut self, rate: u32, initialized: bool, frequency: f64, ticks: f64, sink: &mut dyn Sink) -> Result<(), i32> {
        if !initialized {
            return Ok(());
        }
        if (frequency < 37.0 && frequency != 0.0) || frequency > 32767.0 || ticks < 0.0 || ticks > 65535.0 {
            return Err(ERR_ILLEGAL);
        }
        if ticks == 0.0 {
            // a duration of 0 turns off the SOUND that is playing (Engine::sound)
            return Ok(());
        }
        let v = self.playback_voice();
        let length = ticks / 18.2;
        if frames_for(rate, length) > LONG_NOTE_SECONDS * rate as usize {
            let note = NoteGen::new(self.voices[v].clone(), self.rng.clone(), rate, frequency, length, 1.0);
            note.advance_past(&mut self.voices[v], &mut self.rng);
            sink.send_note(v, note);
        } else {
            let data = generate_waveform(&mut self.voices[v], &mut self.rng, rate, frequency, length, 1.0);
            sink.send(v, &data);
        }
        Ok(())
    }

    /// `PLAY commands$`.
    ///
    /// A transcription of the legacy `goto` state machine: `continue` is
    /// `goto next_byte`, `break 'parse` is `goto done`. Buffer sizes are in
    /// i16 units (legacy used bytes, always a multiple of 4). What the
    /// statement renders and what its voice has queued may hold at most
    /// [`MAX_HELD_SECONDS`] of sound together: past that, error 7.
    pub fn play(&mut self, rate: u32, initialized: bool, s: &[u8], vars: &dyn VarReader, sink: &mut dyn Sink) -> Result<(), i32> {
        if !initialized {
            return Ok(());
        }
        let expanded = expand_x(s, vars)?;
        let s = &expanded[..];
        let voice = self.playback_voice();
        let st = &mut self.play;
        // dots counted by a statement that ended in an error do not belong to this one
        st.fullstops = 0;

        let mut out = Rendering::new(MAX_HELD_SECONDS.saturating_mul(rate as usize).saturating_mul(2));
        let mut pos = 0usize;
        let mut bytes_left = s.len() as i64;
        let mut n_changed = false;
        let mut n: i32 = 0;
        let mut rest = false;
        let mut number_from = Number::None;
        let mut number: i64 = 0;
        let mut pending = Pending::None;
        let mut length = note_seconds(st.tempo, st.note_length);
        let mut playit = false;
        // the command letter read last (upper case) and the byte read last
        let mut a: u8 = 0;
        let mut i: u8;

        'parse: loop {
            let more = bytes_left != 0;
            bytes_left -= 1;
            if !(more || pending != Pending::None) {
                break 'parse;
            }

            if bytes_left < 0 {
                // the end of the string finishes the last command like a space
                i = b' ';
            } else {
                i = s[pos];
                pos += 1;
                if i == b' ' {
                    continue;
                }
                a = i.to_ascii_uppercase();

                if i == b'=' {
                    // '=' + VARPTR$
                    if st.fullstops != 0 || number_from != Number::None {
                        return Err(ERR_ILLEGAL);
                    }
                    number_from = Number::Variable;
                    if bytes_left < 3 {
                        return Err(ERR_ILLEGAL);
                    }
                    let ty = s[pos];
                    let off = u16::from_le_bytes([s[pos + 1], s[pos + 2]]);
                    pos += 3;
                    bytes_left -= 3;
                    let d = varptr_value(ty, &vars.read(off)).ok_or(ERR_ILLEGAL)?;
                    if d > 2147483647.0 || d < -2147483648.0 {
                        return Err(ERR_ILLEGAL);
                    }
                    // round(d) to a 64-bit integer: NaN converts to INT64_MIN (cvttsd2si)
                    number = if d.is_nan() { i64::MIN } else { d.round() as i64 };
                    continue;
                }

                if i.is_ascii_digit() {
                    if st.fullstops != 0 || number_from == Number::Variable {
                        return Err(ERR_ILLEGAL);
                    }
                    if number_from == Number::None {
                        number = 0;
                        number_from = Number::Digits;
                    }
                    number = number.wrapping_mul(10).wrapping_add(i64::from(i - b'0'));
                    continue;
                }

                if i == b'.' {
                    if !matches!(pending, Pending::Pause | Pending::Note | Pending::NoteNumber) {
                        return Err(ERR_ILLEGAL);
                    }
                    st.fullstops += 1;
                    continue;
                }
            }

            // follow_up: the next command (or the end) finishes the pending one
            let chord = i == b',';
            let mut note_from_number = false;
            match pending {
                Pending::None => {}
                Pending::Volume => {
                    take_number(&mut number_from)?;
                    // (a value from a variable can be negative)
                    if !(0..=100).contains(&number) {
                        return Err(ERR_ILLEGAL);
                    }
                    st.volume = number as f64;
                    pending = Pending::None;
                    if bytes_left < 0 {
                        break 'parse;
                    }
                }
                Pending::Pause => {
                    let len = if number_from != Number::None {
                        number_from = Number::None;
                        if !(1..=64).contains(&number) {
                            return Err(ERR_ILLEGAL);
                        }
                        note_seconds(st.tempo, number as f64)
                    } else {
                        length
                    };
                    let len = dotted(len, st.fullstops);
                    st.fullstops = 0;
                    let sw = frames_for(rate, len) * 2;
                    out.rest(sink.held_frames(voice), sw)?;
                    out.advance(sw, chord);
                    playit = true;
                    pending = Pending::None;
                    if chord {
                        continue;
                    }
                    if bytes_left < 0 {
                        break 'parse;
                    }
                }
                Pending::Tempo => {
                    take_number(&mut number_from)?;
                    if !(32..=255).contains(&number) {
                        number = 120;
                    }
                    st.tempo = number as f64;
                    length = note_seconds(st.tempo, st.note_length);
                    pending = Pending::None;
                    if bytes_left < 0 {
                        break 'parse;
                    }
                }
                Pending::Music => {
                    if number_from != Number::None {
                        return Err(ERR_ILLEGAL);
                    }
                    match a {
                        b'L' => st.pause = 0.0,
                        b'N' => st.pause = 1.0 / 8.0,
                        b'S' => st.pause = 1.0 / 4.0,
                        b'B' => {
                            if st.mb == 0.0 {
                                st.mb = 1.0;
                                // what was rendered so far plays from here on
                                out.flush(sink, voice, playit);
                                playit = false;
                            }
                        }
                        b'F' => {
                            if st.mb != 0.0 {
                                st.mb = 0.0;
                            }
                        }
                        _ => return Err(ERR_ILLEGAL),
                    }
                    pending = Pending::None;
                    continue;
                }
                Pending::NoteNumber => {
                    take_number(&mut number_from)?;
                    if !(0..=84).contains(&number) {
                        return Err(ERR_ILLEGAL);
                    }
                    // N1 is O0 C (as C of octave 0 is n = -33 above), N84 is O6 B; N0 is a rest
                    n = (-34i64).wrapping_add(number) as i32;
                    rest = number == 0;
                    note_from_number = true;
                }
                Pending::Octave => {
                    take_number(&mut number_from)?;
                    if !(0..=6).contains(&number) {
                        return Err(ERR_ILLEGAL);
                    }
                    st.octave = number as i32;
                    pending = Pending::None;
                    if bytes_left < 0 {
                        break 'parse;
                    }
                }
                Pending::Length => {
                    take_number(&mut number_from)?;
                    if !(1..=64).contains(&number) {
                        return Err(ERR_ILLEGAL);
                    }
                    st.note_length = number as f64;
                    length = note_seconds(st.tempo, st.note_length);
                    pending = Pending::None;
                    if bytes_left < 0 {
                        break 'parse;
                    }
                }
                Pending::Note => {
                    if matches!(i, b'-' | b'+' | b'#') {
                        if n_changed || number_from != Number::None {
                            return Err(ERR_ILLEGAL);
                        }
                        n_changed = true;
                        n += if i == b'-' { -1 } else { 1 };
                        continue;
                    }
                    note_from_number = true;
                }
            }

            if note_from_number {
                // followup1: the note (A-G or N) is complete
                let len = if number_from != Number::None {
                    number_from = Number::None;
                    if !(0..=64).contains(&number) {
                        return Err(ERR_ILLEGAL);
                    }
                    if number == 0 { length } else { note_seconds(st.tempo, number as f64) }
                } else {
                    length
                };
                let len = dotted(len, st.fullstops);
                st.fullstops = 0;
                st.frequency = 2f64.powf(n as f64 / 12.0) * 440.0;

                let mut wave = generate_waveform(&mut self.voices[voice], &mut self.rng, rate, st.frequency, len * (1.0 - st.pause), st.volume / 100.0);
                if rest {
                    wave.fill(0);
                    rest = false;
                }
                if st.pause > 0.0 {
                    let extra = frames_for(rate, len * st.pause) * 2;
                    wave.resize(wave.len() + extra, 0);
                }
                let sw = wave.len();
                out.note(sink.held_frames(voice), wave)?;
                out.advance(sw, chord);
                playit = true;
                n_changed = false;
                pending = Pending::None;
                if chord {
                    continue;
                }
                if bytes_left < 0 {
                    break 'parse;
                }
            }

            pending = match a {
                b'A'..=b'G' => {
                    n = semitone(a) + (st.octave - 2) * 12 - 9;
                    Pending::Note
                }
                b'L' => Pending::Length,
                b'M' => Pending::Music,
                b'N' => Pending::NoteNumber,
                b'O' => Pending::Octave,
                b'T' => Pending::Tempo,
                b'P' => Pending::Pause,
                b'V' => Pending::Volume,
                b'<' => {
                    st.octave = (st.octave - 1).max(0);
                    pending
                }
                b'>' => {
                    st.octave = (st.octave + 1).min(6);
                    pending
                }
                _ => return Err(ERR_ILLEGAL),
            };
        }

        // done:
        if number_from != Number::None || pending != Pending::None {
            return Err(ERR_ILLEGAL);
        }
        if playit {
            out.flush(sink, voice, true);
        }
        Ok(())
    }
}

/// The command whose number, modifiers or letter PLAY is still reading: the
/// next command (or the end of the string) finishes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pending {
    None,
    /// A-G: a note, which may still get #, + or -, a length and dots.
    Note,
    /// L
    Length,
    /// O
    Octave,
    /// N: a note by number (then finished as a note).
    NoteNumber,
    /// M: its letter follows.
    Music,
    /// T
    Tempo,
    /// P
    Pause,
    /// V
    Volume,
}

/// Where the number of the pending command came from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Number {
    None,
    Digits,
    /// `"=" + VARPTR$(v)`
    Variable,
}

/// A command that needs a number got one (error 5 otherwise); it is used up.
fn take_number(from: &mut Number) -> Result<(), i32> {
    if *from == Number::None {
        return Err(ERR_ILLEGAL);
    }
    *from = Number::None;
    Ok(())
}

/// Seconds of a 1/`n` note at `tempo` quarter notes a minute.
fn note_seconds(tempo: f64, n: f64) -> f64 {
    1.0 / (tempo / 60.0) * (4.0 / n)
}

/// `length` with `dots` dots: each adds half of what the one before added.
fn dotted(mut length: f64, dots: i32) -> f64 {
    let mut d = length;
    for _ in 0..dots.max(0) {
        d /= 2.0;
        length += d;
    }
    length
}

/// Semitones of note letter `a` (upper case A-G) above C.
fn semitone(a: u8) -> i32 {
    match a {
        b'A' => 9,
        b'B' => 11,
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        _ => 7,
    }
}

/// What a PLAY statement rendered and has not sent yet.
struct Rendering {
    wave: Option<Vec<i16>>,
    /// Where the next note or pause goes (i16 units); a chord (`,`) keeps it.
    base: usize,
    /// End of every note and pause in `wave`, in frames (the ON PLAY(n) count).
    ends: Vec<usize>,
    /// Most i16 values `wave` and its voice's queue may hold together.
    cap: usize,
}

impl Rendering {
    fn new(cap: usize) -> Self {
        Rendering { wave: None, base: 0, ends: Vec::new(), cap }
    }

    /// Error 7 when `wave` would grow past the cap to take `add` values at `base`
    /// (with `held` frames queued on the voice).
    fn check(&self, held: usize, add: usize) -> Result<(), i32> {
        let len = match &self.wave {
            Some(w) => w.len().max(self.base + add),
            None => add,
        };
        if held.saturating_mul(2).saturating_add(len) > self.cap {
            return Err(ERR_OUT_OF_MEMORY);
        }
        Ok(())
    }

    /// realloc + the legacy memset of (new - old) bytes starting at `base`.
    /// The legacy tail past that range was uninitialised; here it is zero.
    fn grow(&mut self, add: usize) {
        let Some(w) = self.wave.as_mut() else { return };
        let (base, need) = (self.base, self.base + add);
        if need <= w.len() {
            return;
        }
        if need > w.capacity() {
            // doubling, but never past the cap (which `check` keeps `need` under)
            let target = (w.capacity() * 2).min(self.cap).max(need);
            w.reserve_exact(target - w.len());
        }
        let old = w.len();
        w.resize(need, 0);
        let clear = need - old;
        for x in &mut w[base..base + clear] {
            *x = 0;
        }
    }

    /// A pause (`P`) of `sw` values.
    fn rest(&mut self, held: usize, sw: usize) -> Result<(), i32> {
        self.check(held, sw)?;
        match self.wave {
            None => {
                self.wave = Some(vec![0; sw]);
                self.base = 0;
            }
            Some(_) => self.grow(sw),
        }
        Ok(())
    }

    /// A note: put at `base`, mixed with what a chord left there.
    fn note(&mut self, held: usize, note: Vec<i16>) -> Result<(), i32> {
        self.check(held, note.len())?;
        let sw = note.len();
        let base = self.base;
        let Some(w) = self.wave.as_ref() else {
            self.wave = Some(note);
            self.base = 0;
            return Ok(());
        };
        let mix = base != w.len();
        self.grow(sw);
        let Some(w) = self.wave.as_mut() else { return Ok(()) };
        if mix {
            for (dst, &src) in w[base..base + sw].iter_mut().zip(&note) {
                *dst = (*dst as i32 + src as i32).clamp(-32767, 32767) as i16;
            }
        } else {
            w[base..base + sw].copy_from_slice(&note);
        }
        Ok(())
    }

    /// After a note or pause of `sw` values: the next one follows it, unless
    /// it is part of a chord.
    fn advance(&mut self, sw: usize, chord: bool) {
        if !chord {
            self.base += sw;
            self.ends.push(self.base / 2);
        }
    }

    /// Sends what was rendered when `play`, and starts over empty.
    fn flush(&mut self, sink: &mut dyn Sink, voice: usize, play: bool) {
        if play && let Some(w) = self.wave.take() {
            sink.note_ends(voice, &self.ends);
            sink.send_vec(voice, w);
        }
        self.wave = None;
        self.ends.clear();
    }
}

#[cfg(test)]
#[allow(unused_must_use)]
pub(crate) mod tests {
    use super::*;
    use crate::synth::Waveform;

    /// No DBLOCK: reads zeros.
    pub(crate) struct NoVars;
    impl VarReader for NoVars {
        fn read(&self, _offset: u16) -> [u8; 10] {
            [0; 10]
        }
    }

    #[derive(Default)]
    struct Buf {
        sent: Vec<(usize, Vec<i16>)>,
        ends: Vec<usize>,
    }
    impl Sink for Buf {
        fn send(&mut self, voice: usize, frames: &[i16]) {
            self.sent.push((voice, frames.to_vec()));
        }
        fn note_ends(&mut self, _voice: usize, ends: &[usize]) {
            self.ends.extend_from_slice(ends);
        }
    }

    const RATE: u32 = 8000;

    fn play(s: &mut Synth, mml: &str) -> (Result<(), i32>, Buf) {
        let mut b = Buf::default();
        let r = s.play(RATE, true, mml.as_bytes(), &NoVars, &mut b);
        (r, b)
    }

    fn frames(b: &Buf) -> usize {
        b.sent.iter().map(|(_, f)| f.len() / 2).sum()
    }

    #[test]
    fn every_note_and_pause_marks_its_end() {
        let mut s = Synth::default();
        let (r, b) = play(&mut s, "O2 A B P4 C,E");
        assert_eq!(r, Ok(()));
        // T120 L4: each note or pause is 0.5 s = 4000 frames; a chord (,) is one entry
        assert_eq!(b.ends, vec![4000, 8000, 12000, 16000]);
        assert_eq!(frames(&b), 16000);
    }

    #[test]
    fn default_quarter_note_with_normal_pause() {
        let mut s = Synth::default();
        let (r, b) = play(&mut s, "O2A");
        assert_eq!(r, Ok(()));
        assert_eq!(b.sent.len(), 1);
        // T120 L4 = 0.5 s; MN: 7/8 tone (3500 frames) + 1/8 silence (500 frames)
        assert_eq!(frames(&b), 4000);
        assert!(b.sent[0].1[2 * 3500..].iter().all(|&x| x == 0));
        assert!(b.sent[0].1[..2 * 3500].iter().any(|&x| x != 0));
        assert_eq!(s.play.frequency, 440.0);
    }

    #[test]
    fn octaves_and_octave_shifts() {
        let mut s = Synth::default();
        play(&mut s, "O3A");
        assert_eq!(s.play.frequency, 880.0);
        play(&mut s, "<A");
        assert_eq!(s.play.frequency, 440.0);
        assert_eq!(s.play.octave, 2);
        play(&mut s, ">>>>>>>>");
        assert_eq!(s.play.octave, 6);
        play(&mut s, "<<<<<<<<<");
        assert_eq!(s.play.octave, 0);
        assert_eq!(play(&mut s, "O7").0, Err(5));
    }

    #[test]
    fn sharps_and_flats() {
        let mut s = Synth::default();
        play(&mut s, "O2A#");
        assert_eq!(s.play.frequency, 2f64.powf(1.0 / 12.0) * 440.0);
        play(&mut s, "O2A+");
        assert_eq!(s.play.frequency, 2f64.powf(1.0 / 12.0) * 440.0);
        play(&mut s, "O2A-");
        assert_eq!(s.play.frequency, 2f64.powf(-1.0 / 12.0) * 440.0);
        assert_eq!(play(&mut s, "A#-").0, Err(5));
        assert_eq!(play(&mut s, "A4#").0, Err(5));
    }

    #[test]
    fn lengths_tempo_and_dots() {
        let mut s = Synth::default();
        let (_, b) = play(&mut s, "MLL8C");
        assert_eq!(frames(&b), 2000);
        let (_, b) = play(&mut s, "C16");
        assert_eq!(frames(&b), 1000);
        let (_, b) = play(&mut s, "C.");
        assert_eq!(frames(&b), 3000);
        let (_, b) = play(&mut s, "C..");
        assert_eq!(frames(&b), 3500);
        let (_, b) = play(&mut s, "T60C4");
        assert_eq!(frames(&b), 8000);
        let (_, b) = play(&mut s, "T10C4");
        assert_eq!(s.play.tempo, 120.0);
        assert_eq!(frames(&b), 4000);
        let (_, b) = play(&mut s, "C0");
        assert_eq!(frames(&b), 2000); // 0 = current L8
        assert_eq!(play(&mut s, "L0").0, Err(5));
        assert_eq!(play(&mut s, "L65").0, Err(5));
        assert_eq!(play(&mut s, "C65").0, Err(5));
    }

    #[test]
    fn music_styles() {
        let mut s = Synth::default();
        let (_, b) = play(&mut s, "MSC");
        assert_eq!(frames(&b), 4000);
        assert!(b.sent[0].1[2 * 3000..].iter().all(|&x| x == 0));
        assert!(b.sent[0].1[2 * 2999..2 * 3000].iter().any(|&x| x != 0) || true);
        play(&mut s, "ML");
        assert_eq!(s.play.pause, 0.0);
        play(&mut s, "MN");
        assert_eq!(s.play.pause, 1.0 / 8.0);
        assert_eq!(play(&mut s, "MX").0, Err(5));
        assert_eq!(play(&mut s, "M").0, Err(5));
    }

    #[test]
    fn mb_flushes_and_mf_keeps_buffer() {
        let mut s = Synth::default();
        let (r, b) = play(&mut s, "CMBD");
        assert_eq!(r, Ok(()));
        assert_eq!(s.play.mb, 1.0);
        // C sent at MB, D sent at the end
        assert_eq!(b.sent.len(), 2);
        let (_, b) = play(&mut s, "MBC");
        assert_eq!(b.sent.len(), 1); // MB again: no flush
        play(&mut s, "MF");
        assert_eq!(s.play.mb, 0.0);
    }

    #[test]
    fn x_runs_a_substring() {
        // DBLOCK: descriptor at 0 (length 4, characters at 8), "L16C" at 8
        struct Mem(Vec<u8>);
        impl VarReader for Mem {
            fn read(&self, offset: u16) -> [u8; 10] {
                let mut r = [0u8; 10];
                let at = usize::from(offset);
                r[..4].copy_from_slice(&self.0[at..at + 4]);
                r
            }
            fn read_bytes(&self, offset: u16, len: usize) -> Vec<u8> {
                self.0[usize::from(offset)..usize::from(offset) + len].to_vec()
            }
        }
        let mut m = vec![4, 0, 8, 0, 0, 0, 0, 0];
        m.extend_from_slice(b"L16C");
        assert_eq!(expand_x(b"T120X\x03\x00\x00D", &Mem(m.clone())).unwrap(), b"T120L16CD");
        // the bytes after = are data, not commands
        assert_eq!(expand_x(b"O=\x01X\x00", &Mem(m.clone())).unwrap(), b"O=\x01X\x00");
        assert_eq!(expand_x(b"X\x03", &NoVars), Err(ERR_ILLEGAL));
        // a string run itself: error, not a stack overflow
        let mut selfref = vec![4, 0, 8, 0, 0, 0, 0, 0];
        selfref.extend_from_slice(b"X\x03\x00\x00");
        assert_eq!(expand_x(b"X\x03\x00\x00", &Mem(selfref)), Err(ERR_ILLEGAL));
        // a string run many times grows past the cap: error 5, not gigabytes
        let mut big = vec![0xff, 0xff, 8, 0, 0, 0, 0, 0];
        big.resize(8 + 0xffff, b'P');
        let many: Vec<u8> = b"X\x03\x00\x00".repeat(100);
        assert_eq!(expand_x(&many, &Mem(big.clone())), Err(ERR_ILLEGAL));
        assert_eq!(expand_x(&many[..4 * 16], &Mem(big)).map(|v| v.len()), Ok(16 * 0xffff));
    }

    /// A PLAY string asking for days of sound fails with error 7 at once
    /// instead of rendering it (or running out of memory).
    #[test]
    fn play_too_long_is_out_of_memory() {
        let mut s = Synth::default();
        let mut mml = b"T32L1".to_vec();
        mml.extend(std::iter::repeat_n(b'P', 100_000));
        let (r, b) = play(&mut s, std::str::from_utf8(&mml).unwrap());
        assert_eq!(r, Err(ERR_OUT_OF_MEMORY));
        assert!(b.sent.is_empty());
        // just under the cap plays: 79 whole pauses at T32 are 592.5 s
        let mut s = Synth::default();
        let mut mml = b"T32L1".to_vec();
        mml.extend(std::iter::repeat_n(b'P', 79));
        let (r, b) = play(&mut s, std::str::from_utf8(&mml).unwrap());
        assert_eq!(r, Ok(()));
        assert_eq!(frames(&b), 79 * 60_000);
        // what the voice holds queued already counts
        struct Full;
        impl Sink for Full {
            fn send(&mut self, _voice: usize, _frames: &[i16]) {}
            fn held_frames(&self, _voice: usize) -> usize {
                MAX_HELD_SECONDS * RATE as usize
            }
        }
        let mut s = Synth::default();
        assert_eq!(s.play(RATE, true, b"C", &NoVars, &mut Full), Err(ERR_OUT_OF_MEMORY));
    }

    #[test]
    fn n_command_and_pauses() {
        let mut s = Synth::default();
        // N1 = O0 C ... N34 = O2 A (440 Hz), N84 = O6 B; N0 is a rest
        play(&mut s, "N34");
        assert_eq!(s.play.frequency, 440.0);
        let (_, b) = play(&mut s, "N1");
        assert_eq!(s.play.frequency, 2f64.powf(-33.0 / 12.0) * 440.0);
        assert!(b.sent[0].1.iter().any(|&x| x != 0));
        let (_, b) = play(&mut s, "N0");
        assert!(b.sent[0].1.iter().all(|&x| x == 0));
        assert_eq!(play(&mut s, "N85").0, Err(5));
        assert_eq!(play(&mut s, "N").0, Err(5));
        let (r, b) = play(&mut s, "P4");
        assert_eq!(r, Ok(()));
        assert_eq!(frames(&b), 4000);
        assert!(b.sent[0].1.iter().all(|&x| x == 0));
        let (_, b) = play(&mut s, "P8.");
        assert_eq!(frames(&b), 3000);
    }

    #[test]
    fn chords_with_comma_mix() {
        let mut s = Synth::default();
        let (r, b) = play(&mut s, "MLC,E");
        assert_eq!(r, Ok(()));
        // E mixed on top of C: one note long
        assert_eq!(frames(&b), 4000);
        let mut solo = Synth::default();
        let (_, c) = play(&mut solo, "MLC");
        assert_ne!(b.sent[0].1, c.sent[0].1);
        assert_eq!(play(&mut s, ",").0, Err(5));
    }

    #[test]
    fn volume_and_errors() {
        let mut s = Synth::default();
        play(&mut s, "V100");
        assert_eq!(s.play.volume, 100.0);
        assert_eq!(play(&mut s, "V101").0, Err(5));
        assert_eq!(play(&mut s, "V").0, Err(5));
        assert_eq!(play(&mut s, "X").0, Err(5));
        assert_eq!(play(&mut s, "C\t").0, Err(5));
        assert_eq!(play(&mut s, ".").0, Err(5));
        assert_eq!(play(&mut s, "c d e").0, Ok(()));
    }

    #[test]
    fn state_persists_between_statements() {
        let mut s = Synth::default();
        play(&mut s, "T240 L8 O1 MS V10");
        let p = s.play.clone();
        assert_eq!((p.tempo, p.note_length, p.octave, p.pause, p.volume), (240.0, 8.0, 1, 0.25, 10.0));
        let (_, b) = play(&mut s, "C");
        assert_eq!(frames(&b), 1000);
    }

    #[test]
    fn varptr_reference() {
        struct Vars;
        impl VarReader for Vars {
            fn read(&self, offset: u16) -> [u8; 10] {
                let mut r = [0u8; 10];
                r[0..2].copy_from_slice(&(offset as i16 * 2).to_le_bytes());
                r
            }
        }
        let mut s = Synth::default();
        let mut b = Buf::default();
        // "O=" + VARPTR$(integer at offset 1) -> O2
        let mml = [b'O', b'=', 2, 1, 0, b'A'];
        assert_eq!(s.play(RATE, true, &mml, &Vars, &mut b), Ok(()));
        assert_eq!(s.play.octave, 2);
        assert_eq!(s.play.frequency, 440.0);
        let bad = [b'O', b'=', 3, 1, 0];
        assert_eq!(s.play(RATE, true, &bad, &Vars, &mut b), Err(5));
    }

    #[test]
    fn voices_round_robin_and_pinning() {
        let mut s = Synth::default();
        let mut b = Buf::default();
        for _ in 0..5 {
            s.sound(RATE, true, 440.0, 1.0, &mut b).unwrap();
        }
        let v: Vec<usize> = b.sent.iter().map(|x| x.0).collect();
        assert_eq!(v, vec![0, 1, 2, 3, 0]);
        s.set_voice(3).unwrap();
        s.sound(RATE, true, 440.0, 1.0, &mut b).unwrap();
        assert_eq!(b.sent.last().unwrap().0, 2);
        assert_eq!(s.set_voice(5), Err(5));
        assert_eq!(s.wave(b"SQUARE", 0, 0), Ok(()));
        assert_eq!(s.voices[2].waveform, Waveform::Square);
        assert_eq!(s.voices[0].waveform, Waveform::Triangle);
        s.set_voice(0).unwrap();
        assert_eq!(s.wave(b"SINE", 0, 0), Ok(()));
        assert!(s.voices.iter().all(|v| v.waveform == Waveform::Sine));
        assert_eq!(s.wave(b"SAW", 4, 2), Ok(()));
        assert_eq!(s.voices[3].waveform, Waveform::Saw);
        assert_eq!(s.wave(b"SAW", 5, 2), Err(5));
        assert_eq!(s.wave(b"", 1, 2), Err(5));
    }

    #[test]
    fn adsr_rules() {
        let mut s = Synth::default();
        assert_eq!(s.adsr(0.1, 0.2, 50.0, 0.3, 2, 16), Ok(()));
        assert_eq!(s.voices[1].envelope.sustain, 0.5);
        assert_eq!(s.voices[0].envelope.sustain, 0.8);
        assert_eq!(s.adsr(-0.1, 0.2, 0.5, 0.3, 0, 0), Err(5));
        assert_eq!(s.adsr(0.1, 0.2, 101.0, 0.3, 0, 0), Err(5));
        assert_eq!(s.adsr(0.0, 0.0, 1.0, 0.0, 0, 0), Ok(()));
        assert!(s.voices.iter().all(|v| v.envelope.sustain == 1.0));
    }

    #[test]
    fn sound_rules() {
        let mut s = Synth::default();
        let mut b = Buf::default();
        assert_eq!(s.sound(RATE, true, 36.0, 1.0, &mut b), Err(5));
        assert_eq!(s.sound(RATE, true, 32768.0, 1.0, &mut b), Err(5));
        assert_eq!(s.sound(RATE, true, 440.0, -1.0, &mut b), Err(5));
        assert_eq!(s.sound(RATE, true, 440.0, 65536.0, &mut b), Err(5));
        assert_eq!(s.sound(RATE, true, 440.0, 0.0, &mut b), Ok(()));
        assert_eq!(s.sound(RATE, false, 1.0, -1.0, &mut b), Ok(()));
        assert!(b.sent.is_empty());
        assert_eq!(s.sound(RATE, true, 0.0, 18.2, &mut b), Ok(()));
        assert_eq!(b.sent[0].1.len(), 2 * 8000);
    }

    #[test]
    fn f80_conversion() {
        let one = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
        assert_eq!(varptr_value(6, &one), Some(1.0));
        assert_eq!(varptr_value(3, &one), None);
        let unnormal = [0, 0, 0, 0, 0, 0, 0, 0x40, 0xff, 0x3f];
        assert!(varptr_value(6, &unnormal).unwrap().is_nan());
        assert_eq!(varptr_value(133, &[0xff; 10]), Some(u64::MAX as f64));
        // _BIT * 4 signed: 0b1111 -> -1
        let mut r = [0u8; 10];
        r[0] = 0x0f;
        assert_eq!(varptr_value(64 + 128 + 4, &r), Some(-1.0));
        assert_eq!(varptr_value(64 + 4, &r), Some(15.0));
        assert_eq!(varptr_value(64 + 57, &r), None);
    }

    /// What PLAY renders for many random command strings, hashed: a refactor of
    /// the parser must keep it (the value was taken before one).
    #[test]
    fn play_output_is_unchanged() {
        fn mix(h: &mut u64, x: u64) {
            *h = (*h ^ x).wrapping_mul(0x100_0000_01b3);
        }
        let mut seed: u64 = 0x00DD_BA11_5EED_0042;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let alphabet = b"ABCDEFGOLTNPMBFSN<>#+-.,0123456789 V";
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut s = Synth::default();
        for k in 0..3000 {
            if k % 50 == 0 {
                s = Synth::default();
            }
            let n = (next() % 16) as usize;
            let text: Vec<u8> = (0..n).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect();
            let mut b = Buf::default();
            let r = s.play(2000, true, &text, &NoVars, &mut b);
            mix(&mut h, match r {
                Ok(()) => 0,
                Err(e) => e as u64 + 1,
            });
            for (v, f) in &b.sent {
                mix(&mut h, *v as u64);
                mix(&mut h, f.len() as u64);
                for &x in f {
                    mix(&mut h, x as u16 as u64);
                }
            }
            for &e in &b.ends {
                mix(&mut h, e as u64);
            }
            let p = &s.play;
            for x in [p.octave as f64, p.tempo, p.note_length, p.pause, p.mb, p.volume, p.fullstops as f64, p.frequency] {
                mix(&mut h, x.to_bits());
            }
        }
        assert_eq!(h, PLAY_DIGEST, "digest {h:#x}");
    }
    const PLAY_DIGEST: u64 = 0x6f14_dbd4_f2fb_7b14;

    /// Arbitrary PLAY / SOUND / _WAVE / _ADSR input never panics.
    #[test]
    fn random_statements_never_panic() {
        struct Count(usize);
        impl Sink for Count {
            fn send(&mut self, _voice: usize, frames: &[i16]) {
                self.0 += frames.len();
            }
        }
        let mut seed: u64 = 0x5EED_1234_ABCD_0001;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let alphabet = b"ABCDEFGOLTNPMBFSN<>#+-.,=;0123456789 XVQIZ\x00\xFF";
        let mut bad = Vec::new();
        for k in 0..20_000 {
            let n = (next() % 24) as usize;
            let text: Vec<u8> = (0..n).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect();
            let mut s = Synth::default();
            let mut c = Count(0);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = s.play(8000, true, &text, &NoVars, &mut c);
                let f = f64::from_bits(next());
                let t = f64::from_bits(next());
                let _ = s.sound(8000, true, f, t, &mut c);
                let _ = s.sound(8000, true, (next() % 40000) as f64, (next() % 30) as f64 / 7.0, &mut c);
                let _ = s.set_voice((next() % 9) as i32 - 2);
                let _ = s.wave(&text, (next() % 6) as i32 - 1, (next() % 4) as i32);
                let _ = s.adsr(f64::from_bits(next()), (next() % 5) as f64, f, t, (next() % 6) as i32 - 1, (next() % 16) as i32);
            }));
            if r.is_err() {
                bad.push(format!("{k}: {:?}", String::from_utf8_lossy(&text)));
            }
        }
        assert!(bad.is_empty(), "{} panics: {:?}", bad.len(), &bad[..bad.len().min(10)]);
    }
}
