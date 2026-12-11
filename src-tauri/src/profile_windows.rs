//! Vensterprofielen bewaren en openen. De rekenregels staan in `profiles.rs`.

use crate::profiles::{self, Layout, Profiles, Step};
use crate::{placement, windows};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct SavedProfiles(Mutex<Profiles>);

fn lock(state: &SavedProfiles) -> MutexGuard<'_, Profiles> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_file(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("window-profiles.json"))
}

/// Bij het starten: lees de bewaarde profielen.
pub fn restore(app: &AppHandle) {
    let profiles = config_file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| profiles::parse(&text))
        .unwrap_or_default();
    *lock(&app.state::<SavedProfiles>()) = profiles;
}

fn check_kind(kind: &str) -> Result<(), String> {
    if profiles::is_kind(kind) { Ok(()) } else { Err(format!("unknown profile: {kind}")) }
}

/// Per profiel de vensters die erin zitten (leeg = nog niet bewaard).
#[tauri::command]
pub fn profiles_state(state: tauri::State<'_, SavedProfiles>) -> BTreeMap<String, Vec<String>> {
    profiles::summary(&lock(&state))
}

/// Bewaart de vensters die nu open staan, met plek en grootte, in dit profiel.
/// Zonder open vensters blijft het oude profiel staan (fout `noWindows`).
#[tauri::command]
pub fn save_profile(app: AppHandle, kind: String) -> Result<Vec<String>, String> {
    check_kind(&kind)?;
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
    let state = app.state::<SavedProfiles>();
    let snapshot = {
        let mut saved = lock(&state);
        saved.insert(kind.clone(), layout);
        saved.clone()
    };
    if let Some(path) = config_file(&app) {
        crate::storage::write_atomic(&path, &profiles::serialize(&snapshot)).map_err(|e| e.to_string())?;
    }
    let _ = app.emit("profiles-changed", ());
    Ok(profiles::summary(&snapshot).remove(&kind).unwrap_or_default())
}

/// Opent een profiel: de vensters uit het profiel gaan open op hun bewaarde plek
/// (vastgezet), alle andere overlay-vensters gaan dicht. Een venster waarvan de
/// plek niet meer op een scherm valt, opent op het actieve scherm in de
/// plaatsmodus, zodat je het meteen ziet en kunt neerzetten.
/// Async, omdat een venster maken niet op de hoofddraad mag wachten.
#[tauri::command]
pub async fn open_profile(app: AppHandle, kind: String) -> Result<(), String> {
    check_kind(&kind)?;
    let layout = lock(&app.state::<SavedProfiles>())
        .get(&kind)
        .cloned()
        .ok_or_else(|| "emptyProfile".to_string())?;
    let monitors = placement::monitor_rects(&app);
    let mut errors = Vec::new();
    for (label, step) in profiles::plan(&layout, &monitors) {
        if let Err(e) = open_step(&app, label, step) {
            errors.push(format!("{label}: {e}"));
        }
    }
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
            window.show().map_err(|e| e.to_string())?;
            let _ = app.emit(
                "overlay-visibility",
                serde_json::json!({ "label": label, "visible": true }),
            );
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
