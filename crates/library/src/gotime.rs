//! Go time.Time as stored in steps.json (RFC 3339 with nanoseconds, local offset) and file
//! modification times in nanoseconds.

use std::fs;
use std::time::UNIX_EPOCH;

use chrono::{DateTime, FixedOffset, Local, NaiveDate, Timelike};
use serde::{Deserialize, Deserializer};

pub type Time = DateTime<FixedOffset>;

/// time.Now() in the local zone.
pub fn now() -> Time {
    Local::now().fixed_offset()
}

/// The zero time.Time (0001-01-01T00:00:00Z).
pub fn zero() -> Time {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
        .fixed_offset()
}

/// Nanoseconds since the Unix epoch.
pub fn nanos(t: &Time) -> i128 {
    t.timestamp() as i128 * 1_000_000_000 + t.nanosecond() as i128
}

/// ModTime().UnixNano() of a file.
pub fn mtime_nanos(md: &fs::Metadata) -> i128 {
    match md.modified() {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_nanos() as i128,
            Err(e) => -(e.duration().as_nanos() as i128),
        },
        Err(_) => 0,
    }
}

/// time.RFC3339Nano formatting (trailing zeros of the fraction dropped, Z for offset 0).
pub fn format_rfc3339_nano(t: &Time) -> String {
    let mut s = t.format("%Y-%m-%dT%H:%M:%S").to_string();
    let ns = t.nanosecond() % 1_000_000_000;
    if ns != 0 {
        let frac = format!("{ns:09}");
        s.push('.');
        s.push_str(frac.trim_end_matches('0'));
    }
    let off = t.offset().local_minus_utc();
    if off == 0 {
        s.push('Z');
    } else {
        let sign = if off < 0 { '-' } else { '+' };
        let a = off.abs();
        s.push_str(&format!("{sign}{:02}:{:02}", a / 3600, a % 3600 / 60));
    }
    s
}

pub mod serde_time {
    use super::*;
    use serde::Serializer;

    pub fn serialize<S: Serializer>(t: &Time, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format_rfc3339_nano(t))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Time, D::Error> {
        // Go: null leaves the zero time
        match Option::<String>::deserialize(d)? {
            None => Ok(zero()),
            Some(s) => DateTime::parse_from_rfc3339(&s).map_err(serde::de::Error::custom),
        }
    }
}

/// Go decodes null into a non-pointer field as "no change" (zero value).
pub fn null_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_nano_like_go() {
        let t = DateTime::parse_from_rfc3339("2026-12-16T10:11:12.120000000+01:00").unwrap();
        assert_eq!(format_rfc3339_nano(&t), "2026-12-16T10:11:12.12+01:00");
        let t = DateTime::parse_from_rfc3339("2026-12-16T10:11:12Z").unwrap();
        assert_eq!(format_rfc3339_nano(&t), "2026-12-16T10:11:12Z");
        assert_eq!(format_rfc3339_nano(&zero()), "0001-01-01T00:00:00Z");
        let t = DateTime::parse_from_rfc3339("2026-01-02T03:04:05.000000001-05:30").unwrap();
        assert_eq!(format_rfc3339_nano(&t), "2026-01-02T03:04:05.000000001-05:30");
    }
}
