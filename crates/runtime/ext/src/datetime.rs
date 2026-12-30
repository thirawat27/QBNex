//! Date and time: Unix milliseconds (UTC) as the single representation,
//! ISO 8601 / RFC 3339 text, strftime-like formatting and parsing, local
//! time through the operating system's time zone.

use jiff::civil::{DateTime, Time};
use jiff::fmt::strtime::{self, BrokenDownTime};
use jiff::fmt::temporal::Pieces;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};
use jiff::{SignedDuration, Timestamp, ZonedDateTime};

/// Current time in milliseconds since 1970-01-01T00:00:00Z.
pub fn now_ms() -> f64 {
    Timestamp::now().as_millisecond() as f64
}

const EPOCH: DateTime = DateTime::constant(1970, 1, 1, 0, 0, 0, 0);

/// The UTC calendar time of `ms`; `None` when it is not finite or outside the
/// years -9999 ..= 9999.
fn civil_utc(ms: f64) -> Option<DateTime> {
    if !ms.is_finite() {
        return None;
    }
    EPOCH.checked_add(SignedDuration::from_millis(ms.floor() as i64)).ok()
}

/// `ms` as an instant; `None` when it is not finite or outside jiff's range, which
/// ends about a day inside the years -9999 ..= 9999 (see [`civil_utc`]).
fn utc(ms: f64) -> Option<Timestamp> {
    if !ms.is_finite() {
        return None;
    }
    Timestamp::from_millisecond(ms.floor() as i64).ok()
}

fn zone(local: bool) -> TimeZone {
    if local { TimeZone::system() } else { TimeZone::UTC }
}

/// Offset of local time from UTC at `ms`, in seconds (east positive).
pub fn local_offset_seconds(ms: f64) -> Option<i32> {
    utc(ms).map(|t| TimeZone::system().to_offset(t).seconds())
}

fn zoned(ms: f64, local: bool) -> Option<ZonedDateTime> {
    Some(utc(ms)?.to_zoned_datetime(zone(local)))
}

/// The calendar time of `ms`, UTC or local.
fn civil(ms: f64, local: bool) -> Option<DateTime> {
    if local { zoned(ms, true).map(|t| t.datetime()) } else { civil_utc(ms) }
}

/// `ms` ready to be written as text.
fn broken_down(ms: f64, local: bool) -> Option<BrokenDownTime> {
    if let Some(t) = zoned(ms, local) {
        return Some(BrokenDownTime::from(&t));
    }
    let mut t = BrokenDownTime::from(civil(ms, local)?);
    t.set_offset(Some(Offset::UTC));
    Some(t)
}

/// ISO 8601 text with milliseconds: `2024-03-05T07:08:09.010Z` (UTC) or
/// `2024-03-05T14:08:09.010+07:00` (local).
pub fn iso(ms: f64, local: bool) -> Option<String> {
    let t = broken_down(ms, local)?;
    let year = t.year()?;
    // ISO 8601 writes a year before 0 with a sign and six digits (as JavaScript does)
    let year = if year < 0 { format!("-{:06}", -i32::from(year)) } else { format!("{year:04}") };
    strtime::format(if local { "-%m-%dT%H:%M:%S%.3f%:z" } else { "-%m-%dT%H:%M:%S%.3fZ" }, t).ok().map(|rest| year + &rest)
}

/// strftime-like formatting (`%Y-%m-%d %H:%M:%S`, `%A`, `%B`, `%j`, `%3f`,
/// `%z`, `%%`, ...). `Err` for an invalid format.
pub fn format(ms: f64, fmt: &str, local: bool) -> Result<String, String> {
    let t = broken_down(ms, local).ok_or("time out of range")?;
    strtime::format(epoch_seconds(fmt, ms), t).map_err(|_| format!("invalid format: {fmt}"))
}

/// `fmt` with its `%s` filled in: the whole second `ms` lies in, also before 1970 (-1.5 s
/// is in second -2, whose `%S` is 58; the formatter rounds towards zero).
fn epoch_seconds(fmt: &str, ms: f64) -> String {
    let mut out = String::with_capacity(fmt.len());
    let mut chars = fmt.chars();
    while let Some(c) = chars.next() {
        match (c, chars.as_str().chars().next()) {
            ('%', Some('s')) => {
                chars.next();
                out.push_str(&format!("{}", (ms / 1000.0).floor()));
            }
            ('%', Some(next)) => {
                chars.next();
                out.extend(['%', next]);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Parses text. With an empty `fmt`: RFC 3339 / ISO 8601 (with offset, or
/// `Z`; without an offset the time is UTC, or local with `local`), a plain
/// date `2024-03-05` (midnight) also works. Otherwise `fmt` is a strftime
/// pattern (a pattern without an offset reads UTC or local time).
pub fn parse(text: &str, fmt: &str, local: bool) -> Result<f64, String> {
    let text = text.trim();
    let civil = if fmt.is_empty() {
        if let Ok(t) = text.parse::<Timestamp>() {
            return Ok(floor_ms(t.as_nanosecond()));
        }
        // a time with an offset past the range of `Timestamp`
        if let Ok(pieces) = Pieces::parse(text)
            && let Some(offset) = pieces.to_numeric_offset()
        {
            return at_offset(pieces.date().to_datetime(pieces.time().unwrap_or(Time::midnight())), offset).ok_or_else(|| format!("time out of range: {text}"));
        }
        text.parse::<DateTime>().map_err(|_| format!("not an ISO 8601 date/time: {text}"))?
    } else {
        let parts = strtime::parse(fmt, text).map_err(|e| format!("{e}: {text}"))?;
        if let Ok(t) = parts.to_timestamp() {
            return Ok(floor_ms(t.as_nanosecond()));
        }
        let date = parts.to_date().map_err(|e| format!("{e}: {text}"))?;
        // what the pattern leaves out is 0, as an hour without minutes already is
        let time = parts.to_time().or_else(|_| {
            Time::new(parts.hour().unwrap_or(0), parts.minute().unwrap_or(0), parts.second().unwrap_or(0), parts.subsec_nanosecond().unwrap_or(0))
        });
        let civil = date.to_datetime(time.map_err(|e| format!("{e}: {text}"))?);
        if let Some(offset) = parts.offset() {
            return at_offset(civil, offset).ok_or_else(|| format!("time out of range: {text}"));
        }
        civil
    };
    to_ms(civil, local)
}

/// The time a clock `offset` ahead of UTC shows as `civil`. None past the years there are.
fn at_offset(civil: DateTime, offset: Offset) -> Option<f64> {
    let utc = civil.checked_sub(SignedDuration::from_secs(offset.seconds().into())).ok()?;
    to_ms(utc, false).ok()
}

/// The whole millisecond a time lies in, also before 1970.
fn floor_ms(nanoseconds: i128) -> f64 {
    nanoseconds.div_euclid(1_000_000) as f64
}

fn to_ms(dt: DateTime, local: bool) -> Result<f64, String> {
    if !local {
        return Ok(floor_ms(dt.duration_since(EPOCH).as_nanos()));
    }
    let zone = zone(local);
    let t = zone.to_ambiguous_timestamp(dt);
    // The earlier of two candidates in a DST overlap, an error in a gap.
    if matches!(t.offset(), AmbiguousOffset::Gap { .. }) {
        return Err("time does not exist in the local time zone".into());
    }
    t.earlier().map(|t| floor_ms(t.as_nanosecond())).map_err(|e| e.to_string())
}

/// Builds a time from calendar parts (month 1-12). Out-of-range parts are
/// an error (no rolling over).
#[allow(clippy::too_many_arguments)]
pub fn make(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32, millis: u32, local: bool) -> Result<f64, String> {
    let bad = || format!("invalid date/time {year}-{month}-{day} {hour}:{minute}:{second}.{millis}");
    let small = |v: u32| i8::try_from(v).map_err(|_| bad());
    let year = i16::try_from(year).map_err(|_| bad())?;
    let nanos = i32::try_from(millis).ok().and_then(|m| m.checked_mul(1_000_000)).ok_or_else(bad)?;
    let dt = DateTime::new(year, small(month)?, small(day)?, small(hour)?, small(minute)?, small(second)?, nanos).map_err(|_| bad())?;
    to_ms(dt, local)
}

/// Calendar parts, numbered as in the export interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Year = 1,
    Month = 2,
    Day = 3,
    Hour = 4,
    Minute = 5,
    Second = 6,
    Millisecond = 7,
    /// 0 = Sunday ... 6 = Saturday.
    Weekday = 8,
    /// 1 ..= 366.
    YearDay = 9,
    /// ISO 8601 week number.
    IsoWeek = 10,
}

impl Part {
    pub fn from_code(c: i32) -> Option<Self> {
        use Part::*;
        Some(match c {
            1 => Year,
            2 => Month,
            3 => Day,
            4 => Hour,
            5 => Minute,
            6 => Second,
            7 => Millisecond,
            8 => Weekday,
            9 => YearDay,
            10 => IsoWeek,
            _ => return None,
        })
    }
}

/// One calendar part of `ms` (UTC or local).
pub fn part(ms: f64, p: Part, local: bool) -> Option<i64> {
    let t = civil(ms, local)?;
    Some(match p {
        Part::Year => i64::from(t.year()),
        Part::Month => i64::from(t.month()),
        Part::Day => i64::from(t.day()),
        Part::Hour => i64::from(t.hour()),
        Part::Minute => i64::from(t.minute()),
        Part::Second => i64::from(t.second()),
        Part::Millisecond => i64::from(t.millisecond()),
        Part::Weekday => i64::from(t.weekday().to_sunday_zero_offset()),
        Part::YearDay => i64::from(t.day_of_year()),
        Part::IsoWeek => i64::from(t.iso_week_date().week()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: f64 = 1_709_622_489_010.0; // 2024-03-05T07:08:09.010Z (Tuesday)

    #[test]
    fn iso_format_parts() {
        assert_eq!(iso(T, false).unwrap(), "2024-03-05T07:08:09.010Z");
        assert_eq!(iso(-1.0, false).unwrap(), "1969-12-31T23:59:59.999Z");
        assert_eq!(format(T, "%A %d %B %Y, %H:%M:%S.%3f day %j week %V %%", false).unwrap(), "Tuesday 05 March 2024, 07:08:09.010 day 065 week 10 %");
        assert!(format(T, "%v", false).is_err());
        assert!(format(T, "abc%", false).is_err());
        assert_eq!(part(T, Part::Weekday, false), Some(2));
        assert_eq!(part(T, Part::YearDay, false), Some(65));
        assert_eq!(part(T, Part::Millisecond, false), Some(10));
        assert_eq!(part(f64::NAN, Part::Year, false), None);
        assert!(iso(T, true).is_some());
        assert!(local_offset_seconds(T).is_some());
    }

    /// Every format code the standard library documents (compiler/stdlib/datetime.bas).
    #[test]
    fn documented_format_codes() {
        let f = |s: &str| format(T, s, false).unwrap();
        assert_eq!(f("%Y-%m-%d %H %I %M %S %3f %p"), "2024-03-05 07 07 08 09 010 AM");
        assert_eq!(f("%A %a %B %b %j %V"), "Tuesday Tue March Mar 065 10");
        assert_eq!(f("%z %:z %s"), "+0000 +00:00 1709622489");
        assert_eq!(f("%F %T %%"), "2024-03-05 07:08:09 %");
        assert_eq!(format(T + 12.0 * 3_600_000.0, "%I %p", false).unwrap(), "07 PM");
        // the representable years are -9999 ..= 9999
        assert_eq!(iso(1e18, false), None);
    }

    /// "No end date" is written as the last day of 9999, which is past jiff's `Timestamp`.
    #[test]
    fn the_last_day_of_9999() {
        let last = 253_402_300_799_999.0;
        assert_eq!(make(9999, 12, 31, 23, 59, 59, 999, false), Ok(last));
        assert_eq!(make(9999, 12, 31, 0, 0, 0, 0, false), Ok(last - 86_399_999.0));
        assert_eq!(parse("9999-12-31", "", false), Ok(last - 86_399_999.0));
        assert_eq!(parse("9999-12-31T23:59:59.999Z", "", false), Ok(last));
        assert_eq!(parse("9999-12-31T23:59:59.999+07:00", "", false), Ok(last - 7.0 * 3_600_000.0));
        assert!(parse("9999-12-31T23:59:59-07:00", "", false).is_err());
        assert_eq!(parse("31/12/9999", "%d/%m/%Y", false), Ok(last - 86_399_999.0));
        assert_eq!(iso(last, false).unwrap(), "9999-12-31T23:59:59.999Z");
        assert_eq!(format(last, "%F %T %A %j %V %z %:z", false).unwrap(), "9999-12-31 23:59:59 Friday 365 52 +0000 +00:00");
        assert_eq!((part(last, Part::Year, false), part(last, Part::Weekday, false), part(last, Part::Millisecond, false)), (Some(9999), Some(5), Some(999)));
        assert_eq!((iso(last + 1.0, false), part(last + 1.0, Part::Year, false)), (None, None));
        let first = make(-9999, 1, 1, 0, 0, 0, 0, false).unwrap();
        assert_eq!((part(first, Part::Year, false), part(first - 1.0, Part::Year, false)), (Some(-9999), None));
    }

    #[test]
    fn parse_and_make() {
        assert_eq!(parse("2024-03-05T07:08:09.010Z", "", false), Ok(T));
        assert_eq!(parse("2024-03-05T14:08:09.010+07:00", "", false), Ok(T));
        assert_eq!(parse("2024-03-05 07:08:09.010", "", false), Ok(T));
        assert_eq!(parse("2024-03-05T07:08", "", false), Ok(T - 9_010.0));
        assert_eq!(parse("2024-03-05", "", false), Ok(1_709_596_800_000.0));
        assert_eq!(parse("05/03/2024 07:08", "%d/%m/%Y %H:%M", false), Ok(1_709_622_480_000.0));
        assert_eq!(parse("05.03.2024", "%d.%m.%Y", false), Ok(1_709_596_800_000.0));
        assert_eq!(parse("05.03.2024 14:08 +0700", "%d.%m.%Y %H:%M %z", false), Ok(1_709_622_480_000.0));
        // the offset counts also where the time is put together from its parts
        assert_eq!(parse("05.03.2024 30 +0700", "%d.%m.%Y %M %z", false), Ok(1_709_596_800_000.0 + 1_800_000.0 - 7.0 * 3_600_000.0));
        // before 1970 a time lies in the millisecond that began before it, too
        assert_eq!(parse("1969-12-31T23:59:59.9999Z", "", false), Ok(-1.0));
        assert_eq!(parse("1969-12-31T23:59:59.9999", "", false), Ok(-1.0));
        assert!(parse("yesterday", "", false).is_err());
        assert!(parse("31.02.2024", "%d.%m.%Y", false).is_err());
        // a time that was read is used or refused, never left out
        assert_eq!(parse("05/03/2024 30", "%d/%m/%Y %M", false), Ok(1_709_596_800_000.0 + 1_800_000.0));
        assert_eq!(parse("05/03/2024 09", "%d/%m/%Y %S", false), Ok(1_709_596_800_000.0 + 9_000.0));
        assert_eq!(parse("05/03/2024 07", "%d/%m/%Y %H", false), Ok(1_709_596_800_000.0 + 7.0 * 3_600_000.0));
        assert_eq!(make(2024, 3, 5, 7, 8, 9, 10, false), Ok(T));
        assert_eq!(make(1900, 1, 1, 0, 0, 0, 0, false), Ok(-2_208_988_800_000.0));
        assert!(make(2023, 2, 29, 0, 0, 0, 0, false).is_err());
        assert!(make(2024, 3, 5, 7, 8, 9, 1000, false).is_err());
        let local = make(2024, 3, 5, 7, 8, 9, 10, true).unwrap();
        assert_eq!(local + f64::from(local_offset_seconds(local).unwrap()) * 1000.0, T);
    }
}