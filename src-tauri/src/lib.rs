pub mod app_menu;
pub mod away;
pub mod backup;
pub mod circuits;
pub mod clicked;
pub mod client;
pub mod common;
pub mod contract;
pub mod crash;
pub mod desktops;
pub mod director;
pub mod fonts;
pub mod geometry;
pub mod graphql;
pub mod hue;
pub mod lap_archive;
pub mod lap_delta;
pub mod lap_estimate;
pub mod lap_log;
pub mod laps;
pub mod lights;
pub mod lights_task;
pub mod live_session;
pub mod model;
pub mod multiviewer;
pub mod on_top;
pub mod openf1;
pub mod panic_log;
pub mod passes;
pub mod phone;
pub mod phone_seal;
pub mod phone_task;
pub mod pit_topics;
pub mod pits;
pub mod placement;
pub mod places;
pub mod player_layout;
pub mod positions;
pub mod problem_report;
pub mod profile_windows;
pub mod profiles;
pub mod publish;
pub mod quali;
pub mod reading;
pub mod session;
pub mod shortcuts;
pub mod start_multiviewer;
pub mod storage;
pub mod sync;
pub mod timeline;
pub mod timing;
#[cfg(test)]
mod ts_types;
pub mod tyres;
pub mod weekend;
pub mod weekend_fetch;
pub mod window_menu;
pub mod windows;
pub mod zoom;

use client::{EventSink, Shared, SharedState};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use sync::{SyncStatus, Syncer};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

/// Sends events from the connection logic to all windows.
struct TauriSink(AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, event: &str, payload: Value) {
        let away = (event == "sessionType").then(|| self.0.state::<away::Away>().follow(payload["id"].as_str()));
        let _ = self.0.emit(event, payload);
        if let Some(status) = away.flatten() {
            let _ = self.0.emit("away", &status);
        }
    }
}

/// Gives the last known state to a window that has just opened.
#[tauri::command]
fn current_state(state: tauri::State<'_, SharedState>) -> Shared {
    state.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether you are "stepping away", and if so since when (for a window that just opens).
#[tauri::command]
fn away_status(away: tauri::State<'_, away::Away>) -> away::AwayStatus {
    away.status()
}

/// The button "Step away" / "Back" in the windows: the same as the shortcut.
#[tauri::command]
fn toggle_away(app: AppHandle) {
    shortcuts::run(&app, shortcuts::Action::Away);
}

/// Settings for syncing automatically.
#[tauri::command]
fn set_sync_config(syncer: tauri::State<'_, Syncer>, enabled: bool, lead: String) {
    syncer.configure(enabled, &lead);
}

#[tauri::command]
fn sync_status(syncer: tauri::State<'_, Syncer>) -> SyncStatus {
    syncer.status()
}

#[tauri::command]
async fn sync_now(app: AppHandle, syncer: tauri::State<'_, Syncer>) -> Result<(), String> {
    let result = syncer.sync_now().await;
    let _ = app.emit("sync", syncer.status());
    result
}

#[tauri::command]
async fn jump_to(
    app: AppHandle,
    syncer: tauri::State<'_, Syncer>,
    at: i64,
    before: u32,
    label: Option<sync::JumpLabel>,
) -> Result<(), String> {
    let result = syncer.jump_with(at, before, label).await;
    let _ = app.emit("sync", syncer.status());
    result
}

#[tauri::command]
async fn jump_back(app: AppHandle, syncer: tauri::State<'_, Syncer>) -> Result<(), String> {
    let result = syncer.back().await;
    let _ = app.emit("sync", syncer.status());
    result
}

/// A window was shown or hidden (event `overlay-visibility`).
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OverlayVisibility {
    pub label: String,
    pub visible: bool,
}

/// Shows or hides an overlay window. Other labels are refused, so that
/// the settings window does not disappear by accident.
/// Async, because creating a window must not wait on the main thread.
#[tauri::command]
async fn set_overlay_visible(app: AppHandle, label: String, visible: bool) -> Result<(), String> {
    overlay_visible(app, label, visible)
}

/// Puts an overlay window on the screen and desktop you are looking at, wherever it was.
/// Async, because creating a window must not wait on the main thread.
#[tauri::command]
async fn bring_window_here(app: AppHandle, label: String) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    placement::bring_here(&app, &label, &[])?;
    shortcuts::forget_hidden(&app, &label);
    let _ = app.emit("overlay-visibility", OverlayVisibility { label, visible: true });
    overlays_changed(&app);
    Ok(())
}

fn overlay_visible(app: AppHandle, label: String, visible: bool) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    if visible {
        placement::ensure_window(&app, &label)?;
    }
    // A window that has never been opened does not exist, so it is already closed.
    let Some(window) = app.get_webview_window(&label) else {
        return if visible { Err(format!("window not found: {label}")) } else { Ok(()) };
    };
    if visible {
        if windows::is_placeable(&label) {
            // A window that is invisible between notifications always opens in
            // placement mode: visible, with controls, until you lock it.
            placement::begin_placing(&app, &label)?;
        } else {
            window.show().map_err(|e| e.to_string())?;
        }
    } else {
        // A window that closes also stops being placed (and saves its position).
        placement::end_placing(&app, &label);
        window.hide().map_err(|e| e.to_string())?;
    }
    shortcuts::forget_hidden(&app, &label);
    // Windows that only do work when they are open (the radar) hear it here.
    let _ = app.emit("overlay-visibility", OverlayVisibility { label, visible });
    overlays_changed(&app);
    Ok(())
}

/// Shows an overlay in its place again, without placement mode: for the shortcut that
/// hides overlays and puts them back. Deliberately different from `overlay_visible(true)`,
/// which opens a window to place it.
pub(crate) fn show_overlay_quietly(app: &AppHandle, label: &str) -> Result<(), String> {
    if !windows::is_overlay(label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    placement::ensure_window(app, label)?;
    let window = app.get_webview_window(label).ok_or_else(|| format!("window not found: {label}"))?;
    window.show().map_err(|e| e.to_string())?;
    let _ = app.emit("overlay-visibility", OverlayVisibility { label: label.to_string(), visible: true });
    overlays_changed(app);
    Ok(())
}

/// A signal for the connection to MultiViewer, which takes it easier without a visible
/// overlay or lights (see `client::Demand`).
struct OverlayWake(std::sync::Arc<tokio::sync::Notify>);

/// After showing or hiding an overlay: the connection looks again at once.
pub(crate) fn overlays_changed(app: &AppHandle) {
    if let Some(wake) = app.try_state::<OverlayWake>() {
        wake.0.notify_one();
    }
}

/// Whether at least one overlay is visible.
fn any_overlay_visible(app: &AppHandle) -> bool {
    windows::OVERLAYS.iter().any(|label| is_visible(app, label))
}

fn is_visible(app: &AppHandle, label: &str) -> bool {
    app.get_webview_window(label).and_then(|w| w.is_visible().ok()).unwrap_or(false)
}

/// Which overlay windows are visible now.
#[tauri::command]
fn overlay_visibility(app: AppHandle) -> HashMap<String, bool> {
    windows::OVERLAYS
        .iter()
        .map(|label| {
            let visible = app.get_webview_window(label).and_then(|w| w.is_visible().ok()).unwrap_or(false);
            ((*label).to_string(), visible)
        })
        .collect()
}

/// The open onboards in MultiViewer, and which one is the Director screen.
#[tauri::command]
async fn director_screens(director: tauri::State<'_, director::Director>) -> Result<Vec<director::Screen>, String> {
    director.screens().await
}

/// Makes this onboard the Director screen.
#[tauri::command]
fn director_choose(director: tauri::State<'_, director::Director>, id: String) {
    director.choose(id);
}

/// Puts this driver's onboard on the Director screen.
#[tauri::command]
async fn director_cut(
    director: tauri::State<'_, director::Director>,
    syncer: tauri::State<'_, Syncer>,
    tla: String,
) -> Result<director::Cut, String> {
    director.cut(&syncer, &tla).await
}

/// The duration of the crash alert from the settings; applies to new alerts.
#[tauri::command]
fn set_crash_display_seconds(seconds: u64) {
    crash::set_display_seconds(seconds);
}

/// The sector window shows the cars on the map, or no longer does.
#[tauri::command]
fn set_car_positions(wanted: bool) {
    positions::set_wanted(wanted);
}

/// Waits a very short while until the lights are back (if Companion had changed them).
fn put_lights_back(app: &AppHandle) {
    let lights = app.state::<lights_task::Lights>().inner().clone();
    tauri::async_runtime::block_on(lights.close());
}

/// Restarts the app, after installing an update. First the windows that have not
/// been locked yet save their position, just as with Quit.
#[tauri::command]
fn restart_app(app: AppHandle) {
    placement::save_all_placing(&app);
    put_lights_back(&app);
    app.restart();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Looks for and installs updates, only at the request of the settings window
        // (capabilities/config.json). Address and key are in tauri.conf.json.
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Only the macOS window for choosing a location or file, when exporting
        // and importing; called from Rust (backup.rs), not from the pages.
        .plugin(tauri_plugin_dialog::init())
        // Global shortcuts (shortcuts.rs); the settings window says which keys.
        .plugin(shortcuts::plugin())
        .manage(shortcuts::Shortcuts::default())
        .manage(away::Away::default())
        .manage(SharedState::default())
        .manage(OverlayWake(std::sync::Arc::default()))
        .manage(Syncer::new(client::url(), sync::Timing::default()))
        .manage(lights_task::Lights::default())
        .manage(phone_task::Phone::default())
        .manage(director::Director::new(client::url()))
        .manage(placement::SavedGeometry::default())
        .manage(placement::Placing::default())
        .manage(window_menu::OnTop::default())
        .manage(app_menu::MenuTexts::default())
        .manage(profile_windows::SavedSetups::default())
        .on_menu_event(|app, event| {
            window_menu::handle(app, event.id().as_ref());
            app_menu::handle(app, event.id().as_ref());
        })
        .setup(|app| {
            // Only macOS has a menu bar separate from the windows; elsewhere the
            // menu would appear in every overlay.
            if cfg!(target_os = "macos") {
                app.set_menu(app_menu::build(app.handle())?)?;
            }
            placement::restore(app.handle());
            window_menu::restore(app.handle());
            profile_windows::restore(app.handle());
            zoom::restore(app.handle());
            placement::show_config(app.handle());
            let sink = TauriSink(app.handle().clone());
            let shared = app.state::<SharedState>().inner().clone();
            let syncer = app.state::<Syncer>().inner().clone();
            // Log of the jumps: ~/Library/Logs/<app>/jumps.log on macOS.
            if let Ok(dir) = app.path().app_log_dir() {
                syncer.set_log_path(dir.join("jumps.log"));
                // If Companion itself crashes, crash.log says where and why.
                panic_log::install(dir.join("crash.log"));
                // Measurement of the current lap time on the knockout board.
                lap_log::set_path(dir.join("laptimer.log"));
            }
            // Weekend memory (long runs, tyre sets): can be fetched again, so it goes in the cache.
            if let Ok(dir) = app.path().app_cache_dir() {
                weekend_fetch::set_path(dir.join("weekend.json"));
            }
            let visible_app = app.handle().clone();
            lights_task::restore(app.handle());
            let lights = app.state::<lights_task::Lights>().inner().clone();
            let lights_need = lights.clone();
            let phone = app.state::<phone_task::Phone>().inner().clone();
            let demand = client::Demand {
                need: Box::new(move || {
                    positions::set_timing(is_visible(&visible_app, "flying"));
                    client::Need {
                        // A phone that is watching needs the same as an overlay.
                        overlay: phone.watching() || any_overlay_visible(&visible_app),
                        lights: lights_need.wants_live(),
                        crashes: lights_need.wants_crashes(),
                    }
                }),
                wake: app.state::<OverlayWake>().0.clone(),
                idle_interval: client::IDLE_INTERVAL,
            };
            // The lights (Philips Hue) follow the same data, separately from the windows.
            let (lights_shared, lights_app) = (shared.clone(), app.handle().clone());
            tauri::async_runtime::spawn(async move {
                let tell = |status: &lights_task::LightsStatus| {
                    let _ = lights_app.emit("lights", status);
                };
                lights.run(lights_shared, lights_task::Pace::default(), tell).await
            });
            phone_task::start(app.handle());
            tauri::async_runtime::spawn(client::run(sink, shared, syncer.track_hint(), demand));
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                syncer
                    .run(move |status| {
                        let _ = handle.emit("sync", status);
                    })
                    .await
            });
            Ok(())
        })
        // Closing the settings window quits the whole app.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event
                && window.label() == windows::CONFIG
            {
                placement::save_all_placing(window.app_handle());
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            current_state,
            away_status,
            toggle_away,
            restart_app,
            shortcuts::set_shortcuts,
            app_menu::set_menu_texts,
            set_crash_display_seconds,
            set_car_positions,
            clicked::click_driver,
            set_sync_config,
            sync_status,
            sync_now,
            jump_to,
            jump_back,
            director_screens,
            director_choose,
            director_cut,
            set_overlay_visible,
            bring_window_here,
            overlay_visibility,
            placement::window_bounds,
            placement::set_window_bounds,
            placement::grow_window,
            placement::set_placing,
            placement::placing_state,
            window_menu::on_top_state,
            window_menu::set_on_top,
            window_menu::show_window_menu,
            profile_windows::setups_state,
            profile_windows::save_setup,
            profile_windows::delete_setup,
            profile_windows::open_setup,
            profile_windows::arrange_players,
            start_multiviewer::start_multiviewer,
            backup::read_settings_files,
            backup::save_backup,
            backup::open_backup,
            backup::apply_backup,
            fonts::own_fonts,
            fonts::open_font,
            fonts::save_font,
            lights_task::set_lights_config,
            lights_task::lights_status,
            lights_task::lights_find,
            lights_task::lights_pair,
            lights_task::lights_forget,
            lights_task::lights_rooms,
            lights_task::lights_preview,
            phone_task::phone_status,
            phone_task::phone_enable,
            phone_task::phone_unpair,
            problem_report::problem_report_data
        ])
        .build(tauri::generate_context!())
        .expect("error while starting the application")
        // Also save the positions when quitting outside the menu (Dock, logging out).
        .run(|app, event| {
            if let RunEvent::Exit = event {
                placement::save_all_placing(app);
                // And put the lights back: your room must not stay red.
                put_lights_back(app);
            }
        });
}
