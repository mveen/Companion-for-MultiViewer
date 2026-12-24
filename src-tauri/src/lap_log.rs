//! Measurement log of the running lap time on the knockout board: `laptimer.log`, next to
//! `jumps.log`. For each sector and each lap it says what the running clock showed at the
//! moment that the official time arrived, so that we know how large the deviation is.

use std::path::PathBuf;
use std::sync::OnceLock;

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Where the log is stored; without a path `write` writes nothing.
pub fn set_path(path: PathBuf) {
    let _ = PATH.set(path);
}

/// Adds the lines (above 1 MB the log starts again).
pub fn write(lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let Some(path) = PATH.get() else { return };
    let text = lines.join("\n") + "\n";
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let too_big = std::fs::metadata(path).is_ok_and(|m| m.len() > 1_000_000);
    let file = std::fs::OpenOptions::new().create(true).append(!too_big).write(true).truncate(too_big).open(path);
    if let Ok(mut f) = file {
        use std::io::Write;
        let _ = f.write_all(text.as_bytes());
    }
}
