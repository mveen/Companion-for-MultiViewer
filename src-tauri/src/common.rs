//! Small helpers that several parts use.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// This computer's clock, in ms since 1970.
pub fn epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A connection that gives up after `timeout`.
pub fn http_client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder().timeout(timeout).build().expect("could not create the http client")
}

/// Time as seconds since 1970, from `2026-08-23T15:33:47(.123)(Z)`.
/// Only for measuring differences; the time zone does not matter.
pub fn utc_seconds(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches('Z');
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: i64 = d.next()?.parse().ok()?;
    let day: i64 = d.next()?.parse().ok()?;
    if d.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut t = time.split(':');
    let hours: f64 = t.next()?.parse().ok()?;
    let minutes: f64 = t.next()?.parse().ok()?;
    let seconds: f64 = t.next()?.parse().ok()?;
    if t.next().is_some() {
        return None;
    }
    // Days since 1970 (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as f64 * 86_400.0 + hours * 3_600.0 + minutes * 60.0 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_parsed_to_seconds() {
        assert_eq!(utc_seconds("1970-01-01T00:00:00"), Some(0.0));
        assert_eq!(utc_seconds("1970-01-02T00:00:01Z"), Some(86_401.0));
        assert_eq!(utc_seconds("2026-08-23T15:33:47"), Some(1_787_499_227.0));
        assert_eq!(utc_seconds("2026-08-23T15:33:47.250Z"), Some(1_787_499_227.25));
        // Difference across midnight and the end of a month.
        let a = utc_seconds("2026-02-28T23:59:59").unwrap();
        let b = utc_seconds("2026-03-01T00:00:01").unwrap();
        assert_eq!(b - a, 2.0);
        let c = utc_seconds("2028-02-28T23:59:59").unwrap();
        let d = utc_seconds("2028-03-01T00:00:01").unwrap();
        assert_eq!(d - c, 2.0 + 86_400.0); // 2028 is a leap year
        for bad in ["", "kapot", "2026-08-23", "2026-13-01T00:00:00", "2026-08-23T15:33", "x-y-zT1:2:3"] {
            assert_eq!(utc_seconds(bad), None, "{bad}");
        }
    }
}
