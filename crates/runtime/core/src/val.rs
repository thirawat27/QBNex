//! `VAL(s$)`: string -> number.
//!
//! Decimal input is normalised the way QB64 does and then converted with
//! correct rounding (nearest, ties to even) to the x87 80-bit format, which is
//! what `sscanf("%Lf")` did in the legacy build. `&H`, `&O` and
//! `&B` literals are parsed as 64-bit integers; too many digits is error 6
//! (overflow).

use crate::error::code;
use crate::round::F80;


/// Significant digits kept exactly; any further non-zero digit only makes
/// the value "a little larger" for rounding. QB64 overran a 256-byte
/// buffer beyond 256 digits, so nothing longer had defined behaviour.
const MAX_DIGITS: usize = 1000;

/// Parses like legacy `func_val`. `Err(code)` means the runtime must raise
/// that error and use 0 as the result.
pub fn val(s: &[u8]) -> Result<F80, i32> {
    if let Some(p) = plain(s) {
        return Ok(p.to_f80());
    }
    match scan(s) {
        Scan::Literal(at) => literal(&s[at..]).map(int_to_f80),
        Scan::Decimal(d) => Ok(d.to_f80()),
    }
}

/// [`val`] as a DOUBLE, rounded once: by way of the 80-bit value a number just past
/// the middle of two DOUBLEs was rounded to that middle first, and then down.
pub fn val_f64(s: &[u8]) -> Result<f64, i32> {
    if let Some(v) = plain(s).and_then(|p| p.to_f64()) {
        return Ok(v);
    }
    match scan(s) {
        Scan::Literal(at) => literal(&s[at..]).map(|v| v as f64),
        Scan::Decimal(d) => Ok(d.to_f64()),
    }
}

/// `(-1)^neg * number / 10^decimals`: a number as people write it, which one division of
/// two exact values rounds correctly.
struct Plain {
    neg: bool,
    /// below 10^18
    number: u64,
    /// at most 19
    decimals: usize,
}

const POW10: [u64; 20] = {
    let mut p = [1u64; 20];
    let mut i = 1;
    while i < 20 {
        p[i] = p[i - 1] * 10;
        i += 1;
    }
    p
};

/// What [`scan`] reads, without its list of digits: `None` (for [`scan`]) with an
/// exponent, `&` in front, or more digits than [`Plain`] holds.
fn plain(s: &[u8]) -> Option<Plain> {
    let mut p = Plain { neg: false, number: 0, decimals: 0 };
    let (mut started, mut point) = (false, false);
    for &c in s {
        match c {
            b' ' | b'\t' => continue,
            b'0'..=b'9' => {
                if p.number >= POW10[17] || p.decimals == 19 {
                    return None;
                }
                p.number = p.number * 10 + u64::from(c - b'0');
                p.decimals += usize::from(point);
            }
            b'-' if !started => p.neg = true,
            b'+' if !started => {}
            b'.' if !point => point = true,
            b'D' | b'E' | b'd' | b'e' => return None,
            b'&' if !started => return None,
            _ => break,
        }
        started = true;
    }
    Some(p)
}

impl Plain {
    fn signed(&self) -> i64 {
        if self.neg { -(self.number as i64) } else { self.number as i64 }
    }

    fn to_f80(&self) -> F80 {
        let n = int_to_f80(self.signed());
        if self.decimals == 0 || self.number == 0 {
            return n;
        }
        (qb_float80::F80::from_bytes(n) / qb_float80::F80::from_u64(POW10[self.decimals])).to_bytes()
    }

    /// `None` when the number or the power is not exact as a DOUBLE.
    fn to_f64(&self) -> Option<f64> {
        (self.number <= 1 << 53).then(|| self.signed() as f64 / POW10[self.decimals] as f64)
    }
}

enum Scan {
    /// `&` seen at the start (index of the `&`).
    Literal(usize),
    Decimal(Decimal),
}

#[derive(Default)]
struct Decimal {
    neg: bool,
    /// Significant digits (0..=9), first one non-zero.
    digits: Vec<u8>,
    /// A non-zero digit was dropped after `MAX_DIGITS`.
    inexact_tail: bool,
    /// Integer value of the digits before the point (fast path only).
    int_value: i64,
    /// Number of significant digits before the point; negative for leading
    /// zeros after it (legacy `most_significant_digit_position`).
    point_pos: i64,
    exponent: i64,
    exponent_neg: bool,
}

/// The legacy scanner: steps 0 = start, 1 = integer part, 2 = fraction,
/// 3 = exponent marker seen, 4 = exponent digits. Blanks are ignored
/// everywhere; any other unexpected byte ends the number.
fn scan(s: &[u8]) -> Scan {
    let mut d = Decimal::default();
    let mut step = 0;
    let mut exponent_digits = 0;
    for (i, &c) in s.iter().enumerate() {
        match c {
            b' ' | b'\t' => {}
            b'&' if step == 0 => return Scan::Literal(i),
            b'-' if step == 0 => {
                d.neg = true;
                step = 1;
            }
            b'-' if step == 3 => {
                d.exponent_neg = true;
                step = 4;
            }
            b'+' if step == 0 || step == 3 => step += 1,
            b'0'..=b'9' => {
                let digit = c - b'0';
                let significant = !d.digits.is_empty() || d.inexact_tail || digit > 0;
                if step <= 1 {
                    step = 1;
                    if significant {
                        d.point_pos += 1;
                        d.push_digit(digit);
                        d.int_value = d.int_value.wrapping_mul(10).wrapping_add(i64::from(digit));
                    }
                } else if step == 2 {
                    if significant {
                        d.push_digit(digit);
                    } else {
                        d.point_pos -= 1;
                    }
                } else {
                    step = 4;
                    if exponent_digits > 0 || digit > 0 {
                        if exponent_digits >= 18 {
                            break;
                        }
                        d.exponent = d.exponent * 10 + i64::from(digit);
                        exponent_digits += 1;
                    }
                }
            }
            b'.' if step <= 1 => step = 2,
            b'D' | b'E' | b'd' | b'e' if step <= 2 => step = 3,
            _ => break,
        }
    }
    Scan::Decimal(d)
}

impl Decimal {
    fn push_digit(&mut self, digit: u8) {
        if self.digits.len() < MAX_DIGITS {
            self.digits.push(digit);
        } else if digit != 0 {
            self.inexact_tail = true;
        }
    }

    fn significant_count(&self) -> usize {
        self.digits.len()
    }

    fn to_f80(&self) -> F80 {
        if self.digits.is_empty() {
            return [0; 10];
        }
        // Integers without exponent take the exact int64 path, as in QB64.
        if self.exponent == 0
            && !self.inexact_tail
            && self.significant_count() as i64 == self.point_pos
            && self.significant_count() < 19
        {
            let v = if self.neg { -self.int_value } else { self.int_value };
            return int_to_f80(v);
        }
        // value = D * 10^e10 with D the digit string as an integer.
        // (Fixes a legacy defect: in `e10` the sign applies to the written exponent.)
        decimal_to_f80(self.neg, &self.digits, self.e10(), self.inexact_tail)
    }

    /// The power of ten the digits, as an integer, are multiplied with.
    fn e10(&self) -> i64 {
        let written = if self.exponent_neg { -self.exponent } else { self.exponent };
        written + self.point_pos - self.digits.len() as i64
    }

    fn to_f64(&self) -> f64 {
        if self.digits.is_empty() {
            return 0.0;
        }
        let mut text = String::with_capacity(self.digits.len() + 24);
        if self.neg {
            text.push('-');
        }
        text.extend(self.digits.iter().map(|&d| char::from(b'0' + d)));
        let mut e10 = self.e10();
        if self.inexact_tail {
            text.push('1');
            e10 -= 1;
        }
        text.push('E');
        text.push_str(&e10.to_string());
        text.parse().unwrap_or(0.0)
    }
}

/// `&H`, `&O`, `&B` literal starting at `&`.
fn literal(s: &[u8]) -> Result<i64, i32> {
    if s.len() < 3 {
        return Ok(0);
    }
    let (bits, radix) = match s[1] {
        b'H' | b'h' => (4, 16),
        b'O' | b'o' => (3, 8),
        b'B' | b'b' => (1, 2),
        _ => return Ok(0),
    };
    let body = &s[2..];
    let mut value: i64 = 0;
    let mut count = 0usize;
    for (k, &c) in body.iter().enumerate() {
        let Some(digit) = (c as char).to_digit(radix) else { break };
        value = (value << bits) | i64::from(digit);
        if count > 0 || digit > 0 {
            count += 1;
        }
        let too_long = match radix {
            16 => count > 16,
            2 => count > 64,
            // 22 octal digits hold 66 bits: only a leading 0 or 1 fits.
            _ => count > 22 || (count == 22 && body[k + 1 - 22] > b'1'),
        };
        if too_long {
            return Err(code::OVERFLOW);
        }
    }
    Ok(value)
}

fn int_to_f80(n: i64) -> F80 {
    if n == 0 {
        return [0; 10];
    }
    let m = n.unsigned_abs();
    let lz = m.leading_zeros();
    encode(n < 0, 16383 + 63 - lz, m << lz)
}

fn encode(neg: bool, exp: u32, mant: u64) -> F80 {
    let mut b = [0u8; 10];
    b[..8].copy_from_slice(&mant.to_le_bytes());
    b[8..].copy_from_slice(&(((neg as u16) << 15) | exp as u16).to_le_bytes());
    b
}

/// Correctly rounded (nearest, ties to even) conversion of
/// `(-1)^neg * (digits + tail) * 10^e10` to x87 extended precision
/// (`qb_float80::dec::decimal_to_f80`).
fn decimal_to_f80(neg: bool, digits: &[u8], e10: i64, inexact_tail: bool) -> F80 {
    qb_float80::dec::decimal_to_f80(neg, digits, e10, inexact_tail).to_bytes()
}

/// Nearest-even conversion of an x87 extended value to `f64`: the tests compare with it.
#[cfg(test)]
pub(crate) fn f64_from_f80(f: F80) -> f64 {
    // x87 `fst qword` (an unnormal gives the indefinite NaN).
    qb_float80::F80::from_bytes(f).to_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f64_from_f80_rounds_to_nearest_even() {
        for x in [0.1, -2.5, 1e300, -1e-300, f64::MAX, f64::MIN_POSITIVE, 5e-324, 1.0 / 3.0] {
            assert_eq!(f64_from_f80(crate::round::f80_from_f64(x)), x);
        }
        assert_eq!(f64_from_f80(v("0.1")), 0.1);
        assert_eq!(f64_from_f80(v("1E400")), f64::INFINITY);
        assert_eq!(f64_from_f80(v("-1E400")), f64::NEG_INFINITY);
        assert_eq!(f64_from_f80(v("1E-400")), 0.0);
        // 2^-1075 is exactly half of the smallest subnormal: ties to even (0).
        assert_eq!(f64_from_f80(encode(false, 16383 - 1075, 1 << 63)).to_bits(), 0);
        assert_eq!(f64_from_f80(encode(false, 16383 - 1075, (1 << 63) | 1)).to_bits(), 1);
        assert_eq!(f64_from_f80(v("2.5E-324")).to_bits(), 1); // just above the tie
        assert_eq!(f64_from_f80(v("2.4E-324")).to_bits(), 0);
        // 1 + 2^-53 + 2^-60: above the halfway point, must round up.
        assert_eq!(f64_from_f80(encode(false, 16383, (1 << 63) | (1 << 10) | (1 << 3))), 1.0 + f64::EPSILON);
        assert_eq!(f64_from_f80(encode(false, 16383, (1 << 63) | (1 << 10))), 1.0); // exact tie -> even
        assert!(f64_from_f80(encode(false, 0x7FFF, (1 << 63) | 1)).is_nan());
    }

    #[test]
    fn a_double_is_rounded_once() {
        // just above the middle of 1 and the next DOUBLE, closer to it than the 80-bit
        // format can tell: the literal is the next DOUBLE
        let s = "1.000000000000000111022302462515654043";
        assert_eq!(f64_from_f80(v(s)), 1.0);
        assert_eq!(val_f64(s.as_bytes()), Ok(1.0 + f64::EPSILON));
        let long = format!("1.00000000000000011102230246251565404236316680908203125{}1", "0".repeat(1200));
        assert_eq!(val_f64(long.as_bytes()), Ok(1.0 + f64::EPSILON));
        assert_eq!(val_f64(&long.as_bytes()[..long.len() - 1]), Ok(1.0));
        for s in ["", "-0", "x", "  -12.5e1xyz", "1 2 3", "&HFFFFFFFFFFFFFFFF", "&O17", "123E-2", "9223372036854775807",
            "1E400", "-1E400", "1E-400", "2.5E-324", "1E999999999999999999", "0.05", "1.7976931348623158E308"] {
            assert_eq!(val_f64(s.as_bytes()), val(s.as_bytes()).map(f64_from_f80), "{s}");
        }
        assert_eq!(val_f64(b"&H10000000000000000"), Err(code::OVERFLOW));
    }

    /// The short way gives the bits of the long one, for every text of a small alphabet
    /// and for longer numbers.
    #[test]
    fn plain_numbers_match_the_scanner() {
        let slow80 = |s: &[u8]| match scan(s) {
            Scan::Literal(at) => literal(&s[at..]).map(int_to_f80),
            Scan::Decimal(d) => Ok(d.to_f80()),
        };
        let slow64 = |s: &[u8]| match scan(s) {
            Scan::Literal(at) => literal(&s[at..]).map(|v| v as f64),
            Scan::Decimal(d) => Ok(d.to_f64()),
        };
        let check = |s: &[u8]| {
            let name = String::from_utf8_lossy(s);
            assert_eq!(val(s), slow80(s), "{name}");
            assert_eq!(val_f64(s).map(f64::to_bits), slow64(s).map(f64::to_bits), "{name}");
        };
        const LETTERS: &[u8] = b"0179.-+ E&x";
        for len in 0..6u32 {
            for mut n in 0..LETTERS.len().pow(len) {
                let text: Vec<u8> = (0..len)
                    .map(|_| {
                        let c = LETTERS[n % LETTERS.len()];
                        n /= LETTERS.len();
                        c
                    })
                    .collect();
                check(&text);
            }
        }
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for _ in 0..100_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let digits = (seed >> (seed & 63)).to_string();
            let point = (seed >> 32) as usize % (digits.len() + 1);
            let zeros = "0".repeat((seed >> 40) as usize % 6);
            for text in [format!("{}.{}", &digits[..point], &digits[point..]), format!("-.{zeros}{digits}"), format!("{digits}{zeros}")] {
                check(text.as_bytes());
            }
        }
    }

    #[test]
    fn returns_value_or_error_code() {
        assert_eq!(val(b"  -12.5e1xyz"), Ok(int_to_f80(-125)));
        assert_eq!(val(b"&H10000000000000000"), Err(code::OVERFLOW));
        assert_eq!(val(b""), Ok([0; 10]));
    }

    fn raw(neg: bool, exp: u16, mant: u64) -> F80 {
        let mut b = [0u8; 10];
        b[..8].copy_from_slice(&mant.to_le_bytes());
        b[8..].copy_from_slice(&(((neg as u16) << 15) | exp).to_le_bytes());
        b
    }

    fn v(s: &str) -> F80 {
        val(s.as_bytes()).expect("no error")
    }

    fn int(n: i64) -> F80 {
        if n == 0 {
            return [0; 10];
        }
        let m = n.unsigned_abs();
        let lz = m.leading_zeros();
        raw(n < 0, (16383 + 63 - lz) as u16, m << lz)
    }

    const ONE_TENTH: F80 = [0xCD, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xFB, 0x3F];

    #[test]
    fn empty_and_garbage_are_zero() {
        assert_eq!(v(""), [0; 10]);
        assert_eq!(v("x"), [0; 10]);
        assert_eq!(v("-"), [0; 10]);
        assert_eq!(v("E5"), [0; 10]);
        assert_eq!(v("."), [0; 10]);
    }

    #[test]
    fn integers_take_the_exact_fast_path() {
        assert_eq!(v("42"), int(42));
        assert_eq!(v("-42"), int(-42));
        assert_eq!(v("+7"), int(7));
        assert_eq!(v("007"), int(7));
        assert_eq!(v("9223372036854775807"), int(i64::MAX));
        assert_eq!(v("1 2 3"), int(123)); // blanks are skipped anywhere
        assert_eq!(v("\t 12abc"), int(12)); // stops at the first invalid char
        assert_eq!(v("12.5.3"), v("12.5"));
    }

    #[test]
    fn decimals_round_correctly_to_extended_precision() {
        assert_eq!(v("0.1"), ONE_TENTH);
        assert_eq!(v(".1"), ONE_TENTH);
        assert_eq!(v("1E-1"), ONE_TENTH);
        assert_eq!(v("1D-1"), ONE_TENTH);
        assert_eq!(v("0.01e1"), ONE_TENTH);
        assert_eq!(v("-0.5"), raw(true, 0x3FFE, 1 << 63));
        assert_eq!(v("12.5"), raw(false, 0x4002, 0xC8 << 56));
        assert_eq!(v("-3e2"), int(-300));
        assert_eq!(v("1.5E+3"), int(1500));
    }

    #[test]
    fn negative_exponent_applies_to_the_written_mantissa() {
        // Legacy defect: QB64 negated the exponent *after* normalising,
        // so VAL("123E-2") was 1.23E-4. QBasic gives 1.23. Intentional deviation.
        assert_eq!(v("123E-2"), v("1.23"));
        assert_eq!(v("0.5E-1"), v("0.05"));
        assert_eq!(v("12E-1"), v("1.2"));
        assert_eq!(v("0.05E-1"), v("0.005"));
        assert_eq!(v("-250E-2"), v("-2.5"));
        assert_eq!(v("1.5E-1"), v("0.15"));
    }

    #[test]
    fn ties_round_to_even() {
        // 2^64 + 1 needs 65 bits; it is exactly half-way, so it rounds down to 2^64.
        assert_eq!(v("18446744073709551617"), raw(false, 16383 + 64, 1 << 63));
        // 2^64 + 3 is half-way between two candidates and rounds up to the even one.
        assert_eq!(v("18446744073709551619"), raw(false, 16383 + 64, (1 << 63) | 2));
    }

    #[test]
    fn extreme_exponents() {
        assert_eq!(v("1E5000"), raw(false, 0x7FFF, 1 << 63)); // +inf
        assert_eq!(v("-1E5000"), raw(true, 0x7FFF, 1 << 63)); // -inf
        assert_eq!(v("1E-5000"), [0; 10]);
        assert_eq!(v("-1E-5000"), raw(true, 0, 0)); // -0
        // Smallest normal 2^-16382 and smallest denormal 2^-16445.
        assert_eq!(v("3.36210314311209350626267781732175260e-4932"), raw(false, 1, 1 << 63));
        assert_eq!(v("3.64519953188247460252840593361941982e-4951"), raw(false, 0, 1));
        assert_eq!(v("1e-4951"), [0; 10]); // below half the smallest denormal
        assert_eq!(v("2e-4951"), raw(false, 0, 1));
        // Largest finite value, and just above it.
        assert_eq!(v("1.18973149535723176502e4932"), raw(false, 0x7FFE, u64::MAX));
        assert_eq!(v("1.2e4932"), raw(false, 0x7FFF, 1 << 63));
    }

    #[test]
    fn hex_octal_binary_literals() {
        assert_eq!(v("&H10"), int(16));
        assert_eq!(v("&hfF"), int(255));
        assert_eq!(v("&HFFFFFFFFFFFFFFFF"), int(-1));
        assert_eq!(v("&O17"), int(15));
        assert_eq!(v("&B1010"), int(10));
        assert_eq!(v("  &H1G"), int(1));
        assert_eq!(v("&H"), [0; 10]);
        assert_eq!(v("&X12"), [0; 10]);
        assert_eq!(v("1&H10"), int(1));
        assert_eq!(v("&H0000000000000000001"), int(1)); // leading zeros do not count
    }

    #[test]
    fn oversized_literals_are_overflow_errors() {
        assert_eq!(val(b"&H10000000000000000"), Err(code::OVERFLOW));
        assert_eq!(val(b"&O2000000000000000000000"), Err(code::OVERFLOW));
        assert_eq!(v("&O1777777777777777777777"), int(-1));
        assert_eq!(val(&[b"&B1".as_slice(), &[b'0'; 64]].concat()), Err(code::OVERFLOW));
    }
}
