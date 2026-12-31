//! Saving, opening and removing setups. The rules are in `profiles.rs`.

use crate::director::Director;
use crate::player_layout::SavedPlayer;
use crate::profiles::{self, Layout, Setups, Step, Summary};
use crate::sync::Syncer;
use crate::{placement, windows};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct SavedSetups(Mutex<Setups>);

fn lock(state: &SavedSetups) -> MutexGuard<'_, Setups> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("window-setups.json"))
}

/// At start: read the saved setups.
pub fn restore(app: &AppHandle) {
    let setups = config_file(app)
        .and_then(|path| crate::storage::read_or_set_aside(&path, profiles::is_list))
        .map(|text| profiles::parse(&text))
        .unwrap_or_default();
    *lock(&app.state::<SavedSetups>()) = setups;
}

/// Writes the list to disk and tells the settings window that it changed.
fn store(app: &AppHandle, setups: Setups) -> Result<(), String> {
    if let Some(path) = config_file(app) {
        crate::storage::write_atomic(&path, &profiles::serialize(&setups)).map_err(|e| e.to_string())?;
    }
    *lock(&app.state::<SavedSetups>()) = setups;
    let _ = app.emit("setups-changed", ());
    Ok(())
}

/// All setups, in the order they were saved, with whether they fit the current screens.
#[tauri::command]
pub fn setups_state(app: AppHandle) -> Vec<Summary> {
    let screens = placement::monitor_rects(&app);
    profiles::summary(&lock(&app.state::<SavedSetups>()), &screens)
}

/// Saves the windows that are open now, with position and size and the current screens,
/// under this name. An existing name is replaced. Without open windows: error
/// `noWindows`; without a name: error `noName`. `players`: MultiViewer's video windows too. If none is
/// open, or MultiViewer does not answer, those that were saved under this name stay.
#[tauri::command]
pub async fn save_setup(
    app: AppHandle,
    director: State<'_, Director>,
    name: String,
    session: Option<String>,
    players: bool,
) -> Result<(), String> {
    let players = if players { video_windows(&app, &director, &name).await } else { Vec::new() };
    let mut layout = Layout::new();
    for label in windows::OVERLAYS {
        let Some(window) = app.get_webview_window(label) else { continue };
        if !window.is_visible().unwrap_or(false) {
            continue;
        }
        layout.insert(label.to_string(), placement::current_rect(&window)?);
    }
    let screens = placement::monitor_rects(&app);
    let setups = profiles::saved(&lock(&app.state::<SavedSetups>()), &name, session, layout, screens, players)?;
    store(&app, setups)
}

async fn video_windows(app: &AppHandle, director: &Director, name: &str) -> Vec<SavedPlayer> {
    let open = director.saved_players().await.unwrap_or_default();
    if open.is_empty() { players_of(app, name) } else { open }
}

fn players_of(app: &AppHandle, name: &str) -> Vec<SavedPlayer> {
    profiles::find(&lock(&app.state::<SavedSetups>()), name).map(|s| s.players.clone()).unwrap_or_default()
}

/// Puts MultiViewer's video windows as in the setup. Separate from `open_setup`, because loading video
/// takes seconds. Gives the names of what could not be put in place; error `noPlayers` if
/// no video is open yet.
#[tauri::command]
pub async fn arrange_players(
    app: AppHandle,
    director: State<'_, Director>,
    syncer: State<'_, Syncer>,
    name: String,
) -> Result<Vec<String>, String> {
    let monitors = placement::monitor_rects(&app);
    director.arrange(&syncer, &players_of(&app, &name), &monitors).await
}

#[tauri::command]
pub fn delete_setup(app: AppHandle, name: String) -> Result<(), String> {
    let mut setups = lock(&app.state::<SavedSetups>()).clone();
    if !profiles::remove(&mut setups, &name) {
        return Err(format!("unknown setup: {name}"));
    }
    store(&app, setups)
}

/// Opens a setup: the windows from the setup open at their saved position
/// (locked), all other overlay windows close. A window whose
/// position is no longer on a screen opens on the active screen in
/// placement mode, so that you see it at once and can place it.
/// Async, because creating a window must not wait on the main thread.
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
    // The settings window keeps the keyboard.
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
            // If the window was in placement mode, it is locked now.
            placement::end_placing(app, label);
            placement::move_and_remember(app, label, rect)?;
            let window = app.get_webview_window(label).ok_or_else(|| format!("window not found: {label}"))?;
            crate::window_menu::show_on_active_desktop(&window).map_err(|e| e.to_string())?;
            crate::shortcuts::forget_hidden(app, label);
            let _ =
                app.emit("overlay-visibility", crate::OverlayVisibility { label: label.to_string(), visible: true });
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
