//! `STR$` number formatting (also used by `PRINT` for numbers).
//!
//! Matches QB64's `qbs_str`, which formats with `printf`
//! ("% .6E" / "% .15E" / "% .Nf") and then edits the text; the
//! port reproduces that text, including one legacy quirk that golden output
//! depends on: non-finite values print as " 0".
//!
//! Intentional deviations (see docs/dev/deviations.md):
//! - DOUBLE: legacy used a buffer index as the significant-digit count, so
//!   values with two or more significant digits got one extra decimal
//!   (`STR$(42.5#)` = " 42.50", `STR$(-0.25#)` = "-.250"). The port prints
//!   the shortest form, as QBasic and QB64 do (" 42.5", "-.25").
//! - Legacy built a broken printf format when more than 19 decimals were
//!   needed (`STR$(1.234567890123456D-16)` gave " .0f"); QBNex prints the
//!   decimals the algorithm asked for.
//! - Legacy SINGLE formatting of infinity/NaN read a stale buffer; the
//!   port prints " 0" like DOUBLE does.

/// `STR$` of any signed integer type (`printf` `"% i"`).
pub fn str_i64(v: i64) -> Vec<u8> {
    let mut out = Vec::with_capacity(21);
    str_i64_into(v, &mut out);
    out
}

/// `STR$` of any unsigned integer type (`printf` `" %u"`).
pub fn str_u64(v: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(21);
    str_u64_into(v, &mut out);
    out
}

/// [`str_i64`] into `out`, replacing its contents but keeping its buffer: loops
/// that build numbers into strings skip the allocation and `format!`.
pub fn str_i64_into(v: i64, out: &mut Vec<u8>) {
    out.clear();
    out.push(if v < 0 { b'-' } else { b' ' });
    push_digits(v.unsigned_abs(), out);
}

/// [`str_u64`] into `out`, as [`str_i64_into`].
pub fn str_u64_into(v: u64, out: &mut Vec<u8>) {
    out.clear();
    out.push(b' ');
    push_digits(v, out);
}

fn push_digits(mut v: u64, out: &mut Vec<u8>) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    out.extend_from_slice(&buf[i..]);
}

/// A finite value as `N` rounded decimal digits, `d.ddd * 10^exp`: what `printf("%E")`
/// shows of it.
struct Digits<const N: usize> {
    digits: [u8; N],
    /// Digits up to the last one that is not `0`; 0 for the value 0.
    len: usize,
    exp: i32,
}

impl<const N: usize> Digits<N> {
    fn of(v: f64) -> Self {
        use std::io::Write;
        let mut text = [0u8; 32];
        let mut rest = &mut text[..];
        write!(rest, "{:.*e}", N - 1, v.abs()).expect("digits, point and exponent fit");
        let mut digits = [0u8; N];
        digits[0] = text[0];
        digits[1..].copy_from_slice(&text[2..=N]);
        // after the `e`: a minus or not, digits, and zero bytes
        let (minus, tail) = if text[N + 2] == b'-' { (true, &text[N + 3..]) } else { (false, &text[N + 2..]) };
        let exp = tail.iter().take_while(|c| **c != 0).fold(0, |e, c| e * 10 + i32::from(c - b'0'));
        let len = digits.iter().rposition(|c| *c != b'0').map_or(0, |i| i + 1);
        Digits { digits, len, exp: if minus { -exp } else { exp } }
    }

    /// `-d.dddE+xx` with the sign column, `mark` for the `E`, without trailing zeros.
    fn scientific(&self, negative: bool, mark: u8) -> Vec<u8> {
        let mut out = sign_column(negative);
        out.push(self.digits[0]);
        if self.len > 1 {
            out.push(b'.');
            out.extend_from_slice(&self.digits[1..self.len]);
        }
        out.extend_from_slice(&[mark, if self.exp < 0 { b'-' } else { b'+' }]);
        if self.exp.abs() < 10 {
            out.push(b'0');
        }
        push_digits(self.exp.unsigned_abs().into(), &mut out);
        out
    }

    /// `-ddd.ddd` with the sign column, without trailing zeros; QBasic leaves out the 0
    /// in front of the point. `exp` is below `N`.
    fn fixed(&self, negative: bool) -> Vec<u8> {
        let mut out = sign_column(negative);
        let digits = &self.digits[..self.len];
        if self.exp < 0 {
            out.push(b'.');
            out.resize(out.len() + (-1 - self.exp) as usize, b'0');
            out.extend_from_slice(digits);
        } else {
            let whole = self.exp as usize + 1;
            out.extend_from_slice(&self.digits[..whole]);
            if self.len > whole {
                out.push(b'.');
                out.extend_from_slice(&digits[whole..]);
            }
        }
        out
    }
}

fn sign_column(negative: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    out.push(if negative { b'-' } else { b' ' });
    out
}

fn zero() -> Vec<u8> {
    b" 0".to_vec()
}

/// `STR$` of a SINGLE.
pub fn str_f32(v: f32) -> Vec<u8> {
    if !v.is_finite() {
        return zero(); // legacy read a stale buffer here
    }
    if v.abs() < 1e7 && v.trunc() == v {
        return str_i64(v as i64); // a whole number of at most 7 digits
    }
    let d = Digits::<7>::of(f64::from(v)); // printf promotes float to double
    if d.len == 0 {
        zero()
    } else if d.exp <= 6 && d.exp - d.len as i32 >= -8 {
        d.fixed(v < 0.0)
    } else {
        d.scientific(v < 0.0, b'E')
    }
}

/// `STR$` of a DOUBLE (and of a _FLOAT, which legacy converted to double).
pub fn str_f64(v: f64) -> Vec<u8> {
    if !v.is_finite() {
        return zero();
    }
    if v.abs() < 1e16 && v.trunc() == v {
        return str_i64(v as i64); // a whole number of at most 16 digits
    }
    let d = Digits::<16>::of(v);
    if d.len == 0 {
        zero()
    } else if (-16..16).contains(&d.exp) {
        d.fixed(v < 0.0)
    } else {
        d.scientific(v < 0.0, b'D')
    }
}

/// `STR$` of a `_FLOAT` given as the 10 bytes of an x87 extended value: QB64's
/// `qbs_str` formats the value converted to `DOUBLE`.
pub fn str_f80(v: [u8; 10]) -> Vec<u8> {
    str_f64(qb_float80::F80::from_bytes(v).to_f64())
}

#[cfg(test)]
mod reference {
    //! `STR$` as QB64 made it, from the text of `printf`: what the functions above must give.

    /// Formats as `% .{prec}E`: sign column, exponent with at least 2 digits.
    fn printf_sci(v: f64, prec: usize) -> Vec<u8> {
        let sign = if v.is_sign_negative() { '-' } else { ' ' };
        let text = format!("{:.*e}", prec, v.abs());
        let (mantissa, exp) = text.split_once('e').expect("exponent");
        let exp: i32 = exp.parse().expect("exponent digits");
        let exp_sign = if exp < 0 { '-' } else { '+' };
        format!("{sign}{mantissa}E{exp_sign}{:02}", exp.abs()).into_bytes()
    }

    /// Formats as `% .{decimals}f`.
    fn printf_fixed(v: f64, decimals: usize) -> Vec<u8> {
        let sign = if v.is_sign_negative() { '-' } else { ' ' };
        format!("{sign}{:.*}", decimals, v.abs()).into_bytes()
    }

    /// Removes the leading "0" of " 0.xxx" / "-0.xxx" (QBasic prints " .xxx").
    fn cull_leading_zero(mut out: Vec<u8>) -> Vec<u8> {
        if out.get(1) == Some(&b'0') && out.len() > 2 {
            out.remove(1);
        }
        out
    }

    fn zero() -> Vec<u8> {
        b" 0".to_vec()
    }

    /// `STR$` of a SINGLE.
    pub fn str_f32(v: f32) -> Vec<u8> {
        if !v.is_finite() {
            return zero(); // legacy read a stale buffer here
        }
        let v = f64::from(v); // printf promotes float to double
        let mut buf = printf_sci(v, 6);
        if buf.len() == 13 {
            buf.insert(11, b'0'); // normalise to a 3-digit exponent
        }
        let mut digits: i32 = 7;
        for i in (1..=8).rev() {
            if buf[i] == b'0' {
                digits -= 1;
            } else if buf[i] != b'.' {
                break;
            }
        }
        if digits == 0 {
            return zero();
        }
        let mut exponent = i32::from(buf[11] - b'0') * 100
            + i32::from(buf[12] - b'0') * 10
            + i32::from(buf[13] - b'0');
        if buf[10] == b'-' {
            exponent = -exponent;
        }
        if exponent <= 6 && exponent - digits >= -8 {
            let decimals = (-(exponent - digits + 1)).max(0) as usize;
            return cull_leading_zero(printf_fixed(v, decimals));
        }
        let mut keep = (digits + 2) as usize;
        if digits == 1 {
            keep -= 1; // no decimal point
        }
        let mut out = buf[..keep].to_vec();
        out.extend_from_slice(&buf[9..=10]); // "E" and sign
        let first = if exponent.abs() > 99 { 11 } else { 12 };
        out.extend_from_slice(&buf[first..=13]);
        out
    }

    /// `STR$` of a DOUBLE (and of a _FLOAT, which legacy converted to double).
    pub fn str_f64(v: f64) -> Vec<u8> {
        if !v.is_finite() {
            return zero();
        }
        let buf = printf_sci(v, 15);
        let l = buf.len();
        let at = |i: usize| buf.get(i).copied().unwrap_or(0); // index l is the NUL terminator

        // Exponent: scan backwards to the sign.
        let (mut exponent, mut mult) = (0i32, 1i32);
        for i in (1..=l).rev() {
            let c = at(i);
            if c == 0 || c == b' ' {
                continue;
            }
            if c == b'+' {
                break;
            }
            if c == b'-' {
                exponent = -exponent;
                break;
            }
            exponent += i32::from(c - b'0') * mult;
            mult *= 10;
        }
        // Position of the 'E' and of the last significant mantissa character.
        let (mut last, mut exp_at) = (0usize, 0usize);
        for i in (1..=l).rev() {
            let c = at(i);
            if exp_at == 0 {
                if c == b'E' {
                    exp_at = i;
                }
            } else if c != b'0' && c != b'.' {
                last = i;
                break;
            }
        }
        if last == 0 {
            return zero();
        }
        if exponent >= 16 || exponent <= -17 {
            let mut out = buf[..=last].to_vec();
            out.push(b'D');
            out.extend_from_slice(&buf[exp_at + 1..l]);
            return out;
        }
        // Significant digits: the mantissa is " d.ddd...", so the digit at index
        // i >= 3 is significant digit number i - 1. (Legacy used the index itself
        // as the count and printed one decimal too many: " 2.50" for 2.5.)
        let digits = if last == 1 { 1 } else { last as i32 - 1 };
        let decimals = (digits - 1 - exponent).max(0) as usize; // no 19 limit
        cull_leading_zero(printf_fixed(v, decimals))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(b: Vec<u8>) -> String {
        String::from_utf8(b).unwrap()
    }

    #[test]
    fn numbers_match_the_printf_version() {
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let check = |v: f64| {
            for v in [v, -v] {
                assert_eq!(s(str_f64(v)), s(reference::str_f64(v)), "{v:e}");
                assert_eq!(s(str_f32(v as f32)), s(reference::str_f32(v as f32)), "{:e}", v as f32);
            }
        };
        for v in [0.0, f64::NAN, f64::INFINITY, f64::MAX, f64::MIN_POSITIVE, 5e-324, 9999999.0, 9999999.5, 1e7] {
            check(v);
        }
        // around every power of ten, where the form changes
        for e in -330..310 {
            let p: f64 = format!("1e{e}").parse().unwrap();
            for v in [p, p.next_up(), p.next_down(), p * 9.5, p * 0.999_999_95, p * 1.234_567_8] {
                check(v);
            }
        }
        for _ in 0..100_000 {
            let r = next();
            check(f64::from_bits(r)); // any size
            check((r >> 40) as f64 / 1000.0); // money, measurements
            check((r >> 12) as f64 * 1e-10);
            check(f64::from(f32::from_bits(r as u32)));
            check((r >> (r & 63)) as f64);
        }
    }

    #[test]
    fn integers_have_a_sign_column() {
        assert_eq!(s(str_i64(0)), " 0");
        assert_eq!(s(str_i64(42)), " 42");
        assert_eq!(s(str_i64(-7)), "-7");
        assert_eq!(s(str_i64(i64::MIN)), "-9223372036854775808");
        assert_eq!(s(str_u64(0)), " 0");
        assert_eq!(s(str_u64(u64::MAX)), " 18446744073709551615");
    }

    #[test]
    fn single_precision_matches_legacy() {
        let cases: [(f32, &str); 13] = [
            (42.0, " 42"),
            (0.1, " .1"),
            (1234567.0, " 1234567"),
            (12345678.0, " 1.234568E+07"),
            (1.5e-8, " 1.5E-08"),
            (-3.25e20, "-3.25E+20"),
            (0.0, " 0"),
            (-0.0, " 0"),
            (1e38, " 1E+38"),
            (f32::from_bits(1), " 1.401298E-45"), // smallest subnormal SINGLE
            (3.5, " 3.5"),
            (-0.25, "-.25"),
            (1.0 / 3.0, " .3333333"),
        ];
        for (v, want) in cases {
            assert_eq!(s(str_f32(v)), want, "STR$({v}!)");
        }
    }

    #[test]
    fn double_precision_prints_the_shortest_form() {
        let cases: [(f64, &str); 31] = [
            (2.5, " 2.5"),
            (-2.5, "-2.5"),
            (12.5, " 12.5"),
            (-0.25, "-.25"),
            (0.25, " .25"),
            (42.0, " 42"),
            (7.0, " 7"),
            (0.1, " .1"),
            (1.0 / 3.0, " .3333333333333333"),
            (2.0 / 3.0, " .6666666666666666"),
            (std::f64::consts::PI, " 3.141592653589793"),
            (0.1 + 0.2, " .3"),
            (1e15, " 1000000000000000"),
            (1e16, " 1D+16"),
            (-1e16, "-1D+16"),
            (1.5e16, " 1.5D+16"),
            (1.5e-5, " .000015"),
            (1e-16, " .0000000000000001"),
            (1.5e-10, " .00000000015"),
            (1e-17, " 1D-17"),
            (123456789012345.6, " 123456789012345.6"),
            (0.000123, " .000123"),
            (1.25e-5, " .0000125"),
            (0.0, " 0"),
            (-0.0, " 0"),
            (-1e-17, "-1D-17"),
            (1e300, " 1D+300"),
            (-1.25e-300, "-1.25D-300"),
            (9.999999999999999e14, " 999999999999999.9"),
            (f64::MAX, " 1.797693134862316D+308"),
            (5e-324, " 4.940656458412465D-324"),
        ];
        for (v, want) in cases {
            assert_eq!(s(str_f64(v)), want, "STR$({v:e}#)");
        }
    }

    #[test]
    fn double_text_reads_back_and_has_no_trailing_zero() {
        let mut x = 1.0f64;
        for _ in 0..1500 {
            for v in [x, -x, 1.0 / x, x * 0.987654321, x / 7.0] {
                let text = s(str_f64(v));
                if let Some(frac) = text.split('D').next().and_then(|m| m.split_once('.')) {
                    assert!(!frac.1.ends_with('0'), "trailing zero in {text}");
                }
                assert!(!text[1..].starts_with("0."), "leading zero in {text}");
                let back: f64 = text.trim().replace('D', "E").parse().unwrap();
                assert!(((back - v) / v).abs() < 1e-15, "{v:e} -> {text}");
            }
            x *= 1.37;
        }
    }

    #[test]
    fn non_finite_values_print_zero() {
        for v in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            assert_eq!(s(str_f64(v)), " 0");
            assert_eq!(s(str_f32(v as f32)), " 0");
        }
    }

    #[test]
    fn more_than_19_decimals_no_longer_breaks_the_format() {
        // Legacy printed " .0f" here. 31 decimals are needed.
        let got = s(str_f64(1.234567890123456e-16));
        assert_eq!(got, " .0000000000000001234567890123456");
    }

    #[test]
    fn float_formats_through_double() {
        let tenth = qb_float80::dec::parse(b"0.1").0;
        assert_eq!(s(str_f80(tenth.to_bytes())), " .1");
        let two_and_half = qb_float80::dec::parse(b"2.5").0;
        assert_eq!(s(str_f80(two_and_half.to_bytes())), " 2.5");
        let third = qb_float80::F80::ONE / qb_float80::F80::from_i64(3);
        assert_eq!(str_f80(third.to_bytes()), str_f64(1.0 / 3.0));
    }
}
