pub mod app_menu;
pub mod client;
pub mod crash;
pub mod geometry;
pub mod model;
pub mod on_top;
pub mod placement;
pub mod storage;
pub mod window_menu;
pub mod windows;

use client::{EventSink, Shared, SharedState};
use serde_json::Value;
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

/// Stuurt events van de verbindingslogica naar alle vensters.
struct TauriSink(AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.0.emit(event, payload);
    }
}

/// Geeft de laatst bekende toestand aan een venster dat net is geopend.
#[tauri::command]
fn current_state(state: tauri::State<'_, SharedState>) -> Shared {
    state.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Toont of verbergt een overlay-venster. Andere labels worden geweigerd, zodat
/// het configuratievenster niet per ongeluk verdwijnt.
#[tauri::command]
fn set_overlay_visible(app: AppHandle, label: String, visible: bool) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("window not found: {label}"))?;
    if visible {
        if windows::is_placeable(&label) {
            // Een venster dat tussen meldingen onzichtbaar is, opent altijd in de
            // plaatsmodus: zichtbaar, met bediening, tot je het vastzet.
            placement::begin_placing(&app, &label)?;
        } else {
            window.show().map_err(|e| e.to_string())?;
        }
    } else {
        // Een venster dat dicht gaat, stopt ook met plaatsen (en bewaart zijn plek).
        placement::end_placing(&app, &label);
        window.hide().map_err(|e| e.to_string())?;
    }
    // Vensters die alleen werk doen als ze open zijn (de radar) horen het hier.
    let _ = app.emit(
        "overlay-visibility",
        serde_json::json!({ "label": label, "visible": visible }),
    );
    Ok(())
}

/// Welke overlay-vensters nu zichtbaar zijn.
#[tauri::command]
fn overlay_visibility(app: AppHandle) -> HashMap<String, bool> {
    windows::OVERLAYS
        .iter()
        .map(|label| {
            let visible = app
                .get_webview_window(label)
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
            ((*label).to_string(), visible)
        })
        .collect()
}

/// De duur van de crashmelding uit de instellingen; geldt voor nieuwe meldingen.
#[tauri::command]
fn set_crash_display_seconds(seconds: u64) {
    crash::set_display_seconds(seconds);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(SharedState::default())
        .manage(placement::SavedGeometry::default())
        .manage(placement::Placing::default())
        .manage(window_menu::OnTop::default())
        .on_menu_event(|app, event| {
            window_menu::handle(app, event.id().as_ref());
            app_menu::handle(app, event.id().as_ref());
        })
        .setup(|app| {
            // Alleen macOS heeft een menubalk los van de vensters; elders zou het
            // menu in elke overlay verschijnen.
            if cfg!(target_os = "macos") {
                app.set_menu(app_menu::build(app.handle())?)?;
            }
            placement::restore(app.handle());
            placement::catch_clicks(app.handle());
            window_menu::restore(app.handle());
            placement::show_config(app.handle());
            let sink = TauriSink(app.handle().clone());
            let shared = app.state::<SharedState>().inner().clone();
            tauri::async_runtime::spawn(client::run(sink, shared));
            Ok(())
        })
        // Het configuratievenster sluiten sluit de hele app af.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event
                && window.label() == windows::CONFIG {
                    placement::save_all_placing(window.app_handle());
                    window.app_handle().exit(0);
                }
        })
        .invoke_handler(tauri::generate_handler![
            current_state,
            set_crash_display_seconds,
            set_overlay_visible,
            overlay_visibility,
            placement::overlay_placed,
            placement::window_bounds,
            placement::set_window_bounds,
            placement::set_placing,
            placement::placing_state,
            window_menu::on_top_state,
            window_menu::show_window_menu
        ])
        .build(tauri::generate_context!())
        .expect("fout bij het starten van de applicatie")
        // Ook bij stoppen buiten het menu om (Dock, uitloggen) de plekken bewaren.
        .run(|app, event| {
            if let RunEvent::Exit = event {
                placement::save_all_placing(app);
            }
        });
}
