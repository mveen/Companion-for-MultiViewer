//! What only the core can read for a problem report: the version of macOS and the last
//! part of the logs. The page decides what of it may be shown (`src/lib/problemReport.ts` and
//! `src/lib/reportLogs.ts`) and copies it; nothing is written or sent here.

use serde::Serialize;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use tauri::{AppHandle, Manager};

/// At most this much from the end of each log: more than ever fits in a report.
const TAIL_BYTES: u64 = 64 * 1024;

/// A small text file of macOS itself, so no program or extra package is needed.
const SYSTEM_VERSION: &str = "/System/Library/CoreServices/SystemVersion.plist";

/// The logs as they are. A log that does not exist (yet) is empty.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "ReportLogs"))]
pub struct Logs {
    crash: String,
    jumps: String,
    laptimer: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReportData {
    /// "26.1 (25B78)"; `None` if macOS does not say.
    mac_os: Option<String>,
    /// "aarch64" (Apple silicon) or "x86_64".
    processor: &'static str,
    logs: Logs,
}

/// The value of one key in a simple property list.
fn plist_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let rest = text.split_once(&format!("<key>{key}</key>"))?.1;
    let value = rest.trim_start().strip_prefix("<string>")?.split_once("</string>")?.0;
    let plain = !value.is_empty() && value.len() <= 20 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    plain.then_some(value)
}

fn mac_version(plist: &str) -> Option<String> {
    let version = plist_value(plist, "ProductVersion")?;
    Some(match plist_value(plist, "ProductBuildVersion") {
        Some(build) => format!("{version} ({build})"),
        None => version.to_string(),
    })
}

/// The last whole lines of a file, at most `max` bytes.
fn tail(path: &Path, max: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let skipped = file.metadata()?.len().saturating_sub(max);
    file.seek(SeekFrom::Start(skipped))?;
    let mut bytes = Vec::new();
    // The log can grow while we read.
    file.take(max).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(match text.split_once('\n') {
        Some((_, whole)) if skipped > 0 => whole.to_string(),
        None if skipped > 0 => String::new(),
        _ => text.into_owned(),
    })
}

#[tauri::command]
pub async fn problem_report_data(app: AppHandle) -> ReportData {
    let logs = app.path().app_log_dir().map_or_else(
        |_| Logs::default(),
        |dir| {
            let read = |path: &Path| tail(path, TAIL_BYTES).unwrap_or_default();
            Logs {
                crash: read(&dir.join("crash.log")),
                jumps: read(&dir.join("jumps.log")),
                laptimer: read(&dir.join("laptimer.log")),
            }
        },
    );
    ReportData {
        mac_os: std::fs::read_to_string(SYSTEM_VERSION).ok().and_then(|text| mac_version(&text)),
        processor: std::env::consts::ARCH,
        logs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_comes_from_the_file_of_macos() {
        let plist = "<dict>\n\t<key>ProductBuildVersion</key>\n\t<string>25B78</string>\n\t<key>ProductName</key>\n\t<string>macOS</string>\n\t<key>ProductVersion</key>\n\t<string>26.1</string>\n</dict>";
        assert_eq!(mac_version(plist).as_deref(), Some("26.1 (25B78)"));
        assert_eq!(mac_version("<key>ProductVersion</key><string>15.7.2</string>").as_deref(), Some("15.7.2"));
        assert_eq!(mac_version(""), None);
        assert_eq!(mac_version("<key>ProductVersion</key><string>/Users/someone</string>"), None);
    }

    #[test]
    fn only_the_last_whole_lines_of_a_log_are_read() {
        let dir = std::env::temp_dir().join(format!("companion-report-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        std::fs::write(&path, "first line\nsecond line\nthird line\n").unwrap();
        assert_eq!(tail(&path, 1000).unwrap(), "first line\nsecond line\nthird line\n");
        assert_eq!(tail(&path, 15).unwrap(), "third line\n");
        assert_eq!(tail(&path, 4).unwrap(), "");
        // Cut in the middle of a character: no error, and the damaged line is left out.
        std::fs::write(&path, "één\ntwee\n").unwrap();
        assert_eq!(tail(&path, 9).unwrap(), "twee\n");
        assert!(tail(&dir.join("missing.txt"), 10).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
