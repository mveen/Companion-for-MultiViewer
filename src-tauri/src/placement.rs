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
use crate::{storage, windows};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow};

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
        // Het oude `geometry.json` bevatte pixels die per scherm anders telden en
        // na herstellen verkeerde maten gaven; dat lezen we bewust niet meer.
        .map(|dir| dir.join("window-positions.json"))
}

fn write_file(app: &AppHandle, saved: &BTreeMap<String, Rect>) {
    let Some(path) = config_file(app) else { return };
    if let Err(e) = crate::storage::write_atomic(&path, &geometry::serialize_saved(saved)) {
        eprintln!("[companion] could not save window positions: {e}");
    }
}

/// De schermen als rechthoeken in logische punten.
pub(crate) fn monitor_rects(app: &AppHandle) -> Vec<Rect> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let pixels = Rect::new(
                m.position().x as f64,
                m.position().y as f64,
                m.size().width as f64,
                m.size().height as f64,
            );
            geometry::to_logical(pixels, m.scale_factor())
        })
        .collect()
}

/// Het actieve scherm: dat waar de muisaanwijzer nu staat.
fn active_monitor(app: &AppHandle) -> Option<Rect> {
    let cursor = app.cursor_position().ok()?;
    // De vensterbibliotheek geeft de muisplek in pixels van het hoofdscherm.
    let scale = app.primary_monitor().ok().flatten()?.scale_factor();
    let point = geometry::to_logical(Rect::new(cursor.x, cursor.y, 0.0, 0.0), scale);
    geometry::monitor_at(point.x, point.y, &monitor_rects(app))
}

fn apply(window: &WebviewWindow, rect: Rect) -> Result<(), String> {
    window
        .set_size(LogicalSize::new(rect.w, rect.h))
        .map_err(|e| e.to_string())?;
    window
        .set_position(LogicalPosition::new(rect.x, rect.y))
        .map_err(|e| e.to_string())
}

pub(crate) fn current_rect(window: &WebviewWindow) -> Result<Rect, String> {
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.inner_size().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let pixels = Rect::new(
        pos.x as f64,
        pos.y as f64,
        size.width as f64,
        size.height as f64,
    );
    Ok(geometry::to_logical(pixels, scale))
}

/// Hoogte van de titelbalk van macOS (logische punten).
const TITLE_BAR: f64 = 28.0;

/// Het deel van het actieve scherm zonder menubalk en Dock, in logische punten.
fn active_work_area(app: &AppHandle) -> Option<Rect> {
    let monitor = active_monitor(app)?;
    app.available_monitors()
        .ok()?
        .iter()
        .map(|m| {
            let area = m.work_area();
            let pixels = Rect::new(
                area.position.x as f64,
                area.position.y as f64,
                area.size.width as f64,
                area.size.height as f64,
            );
            geometry::to_logical(pixels, m.scale_factor())
        })
        .find(|area| area.overlap_area(&monitor) > 0.0)
}

fn config_size_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("config-window.json"))
}

/// Bewaart de grootte van het configuratievenster, voor de volgende start. Niet als
/// het venster schermvullend of geminimaliseerd is: dat is geen gekozen maat.
pub fn save_config_size(app: &AppHandle) {
    let Some(window) = app.get_webview_window(windows::CONFIG) else { return };
    if window.is_fullscreen().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return;
    }
    let Ok(rect) = current_rect(&window) else { return };
    let Some(path) = config_size_file(app) else { return };
    if let Err(e) = storage::write_atomic(&path, &geometry::serialize_size(rect.w, rect.h)) {
        eprintln!("[companion] could not save the configuration window size: {e}");
    }
}

fn saved_config_size(app: &AppHandle) -> Option<(f64, f64)> {
    let text = std::fs::read_to_string(config_size_file(app)?).ok()?;
    geometry::parse_size(&text)
}

/// Opent het configuratievenster midden op het actieve scherm, op de grootte van
/// de vorige keer, of anders op zijn standaardmaat uit `tauri.conf.json` (groot
/// genoeg om alles zonder scrollen te zien). Past dat niet op het scherm, dan wordt
/// het zo groot als er ruimte is. Het staat in
/// `tauri.conf.json` op onzichtbaar, zodat het niet eerst elders verschijnt. Wat er
/// ook misgaat: het wordt altijd getoond.
pub fn show_config(app: &AppHandle) {
    let Some(window) = app.get_webview_window(windows::CONFIG) else { return };
    let config = app.config().app.windows.iter().find(|w| w.label == windows::CONFIG);
    let area = active_work_area(app).or_else(|| active_monitor(app));
    if let (Some(area), Some(config)) = (area, config) {
        let min_w = config.min_width.unwrap_or(MIN_WIDTH);
        let min_h = config.min_height.unwrap_or(MIN_HEIGHT);
        let (w, h) = saved_config_size(app).unwrap_or((config.width, config.height));
        let target = geometry::fit_window(area, w, h, TITLE_BAR, min_w, min_h);
        if let Err(e) = window.set_size(LogicalSize::new(target.w, target.h)) {
            eprintln!("[companion] could not size the configuration window: {e}");
        }
        if let Err(e) = window.set_position(LogicalPosition::new(target.x, target.y)) {
            eprintln!("[companion] could not move the configuration window: {e}");
        }
    }
    if let Err(e) = window.show() {
        eprintln!("[companion] could not show the configuration window: {e}");
    }
    let _ = window.set_focus();
}

/// Een overlay-venster zonder bewaarde plek verschijnt op het actieve scherm, op
/// zijn standaardplek uit `tauri.conf.json`.
pub(crate) fn move_to_active_monitor(app: &AppHandle, window: &WebviewWindow) {
    let Some(monitor) = active_monitor(app) else { return };
    let Some(config) = app.config().app.windows.iter().find(|w| w.label == window.label()) else {
        return;
    };
    let offset = Rect::new(
        config.x.unwrap_or(0.0),
        config.y.unwrap_or(0.0),
        config.width,
        config.height,
    );
    if let Err(e) = apply(window, geometry::placed_on(monitor, offset)) {
        eprintln!("[companion] could not move window {}: {e}", window.label());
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
    for (label, rect) in &mut saved {
        let (min_w, min_h) = windows::min_size(label);
        let Some(usable) = geometry::clamp_rect(*rect, min_w, min_h) else { continue };
        *rect = usable;
        if let Some(window) = app.get_webview_window(label)
            && let Err(e) = apply(&window, usable) {
                eprintln!("[companion] could not restore window {label}: {e}");
            }
    }
    *lock(&app.state::<SavedGeometry>()) = saved;
}

/// Plek en grootte van het aanroepende venster in logische punten (om mee te slepen).
#[tauri::command]
pub fn window_bounds(window: WebviewWindow) -> Result<[f64; 4], String> {
    if !windows::is_overlay(window.label()) {
        return Err(format!("unknown overlay window: {}", window.label()));
    }
    let rect = current_rect(&window)?;
    Ok([rect.x, rect.y, rect.w, rect.h])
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
    // Elk venster geeft zijn eigen minimum op; nooit kleiner dan de vaste ondergrens.
    let min_w = if min_w.is_finite() { min_w.max(FLOOR_WIDTH) } else { MIN_WIDTH };
    let min_h = if min_h.is_finite() { min_h.max(FLOOR_HEIGHT) } else { MIN_HEIGHT };
    let rect = geometry::clamp_rect(Rect::new(x, y, w, h), min_w, min_h)
        .ok_or_else(|| "invalid bounds".to_string())?;
    apply(&window, rect)
}

/// Maakt een venster minstens `w` x `h` (logische punten), op het scherm waar het staat.
/// De nieuwe maat wordt bewaard zodra de gebruiker het venster vergrendelt.
#[tauri::command]
pub fn grow_window(app: AppHandle, label: String, w: f64, h: f64) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    let rect = geometry::grown(current_rect(&window)?, w, h, &monitor_rects(&app));
    let (min_w, min_h) = windows::min_size(&label);
    let rect = geometry::clamp_rect(rect, min_w, min_h).ok_or_else(|| "invalid bounds".to_string())?;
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

/// Alle overlay-vensters vangen muisklikken, ook vergrendeld en waar ze onzichtbaar
/// zijn: een klik ontgrendelt het venster. Uitdrukkelijk instellen is nodig, anders
/// laat macOS klikken op volledig doorzichtige plekken door.
pub fn catch_clicks(app: &AppHandle) {
    for label in windows::PLACEABLE {
        if let Some(window) = app.get_webview_window(label)
            && let Err(e) = window.set_ignore_cursor_events(false) {
                eprintln!("[companion] window {label} cannot catch clicks: {e}");
            }
    }
}

/// Vensters met `"create": false` in `tauri.conf.json` worden pas gemaakt als je
/// ze opent: dat scheelt geheugen en energie voor wie ze niet gebruikt.
pub fn ensure_window(app: &AppHandle, label: &str) -> Result<(), String> {
    if app.get_webview_window(label).is_some() {
        return Ok(());
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    let window = tauri::WebviewWindowBuilder::from_config(app, config)
        .and_then(|builder| builder.build())
        .map_err(|e| e.to_string())?;
    let saved = lock(&app.state::<SavedGeometry>()).get(label).copied();
    match saved {
        Some(rect) => apply(&window, rect)?,
        None => move_to_active_monitor(app, &window),
    }
    if let Err(e) = window.set_ignore_cursor_events(false) {
        eprintln!("[companion] window {label} cannot catch clicks: {e}");
    }
    crate::window_menu::apply_saved(app, label);
    Ok(())
}

/// Start de plaatsmodus: het venster verschijnt direct, zichtbaar, en blijft zo tot je het vastzet.
pub fn begin_placing(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    placing_lock(&app.state::<Placing>()).insert(label.to_string());
    let unplaced = !lock(&app.state::<SavedGeometry>()).contains_key(label);
    if unplaced && !window.is_visible().unwrap_or(false) {
        move_to_active_monitor(app, &window);
    }
    crate::window_menu::show_on_active_desktop(&window).map_err(|e| e.to_string())?;
    let _ = window.set_focus();
    announce(app, &window, label, true);
    Ok(())
}

/// Zet de plaatsmodus van een venster aan of uit. Aan: het venster wordt getoond
/// en krijgt het toetsenbord (voor Esc). Uit: plek en grootte worden bewaard.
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
    let was = placing_lock(&state).remove(&label);
    if was
        && let Err(e) = save_current(&app, &label) {
            eprintln!("[companion] could not save window position: {e}");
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
        let _ = save_current(app, label);
        announce(app, &window, label, false);
    }
}

/// Zet de plaatsmodus van alle vensters uit zonder hun plek te bewaren (bij het
/// terugzetten van een backup: dan gelden de plekken uit de backup).
pub fn cancel_all_placing(app: &AppHandle) {
    let open: Vec<String> = std::mem::take(&mut *placing_lock(&app.state::<Placing>()))
        .into_iter()
        .collect();
    for label in open {
        if let Some(window) = app.get_webview_window(&label) {
            announce(app, &window, &label, false);
        }
    }
}

/// Bij afsluiten: bewaar ook de vensters die nog niet waren vastgezet.
pub fn save_all_placing(app: &AppHandle) {
    save_config_size(app);
    let open: Vec<String> = placing_lock(&app.state::<Placing>()).iter().cloned().collect();
    for label in open {
        if let Err(e) = save_current(app, &label) {
            eprintln!("[companion] could not save window position: {e}");
        }
    }
}

/// Zet een venster op een plek (uit een profiel) en onthoudt die als zijn eigen
/// plek, alsof de gebruiker het daar zelf had neergezet.
pub fn move_and_remember(app: &AppHandle, label: &str, rect: Rect) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    apply(&window, rect)?;
    // De gevraagde plek bewaren, niet de gemeten: het verplaatsen kan nog onderweg zijn.
    let state = app.state::<SavedGeometry>();
    let snapshot = {
        let mut saved = lock(&state);
        saved.insert(label.to_string(), rect);
        saved.clone()
    };
    write_file(app, &snapshot);
    Ok(())
}

/// Welke vensters staan nu in de plaatsmodus?
#[tauri::command]
pub fn placing_state(state: tauri::State<'_, Placing>) -> Vec<String> {
    placing_lock(&state).iter().cloned().collect()
}
