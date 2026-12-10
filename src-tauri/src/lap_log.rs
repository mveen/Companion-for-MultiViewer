//! Meetlogboek van de lopende rondetijd op het afvalbord: `laptimer.log`, naast
//! `jumps.log`. Per sector en per ronde staat erin wat de lopende klok aangaf op het
//! moment dat de officiële tijd binnenkwam, zodat we weten hoe groot de afwijking is.

use std::path::PathBuf;
use std::sync::OnceLock;

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Waar het logboek komt; zonder pad schrijft `write` niets weg.
pub fn set_path(path: PathBuf) {
    let _ = PATH.set(path);
}

/// Voegt de regels toe (boven 1 MB begint het logboek opnieuw).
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
