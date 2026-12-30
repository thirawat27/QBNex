//! DOS-era statements as QB64 has them (`sub_out`, `func_inp`, `sub_wait`,
//! `sub_bload`, `sub_bsave`, `sub_run`, `sub_chain`), `VARPTR` of numeric
//! variables and the
//! RUN / CLEAR requests the VM carries out (`Vm::restart`).
//!
//! QIR variables do not live in conventional memory. `VARPTR` of a numeric
//! variable or array element mirrors its bytes in DBLOCK (the segment
//! `VARSEG` returns): PEEK, BSAVE and CALL ABSOLUTE see the value at the
//! time they run, and POKE / BLOAD into an array mirror are written back to
//! the array (a scalar mirror is a copy only: a SUB's local may be gone).
//!
//! CHAIN passes the COMMON variables by position, as QBasic does: CHAINPUT
//! collects them, CHAIN writes them to a file named by `QBNEX_CHAIN` in the
//! environment of the next program, whose COMMON statement reads them back
//! (CHAINGET) in the same order. A value whose kind or size does not match
//! the receiving variable is skipped. COMMON arrays go in the same sequence
//! with their bounds (CHAINPUTA / CHAINGETA): a dynamic array arrives
//! redimensioned to them, a static one of the same size gets the values.
//! A program lowered in register mode does the same through `Ins::Chain`
//! (vm.rs), with the same bytes, so neither side needs memory mode for it.
//!
//! RUN file$ / CHAIN replace the program, as in QBasic: on Unix the process
//! becomes the next program (`exec`); on Windows, which has no `exec`, this
//! program closes its files, stops its audio and hides its window, waits for
//! the next program and ends with that program's exit code.

use qb_runtime::error::code;
use super::builtins::{Host, RtState, DBLOCK};
use super::{e, R, V};
use std::time::Instant;

/// One VARPTR mirror: DBLOCK offset `off` holds `len` bytes from `addr`.
struct Mirror {
    off: usize,
    addr: u64,
    len: usize,
    /// array descriptor (0 = a scalar)
    desc: u64,
    /// the variable is gone (`end_storage`): the mirror keeps its last bytes
    ended: bool,
}

#[derive(Default)]
pub(crate) struct Dos {
    /// VGA DAC: &H3C8 write index and component, &H3C7 read index and component
    dac_w: u8,
    dac_wn: u8,
    dac_r: u8,
    dac_rn: u8,
    /// emulated 60 Hz vertical retrace: program start and the last frame reported
    retrace_t0: Option<Instant>,
    retrace_frame: u64,
    mirrors: Vec<Mirror>,
    /// RUN / CLEAR asked for: (RUNFROM target, true = RUN)
    pub(crate) restart: Option<(i32, bool)>,
    /// what RUNFROM returns once (set by `Vm::restart`)
    pub(crate) run_from: i32,
    /// RUN file$ / CHAIN ran the other program: this one ends with its exit code
    pub(crate) end_code: Option<i32>,
    /// COMMON values for the program CHAIN runs next
    chain_out: Vec<u8>,
    /// COMMON values from the program that CHAINed here (read at the first CHAINGET)
    chain_in: Option<std::io::Cursor<Vec<u8>>>,
    /// the 8253 timer (ports &H40-&H43) and the speaker gate (&H61)
    pub(crate) pit: Pit,
    /// joystick port &H201: when OUT last fired its one-shots
    joy_fired: Option<Instant>,
}

/// The programmable interval timer as programs reach it through ports: three
/// counters counting down at 1193182 Hz from their reload values, read and
/// written low byte then high byte; counter 2 drives the speaker when port
/// &H61 has bits 0 and 1 set.
#[derive(Default)]
pub(crate) struct Pit {
    /// reload value of each counter (0 = 65536)
    reload: [u16; 3],
    /// the next write / read of the counter is its high byte
    write_hi: [bool; 3],
    read_hi: [bool; 3],
    /// value latched by a counter-latch command, read before the live count
    latch: [Option<u16>; 3],
    /// when each counter was last loaded
    loaded: [Option<Instant>; 3],
    /// port &H61 as last written (bit 0: counter 2 gate, bit 1: speaker on)
    port61: u8,
    /// the tone the speaker plays (Hz), when it is on
    tone: Option<f64>,
}

/// Input clock of the PC's timer.
const PIT_HZ: f64 = 1_193_182.0;

impl Pit {
    fn count(&mut self, k: usize) -> u16 {
        let reload = f64::from(self.period(k));
        let t0 = *self.loaded[k].get_or_insert_with(Instant::now);
        let ticks = (t0.elapsed().as_secs_f64() * PIT_HZ) % reload;
        (reload - ticks) as u32 as u16
    }

    /// The ticks counter `k` counts from its reload value to zero.
    fn period(&self, k: usize) -> u32 {
        if self.reload[k] == 0 { 65536 } else { u32::from(self.reload[k]) }
    }

    /// OUT to port p (&H40-&H43); Some: the speaker's new tone (0 = off).
    fn out(&mut self, p: u16, v: u8) -> Option<f64> {
        if p == 0x43 {
            let k = usize::from(v >> 6);
            if k < 3 {
                if v & 0x30 == 0 {
                    // counter latch command
                    self.latch[k] = Some(self.count(k));
                } else {
                    self.write_hi[k] = false;
                    self.read_hi[k] = false;
                }
            }
            return None;
        }
        let k = usize::from(p - 0x40);
        let r = &mut self.reload[k];
        if self.write_hi[k] {
            *r = *r & 0xFF | u16::from(v) << 8;
            self.loaded[k] = Some(Instant::now());
        } else {
            *r = *r & 0xFF00 | u16::from(v);
        }
        self.write_hi[k] = !self.write_hi[k];
        (k == 2 && !self.write_hi[k]).then(|| self.speaker_tone()).flatten()
    }

    fn inp(&mut self, p: u16) -> u8 {
        let k = usize::from(p - 0x40);
        let v = match self.latch[k] {
            Some(v) => v,
            None => self.count(k),
        };
        let hi = self.read_hi[k];
        self.read_hi[k] = !hi;
        if hi {
            self.latch[k] = None;
            (v >> 8) as u8
        } else {
            v as u8
        }
    }

    /// The tone port &H61 and counter 2 give now, when it changed: Some(0.0) = off.
    fn speaker_tone(&mut self) -> Option<f64> {
        let on = self.port61 & 3 == 3;
        let tone = on.then_some(PIT_HZ / f64::from(self.period(2))).filter(|&f| (37.0..=32767.0).contains(&f));
        if tone == self.tone {
            return None;
        }
        self.tone = tone;
        Some(tone.unwrap_or(0.0))
    }
}

/// One COMMON value: kind (1 = bytes, 2 = STRING, 3 = array of fixed-size
/// elements, 4 = STRING array), length, bytes.
fn chain_item(out: &mut Vec<u8>, kind: u8, b: &[u8]) {
    out.push(kind);
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

/// A COMMON value of `kind` for the program CHAIN runs next.
pub(crate) fn chain_put(d: &mut Dos, kind: u8, b: &[u8]) {
    chain_item(&mut d.chain_out, kind, b);
}

/// The file of COMMON values this program was started with, when no COMMON
/// statement read it (the next program has no COMMON): removed at the end.
pub(crate) fn chain_cleanup(d: &mut Dos) {
    if d.chain_in.is_none()
        && let Some(p) = chain_path()
    {
        let _ = std::fs::remove_file(p);
    }
}

/// Start of the name of a file of COMMON values (`chain_file`).
const CHAIN_FILE_PREFIX: &str = "qbnex-chain-";

/// The file named by QBNEX_CHAIN, when it is one `chain_file` writes: a file of the
/// temporary folder with its name pattern. The variable comes from the environment,
/// and its file is deleted after reading; any other path is left alone.
fn chain_path() -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from(std::env::var_os("QBNEX_CHAIN")?);
    let name = p.file_name()?.to_str()?;
    let ours = name.starts_with(CHAIN_FILE_PREFIX) && name.ends_with(".bin") && p.parent() == Some(std::env::temp_dir().as_path());
    ours.then_some(p)
}

/// The next COMMON value passed by CHAIN, when it is of `kind`.
pub(crate) fn chain_next(d: &mut Dos, kind: u8) -> Option<Vec<u8>> {
    use std::io::Read;
    let c = d.chain_in.get_or_insert_with(|| {
        let data = chain_path().and_then(|p| {
            let b = std::fs::read(&p).ok();
            let _ = std::fs::remove_file(&p);
            b
        });
        std::io::Cursor::new(data.unwrap_or_default())
    });
    let mut head = [0u8; 5];
    c.read_exact(&mut head).ok()?;
    // the length comes from the file: no more than what is left of it
    let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    let left = c.get_ref().len().saturating_sub(c.position() as usize);
    if len > left {
        return None;
    }
    let mut b = vec![0u8; len];
    c.read_exact(&mut b).ok()?;
    (head[0] == kind).then_some(b)
}

/// Bounds of a COMMON array item: their count, then (lower, upper) pairs; none = not dimensioned.
pub(crate) fn put_bounds(out: &mut Vec<u8>, dims: &[(i64, i64)]) {
    out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
    for &(lb, ub) in dims {
        out.extend_from_slice(&lb.to_le_bytes());
        out.extend_from_slice(&ub.to_le_bytes());
    }
}

pub(crate) fn take<'b>(b: &'b [u8], at: &mut usize, n: usize) -> Option<&'b [u8]> {
    let s = b.get(*at..at.checked_add(n)?)?;
    *at += n;
    Some(s)
}

pub(crate) fn take_u32(b: &[u8], at: &mut usize) -> Option<u32> {
    take(b, at, 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub(crate) fn take_bounds(b: &[u8], at: &mut usize) -> Option<Vec<(i64, i64)>> {
    let n = take_u32(b, at)?;
    let i64_at =|at: &mut usize| take(b, at, 8).and_then(|s| s.try_into().ok()).map(i64::from_le_bytes);
    (0..n).map(|_| Some((i64_at(at)?, i64_at(at)?))).collect()
}

/// Number of elements of an array with these bounds (0 = not dimensioned).
pub(crate) fn elements(dims: &[(i64, i64)]) -> u64 {
    if dims.is_empty() {
        return 0;
    }
    dims.iter().fold(1u64, |n, &(lb, ub)| n.saturating_mul(ub.saturating_sub(lb).saturating_add(1).max(0) as u64))
}

/// CHAINPUTA / CHAINPUTAS: the COMMON array at `p` for the next program. Element
/// size `esize` (an item of kind 3): its bounds and element bytes; None (kind 4,
/// variable-length STRINGs): its bounds and each element as length + bytes.
fn chain_put_array(vm: &mut dyn Host<'_>, p: u64, esize: Option<u32>) -> R<()> {
    let (dims, _) = vm.array_dims(p)?;
    let mut b = Vec::new();
    if let Some(es) = esize {
        b.extend_from_slice(&es.to_le_bytes());
    }
    put_bounds(&mut b, &dims);
    let n = elements(&dims);
    if n > 0 {
        let (addr, bytes) = vm.array_extent(p)?;
        if esize.is_some() {
            b.extend_from_slice(vm.bytes(addr, bytes as usize)?);
        } else {
            let stride = bytes.checked_div(n).unwrap_or(0);
            for k in 0..n {
                let s = vm.load_str(addr + k * stride)?;
                b.extend_from_slice(&(s.len() as u32).to_le_bytes());
                b.extend_from_slice(&s);
            }
        }
    }
    chain_item(&mut vm.rt().dos.chain_out, if esize.is_some() { 3 } else { 4 }, &b);
    Ok(())
}

/// CHAINGETA / CHAINGETAS: the COMMON array at `p` takes the array passed at the
/// same position. A dynamic array is redimensioned to the passed bounds; a static
/// one keeps its bounds and takes the values when it has as many elements.
/// An array of another kind or element size is skipped.
fn chain_get_array(vm: &mut dyn Host<'_>, p: u64, esize: Option<u32>) -> R<()> {
    let Some(b) = chain_next(&mut vm.rt().dos, if esize.is_some() { 3 } else { 4 }) else { return Ok(()) };
    let mut at = 0;
    if esize.is_some() && take_u32(&b, &mut at) != esize {
        return Ok(());
    }
    let Some(dims) = take_bounds(&b, &mut at) else { return Ok(()) };
    let n = elements(&dims);
    if n == 0 {
        return Ok(()); // not dimensioned where it came from
    }
    let (cur, fixed) = vm.array_dims(p)?;
    if fixed {
        if elements(&cur) != n {
            return Ok(());
        }
    } else {
        vm.array_redim(p, dims)?;
    }
    let (addr, bytes) = vm.array_extent(p)?;
    if esize.is_some() {
        let data = &b[at..];
        let k = (bytes as usize).min(data.len());
        if k > 0 {
            vm.bytes(addr, k)?.copy_from_slice(&data[..k]);
        }
    } else {
        let stride = bytes.checked_div(n).unwrap_or(0);
        for k in 0..n {
            let Some(len) = take_u32(&b, &mut at) else { break };
            let Some(s) = take(&b, &mut at, len as usize) else { break };
            vm.store_str(addr + k * stride, s)?;
        }
    }
    Ok(())
}

impl Dos {
    /// The statement just executed ends this run of the program.
    pub(crate) fn stops(&self) -> bool {
        self.restart.is_some() || self.end_code.is_some()
    }
}

fn overlap(m: &Mirror, lo: usize, hi: usize) -> Option<(usize, usize)> {
    let (a, b) = (DBLOCK + m.off, DBLOCK + m.off + m.len);
    let (s, t) = (lo.max(a), hi.min(b));
    (s < t).then_some((s, t))
}

/// Whether some address of a variable is held outside the program's variables: by a
/// VARPTR mirror or a FIELD statement.
pub(crate) fn holds_addresses(rt: &RtState<'_>) -> bool {
    !(rt.dos.mirrors.is_empty() && rt.field_vars.is_empty())
}

/// Before the storage `lo..hi` may go: its VARPTR mirrors get what it holds now.
pub(crate) fn keep_last(vm: &mut dyn Host<'_>, lo: u64, hi: u64) {
    let spans: Vec<(usize, usize)> = vm.rt().dos.mirrors.iter().filter(|m| m.addr >= lo && m.addr < hi).map(|m| (DBLOCK + m.off, m.len)).collect();
    for (at, len) in spans {
        // (the bytes are live storage: this cannot fail)
        let _ = sync_in(vm, at, at + len);
    }
}

/// The storage `lo..hi` is gone: PEEK of its VARPTR mirrors reads the bytes they have, and
/// FIELD variables in it are no longer linked (GET stored the record there).
pub(crate) fn end_storage(rt: &mut RtState<'_>, lo: u64, hi: u64) {
    for m in &mut rt.dos.mirrors {
        m.ended |= m.addr >= lo && m.addr < hi;
    }
    rt.field_vars.retain(|f| f.0 < lo || f.0 >= hi);
}

/// Copies the variables mirrored in cmem[lo..hi] into cmem.
fn sync_in(vm: &mut dyn Host<'_>, lo: usize, hi: usize) -> R<()> {
    let spans: Vec<(usize, u64, usize)> = vm
        .rt()
        .dos
        .mirrors
        .iter()
        .filter(|m| !m.ended)
        .filter_map(|m| overlap(m, lo, hi).map(|(s, t)| (s, m.addr + (s - DBLOCK - m.off) as u64, t - s)))
        .collect();
    for (at, addr, n) in spans {
        let b = vm.bytes(addr, n)?.to_vec();
        vm.rt().cmem[at..at + n].copy_from_slice(&b);
    }
    Ok(())
}

/// Writes cmem[lo..hi] back into the array elements mirrored there.
fn sync_out(vm: &mut dyn Host<'_>, lo: usize, hi: usize) -> R<()> {
    let spans: Vec<(usize, u64, usize)> = vm
        .rt()
        .dos
        .mirrors
        .iter()
        .filter(|m| m.desc != 0 && !m.ended)
        .filter_map(|m| overlap(m, lo, hi).map(|(s, t)| (s, m.addr + (s - DBLOCK - m.off) as u64, t - s)))
        .collect();
    for (at, addr, n) in spans {
        let b = vm.rt().cmem[at..at + n].to_vec();
        vm.bytes(addr, n)?.copy_from_slice(&b);
    }
    Ok(())
}

/// VARPTR of a numeric variable (`desc` = 0) or of an element of the array `desc`.
fn varptr(vm: &mut dyn Host<'_>, addr: u64, desc: u64, size: usize) -> R<i64> {
    let (base, len) = if desc != 0 {
        let x = vm.array_extent(desc)?;
        (x.0, x.1 as usize)
    } else {
        (addr, size)
    };
    // The mirror of a variable that is gone serves the next one at its address (a local
    // variable of the same SUB); one that is too short is of the first field of a TYPE.
    let rt = vm.rt();
    let found = rt.dos.mirrors.iter_mut().find(|m| m.addr == base && m.desc == desc && m.len >= len.min(0x10000 - m.off));
    let off = match found {
        Some(m) => {
            m.ended = false;
            m.off
        }
        None => {
            let off = rt.cmem_next;
            // the mirror stays inside the 64 KB segment
            let len = len.min(0x10000usize.saturating_sub(off));
            if len == 0 {
                return e(code::OUT_OF_MEMORY);
            }
            rt.cmem_taken(off + len);
            rt.dos.mirrors.push(Mirror { off, addr: base, len, desc, ended: false });
            off
        }
    };
    let at = off + (addr - base) as usize;
    if at >= 0x10000 {
        return e(code::OUT_OF_MEMORY);
    }
    sync_in(vm, DBLOCK + at, DBLOCK + at + size.max(1))?;
    Ok(at as i64)
}

/// Absolute cmem index of DEF SEG:offset (offset wraps at 64 KB, as PEEK/POKE).
fn seg_at(vm: &mut dyn Host<'_>, off: i64) -> usize {
    let rt = vm.rt();
    (rt.def_seg.unwrap_or(DBLOCK) + (off as u16 as usize)) % rt.cmem.len()
}

/// The write page's palette entry `i` (`None` before the screen started).
fn pal_entry(vm: &mut dyn Host<'_>, i: u8) -> Option<*mut u32> {
    let d = &vm.rt().display;
    if !d.started {
        return None;
    }
    // SAFETY: the write index is a live registry entry once the screen started.
    let pal = unsafe { (*qb_runtime::gfx::registry::img.add(d.write_index as usize)).pal };
    // SAFETY: palettes have 256 entries.
    (!pal.is_null()).then(|| unsafe { pal.add(usize::from(i)) })
}

/// INP; `None` = a port the runtime does not emulate.
pub(crate) fn inp(vm: &mut dyn Host<'_>, port: i64) -> R<Option<i64>> {
    if !(-65536..=65535).contains(&port) {
        return e(code::OVERFLOW);
    }
    match port & 0xFFFF {
        0x3C9 => {
            let (i, n) = (vm.rt().dos.dac_r, vm.rt().dos.dac_rn);
            let v = match pal_entry(vm, i) {
                // SAFETY: valid palette entry.
                Some(p) => {
                    let c = unsafe { *p };
                    let comp = (c >> (16 - 8 * u32::from(n))) & 255;
                    i64::from(qb_runtime::gfx::qbr_d2l(f64::from(comp) / 3.984376 - f64::from(0.4999999f32)))
                }
                None => return Ok(Some(0)),
            };
            let d = &mut vm.rt().dos;
            d.dac_rn += 1;
            if d.dac_rn == 3 {
                d.dac_rn = 0;
                d.dac_r = d.dac_r.wrapping_add(1);
            }
            Ok(Some(v))
        }
        0x3DA => {
            // bit 3: a vertical retrace happened since the last read (60 Hz)
            let d = &mut vm.rt().dos;
            let t0 = *d.retrace_t0.get_or_insert_with(Instant::now);
            let frame = (t0.elapsed().as_micros() * 60 / 1_000_000) as u64;
            if frame != d.retrace_frame {
                d.retrace_frame = frame;
                Ok(Some(8))
            } else {
                Ok(Some(0))
            }
        }
        0x60 => {
            let rt = vm.rt();
            rt.input.pump(&mut rt.cmem);
            Ok(Some(i64::from(rt.input.port60())))
        }
        p @ 0x40..=0x42 => Ok(Some(i64::from(vm.rt().dos.pit.inp(p as u16)))),
        0x61 => {
            // bit 4 toggles with the memory refresh (every 15 microseconds), bit 5 is
            // counter 2's output
            let d = &mut vm.rt().dos;
            let t0 = *d.retrace_t0.get_or_insert_with(Instant::now);
            let us = t0.elapsed().as_micros();
            let refresh = if (us / 15) % 2 == 1 { 0x10 } else { 0 };
            let out2 = if u32::from(d.pit.count(2)) > d.pit.period(2) / 2 { 0x20 } else { 0 };
            Ok(Some(i64::from(d.pit.port61 & 0x0F | refresh | out2)))
        }
        0x201 => Ok(Some(i64::from(joystick_port(vm)))),
        _ => Ok(None),
    }
}

pub(crate) fn out(vm: &mut dyn Host<'_>, port: i64, data: i64) {
    let data = (data & 255) as u8;
    let d = &mut vm.rt().dos;
    match port & 0xFFFF {
        0x3C7 => {
            d.dac_r = data;
            d.dac_rn = 0;
        }
        0x3C8 => {
            d.dac_w = data;
            d.dac_wn = 0;
        }
        0x3C9 => {
            let (i, n) = (d.dac_w, d.dac_wn);
            d.dac_wn += 1;
            if d.dac_wn == 3 {
                d.dac_wn = 0;
                d.dac_w = d.dac_w.wrapping_add(1);
            }
            if let Some(p) = pal_entry(vm, i) {
                let v = qb_runtime::gfx::qbr_i64(f64::from(data & 63) * f64::from(4.063492f32) - f64::from(0.4999999f32)) as u32;
                let shift = 16 - 8 * u32::from(n);
                // SAFETY: valid palette entry.
                unsafe { *p = (*p & !(0xFF << shift)) | ((v & 0xFF) << shift) };
            }
        }
        // attribute controller: bit 3 switches blinking (see `_BLINK`)
        0x3C0 => super::display::BLINK.store(data & 8 != 0, std::sync::atomic::Ordering::Relaxed),
        p @ 0x40..=0x43 => {
            if let Some(f) = d.pit.out(p as u16, data) {
                super::audiox::speaker(vm.rt(), f);
            }
        }
        0x61 => {
            d.pit.port61 = data;
            if let Some(f) = d.pit.speaker_tone() {
                super::audiox::speaker(vm.rt(), f);
            }
        }
        // starts the joystick's one-shots (see `joystick_port`)
        0x201 => d.joy_fired = Some(Instant::now()),
        _ => {}
    }
}

/// INP(&H201): bits 0-3 are 1 while the one-shot of joystick A x, A y, B x, B y
/// is still running since the last OUT &H201 (for a time that grows with the
/// stick position, as STICK reads it: 128 when there is no such stick), bits
/// 4-7 are 0 while button 1 of A, 2 of A, 1 of B, 2 of B is down (as STRIG).
fn joystick_port(vm: &mut dyn Host<'_>) -> u8 {
    /// one-shot time per STICK step
    const MICROS_PER_STEP: u128 = 10;
    let rt = vm.rt();
    rt.input.devices.controllers = true;
    rt.input.pump(&mut rt.cmem);
    let since = rt.dos.joy_fired.map_or(u128::MAX, |t| t.elapsed().as_micros());
    let d = &mut rt.input.devices;
    let mut v = 0u8;
    for k in 0..4 {
        if since < d.stick(k, 1) as u128 * MICROS_PER_STEP {
            v |= 1 << k;
        }
    }
    // STRIG(1), (5), (3), (7): button 1 / 2 of joystick A / B down now
    for (bit, n) in [(4, 1), (5, 5), (6, 3), (7, 7)] {
        if d.strig(n, None) == 0 {
            v |= 1 << bit;
        }
    }
    v
}

fn bload(vm: &mut dyn Host<'_>, file: &[u8], offset: i64, passed: bool) -> R<()> {
    let mut offset = offset;
    if passed {
        if !(-65536..=65535).contains(&offset) {
            return e(code::OVERFLOW);
        }
        offset &= 0xFFFF;
    }
    // as OPEN reads a name: "data\pic.bin" on Linux and macOS too
    let data = qb_runtime::hostfs::read(&qb_runtime::gfs::user_path(file)).or_else(|_| e(code::FILE_NOT_FOUND))?;
    if data.len() < 7 || data[0] != 253 {
        return e(code::BAD_FILE_MODE);
    }
    let le = |i: usize| usize::from(u16::from_le_bytes([data[i], data[i + 1]]));
    let (seg, off) = (le(1), le(3));
    let mut size = le(5);
    if size == 0 {
        size = data.len() - 7;
        if size < 65536 {
            size = 0;
        }
    }
    if data.len() - 7 < size {
        return e(code::BAD_FILE_MODE);
    }
    let at = if passed { seg_at(vm, offset) } else { seg * 16 + off };
    let rt = vm.rt();
    if at + size > rt.cmem.len() {
        return e(code::BAD_FILE_MODE);
    }
    rt.cmem[at..at + size].copy_from_slice(&data[7..7 + size]);
    sync_out(vm, at, at + size)
}

fn bsave(vm: &mut dyn Host<'_>, file: &[u8], offset: i64, size: i64) -> R<()> {
    if !(-65536..=65535).contains(&offset) || !(-65536..=65536).contains(&size) {
        return e(code::OVERFLOW);
    }
    let size = if size == 65536 { 65536 } else { (size & 0xFFFF) as usize };
    let at = seg_at(vm, offset & 0xFFFF);
    sync_in(vm, at, at + size)?;
    let rt = vm.rt();
    let seg = (rt.def_seg.unwrap_or(DBLOCK) / 16) as u16;
    let mut b = vec![253u8];
    b.extend_from_slice(&seg.to_le_bytes());
    b.extend_from_slice(&((offset & 0xFFFF) as u16).to_le_bytes());
    b.extend_from_slice(&(if size > 65535 { 0 } else { size as u16 }).to_le_bytes());
    let end = (at + size).min(rt.cmem.len());
    b.extend_from_slice(&rt.cmem[at..end]);
    qb_runtime::hostfs::write(&qb_runtime::gfs::user_path(file), &b).or_else(|_| e(code::BAD_FILE_NAME))
}

/// What this program holds that the next one may need, released before
/// RUN file$ / CHAIN hands over: open files (flushed and closed) and the
/// audio device; a program window is hidden (the window thread owns it and
/// closes it when this process ends).
fn release_for_next(vm: &mut dyn Host<'_>) -> R<()> {
    vm.rt().flush();
    if let Some(r) = super::files::call(vm, "CLOSEALL", &[]) {
        r?;
    }
    let rt = vm.rt();
    // the page LPRINT has collected: `exec` drops nothing
    rt.lprint.eject();
    if rt.snd_started {
        qb_audio::ffi::qb_snd_un_init();
        rt.snd_started = false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if rt.window {
        qb_runtime::window::qb_window_show(0);
    }
    Ok(())
}

/// Writes the COMMON values for the next program to a new file in the temporary
/// folder. The file is created, never opened: a name that already exists (in a
/// shared /tmp it can be someone's symbolic link to a file of the user) is passed
/// over, and only the user can read it.
fn chain_file(common: &[u8]) -> Option<std::path::PathBuf> {
    use std::io::Write;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    for k in 0..16u32 {
        let path = std::env::temp_dir().join(format!("{CHAIN_FILE_PREFIX}{}-{:08x}.bin", std::process::id(), nanos.wrapping_add(k)));
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        match o.open(&path) {
            Ok(mut f) => {
                if f.write_all(common).is_err() {
                    let _ = std::fs::remove_file(&path);
                    return None;
                }
                return Some(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }
    None
}

/// RUN file$ / CHAIN: the program `cmd` replaces this one. Unix: the process
/// becomes it (`exec`, through the shell as SHELL does). Windows: this program
/// releases its files, audio and window, waits for it and ends with its exit
/// code (rather than starting it and ending at once: waiting keeps the console
/// output in order and the exit code for whoever started this program).
fn run_program(vm: &mut dyn Host<'_>, cmd: &str, exe: &str) -> R<()> {
    // taken also when nothing starts: the next CHAIN gives its own values
    let common = std::mem::take(&mut vm.rt().dos.chain_out);
    let found = std::path::Path::new(exe).is_file() || (cfg!(windows) && std::path::Path::new(&format!("{exe}.exe")).is_file());
    if !found {
        return e(code::FILE_NOT_FOUND);
    }
    // shell_command keeps the quotes of "C:\Program Files (x86)\next.exe" "a b" itself
    let mut c = super::builtins::shell_command(cmd.as_bytes());
    let file = if common.is_empty() {
        None
    } else {
        let Some(f) = chain_file(&common) else { return e(code::PATH_FILE_ACCESS_ERROR) };
        Some(f)
    };
    match &file {
        Some(f) => {
            c.env("QBNEX_CHAIN", f);
        }
        None => {
            c.env_remove("QBNEX_CHAIN");
        }
    }
    // Every way back from here removes the file of COMMON values this program
    // wrote: the next program has ended (Windows) or could not be started. When
    // `exec` works this process is gone, and the next program removes the file
    // when it reads it.
    let _file = std::mem::DropGuard::new(file, |f| {
        if let Some(f) = f {
            let _ = std::fs::remove_file(f);
        }
    });
    // the file of COMMON values this program got is no longer needed
    chain_cleanup(&mut vm.rt().dos);
    release_for_next(vm)?;
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // returns only when the shell could not be started
        let _ = c.exec();
        e(code::FILE_NOT_FOUND)
    }
    #[cfg(not(unix))]
    {
        let Ok(st) = c.status() else { return e(code::FILE_NOT_FOUND) };
        vm.rt().dos.end_code = Some(st.code().unwrap_or(1));
        Ok(())
    }
}

/// CHAIN name: `.bas` runs the `.exe` of the same name; without an extension
/// the first word gets `.exe` and the rest are its arguments (as QB64's `sub_chain`).
fn chain_command(f: &str) -> (String, String) {
    let up = f.to_ascii_uppercase();
    // the extension of the file name, not a "." of a folder (..\next.bas, C:\john.smith\x.bas);
    // it ends the name (at the end or a space): "next.basic.bas" is next.basic
    let name_end = up.find(' ').unwrap_or(up.len());
    let name_start = up[..name_end].rfind(['/', '\\', ':']).map_or(0, |i| i + 1);
    let ends_name = |i: usize| (up[i + 1..].starts_with("BAS") || up[i + 1..].starts_with("EXE")) && up[i + 4..].chars().next().is_none_or(|c| c == ' ');
    let dot = up[name_start..].match_indices('.').map(|(i, _)| i + name_start).find(|&i| ends_name(i));
    if let Some(p) = dot {
        let exe = sys_path(&format!("{}{}", &f[..p], if cfg!(windows) { ".exe" } else { "" }));
        return (format!("{}{}", quoted_program(&exe), &f[p + 4..]), exe);
    }
    let (name, args) = split_program(f);
    let exe = sys_path(&format!("{name}{}", if cfg!(windows) { ".exe" } else { "" }));
    (program_command(&exe, args), exe)
}

/// RUN file$: the command line and the program, as CHAIN without the extension change.
fn run_file_command(f: &str) -> (String, String) {
    let (exe, args) = split_program(f);
    let exe = sys_path(exe);
    (program_command(&exe, args), exe)
}

/// A program name as the program wrote it (`\` or `/`, any OS) with the system's
/// separators, as OPEN takes a file name: `sh` and the existence check of
/// [`run_program`] took "sub\next" for one file name on Linux and macOS.
fn sys_path(exe: &str) -> String {
    let mut v = exe.as_bytes().to_vec();
    qb_runtime::gfs::fixdir(&mut v);
    String::from_utf8(v).unwrap_or_else(|_| exe.to_string())
}

/// RUN / CHAIN text as (program, arguments): the program is a quoted name, else the
/// longest part up to a space that names an existing program (`C:\My Games\next.exe -x`;
/// the first space made `C:\My` the program, and quotes made `"C:\My` it), else the
/// first word.
fn split_program(f: &str) -> (&str, &str) {
    let f = f.trim_start();
    if let Some(rest) = f.strip_prefix('"')
        && let Some(end) = rest.find('"')
    {
        return (&rest[..end], rest[end + 1..].trim_start());
    }
    let is_program = |p: &str| {
        let p = qb_runtime::gfs::user_path(p.as_bytes());
        p.is_file() || (cfg!(windows) && std::path::Path::new(&format!("{}.exe", p.display())).is_file())
    };
    if is_program(f) {
        return (f, "");
    }
    let spaces: Vec<usize> = f.match_indices(' ').map(|(i, _)| i).collect();
    for &i in spaces.iter().rev() {
        if is_program(&f[..i]) {
            return (&f[..i], f[i + 1..].trim_start());
        }
    }
    f.split_once(' ').map_or((f, ""), |(a, b)| (a, b))
}

/// The command line of program `exe` with its arguments.
fn program_command(exe: &str, args: &str) -> String {
    if args.is_empty() { quoted_program(exe) } else { format!("{} {args}", quoted_program(exe)) }
}

/// The program name as one word of the shell's command line. `sh` still expands
/// `$name`, `$(...)` and backticks between double quotes, so a file called `my$app`
/// ran `./my`: there the name goes between single quotes.
fn quoted_program(exe: &str) -> String {
    let path = in_dir(exe);
    if cfg!(windows) { format!("\"{path}\"") } else { format!("'{}'", path.replace('\'', "'\\''")) }
}

/// A program name without a directory runs from the current directory, as DOS did:
/// `sh` searches only the PATH, and so does `cmd` with NoDefaultCurrentDirectoryInExePath.
fn in_dir(exe: &str) -> String {
    if exe.contains(['/', '\\', ':']) {
        exe.to_string()
    } else if cfg!(windows) {
        format!(".\\{exe}")
    } else {
        format!("./{exe}")
    }
}

/// RUN / CLEAR: what CLEAR (and for RUN also the run-time init) resets that
/// lives in the runtime; the variables are the VM's (`Vm::restart`).
fn clear(vm: &mut dyn Host<'_>, run: bool) -> R<()> {
    if let Some(r) = super::files::call(vm, "CLOSEALL", &[]) {
        r?;
    }
    let rt = vm.rt();
    rt.cmem_strs.clear();
    rt.cmem_sdata.clear();
    rt.field_vars.clear();
    rt.dos.mirrors.clear();
    // Everything that was allocated in DBLOCK is gone with these tables: the space is
    // free again. Kept, every RUN took its SADD/VARPTR areas from what was left of the
    // 64 KB segment until error 7.
    rt.cmem_next = super::builtins::CMEM_FIRST;
    rt.varptr_slots = 0;
    rt.varptr_next = 0;
    rt.abs_mark = None;
    rt.abs_args.clear();
    if run {
        rt.rnd = Default::default();
        if rt.display.started {
            // SCREEN 0, COLOR 7, 0 (sub_run_init)
            for (name, a) in [("qbg_screen", vec![0, 0, 0, 0, 0, 1 | 4 | 8]), ("qbg_sub_color", vec![7, 0, 0, 3])] {
                let a: Vec<V> = a.into_iter().map(V::I).collect();
                if let Some(r) = super::display::call(vm, name, &a) {
                    r?;
                }
            }
        }
    }
    Ok(())
}

/// FILES [spec$]: the directory line, entries of 18 columns
/// (a new line when one does not fit in 80), then "n Bytes free".
fn files(vm: &mut dyn Host<'_>, spec: &[u8], passed: bool) -> R<()> {
    let (err, lines) = qb_runtime::fsops::files(passed.then_some(spec));
    if err == 5 {
        return e(code::ILLEGAL_FUNCTION_CALL);
    }
    let Some((dir, rest)) = lines.split_first() else { return Ok(()) };
    let p = |vm: &mut dyn Host<'_>, s: &[u8], nl: bool| -> R<()> {
        super::builtins::call(vm, "PRINTS", vec![V::I(0), V::S(s.to_vec())])?;
        if nl {
            super::builtins::call(vm, "PRINTNL", vec![V::I(0)])?;
        }
        Ok(())
    };
    p(vm, dir, true)?;
    if err != 0 {
        return e(err);
    }
    let Some((last, entries)) = rest.split_last() else { return Ok(()) };
    for x in entries {
        let pos = super::builtins::call(vm, "POS", vec![V::I(0)])?.map_or(1, |v| v.i());
        if pos > 1 && pos as usize - 1 + x.len() > 80 {
            p(vm, b"", true)?;
        }
        p(vm, x, false)?;
    }
    let pos = super::builtins::call(vm, "POS", vec![V::I(0)])?.map_or(1, |v| v.i());
    if pos > 1 {
        p(vm, b"", true)?;
    }
    p(vm, last, true)
}

pub(crate) fn call(vm: &mut dyn Host<'_>, name: &str, a: &[V]) -> Option<R<Option<V>>> {
    let i = |k: usize| a[k].i();
    let none = Ok(None);
    Some(match name {
        "sub_out" => {
            out(vm, i(0), i(1));
            none
        }
        "func_inp" => inp(vm, i(0)).map(|v| Some(V::I(v.unwrap_or(0)))),
        "sub_wait" => {
            let (port, and, xor, passed) = (i(0), i(1), i(2), i(3) != 0);
            if !(-65536..=65535).contains(&port) || !(-32768..=65535).contains(&and) || (passed && !(-32768..=65535).contains(&xor)) {
                return Some(e(code::OVERFLOW));
            }
            loop {
                // the VM looks at the window only between statements: a closed
                // window has to end the program from inside this wait
                super::builtins::idle_frame(vm.rt());
                match inp(vm, port) {
                    Err(x) => return Some(Err(x)),
                    // an unsupported port does not block the program
                    Ok(None) => break none,
                    Ok(Some(v)) => {
                        let v = if passed { v ^ (xor & 255) } else { v };
                        if v & and & 255 != 0 {
                            break none;
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        "sub_bload" => bload(vm, a[0].s(), i(1), i(2) != 0).map(|_| None),
        "sub_bsave" => bsave(vm, a[0].s(), i(1), i(2)).map(|_| None),
        "VARPTR.n" => varptr(vm, a[0].p(), a[1].p(), i(2).max(0) as usize).map(|v| Some(V::I(v))),
        "PEEK" | "POKE" if !vm.rt().dos.mirrors.is_empty() => {
            let at = seg_at(vm, i(0));
            super::builtins::refresh_bios(vm.rt(), at);
            if name == "POKE" {
                vm.rt().cmem[at] = i(1) as u8;
                sync_out(vm, at, at + 1).map(|_| None)
            } else {
                sync_in(vm, at, at + 1).map(|_| Some(V::I(vm.rt().cmem[at].into())))
            }
        }
        "RUN" | "CLEAR" => {
            let run = name == "RUN";
            clear(vm, run).map(|_| {
                vm.rt().dos.restart = Some((i(0) as i32, run));
                None
            })
        }
        "RUNFROM" => {
            let d = &mut vm.rt().dos;
            let k = std::mem::take(&mut d.run_from);
            Ok(Some(V::I(i64::from(k))))
        }
        "RUNFILE" => {
            let f = String::from_utf8_lossy(a[0].s()).into_owned();
            // as CHAIN: a name without a directory is the program in the current directory
            let (cmd, exe) = run_file_command(&f);
            // RUN passes no COMMON variables
            vm.rt().dos.chain_out.clear();
            run_program(vm, &cmd, &exe).map(|_| None)
        }
        "CHAINPUT" => {
            let b = match vm.bytes(a[0].p(), i(1).max(0) as usize) {
                Ok(b) => b.to_vec(),
                Err(x) => return Some(Err(x)),
            };
            chain_item(&mut vm.rt().dos.chain_out, 1, &b);
            none
        }
        "CHAINPUTS" => {
            let s = match vm.load_str(a[0].p()) {
                Ok(s) => s,
                Err(x) => return Some(Err(x)),
            };
            chain_item(&mut vm.rt().dos.chain_out, 2, &s);
            none
        }
        "CHAINGET" => {
            let n = i(1).max(0) as usize;
            match chain_next(&mut vm.rt().dos, 1) {
                Some(b) if b.len() == n => vm.bytes(a[0].p(), n).map(|m| {
                    m.copy_from_slice(&b);
                    None
                }),
                _ => none,
            }
        }
        "CHAINGETS" => match chain_next(&mut vm.rt().dos, 2) {
            Some(s) => vm.store_str(a[0].p(), &s).map(|_| None),
            None => none,
        },
        "CHAINPUTA" => chain_put_array(vm, a[0].p(), Some(i(1).max(0) as u32)).map(|_| None),
        "CHAINPUTAS" => chain_put_array(vm, a[0].p(), None).map(|_| None),
        "CHAINGETA" => chain_get_array(vm, a[0].p(), Some(i(1).max(0) as u32)).map(|_| None),
        "CHAINGETAS" => chain_get_array(vm, a[0].p(), None).map(|_| None),
        "CHAIN" => {
            let f = String::from_utf8_lossy(a[0].s()).into_owned();
            if f.is_empty() {
                vm.rt().dos.chain_out.clear();
                return Some(e(code::FILE_NOT_FOUND));
            }
            let (cmd, exe) = chain_command(&f);
            run_program(vm, &cmd, &exe).map(|_| None)
        }
        // STRIG[(n[, controller])] ON|OFF|STOP (+ passed)
        "sub_strig" => {
            let (n, ctl, opt, passed) = (i(0) as i32, i(1) as i32, i(2) as i32, i(3) as i32);
            qb_runtime::events::with_onstrigs(|ev| qb_runtime::events::strig_statement(ev, n, ctl, opt, passed)).map_or_else(e, |_| Ok(None))
        }
        "sub_files" => files(vm, a[0].s(), i(1) != 0).map(|_| None),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{chain_command, quoted_program, Pit};

    /// The speaker sounds at 1193182 / divisor Hz once &H61 opens its gate, and
    /// stops when the gate closes; counters read back low byte, high byte.
    #[test]
    fn timer_ports_drive_the_speaker() {
        let mut p = Pit::default();
        // counter 2, low then high byte, square wave; divisor 1193 (1000 Hz)
        assert_eq!(p.out(0x43, 0xB6), None);
        assert_eq!(p.out(0x42, (1193 & 255) as u8), None);
        assert_eq!(p.out(0x42, (1193 >> 8) as u8), None, "the gate is still closed");
        p.port61 = 3;
        let f = p.speaker_tone().expect("on");
        assert!((f - 1000.15).abs() < 0.1, "{f}");
        assert_eq!(p.speaker_tone(), None, "no change");
        p.port61 = 0;
        assert_eq!(p.speaker_tone(), Some(0.0));
        // latch and read counter 2: a value below the reload
        assert_eq!(p.out(0x43, 0x80), None);
        let v = u16::from(p.inp(0x42)) | u16::from(p.inp(0x42)) << 8;
        assert!(v <= 1193, "{v}");
        // a reload value of 0 counts 65536 ticks
        assert_eq!(Pit::default().period(2), 65536);
    }

    #[test]
    fn common_values_come_back_in_order_and_mismatches_are_skipped() {
        use super::{chain_item, chain_next, Dos};
        let mut out = Vec::new();
        chain_item(&mut out, 1, &7i16.to_le_bytes());
        chain_item(&mut out, 2, b"text");
        chain_item(&mut out, 1, &[1, 2, 3, 4]);
        let mut d = Dos { chain_in: Some(std::io::Cursor::new(out)), ..Dos::default() };
        assert_eq!(chain_next(&mut d, 1), Some(7i16.to_le_bytes().to_vec()));
        assert_eq!(chain_next(&mut d, 2), Some(b"text".to_vec()));
        // a STRING asked for where bytes were passed: skipped
        assert_eq!(chain_next(&mut d, 2), None);
        assert_eq!(chain_next(&mut d, 1), None);
    }

    #[test]
    fn common_array_bounds_round_trip() {
        use super::{elements, put_bounds, take_bounds, take_u32};
        let mut b = 6u32.to_le_bytes().to_vec();
        put_bounds(&mut b, &[(-1, 1), (0, 2)]);
        b.extend_from_slice(b"rest");
        let mut at = 0;
        assert_eq!(take_u32(&b, &mut at), Some(6));
        let dims = take_bounds(&b, &mut at).unwrap();
        assert_eq!(dims, vec![(-1, 1), (0, 2)]);
        assert_eq!(elements(&dims), 9);
        assert_eq!(&b[at..], b"rest");
        // not dimensioned: no bounds, no elements
        let mut e = Vec::new();
        put_bounds(&mut e, &[]);
        assert_eq!(elements(&take_bounds(&e, &mut 0).unwrap()), 0);
        // a cut item gives no bounds instead of reading past its end
        assert_eq!(take_bounds(&b[4..20], &mut 0), None);
    }

    #[test]
    fn chain_names() {
        let x = if cfg!(windows) { ".exe" } else { "" };
        assert_eq!(chain_command("next.bas").1, format!("next{x}"));
        assert_eq!(chain_command("NEXT.EXE").1, format!("NEXT{x}"));
        let dir = if cfg!(windows) { ".\\" } else { "./" };
        // one word for the shell: double quotes for cmd, single quotes for sh
        let q = if cfg!(windows) { '"' } else { '\'' };
        assert_eq!(chain_command("menu a b"), (format!("{q}{dir}menu{x}{q} a b"), format!("menu{x}")));
        if !cfg!(windows) {
            // sh expands nothing of the name: not $HOME, and not a quote in it
            assert_eq!(quoted_program("my$app"), "'./my$app'");
            assert_eq!(quoted_program("it's"), "'./it'\\''s'");
        }
        // a "." in a folder name is not the extension (the separator becomes the system's)
        let s = if cfg!(windows) { "\\" } else { "/" };
        assert_eq!(chain_command("../next.bas").1, format!("..{s}next{x}"));
        assert_eq!(chain_command("v1.2/next.bas").1, format!("v1.2{s}next{x}"));
        assert_eq!(chain_command("C:\\john.smith\\next.bas").1, format!("C:{s}john.smith{s}next{x}"));
        assert_eq!(chain_command("next.v2.bas").1, format!("next.v2{x}"));
        // the extension ends the name: ".basic" is part of it
        assert_eq!(chain_command("next.basic.bas").1, format!("next.basic{x}"));
        assert_eq!(chain_command("next.exe2.exe a").1, format!("next.exe2{x}"));
    }

    /// A `\` (or `/`) in a RUN or CHAIN name is the system's separator, as for OPEN.
    #[test]
    fn program_names_use_the_system_separator() {
        use super::run_file_command;
        let (sep, x) = if cfg!(windows) { ("\\", ".exe") } else { ("/", "") };
        assert_eq!(chain_command("sub\\next.bas").1, format!("sub{sep}next{x}"));
        assert_eq!(chain_command("sub/next").1, format!("sub{sep}next{x}"));
        assert_eq!(run_file_command("sub\\next a\\b").1, format!("sub{sep}next"));
        // the arguments stay as written
        assert!(run_file_command("sub\\next a\\b").0.ends_with(" a\\b"));
    }

    #[test]
    fn a_program_path_with_spaces_is_one_name() {
        use super::split_program;
        let d = std::env::temp_dir().join(format!("qb_test_{}_run My Games", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join(if cfg!(windows) { "next.exe" } else { "next" });
        std::fs::write(&exe, b"").unwrap();
        let p = exe.display().to_string();
        assert_eq!(split_program(&p), (p.as_str(), ""));
        let with_args = format!("{p} -x \"a b\"");
        assert_eq!(split_program(&with_args), (p.as_str(), "-x \"a b\""));
        let quoted = format!("\"{p}\" -x");
        assert_eq!(split_program(&quoted), (p.as_str(), "-x"));
        // a name that does not exist: its first word, as before
        assert_eq!(split_program("menu a b"), ("menu", "a b"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
