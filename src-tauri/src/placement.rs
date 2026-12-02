//! Een venster een plek geven: het venster zelf is tijdens het plaatsen zichtbaar,
//! te slepen en van formaat te veranderen; met Esc laat de gebruiker het los.
//! De app onthoudt plek en grootte voor de volgende start.
//!
//! De rekenregels staan in `geometry.rs` (getest zonder Tauri); dit bestand
//! regelt alleen de vensters en het bewaren van het bestand.

use crate::geometry::{self, Rect, MIN_HEIGHT, MIN_WIDTH};

/// Absolute ondergrens bij het slepen (logische punten); een venster kiest zelf een hogere.
const FLOOR_WIDTH: f64 = 100.0;
const FLOOR_HEIGHT: f64 = 24.0;
use crate::windows;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

/// Plaats en grootte die de gebruiker koos (alleen overlay-vensters).
#[derive(Default)]
pub struct SavedGeometry(Mutex<BTreeMap<String, Rect>>);

fn lock(state: &SavedGeometry) -> MutexGuard<'_, BTreeMap<String, Rect>> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_file(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("geometry.json"))
}

fn write_file(app: &AppHandle, saved: &BTreeMap<String, Rect>) {
    let Some(path) = config_file(app) else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, geometry::serialize_saved(saved)) {
        eprintln!("[companion] could not save window positions: {e}");
    }
}

/// De schermen als rechthoeken in fysieke pixels.
fn monitor_rects(app: &AppHandle) -> Vec<Rect> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            Rect::new(
                m.position().x as f64,
                m.position().y as f64,
                m.size().width as f64,
                m.size().height as f64,
            )
        })
        .collect()
}

fn apply(window: &WebviewWindow, rect: Rect) -> Result<(), String> {
    window
        .set_size(PhysicalSize::new(rect.w.round() as u32, rect.h.round() as u32))
        .map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(rect.x.round() as i32, rect.y.round() as i32))
        .map_err(|e| e.to_string())
}

fn current_rect(window: &WebviewWindow) -> Result<Rect, String> {
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.inner_size().map_err(|e| e.to_string())?;
    Ok(Rect::new(
        pos.x as f64,
        pos.y as f64,
        size.width as f64,
        size.height as f64,
    ))
}

/// Bij het starten: zet de vensters terug waar de gebruiker ze eerder neerzette.
/// Een bewaarde plek die niet meer op een scherm valt wordt vergeten.
pub fn restore(app: &AppHandle) {
    let text = config_file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    let monitors = monitor_rects(app);
    let mut saved = geometry::parse_saved(&text);
    saved.retain(|label, rect| windows::is_overlay(label) && geometry::visible_enough(rect, &monitors));
    for (label, rect) in &saved {
        if let Some(window) = app.get_webview_window(label) {
            if let Err(e) = apply(&window, *rect) {
                eprintln!("[companion] could not restore window {label}: {e}");
            }
        }
    }
    *lock(&app.state::<SavedGeometry>()) = saved;
}

/// Heeft de gebruiker voor dit venster al een plek gekozen?
#[tauri::command]
pub fn overlay_placed(state: tauri::State<'_, SavedGeometry>, label: String) -> bool {
    lock(&state).contains_key(&label)
}

/// Plek en grootte van het aanroepende venster in logische punten (om mee te slepen).
#[tauri::command]
pub fn window_bounds(window: WebviewWindow) -> Result<[f64; 4], String> {
    if !windows::is_overlay(window.label()) {
        return Err(format!("unknown overlay window: {}", window.label()));
    }
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let rect = current_rect(&window)?;
    Ok([rect.x / scale, rect.y / scale, rect.w / scale, rect.h / scale])
}

/// Zet het aanroepende venster op deze plek en grootte (logische punten), tijdens
/// het slepen aan een rand of hoek. De grootte blijft binnen de grenzen van `geometry`.
#[tauri::command]
pub fn set_window_bounds(
    window: WebviewWindow,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    min_w: f64,
    min_h: f64,
) -> Result<(), String> {
    if !windows::is_overlay(window.label()) {
        return Err(format!("unknown overlay window: {}", window.label()));
    }
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let wanted = Rect::new(x * scale, y * scale, w * scale, h * scale);
    // Elk venster geeft zijn eigen minimum op; nooit kleiner dan de vaste ondergrens.
    let min_w = if min_w.is_finite() { min_w.max(FLOOR_WIDTH) } else { MIN_WIDTH };
    let min_h = if min_h.is_finite() { min_h.max(FLOOR_HEIGHT) } else { MIN_HEIGHT };
    let rect = geometry::clamp_rect(wanted, min_w * scale, min_h * scale)
        .ok_or_else(|| "invalid bounds".to_string())?;
    apply(&window, rect)
}

/// Bewaart de plek en grootte die een venster nu heeft.
fn save_current(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    let rect = current_rect(&window)?;
    let state = app.state::<SavedGeometry>();
    let snapshot = {
        let mut saved = lock(&state);
        saved.insert(label.to_string(), rect);
        saved.clone()
    };
    write_file(app, &snapshot);
    Ok(())
}

/// Welke vensters nu in de plaatsmodus staan. De Rust-kant houdt dit bij, niet de
/// webpagina: zo hangt het zichtbaar worden van het venster nergens van events af.
#[derive(Default)]
pub struct Placing(Mutex<BTreeSet<String>>);

fn placing_lock(state: &Placing) -> MutexGuard<'_, BTreeSet<String>> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Vertelt de pagina rechtstreeks (zonder events) en via een event dat de modus wisselde.
fn announce(app: &AppHandle, window: &WebviewWindow, label: &str, placing: bool) {
    let script = format!(
        "window.__companionPlacing = {placing}; \
         window.dispatchEvent(new CustomEvent('companion-placing', {{ detail: {placing} }}));"
    );
    if let Err(e) = window.eval(&script) {
        eprintln!("[companion] could not tell window {label} about placing mode: {e}");
    }
    let _ = app.emit("placing-changed", serde_json::json!({ "label": label, "placing": placing }));
}

/// Alle vensters die tussen meldingen onzichtbaar zijn laten klikken door, tot ze geplaatst worden.
pub fn lock_all(app: &AppHandle) {
    for label in windows::PLACEABLE {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_ignore_cursor_events(true);
        }
    }
}

/// Start de plaatsmodus: het venster verschijnt direct, zichtbaar, en blijft zo tot je het vastzet.
pub fn begin_placing(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    placing_lock(&app.state::<Placing>()).insert(label.to_string());
    window.show().map_err(|e| e.to_string())?;
    window.set_ignore_cursor_events(false).map_err(|e| e.to_string())?;
    let _ = window.set_focus();
    announce(app, &window, label, true);
    Ok(())
}

/// Zet de plaatsmodus van een venster aan of uit. Aan: het venster wordt getoond,
/// pakt muisklikken en krijgt het toetsenbord (voor Esc). Uit: plek en grootte worden
/// bewaard en het venster laat klikken weer door.
#[tauri::command]
pub fn set_placing(
    app: AppHandle,
    state: tauri::State<'_, Placing>,
    label: String,
    placing: bool,
) -> Result<(), String> {
    if !windows::is_placeable(&label) {
        return Err(format!("this window cannot be placed: {label}"));
    }
    if placing {
        return begin_placing(&app, &label);
    }
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    {
        let was = placing_lock(&state).remove(&label);
        window.set_ignore_cursor_events(true).map_err(|e| e.to_string())?;
        if was {
            if let Err(e) = save_current(&app, &label) {
                eprintln!("[companion] could not save window position: {e}");
            }
        }
    }
    announce(&app, &window, &label, false);
    Ok(())
}

/// Stopt de plaatsmodus als het venster wordt gesloten (en bewaart de plek).
pub fn end_placing(app: &AppHandle, label: &str) {
    let was = placing_lock(&app.state::<Placing>()).remove(label);
    if !was {
        return;
    }
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.set_ignore_cursor_events(true);
        let _ = save_current(app, label);
        announce(app, &window, label, false);
    }
}

/// Welke vensters staan nu in de plaatsmodus?
#[tauri::command]
pub fn placing_state(state: tauri::State<'_, Placing>) -> Vec<String> {
    placing_lock(&state).iter().cloned().collect()
}
