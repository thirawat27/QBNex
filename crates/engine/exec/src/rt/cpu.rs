//! CALL ABSOLUTE: an interpreter of the 16-bit x86 (8086 integer set, plus the
//! 186/386 forms routines of the QBasic era use: operand and address size
//! prefixes, PUSHA/POPA, ENTER/LEAVE, IMUL with an immediate, MOVZX/MOVSX,
//! Jcc near, FS/GS) over the program's conventional memory.
//!
//! [`Machine::run`] runs until the routine returns to BASIC (a far return
//! with no far call of its own open), and stops at every `INT n`, `IN` and
//! `OUT` so the caller can answer it with the whole runtime at hand (the
//! memory is not borrowed then), and every [`YIELD_STEPS`] instructions so a
//! closed window still ends a program caught in a loop. An opcode it does not
//! know, HLT, or more than [`BUDGET`] instructions is an "X86 Error" (86).

pub(crate) const ES: usize = 0;
pub(crate) const CS: usize = 1;
pub(crate) const SS: usize = 2;
pub(crate) const DS: usize = 3;
pub(crate) const FS: usize = 4;
pub(crate) const GS: usize = 5;

/// Register numbers (`Machine::r`): the x86 encoding order.
pub(crate) const AX: usize = 0;
pub(crate) const CX: usize = 1;
pub(crate) const DX: usize = 2;
pub(crate) const BX: usize = 3;
pub(crate) const SP: usize = 4;
pub(crate) const BP: usize = 5;
pub(crate) const SI: usize = 6;
pub(crate) const DI: usize = 7;

pub(crate) const CF: u16 = 0x0001;
pub(crate) const PF: u16 = 0x0004;
pub(crate) const AF: u16 = 0x0010;
pub(crate) const ZF: u16 = 0x0040;
pub(crate) const SF: u16 = 0x0080;
pub(crate) const IF: u16 = 0x0200;
pub(crate) const DF: u16 = 0x0400;
pub(crate) const OF: u16 = 0x0800;

/// Instructions one CALL ABSOLUTE may run (a routine that never returns stops
/// with error 86 instead of hanging the program).
pub(crate) const BUDGET: u64 = 500_000_000;
/// Instructions between two [`Exit::Yield`]s.
pub(crate) const YIELD_STEPS: u64 = 1 << 20;

/// Why [`Machine::run`] stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exit {
    /// the routine returned to BASIC
    Return,
    /// `INT n` (`n` = 3 for INT3, 4 for INTO): answer it and run again
    Int(u8),
    /// `IN` of `size` bits from `port`: put the value into AL/AX and run again
    In { port: u16, size: u32 },
    /// `OUT` of `value` (`size` bits) to `port`
    Out { port: u16, value: u32, size: u32 },
    /// a pause to look at the window; run again
    Yield,
}

/// The processor state of one CALL ABSOLUTE (or CALL INTERRUPT).
pub(crate) struct Machine {
    /// eax ecx edx ebx esp ebp esi edi
    pub r: [u32; 8],
    /// es cs ss ds fs gs
    pub s: [u16; 6],
    pub flags: u16,
    /// offset of the next instruction in CS
    pub ip: u16,
    /// far calls of the routine not returned from yet
    far_depth: u32,
    steps: u64,
}

#[derive(Clone, Copy)]
enum Loc {
    Reg(usize),
    Mem(usize),
}

/// What prefixes say about one instruction.
#[derive(Clone, Copy)]
struct Pre {
    /// segment base for operands, and for those based on BP/SP
    seg: usize,
    seg_bp: usize,
    /// segment base of string sources (DS unless overridden)
    seg_src: usize,
    a32: bool,
    o32: bool,
    rep: u8,
}

struct Cpu<'a, 'b> {
    c: &'a mut Machine,
    m: &'b mut [u8],
    p: Pre,
    /// offset (in its segment) of the last memory operand: LEA
    last_off: u32,
}

impl Machine {
    /// The state CALL ABSOLUTE starts in: code at `defseg` (bytes) + `offset`,
    /// DS = `ds`, the stack at FFFF:0 holding `args` (pushed in order) and the
    /// far return to BASIC.
    pub(crate) fn absolute(m: &mut [u8], defseg: usize, ds: u16, offset: u16, args: &[u16]) -> Machine {
        let mut c = Machine { r: [0; 8], s: [0; 6], flags: 0x0002 | IF, ip: offset, far_depth: 0, steps: 0 };
        c.s[CS] = (defseg >> 4) as u16;
        c.s[SS] = 0xFFFF;
        c.s[DS] = ds;
        c.s[ES] = ds;
        {
            let mut cpu = Cpu { c: &mut c, m, p: Pre::plain(0, 0), last_off: 0 };
            for &a in args {
                cpu.push(u32::from(a), 16);
            }
            cpu.push(0xFFFF_FFFF, 32); // far return to BASIC
        }
        // (the code segment's base may lie past 64 KB of the segment: keep the exact byte)
        let base = usize::from(c.s[CS]) * 16;
        c.ip = offset.wrapping_add((defseg - base) as u16);
        c
    }

    fn base(&self, s: usize) -> usize {
        usize::from(self.s[s]) * 16
    }

    /// Runs until the routine returns or needs the caller (see [`Exit`]).
    pub(crate) fn run(&mut self, m: &mut [u8]) -> Result<Exit, i32> {
        let mut cpu = Cpu { c: self, m, p: Pre::plain(0, 0), last_off: 0 };
        let mut since = 0u64;
        loop {
            // QB64's rule: a 0 byte where an instruction starts ends the routine
            // (memory past the code is zero)
            if cpu.rd(cpu.ip_at()) == 0 {
                return Ok(Exit::Return);
            }
            cpu.c.steps += 1;
            if cpu.c.steps > BUDGET {
                return Err(86);
            }
            if let Some(x) = cpu.step()? {
                return Ok(x);
            }
            since += 1;
            if since >= YIELD_STEPS {
                return Ok(Exit::Yield);
            }
        }
    }
}

impl Pre {
    fn plain(ds: usize, ss: usize) -> Pre {
        Pre { seg: ds, seg_bp: ss, seg_src: ds, a32: false, o32: false, rep: 0 }
    }
}

fn mask(size: u32) -> u32 {
    if size == 32 { u32::MAX } else { (1u32 << size) - 1 }
}

fn sign(size: u32) -> u32 {
    1u32 << (size - 1)
}

/// Sign extension of the low `size` bits of `v` to 64 bits.
fn sx(v: u32, size: u32) -> i64 {
    match size {
        8 => i64::from(v as u8 as i8),
        16 => i64::from(v as u16 as i16),
        _ => i64::from(v as i32),
    }
}

impl Cpu<'_, '_> {
    /// Byte at linear address `a`; outside the memory image it reads as 0
    /// (which also ends the routine) instead of panicking.
    fn rd(&self, a: usize) -> u8 {
        self.m.get(a).copied().unwrap_or(0)
    }
    /// Stores a byte; writes outside the memory image are dropped.
    fn wr(&mut self, a: usize, v: u8) {
        if let Some(x) = self.m.get_mut(a) {
            *x = v;
        }
    }
    fn rd_n<const N: usize>(&self, a: usize) -> [u8; N] {
        core::array::from_fn(|k| self.rd(a + k))
    }
    fn wr_n(&mut self, a: usize, bytes: &[u8]) {
        for (k, &v) in bytes.iter().enumerate() {
            self.wr(a + k, v);
        }
    }
    fn ip_at(&self) -> usize {
        self.c.base(CS) + usize::from(self.c.ip)
    }
    fn b(&mut self) -> u8 {
        let v = self.rd(self.ip_at());
        self.c.ip = self.c.ip.wrapping_add(1);
        v
    }
    fn w(&mut self) -> u16 {
        u16::from_le_bytes([self.b(), self.b()])
    }
    fn d(&mut self) -> u32 {
        u32::from_le_bytes([self.b(), self.b(), self.b(), self.b()])
    }
    /// Immediate of `size` bits.
    fn imm(&mut self, size: u32) -> u32 {
        match size {
            8 => u32::from(self.b()),
            16 => u32::from(self.w()),
            _ => self.d(),
        }
    }
    fn r16(&self, i: usize) -> u16 {
        self.c.r[i] as u16
    }
    fn flag(&self, f: u16) -> bool {
        self.c.flags & f != 0
    }
    fn set_flag(&mut self, f: u16, on: bool) {
        if on {
            self.c.flags |= f;
        } else {
            self.c.flags &= !f;
        }
    }
    /// ZF, SF and PF of result `r` (`size` bits).
    fn szp(&mut self, r: u32, size: u32) {
        let r = r & mask(size);
        self.set_flag(ZF, r == 0);
        self.set_flag(SF, r & sign(size) != 0);
        self.set_flag(PF, (r as u8).count_ones().is_multiple_of(2));
    }

    /// (base + scaled index, the base is ESP or EBP: the operand is in the stack segment)
    fn sib(&mut self, mod0: bool) -> (u32, bool) {
        let i = u32::from(self.b());
        // index field 4 = no index (not ESP)
        let idx = if i >> 3 & 7 == 4 { 0 } else { self.c.r[(i >> 3 & 7) as usize] << (i >> 6) };
        if mod0 && i & 7 == 5 {
            return (self.d().wrapping_add(idx), false);
        }
        (self.c.r[(i & 7) as usize].wrapping_add(idx), matches!(i & 7, 4 | 5))
    }
    /// ModR/M operand (8/16/32-bit register or memory; 16-bit offsets inside the
    /// segment). The `reg` field is read separately, from the byte before.
    fn ea(&mut self) -> Loc {
        let i = usize::from(self.b());
        let (m, rm) = (i >> 6, i & 7);
        if m == 3 {
            return Loc::Reg(rm);
        }
        let (seg, sbp) = (self.p.seg, self.p.seg_bp);
        let (bx, si, di, bp) = (self.r16(BX), self.r16(SI), self.r16(DI), self.r16(BP));
        let off: (usize, u32) = if self.p.a32 {
            // the SIB byte comes before the displacement
            let (sib, stack) = if rm == 4 { self.sib(m == 0) } else { (0, false) };
            let disp: u32 = match m {
                0 => 0,
                1 => self.b() as i8 as i32 as u32,
                _ => self.d(),
            };
            match rm {
                4 => (if stack { sbp } else { seg }, sib.wrapping_add(disp)),
                5 if m == 0 => (seg, self.d()),
                5 => (sbp, self.c.r[BP].wrapping_add(disp)),
                k => (seg, self.c.r[k].wrapping_add(disp)),
            }
        } else {
            let disp: u16 = match m {
                0 => 0,
                1 => self.b() as i8 as i16 as u16,
                _ => self.w(),
            };
            let (seg, off) = match rm {
                0 => (seg, bx.wrapping_add(si).wrapping_add(disp)),
                1 => (seg, bx.wrapping_add(di).wrapping_add(disp)),
                2 => (sbp, bp.wrapping_add(si).wrapping_add(disp)),
                3 => (sbp, bp.wrapping_add(di).wrapping_add(disp)),
                4 => (seg, si.wrapping_add(disp)),
                5 => (seg, di.wrapping_add(disp)),
                6 if m == 0 => (seg, self.w()),
                6 => (sbp, bp.wrapping_add(disp)),
                _ => (seg, bx.wrapping_add(disp)),
            };
            (seg, u32::from(off))
        };
        self.last_off = off.1;
        Loc::Mem(off.0 + usize::from(off.1 as u16))
    }
    fn get(&self, l: Loc, size: u32) -> u32 {
        match l {
            Loc::Reg(k) => match size {
                8 => {
                    if k < 4 { self.c.r[k] & 255 } else { self.c.r[k - 4] >> 8 & 255 }
                }
                16 => self.c.r[k] & 0xFFFF,
                _ => self.c.r[k],
            },
            Loc::Mem(a) => match size {
                8 => u32::from(self.rd(a)),
                16 => u32::from(u16::from_le_bytes(self.rd_n(a))),
                _ => u32::from_le_bytes(self.rd_n(a)),
            },
        }
    }
    fn set(&mut self, l: Loc, size: u32, v: u32) {
        match l {
            Loc::Reg(k) => match size {
                8 => {
                    if k < 4 {
                        self.c.r[k] = self.c.r[k] & !255 | (v & 255);
                    } else {
                        self.c.r[k - 4] = self.c.r[k - 4] & !0xFF00 | (v & 255) << 8;
                    }
                }
                16 => self.c.r[k] = self.c.r[k] & !0xFFFF | (v & 0xFFFF),
                _ => self.c.r[k] = v,
            },
            Loc::Mem(a) => match size {
                8 => self.wr(a, v as u8),
                16 => self.wr_n(a, &(v as u16).to_le_bytes()),
                _ => self.wr_n(a, &v.to_le_bytes()),
            },
        }
    }
    fn sp(&self) -> u16 {
        self.r16(SP)
    }
    fn set_sp(&mut self, v: u16) {
        self.c.r[SP] = self.c.r[SP] & !0xFFFF | u32::from(v);
    }
    fn push(&mut self, v: u32, size: u32) {
        let sp = self.sp().wrapping_sub((size / 8) as u16);
        self.set_sp(sp);
        let a = self.c.base(SS) + usize::from(sp);
        self.set(Loc::Mem(a), size, v);
    }
    fn pop(&mut self, size: u32) -> u32 {
        let a = self.c.base(SS) + usize::from(self.sp());
        let v = self.get(Loc::Mem(a), size);
        self.set_sp(self.sp().wrapping_add((size / 8) as u16));
        v
    }
    /// Index register `k` (SI or DI) as the string instructions use it.
    fn idx(&self, k: usize) -> u32 {
        if self.p.a32 { self.c.r[k] } else { self.c.r[k] & 0xFFFF }
    }
    fn step_idx(&mut self, k: usize, bytes: u32) {
        let d = if self.flag(DF) { bytes.wrapping_neg() } else { bytes };
        if self.p.a32 {
            self.c.r[k] = self.c.r[k].wrapping_add(d);
        } else {
            self.c.r[k] = self.c.r[k] & !0xFFFF | (self.c.r[k].wrapping_add(d) & 0xFFFF);
        }
    }
    fn count(&self) -> u32 {
        if self.p.a32 { self.c.r[CX] } else { self.c.r[CX] & 0xFFFF }
    }
    fn set_count(&mut self, v: u32) {
        if self.p.a32 {
            self.c.r[CX] = v;
        } else {
            self.c.r[CX] = self.c.r[CX] & !0xFFFF | (v & 0xFFFF);
        }
    }
    fn jump_rel(&mut self, rel: i32) {
        self.c.ip = (i32::from(self.c.ip).wrapping_add(rel)) as u16;
    }

    /// `a op b` of the ALU group (ADD OR ADC SBB AND SUB XOR CMP), flags set.
    fn alu(&mut self, op: u8, a: u32, b: u32, size: u32) -> u32 {
        let (mk, sg) = (mask(size), sign(size));
        let (a, b) = (a & mk, b & mk);
        let carry = u32::from(self.flag(CF));
        let r = match op & 7 {
            0 | 2 => {
                let c = if op & 7 == 2 { carry } else { 0 };
                let r64 = u64::from(a) + u64::from(b) + u64::from(c);
                let r = r64 as u32 & mk;
                self.set_flag(CF, r64 > u64::from(mk));
                self.set_flag(OF, (a ^ r) & (b ^ r) & sg != 0);
                self.set_flag(AF, (a ^ b ^ r) & 0x10 != 0);
                r
            }
            3 | 5 | 7 => {
                let c = if op & 7 == 3 { carry } else { 0 };
                let r = a.wrapping_sub(b).wrapping_sub(c) & mk;
                self.set_flag(CF, u64::from(b) + u64::from(c) > u64::from(a));
                self.set_flag(OF, (a ^ b) & (a ^ r) & sg != 0);
                self.set_flag(AF, (a ^ b ^ r) & 0x10 != 0);
                r
            }
            k => {
                let r = match k {
                    1 => a | b,
                    4 => a & b,
                    _ => a ^ b,
                };
                self.set_flag(CF, false);
                self.set_flag(OF, false);
                self.set_flag(AF, false);
                r
            }
        };
        self.szp(r, size);
        r
    }

    fn inc_dec(&mut self, v: u32, size: u32, dec: bool) -> u32 {
        let cf = self.flag(CF);
        let r = self.alu(if dec { 5 } else { 0 }, v, 1, size);
        self.set_flag(CF, cf);
        r
    }

    /// Shift or rotate group (ROL ROR RCL RCR SHL SHR SAL SAR) of `v` by `n`.
    fn shift(&mut self, op: u8, v: u32, n: u32, size: u32) -> u32 {
        let n = n & 31;
        if n == 0 {
            return v;
        }
        let (mk, sg) = (mask(size), sign(size));
        let v = v & mk;
        let r = match op & 7 {
            0 => {
                let k = n % size;
                let r = if k == 0 { v } else { (v << k | v >> (size - k)) & mk };
                self.set_flag(CF, r & 1 != 0);
                self.set_flag(OF, ((r & sg != 0) as u32 ^ (r & 1)) != 0);
                return r;
            }
            1 => {
                let k = n % size;
                let r = if k == 0 { v } else { (v >> k | v << (size - k)) & mk };
                self.set_flag(CF, r & sg != 0);
                self.set_flag(OF, ((r ^ (r << 1)) & sg) != 0);
                return r;
            }
            2 | 3 => {
                // through the carry: size + 1 bits
                let mut r = u64::from(v);
                let mut c = u64::from(self.flag(CF));
                for _ in 0..n % (size + 1) {
                    if op & 7 == 2 {
                        let out = r >> (size - 1) & 1;
                        r = (r << 1 | c) & u64::from(mk);
                        c = out;
                    } else {
                        let out = r & 1;
                        r = r >> 1 | c << (size - 1);
                        c = out;
                    }
                }
                let r = r as u32;
                self.set_flag(CF, c != 0);
                // the sign changed: by RCL the old sign is in CF, by RCR below the new one
                let old = if op & 7 == 2 { c != 0 } else { r << 1 & sg != 0 };
                self.set_flag(OF, (r & sg != 0) != old);
                return r;
            }
            4 | 6 => {
                let r = if n >= 32 { 0 } else { (u64::from(v) << n) as u32 & mk };
                self.set_flag(CF, n <= size && (u64::from(v) >> (size - n)) & 1 != 0);
                self.set_flag(OF, ((r & sg != 0) ^ self.flag(CF)) && n == 1);
                r
            }
            5 => {
                let r = if n >= 32 { 0 } else { v >> n };
                self.set_flag(CF, (v >> (n - 1)) & 1 != 0);
                self.set_flag(OF, n == 1 && v & sg != 0);
                r
            }
            _ => {
                let s = sx(v, size);
                let r = (s >> n.min(63)) as u32 & mk;
                self.set_flag(CF, (s >> (n - 1).min(63)) & 1 != 0);
                self.set_flag(OF, false);
                r
            }
        };
        self.szp(r, size);
        r
    }

    /// Condition `cc` of Jcc/SETcc.
    fn cond(&self, cc: u8) -> bool {
        let (c, z, s, o, p) = (self.flag(CF), self.flag(ZF), self.flag(SF), self.flag(OF), self.flag(PF));
        let t = match cc >> 1 {
            0 => o,
            1 => c,
            2 => z,
            3 => c || z,
            4 => s,
            5 => p,
            6 => s != o,
            _ => z || s != o,
        };
        t ^ (cc & 1 != 0)
    }

    /// Far return: to BASIC when no far call of the routine is open.
    fn far_ret(&mut self, size: u32, extra: u16, iret: bool) -> Option<Exit> {
        if self.c.far_depth == 0 {
            return Some(Exit::Return);
        }
        self.c.far_depth -= 1;
        self.c.ip = self.pop(size) as u16;
        self.c.s[CS] = self.pop(size) as u16;
        if iret {
            self.c.flags = self.pop(size) as u16 | 2;
        }
        self.set_sp(self.sp().wrapping_add(extra));
        None
    }

    /// Group 3 (F6/F7): TEST NOT NEG MUL IMUL DIV IDIV.
    fn group3(&mut self, size: u32, r: usize) -> Result<(), i32> {
        let l = self.ea();
        let v = self.get(l, size);
        let mk = mask(size);
        match r {
            0 | 1 => {
                let k = self.imm(size);
                self.alu(4, v, k, size);
            }
            2 => self.set(l, size, !v & mk),
            3 => {
                let r = self.alu(5, 0, v, size);
                self.set_flag(CF, v & mk != 0);
                self.set(l, size, r);
            }
            4 | 5 => {
                // AX = AL * v, DX:AX = AX * v, EDX:EAX = EAX * v
                let a = self.get(Loc::Reg(AX), size);
                let (p, high_used) = if r == 4 {
                    let p = u64::from(a) * u64::from(v & mk);
                    (p, p >> size != 0)
                } else {
                    let p = sx(a, size) * sx(v, size);
                    (p as u64, sx(p as u32 & mk, size) != p)
                };
                if size == 8 {
                    self.set(Loc::Reg(AX), 16, p as u32);
                } else {
                    self.set(Loc::Reg(AX), size, p as u32);
                    self.set(Loc::Reg(DX), size, (p >> size) as u32);
                }
                self.set_flag(CF, high_used);
                self.set_flag(OF, high_used);
            }
            _ => {
                // DIV / IDIV: AX / v -> AL, AH; DX:AX / v -> AX, DX
                let num: u64 = if size == 8 {
                    u64::from(self.get(Loc::Reg(AX), 16))
                } else {
                    u64::from(self.get(Loc::Reg(AX), size)) | u64::from(self.get(Loc::Reg(DX), size)) << size
                };
                let v = v & mk;
                if v == 0 {
                    return Err(qb_runtime::error::code::DIVISION_BY_ZERO);
                }
                let (q, rem) = if r == 6 {
                    let q = num / u64::from(v);
                    if q > u64::from(mk) {
                        return Err(qb_runtime::error::code::DIVISION_BY_ZERO);
                    }
                    (q as u32, (num % u64::from(v)) as u32)
                } else {
                    let n = match size {
                        8 => i64::from(num as u16 as i16),
                        16 => i64::from(num as u32 as i32),
                        _ => num as i64,
                    };
                    let d = sx(v, size);
                    let q = n.wrapping_div(d);
                    if sx(q as u32 & mk, size) != q {
                        return Err(qb_runtime::error::code::DIVISION_BY_ZERO);
                    }
                    (q as u32, n.wrapping_rem(d) as u32)
                };
                if size == 8 {
                    self.set(Loc::Reg(AX), 16, (q & 255) | (rem & 255) << 8);
                } else {
                    self.set(Loc::Reg(AX), size, q);
                    self.set(Loc::Reg(DX), size, rem);
                }
            }
        }
        Ok(())
    }

    /// One string instruction (`op` = A4..AF), repeated as its prefix says (a
    /// repetition past [`BUDGET`] stops; the caller reports it).
    fn string(&mut self, op: u8, size: u32) {
        let bytes = size / 8;
        let es = self.c.base(ES);
        let compare = matches!(op, 0xA6 | 0xA7 | 0xAE | 0xAF);
        loop {
            if self.p.rep != 0 && self.count() == 0 {
                break;
            }
            let src = self.p.seg_src + self.idx(SI) as usize;
            let dst = es + self.idx(DI) as usize;
            match op {
                0xA4 | 0xA5 => {
                    let v = self.get(Loc::Mem(src), size);
                    self.set(Loc::Mem(dst), size, v);
                    self.step_idx(SI, bytes);
                    self.step_idx(DI, bytes);
                }
                0xA6 | 0xA7 => {
                    let (a, b) = (self.get(Loc::Mem(src), size), self.get(Loc::Mem(dst), size));
                    self.alu(7, a, b, size);
                    self.step_idx(SI, bytes);
                    self.step_idx(DI, bytes);
                }
                0xAA | 0xAB => {
                    let v = self.get(Loc::Reg(AX), size);
                    self.set(Loc::Mem(dst), size, v);
                    self.step_idx(DI, bytes);
                }
                0xAC | 0xAD => {
                    let v = self.get(Loc::Mem(src), size);
                    self.set(Loc::Reg(AX), size, v);
                    self.step_idx(SI, bytes);
                }
                _ => {
                    let (a, b) = (self.get(Loc::Reg(AX), size), self.get(Loc::Mem(dst), size));
                    self.alu(7, a, b, size);
                    self.step_idx(DI, bytes);
                }
            }
            if self.p.rep == 0 {
                break;
            }
            self.set_count(self.count().wrapping_sub(1));
            // REPE (F3) stops on a difference, REPNE (F2) on equality
            if compare && (self.flag(ZF) != (self.p.rep == 0xF3)) {
                break;
            }
            self.c.steps += 1;
            if self.c.steps > BUDGET {
                return;
            }
        }
    }

    /// One instruction; `Some` = stop for the caller.
    #[allow(clippy::too_many_lines)]
    fn step(&mut self) -> Result<Option<Exit>, i32> {
        self.p = Pre::plain(self.c.base(DS), self.c.base(SS));
        // Prefixes in any order (assemblers put the segment override first:
        // `26 66 8B 07`). Every pass takes a byte, and bytes outside memory read 0.
        let mut i = self.b();
        loop {
            let over = |c: &Self, s: usize| c.c.base(s);
            match i {
                0x66 => self.p.o32 = true,
                0x67 => self.p.a32 = true,
                0xF0 => {}
                0xF2 | 0xF3 => self.p.rep = i,
                0x26 | 0x2E | 0x36 | 0x3E | 0x64 | 0x65 => {
                    let s = match i {
                        0x26 => ES,
                        0x2E => CS,
                        0x36 => SS,
                        0x3E => DS,
                        0x64 => FS,
                        _ => GS,
                    };
                    let b = over(self, s);
                    (self.p.seg, self.p.seg_bp, self.p.seg_src) = (b, b, b);
                }
                _ => break,
            }
            i = self.b();
        }
        let wsz = if self.p.o32 { 32 } else { 16 };
        let r = usize::from(self.rd(self.ip_at()) >> 3 & 7);
        match i {
            // ALU group: op Eb,Gb / Ev,Gv / Gb,Eb / Gv,Ev / AL,Ib / eAX,Iv
            0x00..=0x3F if i & 7 < 6 => {
                let op = i >> 3;
                let size = if i & 1 == 0 && i & 7 != 5 { 8 } else { wsz };
                let (dst, src) = match i & 7 {
                    0 | 1 => {
                        let l = self.ea();
                        (l, Loc::Reg(r))
                    }
                    2 | 3 => {
                        let l = self.ea();
                        (Loc::Reg(r), l)
                    }
                    _ => {
                        let k = self.imm(size);
                        let a = self.get(Loc::Reg(AX), size);
                        let v = self.alu(op, a, k, size);
                        if op != 7 {
                            self.set(Loc::Reg(AX), size, v);
                        }
                        return Ok(None);
                    }
                };
                let (a, b) = (self.get(dst, size), self.get(src, size));
                let v = self.alu(op, a, b, size);
                if op != 7 {
                    self.set(dst, size, v);
                }
            }
            0x06 | 0x0E | 0x16 | 0x1E => self.push(u32::from(self.c.s[usize::from(i >> 3)]), 16),
            0x07 | 0x17 | 0x1F => {
                let v = self.pop(16) as u16;
                self.c.s[usize::from(i >> 3)] = v;
            }
            0x27 | 0x2F => {
                // DAA / DAS
                let (al, cf) = (self.c.r[AX] & 255, self.flag(CF));
                let mut v = al;
                let sub = i == 0x2F;
                if al & 15 > 9 || self.flag(AF) {
                    v = if sub { v.wrapping_sub(6) } else { v + 6 };
                    self.set_flag(AF, true);
                } else {
                    self.set_flag(AF, false);
                }
                if al > 0x99 || cf {
                    v = if sub { v.wrapping_sub(0x60) } else { v + 0x60 };
                    self.set_flag(CF, true);
                } else {
                    self.set_flag(CF, false);
                }
                self.set(Loc::Reg(AX), 8, v);
                self.szp(v, 8);
            }
            0x37 | 0x3F => {
                // AAA / AAS
                let ax = self.c.r[AX] & 0xFFFF;
                if ax & 15 > 9 || self.flag(AF) {
                    let ax = if i == 0x37 { ax.wrapping_add(0x106) } else { ax.wrapping_sub(6).wrapping_sub(0x100) };
                    self.set(Loc::Reg(AX), 16, ax & 0xFF0F);
                    self.set_flag(AF, true);
                    self.set_flag(CF, true);
                } else {
                    self.set(Loc::Reg(AX), 16, ax & 0xFF0F);
                    self.set_flag(AF, false);
                    self.set_flag(CF, false);
                }
            }
            0x40..=0x4F => {
                let k = usize::from(i & 7);
                let v = self.get(Loc::Reg(k), wsz);
                let v = self.inc_dec(v, wsz, i >= 0x48);
                self.set(Loc::Reg(k), wsz, v);
            }
            0x50..=0x57 => {
                let v = self.get(Loc::Reg(usize::from(i & 7)), wsz);
                self.push(v, wsz);
            }
            0x58..=0x5F => {
                let v = self.pop(wsz);
                self.set(Loc::Reg(usize::from(i & 7)), wsz, v);
            }
            0x60 => {
                let sp = self.get(Loc::Reg(SP), wsz);
                for k in 0..8 {
                    let v = if k == SP { sp } else { self.get(Loc::Reg(k), wsz) };
                    self.push(v, wsz);
                }
            }
            0x61 => {
                for k in (0..8).rev() {
                    let v = self.pop(wsz);
                    if k != SP {
                        self.set(Loc::Reg(k), wsz, v);
                    }
                }
            }
            0x68 => {
                let v = self.imm(wsz);
                self.push(v, wsz);
            }
            0x6A => {
                let v = self.b() as i8 as i32 as u32;
                self.push(v, wsz);
            }
            0x69 | 0x6B => {
                let l = self.ea();
                let a = self.get(l, wsz);
                let k = if i == 0x69 { self.imm(wsz) } else { self.b() as i8 as i32 as u32 };
                let p = sx(a, wsz) * sx(k, wsz);
                let res = p as u32 & mask(wsz);
                let lost = sx(res, wsz) != p;
                self.set_flag(CF, lost);
                self.set_flag(OF, lost);
                self.set(Loc::Reg(r), wsz, res);
            }
            0x70..=0x7F => {
                let rel = i32::from(self.b() as i8);
                if self.cond(i & 15) {
                    self.jump_rel(rel);
                }
            }
            0x80..=0x83 => {
                let size = if i & 1 == 0 { 8 } else { wsz };
                let l = self.ea();
                let k = if i == 0x83 { self.b() as i8 as i32 as u32 } else { self.imm(size) };
                let a = self.get(l, size);
                let v = self.alu(r as u8, a, k, size);
                if r != 7 {
                    self.set(l, size, v);
                }
            }
            0x84 | 0x85 => {
                let size = if i == 0x84 { 8 } else { wsz };
                let l = self.ea();
                let (a, b) = (self.get(l, size), self.get(Loc::Reg(r), size));
                self.alu(4, a, b, size);
            }
            0x86 | 0x87 => {
                let size = if i == 0x86 { 8 } else { wsz };
                let l = self.ea();
                let (a, b) = (self.get(l, size), self.get(Loc::Reg(r), size));
                self.set(l, size, b);
                self.set(Loc::Reg(r), size, a);
            }
            0x88..=0x8B => {
                let size = if i & 1 == 0 { 8 } else { wsz };
                let l = self.ea();
                if i < 0x8A {
                    let v = self.get(Loc::Reg(r), size);
                    self.set(l, size, v);
                } else {
                    let v = self.get(l, size);
                    self.set(Loc::Reg(r), size, v);
                }
            }
            0x8C => {
                let l = self.ea();
                let v = u32::from(self.c.s[r % 6]);
                self.set(l, 16, v);
            }
            0x8D => {
                let _ = self.ea();
                let off = self.last_off;
                self.set(Loc::Reg(r), wsz, off);
            }
            0x8E => {
                let l = self.ea();
                if r != CS && r < 6 {
                    self.c.s[r] = self.get(l, 16) as u16;
                }
            }
            0x8F => {
                let v = self.pop(wsz);
                let l = self.ea();
                self.set(l, wsz, v);
            }
            0x90 => {}
            0x91..=0x97 => {
                let k = usize::from(i & 7);
                let (a, b) = (self.get(Loc::Reg(AX), wsz), self.get(Loc::Reg(k), wsz));
                self.set(Loc::Reg(AX), wsz, b);
                self.set(Loc::Reg(k), wsz, a);
            }
            0x98 => {
                if self.p.o32 {
                    self.c.r[AX] = sx(self.c.r[AX], 16) as u32;
                } else {
                    self.set(Loc::Reg(AX), 16, sx(self.c.r[AX], 8) as u32);
                }
            }
            0x99 => {
                let neg = self.get(Loc::Reg(AX), wsz) & sign(wsz) != 0;
                self.set(Loc::Reg(DX), wsz, if neg { u32::MAX } else { 0 });
            }
            0x9A => {
                let (off, seg) = (self.w(), self.w());
                self.push(u32::from(self.c.s[CS]), 16);
                self.push(u32::from(self.c.ip), 16);
                self.c.far_depth += 1;
                (self.c.s[CS], self.c.ip) = (seg, off);
            }
            0x9B => {}
            0x9C => self.push(u32::from(self.c.flags), wsz),
            0x9D => self.c.flags = self.pop(wsz) as u16 | 2,
            0x9E => self.c.flags = self.c.flags & 0xFF00 | (self.c.r[AX] >> 8 & 0xD5) as u16 | 2,
            0x9F => self.set(Loc::Reg(4), 8, u32::from(self.c.flags & 0xFF)),
            0xA0..=0xA3 => {
                let size = if i & 1 == 0 { 8 } else { wsz };
                let off = if self.p.a32 { self.d() as u16 } else { self.w() };
                let a = self.p.seg + usize::from(off);
                if i < 0xA2 {
                    let v = self.get(Loc::Mem(a), size);
                    self.set(Loc::Reg(AX), size, v);
                } else {
                    let v = self.get(Loc::Reg(AX), size);
                    self.set(Loc::Mem(a), size, v);
                }
            }
            0xA4..=0xA7 | 0xAA..=0xAF => {
                let size = if i & 1 == 0 { 8 } else { wsz };
                self.string(i, size);
                if self.c.steps > BUDGET {
                    return Err(86);
                }
            }
            0xA8 | 0xA9 => {
                let size = if i == 0xA8 { 8 } else { wsz };
                let k = self.imm(size);
                let a = self.get(Loc::Reg(AX), size);
                self.alu(4, a, k, size);
            }
            0xB0..=0xB7 => {
                let v = self.b();
                self.set(Loc::Reg(usize::from(i & 7)), 8, u32::from(v));
            }
            0xB8..=0xBF => {
                let v = self.imm(wsz);
                self.set(Loc::Reg(usize::from(i & 7)), wsz, v);
            }
            0xC0 | 0xC1 | 0xD0..=0xD3 => {
                let size = if i & 1 == 0 { 8 } else { wsz };
                let l = self.ea();
                let n = match i {
                    0xC0 | 0xC1 => u32::from(self.b()),
                    0xD0 | 0xD1 => 1,
                    _ => self.c.r[CX] & 255,
                };
                let v = self.get(l, size);
                let v = self.shift(r as u8, v, n, size);
                self.set(l, size, v);
            }
            0xC2 | 0xC3 => {
                let extra = if i == 0xC2 { self.w() } else { 0 };
                self.c.ip = self.pop(wsz) as u16;
                self.set_sp(self.sp().wrapping_add(extra));
            }
            0xC4 | 0xC5 => {
                let l = self.ea();
                let Loc::Mem(a) = l else { return Err(86) };
                let off = self.get(Loc::Mem(a), wsz);
                let seg = self.get(Loc::Mem(a + (wsz / 8) as usize), 16) as u16;
                self.set(Loc::Reg(r), wsz, off);
                self.c.s[if i == 0xC4 { ES } else { DS }] = seg;
            }
            0xC6 | 0xC7 => {
                let size = if i == 0xC6 { 8 } else { wsz };
                let l = self.ea();
                let v = self.imm(size);
                self.set(l, size, v);
            }
            0xC8 => {
                let (n, level) = (self.w(), self.b() & 31);
                let bp = self.get(Loc::Reg(BP), wsz);
                self.push(bp, wsz);
                let frame = self.get(Loc::Reg(SP), wsz);
                for k in 1..u32::from(level) {
                    let a = self.c.base(SS) + usize::from(bp.wrapping_sub(k * wsz / 8) as u16);
                    let v = self.get(Loc::Mem(a), wsz);
                    self.push(v, wsz);
                }
                if level > 0 {
                    self.push(frame, wsz);
                }
                self.set(Loc::Reg(BP), wsz, frame);
                self.set_sp(self.sp().wrapping_sub(n));
            }
            0xC9 => {
                let bp = self.get(Loc::Reg(BP), wsz);
                self.set(Loc::Reg(SP), wsz, bp);
                let v = self.pop(wsz);
                self.set(Loc::Reg(BP), wsz, v);
            }
            0xCA | 0xCB => {
                let extra = if i == 0xCA { self.w() } else { 0 };
                return Ok(self.far_ret(wsz, extra, false));
            }
            0xCC => return Ok(Some(Exit::Int(3))),
            0xCD => return Ok(Some(Exit::Int(self.b()))),
            0xCE => {
                if self.flag(OF) {
                    return Ok(Some(Exit::Int(4)));
                }
            }
            0xCF => return Ok(self.far_ret(wsz, 0, true)),
            0xD4 => {
                // AAM base
                let base = u32::from(self.b());
                if base == 0 {
                    return Err(qb_runtime::error::code::DIVISION_BY_ZERO);
                }
                let al = self.c.r[AX] & 255;
                self.set(Loc::Reg(AX), 16, ((al / base) << 8) | (al % base));
                self.szp(al % base, 8);
            }
            0xD5 => {
                // AAD base
                let base = u32::from(self.b());
                let v = ((self.c.r[AX] >> 8 & 255) * base + (self.c.r[AX] & 255)) & 255;
                self.set(Loc::Reg(AX), 16, v);
                self.szp(v, 8);
            }
            0xD6 => {
                let v = if self.flag(CF) { 255 } else { 0 };
                self.set(Loc::Reg(AX), 8, v);
            }
            0xD7 => {
                let off = (self.c.r[BX] as u16).wrapping_add((self.c.r[AX] & 255) as u16);
                let v = u32::from(self.rd(self.p.seg + usize::from(off)));
                self.set(Loc::Reg(AX), 8, v);
            }
            // x87 escapes: a routine of the era without a coprocessor never used them
            0xE0..=0xE3 => {
                let rel = i32::from(self.b() as i8);
                let go = if i == 0xE3 {
                    self.count() == 0
                } else {
                    let n = self.count().wrapping_sub(1);
                    self.set_count(n);
                    n != 0
                        && match i {
                            0xE0 => !self.flag(ZF),
                            0xE1 => self.flag(ZF),
                            _ => true,
                        }
                };
                if go {
                    self.jump_rel(rel);
                }
            }
            0xE4 | 0xE5 | 0xEC | 0xED => {
                let size = if i & 1 == 0 { 8 } else { wsz };
                let port = if i < 0xE8 { u16::from(self.b()) } else { self.c.r[DX] as u16 };
                return Ok(Some(Exit::In { port, size }));
            }
            0xE6 | 0xE7 | 0xEE | 0xEF => {
                let size = if i & 1 == 0 { 8 } else { wsz };
                let port = if i < 0xE8 { u16::from(self.b()) } else { self.c.r[DX] as u16 };
                let value = self.get(Loc::Reg(AX), size);
                return Ok(Some(Exit::Out { port, value, size }));
            }
            0xE8 => {
                let rel = if self.p.o32 { self.d() as i32 } else { i32::from(self.w() as i16) };
                self.push(u32::from(self.c.ip), wsz);
                self.jump_rel(rel);
            }
            0xE9 => {
                let rel = if self.p.o32 { self.d() as i32 } else { i32::from(self.w() as i16) };
                self.jump_rel(rel);
            }
            0xEA => {
                let (off, seg) = (self.w(), self.w());
                (self.c.s[CS], self.c.ip) = (seg, off);
            }
            0xEB => {
                let rel = i32::from(self.b() as i8);
                self.jump_rel(rel);
            }
            0xF5 => self.c.flags ^= CF,
            0xF6 | 0xF7 => self.group3(if i == 0xF6 { 8 } else { wsz }, r)?,
            0xF8 => self.set_flag(CF, false),
            0xF9 => self.set_flag(CF, true),
            0xFA => self.set_flag(IF, false),
            0xFB => self.set_flag(IF, true),
            0xFC => self.set_flag(DF, false),
            0xFD => self.set_flag(DF, true),
            0xFE => {
                let l = self.ea();
                let v = self.get(l, 8);
                match r {
                    0 | 1 => {
                        let v = self.inc_dec(v, 8, r == 1);
                        self.set(l, 8, v);
                    }
                    _ => return Err(86),
                }
            }
            0xFF => {
                let l = self.ea();
                let v = self.get(l, wsz);
                match r {
                    0 | 1 => {
                        let v = self.inc_dec(v, wsz, r == 1);
                        self.set(l, wsz, v);
                    }
                    2 => {
                        self.push(u32::from(self.c.ip), wsz);
                        self.c.ip = v as u16;
                    }
                    3 | 5 => {
                        let Loc::Mem(a) = l else { return Err(86) };
                        let seg = self.get(Loc::Mem(a + (wsz / 8) as usize), 16) as u16;
                        if r == 3 {
                            self.push(u32::from(self.c.s[CS]), 16);
                            self.push(u32::from(self.c.ip), 16);
                            self.c.far_depth += 1;
                        }
                        (self.c.s[CS], self.c.ip) = (seg, v as u16);
                    }
                    4 => self.c.ip = v as u16,
                    6 => self.push(v, wsz),
                    _ => return Err(86),
                }
            }
            0x0F => {
                let j = self.b();
                match j {
                    0x80..=0x8F => {
                        let rel = if self.p.o32 { self.d() as i32 } else { i32::from(self.w() as i16) };
                        if self.cond(j & 15) {
                            self.jump_rel(rel);
                        }
                    }
                    0x90..=0x9F => {
                        let l = self.ea();
                        let v = u32::from(self.cond(j & 15));
                        self.set(l, 8, v);
                    }
                    0xA0 => self.push(u32::from(self.c.s[FS]), 16),
                    0xA8 => self.push(u32::from(self.c.s[GS]), 16),
                    0xA1 => self.c.s[FS] = self.pop(16) as u16,
                    0xA9 => self.c.s[GS] = self.pop(16) as u16,
                    0xAF => {
                        let r = usize::from(self.rd(self.ip_at()) >> 3 & 7);
                        let l = self.ea();
                        let p = sx(self.get(Loc::Reg(r), wsz), wsz) * sx(self.get(l, wsz), wsz);
                        let res = p as u32 & mask(wsz);
                        let lost = sx(res, wsz) != p;
                        self.set_flag(CF, lost);
                        self.set_flag(OF, lost);
                        self.set(Loc::Reg(r), wsz, res);
                    }
                    0xB6 | 0xB7 | 0xBE | 0xBF => {
                        let r = usize::from(self.rd(self.ip_at()) >> 3 & 7);
                        let from = if j & 1 == 0 { 8 } else { 16 };
                        let l = self.ea();
                        let v = self.get(l, from);
                        let v = if j >= 0xBE { sx(v, from) as u32 } else { v };
                        self.set(Loc::Reg(r), wsz, v);
                    }
                    _ => return Err(86),
                }
            }
            _ => return Err(86),
        }
        Ok(None)
    }
}

/// [`Machine::absolute`] run to its end with interrupts answered by `int`
/// (registers and memory) and no port I/O: for the tests and callers without
/// a runtime.
#[cfg(test)]
pub(crate) fn call_absolute(m: &mut [u8], defseg: usize, ds: u16, offset: u16, args: &[u16], int: &mut dyn FnMut(u8, &mut Machine)) -> Result<(), i32> {
    let mut c = Machine::absolute(m, defseg, ds, offset, args);
    loop {
        match c.run(m)? {
            Exit::Return => return Ok(()),
            Exit::Int(n) => int(n, &mut c),
            Exit::In { size, .. } => {
                let v = mask(size);
                c.r[AX] = c.r[AX] & !v | v;
            }
            Exit::Out { .. } | Exit::Yield => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(code: &[u8], args: &[u16]) -> (Machine, Vec<u8>) {
        let mut m = vec![0u8; 0x110000];
        m[0x2000..0x2000 + code.len()].copy_from_slice(code);
        let mut c = Machine::absolute(&mut m, 0x2000, 0x300, 0, args);
        loop {
            match c.run(&mut m).unwrap() {
                Exit::Return => break,
                Exit::Yield | Exit::Out { .. } | Exit::In { .. } | Exit::Int(_) => {}
            }
        }
        (c, m)
    }

    #[test]
    fn stores_through_a_near_pointer_argument() {
        // push bp / mov bp,sp / mov bx,[bp+6] / mov word [bx],1234 / pop bp / retf 2
        let code = [0x55, 0x89, 0xE5, 0x8B, 0x5E, 6, 0xC7, 7, 0xD2, 4, 0x5D, 0xCA, 2, 0];
        let (_, m) = run(&code, &[0x40]);
        assert_eq!(u16::from_le_bytes([m[0x3040], m[0x3041]]), 1234);
    }

    /// Arithmetic, compare and conditional jumps, LOOP, MUL/DIV and shifts:
    /// sum 1..10 with a loop, then (sum * 3) / 7 and remainder, a shift, and
    /// the result stored through the argument.
    #[test]
    fn loops_arithmetic_and_flags() {
        let code = [
            0x55, // push bp
            0x89, 0xE5, // mov bp,sp
            0x31, 0xC0, // xor ax,ax
            0xB9, 10, 0, // mov cx,10
            0x01, 0xC8, // l: add ax,cx
            0xE2, 0xFC, // loop l
            0xBB, 3, 0, // mov bx,3
            0xF7, 0xE3, // mul bx        ; 165
            0xBB, 7, 0, // mov bx,7
            0x31, 0xD2, // xor dx,dx
            0xF7, 0xF3, // div bx        ; ax 23, dx 4
            0xD1, 0xE0, // shl ax,1      ; 46
            0x3D, 46, 0, // cmp ax,46
            0x75, 0x03, // jne bad
            0x83, 0xC0, 100, // add ax,100 ; 146
            0x8B, 0x5E, 6, // bad: mov bx,[bp+6]
            0x89, 0x07, // mov [bx],ax
            0x89, 0x57, 2, // mov [bx+2],dx
            0x5D, // pop bp
            0xCA, 2, 0, // retf 2
        ];
        let (_, m) = run(&code, &[0x40]);
        assert_eq!(u16::from_le_bytes([m[0x3040], m[0x3041]]), 146);
        assert_eq!(u16::from_le_bytes([m[0x3042], m[0x3043]]), 4);
    }

    /// REP MOVSB copies, REPNE SCASB finds a byte, CALL/RET near work.
    #[test]
    fn string_instructions_and_calls() {
        let code = [
            0x1E, // push ds
            0x07, // pop es
            0xBE, 0x00, 0x01, // mov si,100h
            0xBF, 0x00, 0x02, // mov di,200h
            0xB9, 5, 0, // mov cx,5
            0xFC, // cld
            0xF3, 0xA4, // rep movsb
            0xE8, 0x01, 0x00, // call sub
            0xCB, // retf
            0xBF, 0x00, 0x02, // sub: mov di,200h
            0xB0, b'c', // mov al,'c'
            0xB9, 5, 0, // mov cx,5
            0xF2, 0xAE, // repne scasb
            0x89, 0x0E, 0x00, 0x03, // mov [300h],cx
            0xC3, // ret
        ];
        let mut m = vec![0u8; 0x110000];
        m[0x2000..0x2000 + code.len()].copy_from_slice(&code);
        m[0x3000 + 0x100..0x3000 + 0x105].copy_from_slice(b"abcde");
        let mut c = Machine::absolute(&mut m, 0x2000, 0x300, 0, &[]);
        assert_eq!(c.run(&mut m), Ok(Exit::Return));
        assert_eq!(&m[0x3200..0x3205], b"abcde");
        // 'c' is the third byte: 2 left in CX
        assert_eq!(u16::from_le_bytes([m[0x3300], m[0x3301]]), 2);
    }

    /// INT stops for the caller, which may change the registers; the routine goes on.
    #[test]
    fn interrupts_are_answered_by_the_caller() {
        // mov ah,2ch / int 21h / mov [0],cx / retf
        let code = [0xB4, 0x2C, 0xCD, 0x21, 0x89, 0x0E, 0, 0, 0xCB];
        let mut m = vec![0u8; 0x110000];
        m[0x2000..0x2000 + code.len()].copy_from_slice(&code);
        call_absolute(&mut m, 0x2000, 0x300, 0, &[], &mut |n, c| {
            assert_eq!((n, c.r[AX] >> 8 & 255), (0x21, 0x2C));
            c.r[CX] = 0x0C1E;
        })
        .unwrap();
        assert_eq!(u16::from_le_bytes([m[0x3000], m[0x3001]]), 0x0C1E);
    }

    /// A routine that never returns stops with error 86 after the budget.
    #[test]
    fn an_endless_loop_ends_with_error_86() {
        let mut m = vec![0u8; 0x110000];
        m[0x2000..0x2002].copy_from_slice(&[0xEB, 0xFE]); // jmp $
        let mut c = Machine::absolute(&mut m, 0x2000, 0x300, 0, &[]);
        c.steps = BUDGET - 10;
        let r = loop {
            match c.run(&mut m) {
                Ok(Exit::Yield) => {}
                other => break other,
            }
        };
        assert_eq!(r, Err(86));
    }

    #[test]
    fn signed_division_overflow_is_an_error() {
        // mov ax,8000h / cwd / mov bx,-1 / idiv bx
        let code = [0xB8, 0x00, 0x80, 0x99, 0xBB, 0xFF, 0xFF, 0xF7, 0xFB, 0xCB];
        let mut m = vec![0u8; 0x110000];
        m[0x2000..0x2000 + code.len()].copy_from_slice(&code);
        let mut c = Machine::absolute(&mut m, 0x2000, 0x300, 0, &[]);
        assert_eq!(c.run(&mut m), Err(qb_runtime::error::code::DIVISION_BY_ZERO));
    }

    /// Code that runs off the end of conventional memory (no RETF and
    /// no 0 byte before the end) and accesses near the top must not panic.
    #[test]
    fn running_off_the_end_of_memory_does_not_panic() {
        let mut m = vec![0u8; 0x110000];
        // DEF SEG = &HFFFF, offset &HFFF0: MOV AX, imm16 repeated to the end.
        let start = 0xFFFF0 + 0xFFF0;
        for (k, b) in m[start..].iter_mut().enumerate() {
            *b = if k % 3 == 0 { 0xB8 } else { 0x11 };
        }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call_absolute(&mut m, 0xFFFF0, 0xFFFF, 0xFFF0, &[], &mut |_, _| {})));
        assert!(r.is_ok(), "panicked");
        // A memory image smaller than 1 MB + 64 KB (stack at FFFF:xxxx).
        let mut small = vec![0u8; 0x100];
        small[0] = 0x50; // push ax
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call_absolute(&mut small, 0, 0, 0, &[1, 2], &mut |_, _| {})));
        assert!(r.is_ok(), "panicked on a small image");
        // MOV AX,[FFFF] with DS = FFFF reads the last bytes of the image.
        let mut m = vec![0u8; 0x110000];
        m[..5].copy_from_slice(&[0x66, 0xA1, 0xFF, 0xFF, 0xCB]);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call_absolute(&mut m, 0, 0xFFFF, 0, &[], &mut |_, _| {})));
        assert!(r.is_ok(), "panicked on a 32-bit read at the top");
    }

    /// LEA with a 32-bit address keeps all 32 bits; with a 16-bit one it wraps.
    #[test]
    fn lea_gives_the_whole_32_bit_address() {
        // mov eax,20000 / lea eax,[eax+eax*4] / retf
        let (c, _) = run(&[0x66, 0xB8, 0x20, 0x4E, 0, 0, 0x66, 0x67, 0x8D, 0x04, 0x80, 0xCB], &[]);
        assert_eq!(c.r[AX], 100_000);
        // mov bx,0FFFFh / lea eax,[bx+2] / retf
        let (c, _) = run(&[0xBB, 0xFF, 0xFF, 0x66, 0x8D, 0x47, 2, 0xCB], &[]);
        assert_eq!(c.r[AX], 1);
    }

    /// The overflow flag of a rotate through the carry by one bit.
    #[test]
    fn rcl_and_rcr_set_the_overflow_flag() {
        let overflow = |ax: u16, op: u8| {
            // clc / mov ax,n / rcl|rcr ax,1 / retf
            let (c, _) = run(&[0xF8, 0xB8, ax as u8, (ax >> 8) as u8, 0xD1, op, 0xCB], &[]);
            c.flags & OF != 0
        };
        // the sign changes from the operand to the result
        for (ax, rcl, rcr) in [(0x4000, true, false), (0x8000, true, true), (0xC000, false, true), (0x2000, false, false)] {
            assert_eq!((overflow(ax, 0xD0), overflow(ax, 0xD8)), (rcl, rcr), "{ax:#x}");
        }
    }
}
