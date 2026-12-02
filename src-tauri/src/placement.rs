//! Een venster een plek geven: het venster zelf is tijdens het plaatsen zichtbaar,
//! te slepen en van formaat te veranderen; met Esc laat de gebruiker het los.
//! De app onthoudt plek en grootte voor de volgende start.
//!
//! De rekenregels staan in `geometry.rs` (getest zonder Tauri); dit bestand
//! regelt alleen de vensters en het bewaren van het bestand.

use crate::geometry::{self, Rect, MIN_HEIGHT, MIN_WIDTH};
use crate::windows;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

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
) -> Result<(), String> {
    if !windows::is_overlay(window.label()) {
        return Err(format!("unknown overlay window: {}", window.label()));
    }
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let wanted = Rect::new(x * scale, y * scale, w * scale, h * scale);
    let rect = geometry::clamp_rect(wanted, MIN_WIDTH * scale, MIN_HEIGHT * scale)
        .ok_or_else(|| "invalid bounds".to_string())?;
    apply(&window, rect)
}

/// Bewaart de plek en grootte die een venster nu heeft (na verplaatsen in de positiemodus).
#[tauri::command]
pub fn save_overlay_geometry(
    app: AppHandle,
    state: tauri::State<'_, SavedGeometry>,
    label: String,
) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    let rect = current_rect(&window)?;
    let snapshot = {
        let mut saved = lock(&state);
        saved.insert(label, rect);
        saved.clone()
    };
    write_file(&app, &snapshot);
    Ok(())
}
