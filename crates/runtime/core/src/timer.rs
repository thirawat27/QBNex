//! `TIMER` / `TIMER(accuracy)`: seconds since midnight.
//!
//! The arithmetic of QB64's `func_timer`. The clock reads it
//! takes as arguments (`GetTicks` and the start-up time of day) come from
//! [`crate::systime`].

use crate::error::code;
/// Milliseconds in a day; TIMER wraps at midnight.
const DAY_MS: u64 = 86_400_000;

/// TIMER from the milliseconds since program start (`elapsed_ms`) and the time of day
/// at program start (`day_first`, milliseconds since midnight).
///
/// The sum is taken in 64 bits: in 32 bits the elapsed time plus the start time of day
/// passed `u32::MAX` after about 48.7 days, and TIMER was then hours off.
pub fn timer_ms(elapsed_ms: u64, day_first: u32, accuracy: Option<f64>) -> Result<f64, i32> {
    let ms = (elapsed_ms % DAY_MS + u64::from(day_first) % DAY_MS) % DAY_MS;
    let seconds = ms as f64 / 1000.0;
    let steps_per_second = match accuracy {
        None => 18.2,
        Some(a) if a <= 0.0 || a.is_nan() => return Err(code::ILLEGAL_FUNCTION_CALL),
        Some(a) => 1.0 / a,
    };
    let steps = crate::round::qbr(crate::round::f80_from_f64(seconds * steps_per_second));
    let value = steps as f64 / steps_per_second;
    Ok(if accuracy.is_none() { f64::from(value as f32) } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TIMER from a 32-bit tick count `ticks` and the count at start, as the
    /// runner once computed it (the cases below date from then).
    fn timer(ticks: u32, clock_first: u32, day_first: u32, accuracy: Option<f64>) -> Result<f64, i32> {
        timer_ms(u64::from(ticks.wrapping_sub(clock_first)), day_first, accuracy)
    }

    #[test]
    fn millisecond_accuracy_is_exact_seconds() {
        assert_eq!(timer(12_345, 0, 0, Some(0.001)), Ok(12.345));
        assert_eq!(timer(0, 0, 0, Some(0.001)), Ok(0.0));
        assert_eq!(timer(1_000, 0, 0, Some(1.0)), Ok(1.0));
        assert_eq!(timer(1_499, 0, 0, Some(1.0)), Ok(1.0));
        assert_eq!(timer(1_500, 0, 0, Some(1.0)), Ok(2.0)); // half to even
        assert_eq!(timer(2_500, 0, 0, Some(1.0)), Ok(2.0));
    }

    #[test]
    fn default_resolution_is_18_2_hz_as_single() {
        for ms in [0u32, 1, 999, 1_000, 54_321, 3_600_000, 86_399_999] {
            let t = timer(ms, 0, 0, None).unwrap();
            let ticks = (f64::from(ms) / 1000.0 * 18.2).round_ties_even();
            assert_eq!(t, f64::from((ticks / 18.2) as f32), "ms={ms}");
            assert_eq!(t, f64::from(t as f32), "value is a SINGLE");
        }
        assert_eq!(timer(1_000, 0, 0, None), Ok(f64::from((18.0f64 / 18.2) as f32)));
    }

    #[test]
    fn counts_from_start_time_and_wraps_at_midnight() {
        // Started at 23:59:59.000 (day_first) when the tick counter read 5_000.
        let start = (DAY_MS - 1_000) as u32;
        assert_eq!(timer(5_000, 5_000, start, Some(0.001)), Ok(86_399.0));
        assert_eq!(timer(6_500, 5_000, start, Some(0.001)), Ok(0.5));
        // Tick counter overflow (u32 wraps after ~49.7 days) still measures elapsed time.
        assert_eq!(timer(100, u32::MAX - 899, 0, Some(0.001)), Ok(1.0));
    }

    #[test]
    fn keeps_time_past_seven_weeks() {
        // started at 12:00:00.000; 49 days, 1 hour and 2.5 s later it is 13:00:02.5
        let start = 12 * 3_600_000u32;
        let later = 49 * DAY_MS + 3_600_000 + 2_500;
        assert_eq!(timer_ms(later, start, Some(0.001)), Ok(13.0 * 3600.0 + 2.5));
        assert_eq!(timer_ms(60 * DAY_MS, start, Some(0.001)), Ok(12.0 * 3600.0));
        // 32-bit ticks: elapsed + start of day passed u32::MAX here, and TIMER was
        // about 17 hours off
        let ticks = 4_260_000_000u32;
        let want = (u64::from(ticks) + u64::from(start)) % DAY_MS;
        assert_eq!(timer(ticks, 0, start, Some(0.001)), Ok(want as f64 / 1000.0));
    }

    #[test]
    fn non_positive_accuracy_is_illegal_function_call() {
        assert_eq!(timer(1, 0, 0, Some(0.0)), Err(code::ILLEGAL_FUNCTION_CALL));
        assert_eq!(timer(1, 0, 0, Some(-1.0)), Err(code::ILLEGAL_FUNCTION_CALL));
    }
}
