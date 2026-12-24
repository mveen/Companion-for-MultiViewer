//! Writes a crash of Companion itself to `crash.log`, next to `jumps.log`.
//!
//! In the release version a Rust panic stops the app at once (`panic = "abort"`), and the
//! macOS crash report then only says "abort() called". With this log it also says
//! where and why: file, line and message.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Above this size the log starts again.
const MAX_BYTES: u64 = 1_000_000;

/// The lines for one crash.
pub fn report(when: &str, thread: &str, message: &str, location: &str, backtrace: &str) -> String {
    format!(
        "=== {when} Companion crashed\n  thread: {thread}\n  where: {location}\n  why: {message}\n  backtrace:\n{backtrace}\n\n"
    )
}

/// Adds `text` to the log (or starts again if it is too large).
pub fn append(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let too_big = std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(!too_big)
        .write(true)
        .truncate(too_big)
        .open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// The message from a panic (usually a `&str` or `String`).
fn message_of(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_string())
}

/// Turns the handler on: first the log, then what Rust normally does.
pub fn install(path: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let text = report(
            &crate::sync::chrono_like_now(),
            thread.name().unwrap_or("unnamed"),
            &message_of(info),
            &info.location().map_or_else(|| "?".to_string(), |l| l.to_string()),
            &std::backtrace::Backtrace::force_capture().to_string(),
        );
        // Never cause a panic in the handler itself.
        let _ = append(&path, &text);
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_says_where_and_why() {
        let text = report("2026-12-10 16:27:43 UTC", "tokio-rt-worker", "index out of bounds", "src/pits.rs:415:40", "  0: x");
        assert!(text.contains("where: src/pits.rs:415:40"));
        assert!(text.contains("why: index out of bounds"));
        assert!(text.contains("thread: tokio-rt-worker"));
    }

    #[test]
    fn the_log_grows_and_starts_over_when_too_big() {
        let dir = std::env::temp_dir().join(format!("companion-panic-log-{}", std::process::id()));
        let path = dir.join("sub").join("crash.log");
        append(&path, "one\n").unwrap();
        append(&path, "two\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        append(&path, &"x".repeat(MAX_BYTES as usize + 1)).unwrap();
        append(&path, "fresh\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "fresh\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_panic_lands_in_the_log() {
        let dir = std::env::temp_dir().join(format!("companion-panic-hook-{}", std::process::id()));
        let path = dir.join("crash.log");
        install(path.clone());
        let result = std::thread::Builder::new()
            .name("test-worker".into())
            .spawn(|| {
                let list: Vec<u32> = Vec::new();
                let i = list.len() + 1;
                list[i]
            })
            .unwrap()
            .join();
        let _ = std::panic::take_hook();
        assert!(result.is_err());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("thread: test-worker"), "{text}");
        assert!(text.contains("index out of bounds"), "{text}");
        assert!(text.contains("src/panic_log.rs:"), "{text}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
