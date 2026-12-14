//! Groter en kleiner maken van het configuratievenster, zoals in MultiViewer:
//! Cmd+= (Zoom In), Cmd+- (Zoom Out) en Cmd+0 (Actual Size) in het menu View.
//!
//! Alleen het configuratievenster zoomt mee. De overlays hebben hun eigen
//! tekstgrootte (groeit mee met het venster of vast), en een zoom daar zou die
//! berekening verstoren. De gekozen zoom blijft bewaard in `zoom.json`.

use crate::{storage, windows};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Dezelfde stappen als in een webbrowser.
const STEPS: [f64; 11] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
pub const ACTUAL: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    In,
    Out,
    Reset,
}

/// De volgende zoomstap. Een waarde tussen twee stappen in gaat naar de
/// eerstvolgende stap in die richting; aan het eind blijft hij staan.
pub fn next(current: f64, change: Change) -> f64 {
    const EPS: f64 = 1e-6;
    match change {
        Change::Reset => ACTUAL,
        Change::In => STEPS
            .iter()
            .copied()
            .find(|s| *s > current + EPS)
            .unwrap_or(STEPS[STEPS.len() - 1]),
        Change::Out => STEPS
            .iter()
            .rev()
            .copied()
            .find(|s| *s < current - EPS)
            .unwrap_or(STEPS[0]),
    }
}

/// Leest de bewaarde zoom. Een kapot of vreemd bestand geeft gewoon 100%.
pub fn parse(text: &str) -> f64 {
    let value = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("config").and_then(|z| z.as_f64()));
    match value {
        Some(z) if z.is_finite() && (STEPS[0]..=STEPS[STEPS.len() - 1]).contains(&z) => z,
        _ => ACTUAL,
    }
}

pub fn serialize(zoom: f64) -> String {
    serde_json::json!({ "config": zoom }).to_string()
}

fn file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("zoom.json"))
}

fn saved(app: &AppHandle) -> f64 {
    file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| parse(&text))
        .unwrap_or(ACTUAL)
}

fn set(app: &AppHandle, zoom: f64) {
    let Some(window) = app.get_webview_window(windows::CONFIG) else { return };
    if let Err(e) = window.set_zoom(zoom) {
        eprintln!("[companion] could not zoom the configuration window: {e}");
    }
}

/// Bij het starten: de bewaarde zoom terugzetten.
pub fn restore(app: &AppHandle) {
    let zoom = saved(app);
    if (zoom - ACTUAL).abs() > 1e-6 {
        set(app, zoom);
    }
}

/// Na het terugzetten van een backup: de bewaarde zoom, ook als die 100% is.
pub fn reapply(app: &AppHandle) {
    set(app, saved(app));
}

/// Een menuregel uit View: zoom aanpassen en bewaren.
pub fn change(app: &AppHandle, change: Change) {
    let zoom = next(saved(app), change);
    set(app, zoom);
    let Some(path) = file(app) else { return };
    if let Err(e) = storage::write_atomic(&path, &serialize(zoom)) {
        eprintln!("[companion] could not save the zoom: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_up_and_down_like_a_browser() {
        assert_eq!(next(1.0, Change::In), 1.1);
        assert_eq!(next(1.1, Change::In), 1.25);
        assert_eq!(next(1.0, Change::Out), 0.9);
        assert_eq!(next(0.9, Change::Out), 0.8);
        assert_eq!(next(1.75, Change::Reset), 1.0);
    }

    #[test]
    fn stops_at_the_ends() {
        assert_eq!(next(2.0, Change::In), 2.0);
        assert_eq!(next(0.5, Change::Out), 0.5);
    }

    #[test]
    fn a_value_between_steps_goes_to_the_nearest_step_in_that_direction() {
        assert_eq!(next(1.2, Change::In), 1.25);
        assert_eq!(next(1.2, Change::Out), 1.1);
    }

    #[test]
    fn reads_back_what_it_writes() {
        assert_eq!(parse(&serialize(1.25)), 1.25);
    }

    #[test]
    fn a_broken_or_odd_file_means_actual_size() {
        assert_eq!(parse(""), 1.0);
        assert_eq!(parse("{"), 1.0);
        assert_eq!(parse(r#"{"config":"big"}"#), 1.0);
        assert_eq!(parse(r#"{"config":40}"#), 1.0);
        assert_eq!(parse(r#"{"config":0}"#), 1.0);
    }
}
