//! Giving a window a place: the window itself is visible while it is being placed,
//! and can be dragged and resized; with Esc the user lets go of it.
//! The app remembers position and size for the next start.
//!
//! The arithmetic is in `geometry.rs` (tested without Tauri); this file
//! only handles the windows and saving the file.

use crate::geometry::{self, MIN_HEIGHT, MIN_WIDTH, Rect};

/// Absolute lower limit while dragging (logical points); a window chooses a higher one itself.
const FLOOR_WIDTH: f64 = 100.0;
const FLOOR_HEIGHT: f64 = 24.0;
use crate::{storage, windows};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow};

/// Position and size chosen by the user (overlay windows only).
#[derive(Default)]
pub struct SavedGeometry(Mutex<BTreeMap<String, Rect>>);

fn lock(state: &SavedGeometry) -> MutexGuard<'_, BTreeMap<String, Rect>> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_file(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        // The old `geometry.json` held pixels that counted differently per screen and
        // gave wrong sizes after restoring; we deliberately no longer read it.
        .map(|dir| dir.join("window-positions.json"))
}

fn write_file(app: &AppHandle, saved: &BTreeMap<String, Rect>) {
    let Some(path) = config_file(app) else { return };
    if let Err(e) = crate::storage::write_atomic(&path, &geometry::serialize_saved(saved)) {
        eprintln!("[companion] could not save window positions: {e}");
    }
}

/// The screens as rectangles in logical points.
pub(crate) fn monitor_rects(app: &AppHandle) -> Vec<Rect> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let pixels =
                Rect::new(m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64);
            geometry::to_logical(pixels, m.scale_factor())
        })
        .collect()
}

/// The active screen: the one the mouse pointer is on now.
fn active_monitor(app: &AppHandle) -> Option<Rect> {
    let cursor = app.cursor_position().ok()?;
    // The window library gives the mouse position in pixels of the main screen.
    let scale = app.primary_monitor().ok().flatten()?.scale_factor();
    let point = geometry::to_logical(Rect::new(cursor.x, cursor.y, 0.0, 0.0), scale);
    geometry::monitor_at(point.x, point.y, &monitor_rects(app))
}

fn apply(window: &WebviewWindow, rect: Rect) -> Result<(), String> {
    window.set_size(LogicalSize::new(rect.w, rect.h)).map_err(|e| e.to_string())?;
    window.set_position(LogicalPosition::new(rect.x, rect.y)).map_err(|e| e.to_string())
}

pub(crate) fn current_rect(window: &WebviewWindow) -> Result<Rect, String> {
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.inner_size().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let pixels = Rect::new(pos.x as f64, pos.y as f64, size.width as f64, size.height as f64);
    Ok(geometry::to_logical(pixels, scale))
}

/// Height of the macOS title bar (logical points).
const TITLE_BAR: f64 = 28.0;

/// The part of the active screen without the menu bar and Dock, in logical points.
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

/// Where a window can come into view: the active screen, or otherwise the main one.
fn area_in_view(app: &AppHandle) -> Option<Rect> {
    active_work_area(app)
        .or_else(|| active_monitor(app))
        .or_else(|| {
            let main = app.primary_monitor().ok().flatten()?;
            let (at, size) = (main.position(), main.size());
            let pixels = Rect::new(at.x as f64, at.y as f64, size.width as f64, size.height as f64);
            Some(geometry::to_logical(pixels, main.scale_factor()))
        })
        .or_else(|| monitor_rects(app).first().copied())
}

fn config_size_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("config-window.json"))
}

/// Saves the size of the settings window for the next start. Not when the window
/// is full screen or minimised: that is not a chosen size.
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

/// Opens the settings window in the middle of the active screen, at the size it had
/// last time, or otherwise at its default size from `tauri.conf.json` (large enough
/// to see everything without scrolling). If that does not fit on the screen, it becomes
/// as large as there is room for. It is set to invisible in
/// `tauri.conf.json`, so that it does not first appear somewhere else. Whatever goes
/// wrong: it is always shown.
pub fn show_config(app: &AppHandle) {
    let Some(window) = app.get_webview_window(windows::CONFIG) else { return };
    let config = app.config().app.windows.iter().find(|w| w.label == windows::CONFIG);
    let area = area_in_view(app);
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

/// An overlay window without a saved position appears on the active screen, at
/// its default position from `tauri.conf.json`.
pub(crate) fn move_to_active_monitor(app: &AppHandle, window: &WebviewWindow) {
    let Some(monitor) = active_monitor(app) else { return };
    let Some(config) = app.config().app.windows.iter().find(|w| w.label == window.label()) else {
        return;
    };
    let offset = Rect::new(config.x.unwrap_or(0.0), config.y.unwrap_or(0.0), config.width, config.height);
    if let Err(e) = apply(window, geometry::placed_on(monitor, offset)) {
        eprintln!("[companion] could not move window {}: {e}", window.label());
    }
}

/// Is this place (mostly) not on any screen? Without known screens we cannot say, and leave it.
fn is_lost(app: &AppHandle, rect: &Rect) -> bool {
    let screens = monitor_rects(app);
    !screens.is_empty() && !geometry::visible_enough(rect, &screens)
}

/// Is the window itself (mostly) not on any screen? For example because its screen was
/// disconnected while the window was closed: macOS only moves windows that are open.
pub(crate) fn window_is_lost(app: &AppHandle, window: &WebviewWindow) -> bool {
    current_rect(window).is_ok_and(|rect| is_lost(app, &rect))
}

/// A place on the active screen for a window of this size, as free as possible of the settings
/// window and of `others`.
fn place_in_view(app: &AppHandle, label: &str, size: Rect, others: &[Rect]) -> Option<Rect> {
    let area = area_in_view(app)?;
    let config = app.config().app.windows.iter().find(|w| w.label == label)?;
    let mut covers = others.to_vec();
    if let Some(settings) = app.get_webview_window(windows::CONFIG)
        && settings.is_visible().unwrap_or(false)
        && let Ok(rect) = current_rect(&settings)
    {
        covers.push(rect);
    }
    let offset = Rect::new(config.x.unwrap_or(0.0), config.y.unwrap_or(0.0), size.w, size.h);
    Some(geometry::in_view(area, offset, &covers))
}

/// Puts a window that is not on any screen on the active one. Only when it is lost: a place the
/// user chose stays. What was saved also stays, until the user locks the window.
fn rescue(app: &AppHandle, window: &WebviewWindow) {
    if !window_is_lost(app, window) {
        return;
    }
    let Some(rect) = current_rect(window).ok().and_then(|r| place_in_view(app, window.label(), r, &[])) else {
        return;
    };
    if let Err(e) = apply(window, rect) {
        eprintln!("[companion] could not bring window {} back: {e}", window.label());
    }
}

/// Puts a window on the active screen and desktop, wherever it was, in placement mode. Gives the
/// place it got.
pub(crate) fn bring_here(app: &AppHandle, label: &str, others: &[Rect]) -> Result<Rect, String> {
    ensure_window(app, label)?;
    let window = app.get_webview_window(label).ok_or_else(|| format!("window not found: {label}"))?;
    let rect =
        place_in_view(app, label, current_rect(&window)?, others).ok_or_else(|| "no screen found".to_string())?;
    // Only a window that opens comes along to the active desktop.
    window.hide().map_err(|e| e.to_string())?;
    let result = move_and_remember(app, label, rect);
    // Whatever goes wrong: the window is shown again.
    begin_placing(app, label)?;
    result.map(|()| rect)
}

/// Brings back every open window that is not on any screen, and shows the settings window.
pub fn bring_back_lost(app: &AppHandle) {
    let mut placed = Vec::new();
    show_config_in_view(app);
    for label in windows::OVERLAYS {
        let Some(window) = app.get_webview_window(label) else { continue };
        if !window.is_visible().unwrap_or(false) || !window_is_lost(app, &window) {
            continue;
        }
        match bring_here(app, label, &placed) {
            Ok(rect) => placed.push(rect),
            Err(e) => eprintln!("[companion] could not bring window {label} back: {e}"),
        }
    }
}

/// Brings the settings window to the front, and onto a screen if it is not on one.
pub fn show_config_in_view(app: &AppHandle) {
    let Some(window) = app.get_webview_window(windows::CONFIG) else { return };
    let _ = window.unminimize();
    if window_is_lost(app, &window) {
        show_config(app);
        return;
    }
    if let Err(e) = window.show() {
        eprintln!("[companion] could not show the configuration window: {e}");
    }
    let _ = window.set_focus();
}

/// At start: puts the windows back where the user placed them earlier.
/// A saved position on a screen that is not connected now stays saved, for when it is back.
pub fn restore(app: &AppHandle) {
    let text = config_file(app).and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
    let mut saved = geometry::parse_saved(&text);
    saved.retain(|label, _| windows::is_overlay(label));
    for (label, rect) in &mut saved {
        let (min_w, min_h) = windows::min_size(label);
        let Some(usable) = geometry::clamp_rect(*rect, min_w, min_h) else { continue };
        *rect = usable;
        // Such a window gets a place in view as soon as it opens (`ensure_window`).
        if !is_lost(app, rect)
            && let Some(window) = app.get_webview_window(label)
            && let Err(e) = apply(&window, usable)
        {
            eprintln!("[companion] could not restore window {label}: {e}");
        }
    }
    *lock(&app.state::<SavedGeometry>()) = saved;
}

/// Position and size of the calling window in logical points (to drag with).
#[tauri::command]
pub fn window_bounds(window: WebviewWindow) -> Result<[f64; 4], String> {
    if !windows::is_overlay(window.label()) {
        return Err(format!("unknown overlay window: {}", window.label()));
    }
    let rect = current_rect(&window)?;
    Ok([rect.x, rect.y, rect.w, rect.h])
}

/// Puts the calling window at this position and size (logical points), while
/// dragging an edge or corner. The size stays within the limits of `geometry`.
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
    // Each window states its own minimum; never smaller than the fixed lower limit.
    let min_w = if min_w.is_finite() { min_w.max(FLOOR_WIDTH) } else { MIN_WIDTH };
    let min_h = if min_h.is_finite() { min_h.max(FLOOR_HEIGHT) } else { MIN_HEIGHT };
    let rect = geometry::clamp_rect(Rect::new(x, y, w, h), min_w, min_h).ok_or_else(|| "invalid bounds".to_string())?;
    apply(&window, rect)
}

/// Makes a window at least `w` x `h` (logical points), on the screen where it is.
/// The new size is saved as soon as the user locks the window.
#[tauri::command]
pub fn grow_window(app: AppHandle, label: String, w: f64, h: f64) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    let window = app.get_webview_window(&label).ok_or_else(|| format!("window not found: {label}"))?;
    let rect = geometry::grown(current_rect(&window)?, w, h, &monitor_rects(&app));
    let (min_w, min_h) = windows::min_size(&label);
    let rect = geometry::clamp_rect(rect, min_w, min_h).ok_or_else(|| "invalid bounds".to_string())?;
    apply(&window, rect)
}

/// Saves the position and size a window has now.
fn save_current(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app.get_webview_window(label).ok_or_else(|| format!("window not found: {label}"))?;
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

/// Which windows are in placement mode now. The Rust side keeps track of this, not the
/// web page: that way, making the window visible does not depend on events anywhere.
#[derive(Default)]
pub struct Placing(Mutex<BTreeSet<String>>);

fn placing_lock(state: &Placing) -> MutexGuard<'_, BTreeSet<String>> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// A window was unlocked or locked (event `placing-changed`).
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PlacingChanged {
    label: String,
    placing: bool,
}

/// Tells the page that the mode changed, both directly (without events) and through an event.
fn announce(app: &AppHandle, window: &WebviewWindow, label: &str, placing: bool) {
    let script = format!(
        "window.__companionPlacing = {placing}; \
         window.dispatchEvent(new CustomEvent('companion-placing', {{ detail: {placing} }}));"
    );
    if let Err(e) = window.eval(&script) {
        eprintln!("[companion] could not tell window {label} about placing mode: {e}");
    }
    let _ = app.emit("placing-changed", PlacingChanged { label: label.to_string(), placing });
}

/// All overlay windows have `"create": false` in `tauri.conf.json` and are only created
/// when you open them: that saves start-up time, memory and energy for those who do not use them.
/// A window that is not on any screen is put on the active one, however it is opened.
pub fn ensure_window(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(label) {
        rescue(app, &window);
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
        // The screens can have changed since the start, when `restore` looked at them.
        Some(rect) if is_lost(app, &rect) => {
            apply(&window, place_in_view(app, label, rect, &[]).unwrap_or(rect))?;
        }
        Some(rect) => apply(&window, rect)?,
        None => move_to_active_monitor(app, &window),
    }
    // Overlay windows catch mouse clicks, also when locked and where they are invisible: a
    // click unlocks the window. Setting this explicitly is necessary, otherwise macOS lets
    // clicks on fully transparent spots through.
    if let Err(e) = window.set_ignore_cursor_events(false) {
        eprintln!("[companion] window {label} cannot catch clicks: {e}");
    }
    crate::window_menu::apply_saved(app, label);
    Ok(())
}

/// Starts placement mode: the window appears at once, visible, and stays so until you lock it.
pub fn begin_placing(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app.get_webview_window(label).ok_or_else(|| format!("window not found: {label}"))?;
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

/// Turns placement mode of a window on or off. On: the window is shown
/// and gets the keyboard (for Esc). Off: position and size are saved.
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
        if let Some(window) = app.get_webview_window(&label) {
            rescue(&app, &window);
        }
        return begin_placing(&app, &label);
    }
    let window = app.get_webview_window(&label).ok_or_else(|| format!("window not found: {label}"))?;
    let was = placing_lock(&state).remove(&label);
    if was && let Err(e) = save_current(&app, &label) {
        eprintln!("[companion] could not save window position: {e}");
    }
    announce(&app, &window, &label, false);
    Ok(())
}

/// Stops placement mode when the window is closed (and saves the position).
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

/// Turns off placement mode of all windows without saving their position (when
/// restoring a backup: then the positions from the backup apply).
pub fn cancel_all_placing(app: &AppHandle) {
    let open: Vec<String> = std::mem::take(&mut *placing_lock(&app.state::<Placing>())).into_iter().collect();
    for label in open {
        if let Some(window) = app.get_webview_window(&label) {
            announce(app, &window, &label, false);
        }
    }
}

/// On quitting: also save the windows that had not been locked yet.
pub fn save_all_placing(app: &AppHandle) {
    save_config_size(app);
    let open: Vec<String> = placing_lock(&app.state::<Placing>()).iter().cloned().collect();
    for label in open {
        if let Err(e) = save_current(app, &label) {
            eprintln!("[companion] could not save window position: {e}");
        }
    }
}

/// Puts a window at a position (from a profile) and remembers that as its own
/// position, as if the user had put it there. Does not write anything yet: a
/// profile moves many windows, and saves them all at once afterwards (`save_positions`).
pub fn move_and_remember(app: &AppHandle, label: &str, rect: Rect) -> Result<(), String> {
    let window = app.get_webview_window(label).ok_or_else(|| format!("window not found: {label}"))?;
    apply(&window, rect)?;
    // Save the requested position, not the measured one: the move may still be under way.
    lock(&app.state::<SavedGeometry>()).insert(label.to_string(), rect);
    Ok(())
}

/// Writes the remembered positions to disk, after `move_and_remember`.
pub fn save_positions(app: &AppHandle) {
    let snapshot = lock(&app.state::<SavedGeometry>()).clone();
    write_file(app, &snapshot);
}

/// Which windows are in placement mode now?
#[tauri::command]
pub fn placing_state(state: tauri::State<'_, Placing>) -> Vec<String> {
    placing_lock(&state).iter().cloned().collect()
}
