//! The log of the jumps (`jumps.log`), and how times are written there.

use super::Syncer;
use crate::common::epoch_ms;

/// Track time (ms since 1970) as `HH:MM:SS UTC`.
pub(crate) fn utc_clock(ms: i64) -> String {
    let s = ms.div_euclid(1000);
    format!(
        "{:02}:{:02}:{:02} UTC",
        s.div_euclid(3600).rem_euclid(24),
        s.div_euclid(60).rem_euclid(60),
        s.rem_euclid(60)
    )
}

/// Video time (s) as `H:MM:SS.s`.
pub(super) fn video_clock(s: f64) -> String {
    let tenths = (s.max(0.0) * 10.0).round() as i64;
    format!("{}:{:02}:{:04.1}", tenths / 36_000, (tenths / 600) % 60, (tenths % 600) as f64 / 10.0)
}

pub(super) fn opt<T>(v: Option<T>, f: impl Fn(T) -> String) -> String {
    v.map_or_else(|| "?".to_string(), f)
}

/// The time in UTC for the log, without an extra package.
pub(crate) fn chrono_like_now() -> String {
    let ms = epoch_ms() as i64;
    let days = ms.div_euclid(86_400_000);
    // Civil date from days since 1970 (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {}", utc_clock(ms).replace(" UTC", " UTC (computer)"))
}

impl Syncer {
    /// Write the jump log to this file.
    pub fn set_log_path(&self, path: std::path::PathBuf) {
        *self.log_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
    }

    pub(super) fn note(&self, line: impl Into<String>) {
        self.trace.lock().unwrap_or_else(|e| e.into_inner()).push(line.into());
    }

    /// Writes out the lines of this jump (and to the console).
    pub(super) fn flush_trace(&self) {
        let lines = std::mem::take(&mut *self.trace.lock().unwrap_or_else(|e| e.into_inner()));
        if lines.is_empty() {
            return;
        }
        let text = lines.join("\n") + "\n\n";
        eprint!("{text}");
        let Some(path) = self.log_path.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
        // Do not grow endlessly: above 1 MB it starts again.
        let too_big = std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = std::fs::OpenOptions::new().create(true).append(!too_big).write(true).truncate(too_big).open(&path);
        if let Ok(mut f) = file {
            use std::io::Write;
            let _ = f.write_all(text.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_readable() {
        assert_eq!(utc_clock(1_783_263_600_000 + 3_723_000), "16:02:03 UTC");
        assert_eq!(video_clock(3723.45), "1:02:03.5");
        assert_eq!(video_clock(59.96), "0:01:00.0");
    }
}
