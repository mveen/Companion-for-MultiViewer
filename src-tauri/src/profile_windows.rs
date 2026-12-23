//! Setups bewaren, openen en verwijderen. De rekenregels staan in `profiles.rs`.

use crate::profiles::{self, Layout, Setup, Setups, Step, Summary};
use crate::{placement, windows};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct SavedSetups(Mutex<Setups>);

fn lock(state: &SavedSetups) -> MutexGuard<'_, Setups> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("window-setups.json"))
}

/// Bij het starten: lees de bewaarde setups.
pub fn restore(app: &AppHandle) {
    let setups = config_file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| profiles::parse(&text))
        .unwrap_or_default();
    *lock(&app.state::<SavedSetups>()) = setups;
}

/// Schrijft de lijst weg en vertelt het configuratievenster dat ze veranderde.
fn store(app: &AppHandle, setups: Setups) -> Result<(), String> {
    if let Some(path) = config_file(app) {
        crate::storage::write_atomic(&path, &profiles::serialize(&setups)).map_err(|e| e.to_string())?;
    }
    *lock(&app.state::<SavedSetups>()) = setups;
    let _ = app.emit("setups-changed", ());
    Ok(())
}

/// Alle setups, in de volgorde van bewaren, met of ze bij de huidige schermen passen.
#[tauri::command]
pub fn setups_state(app: AppHandle) -> Vec<Summary> {
    let screens = placement::monitor_rects(&app);
    profiles::summary(&lock(&app.state::<SavedSetups>()), &screens)
}

/// Bewaart de vensters die nu open staan, met plek en grootte en de huidige schermen,
/// onder deze naam. Een bestaande naam wordt vervangen. Zonder open vensters: fout
/// `noWindows`; zonder naam: fout `noName`.
#[tauri::command]
pub fn save_setup(app: AppHandle, name: String, session: Option<String>) -> Result<(), String> {
    let name = profiles::clean_name(&name).ok_or_else(|| "noName".to_string())?;
    let session = session.filter(|k| profiles::is_kind(k));
    let mut layout = Layout::new();
    for label in windows::OVERLAYS {
        let Some(window) = app.get_webview_window(label) else { continue };
        if !window.is_visible().unwrap_or(false) {
            continue;
        }
        layout.insert(label.to_string(), placement::current_rect(&window)?);
    }
    if layout.is_empty() {
        return Err("noWindows".to_string());
    }
    let screens = placement::monitor_rects(&app);
    let mut setups = lock(&app.state::<SavedSetups>()).clone();
    profiles::upsert(&mut setups, Setup { name, session, windows: layout, screens });
    store(&app, setups)
}

#[tauri::command]
pub fn delete_setup(app: AppHandle, name: String) -> Result<(), String> {
    let mut setups = lock(&app.state::<SavedSetups>()).clone();
    if !profiles::remove(&mut setups, &name) {
        return Err(format!("unknown setup: {name}"));
    }
    store(&app, setups)
}

/// Opent een setup: de vensters uit de setup gaan open op hun bewaarde plek
/// (vastgezet), alle andere overlay-vensters gaan dicht. Een venster waarvan de
/// plek niet meer op een scherm valt, opent op het actieve scherm in de
/// plaatsmodus, zodat je het meteen ziet en kunt neerzetten.
/// Async, omdat een venster maken niet op de hoofddraad mag wachten.
#[tauri::command]
pub async fn open_setup(app: AppHandle, name: String) -> Result<(), String> {
    let layout = profiles::find(&lock(&app.state::<SavedSetups>()), &name)
        .map(|s| s.windows.clone())
        .ok_or_else(|| format!("unknown setup: {name}"))?;
    let monitors = placement::monitor_rects(&app);
    let mut errors = Vec::new();
    for (label, step) in profiles::plan(&layout, &monitors) {
        if let Err(e) = open_step(&app, label, step) {
            errors.push(format!("{label}: {e}"));
        }
    }
    placement::save_positions(&app);
    // Het configuratievenster houdt het toetsenbord.
    if let Some(config) = app.get_webview_window(windows::CONFIG) {
        let _ = config.set_focus();
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

fn open_step(app: &AppHandle, label: &str, step: Step) -> Result<(), String> {
    match step {
        Step::Hide => crate::overlay_visible(app.clone(), label.to_string(), false),
        Step::Show(rect) => {
            placement::ensure_window(app, label)?;
            // Stond het venster in de plaatsmodus, dan wordt het nu vastgezet.
            placement::end_placing(app, label);
            placement::move_and_remember(app, label, rect)?;
            let window = app
                .get_webview_window(label)
                .ok_or_else(|| format!("window not found: {label}"))?;
            crate::window_menu::show_on_active_desktop(&window).map_err(|e| e.to_string())?;
            let _ = app.emit(
                "overlay-visibility",
                serde_json::json!({ "label": label, "visible": true }),
            );
            crate::overlays_changed(app);
            Ok(())
        }
        Step::ShowOnActiveScreen => {
            placement::ensure_window(app, label)?;
            if let Some(window) = app.get_webview_window(label) {
                placement::move_to_active_monitor(app, &window);
            }
            crate::overlay_visible(app.clone(), label.to_string(), true)
        }
    }
}
