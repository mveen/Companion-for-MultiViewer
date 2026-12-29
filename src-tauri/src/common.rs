//! Small helpers that several parts use.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// This computer's clock, in ms since 1970.
pub fn epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A connection that gives up after `timeout`.
pub fn http_client(timeout: Duration) -> reqwest::Client {
    use rustls::crypto::{CryptoProvider, ring};
    if CryptoProvider::get_default().is_none() {
        // Fails only if another thread was just first, and then there is one too.
        #[allow(deprecated)] // As in hue.rs.
        let _ = ring::default_provider().install_default();
    }
    reqwest::Client::builder().timeout(timeout).build().expect("could not create the http client")
}

/// The name of a screen, to compare: capitals and extra spaces do not count.
pub fn normalise(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

/// Bytes as text, for a policy or a JSON file.
pub fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| (n << 8) | u32::from(part.get(i).copied().unwrap_or(0)));
        for i in 0..4 {
            let sign = SIGNS[(n >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= part.len() { sign } else { '=' });
        }
    }
    out
}

/// Rounds to thousandths, as in F1 timing.
pub fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The middle value, or halfway between the middle two.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let mid = v.len() / 2;
    let upper = *v.get(mid)?;
    Some(if v.len().is_multiple_of(2) { (v[mid - 1] + upper) / 2.0 } else { upper })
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
    fn the_median_is_the_middle_value() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[3.0, 1.0, 9.0]), Some(3.0));
        assert_eq!(median(&[4.0, 1.0, 9.0, 2.0]), Some(3.0));
    }

    #[test]
    fn bytes_become_base64() {
        assert_eq!([base64(b"M"), base64(b"Ma"), base64(b"Man")], ["TQ==", "TWE=", "TWFu"]);
    }

    #[test]
    fn screen_names_are_the_same_apart_from_capitals_and_spaces() {
        assert_eq!(normalise(" Lando  Norris "), "LANDO NORRIS");
    }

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
