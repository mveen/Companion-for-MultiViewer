//! Een venster een plek geven: een doorzichtige laag over elk scherm waarop de
//! gebruiker met de muis een rechthoek trekt (zoals bij een schermafbeelding).
//! Het venster krijgt daarna die plek en grootte, en de app onthoudt dat.
//!
//! De rekenregels staan in `geometry.rs` (getest zonder Tauri); dit bestand
//! regelt alleen de vensters en het bewaren van het bestand.

use crate::geometry::{self, Rect, MIN_HEIGHT, MIN_WIDTH};
use crate::windows;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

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

fn close_pickers(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if windows::is_picker(&label) {
            let _ = window.close();
        }
    }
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

/// Toont over elk scherm een doorzichtige laag om een rechthoek op te trekken.
#[tauri::command]
pub async fn start_region_select(app: AppHandle) -> Result<(), String> {
    if app.webview_windows().keys().any(|label| windows::is_picker(label)) {
        return Ok(());
    }
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    if monitors.is_empty() {
        return Err("no screen found".to_string());
    }
    for (index, monitor) in monitors.iter().enumerate() {
        let label = format!("{}{index}", windows::PICKER_PREFIX);
        let window = WebviewWindowBuilder::new(&app, label, WebviewUrl::App("picker".into()))
            .title("Choose area")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(index == 0)
            .build()
            .map_err(|e| e.to_string())?;
        let rect = Rect::new(
            monitor.position().x as f64,
            monitor.position().y as f64,
            monitor.size().width as f64,
            monitor.size().height as f64,
        );
        apply(&window, rect)?;
    }
    Ok(())
}

/// De gebruiker liet los: `x`, `y`, `w` en `h` zijn de getrokken rechthoek in
/// het venster van de laag (CSS-pixels). Het gekozen venster krijgt die plek.
#[tauri::command]
pub fn finish_region_select(
    app: AppHandle,
    window: WebviewWindow,
    state: tauri::State<'_, SavedGeometry>,
    label: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    let target = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let origin = window.outer_position().map_err(|e| e.to_string())?;
    let drawn = Rect::new(
        origin.x as f64 + x * scale,
        origin.y as f64 + y * scale,
        w * scale,
        h * scale,
    );
    let rect = geometry::clamp_rect(drawn, MIN_WIDTH * scale, MIN_HEIGHT * scale)
        .ok_or_else(|| "invalid area".to_string())?;

    apply(&target, rect)?;
    target.show().map_err(|e| e.to_string())?;

    let snapshot = {
        let mut saved = lock(&state);
        saved.insert(label.clone(), rect);
        saved.clone()
    };
    write_file(&app, &snapshot);

    close_pickers(&app);
    let _ = app.emit("overlay-placed", label);
    Ok(())
}

/// Sluit de lagen zonder iets te veranderen.
#[tauri::command]
pub fn cancel_region_select(app: AppHandle) {
    close_pickers(&app);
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
