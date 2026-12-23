pub mod app_menu;
pub mod away;
pub mod backup;
pub mod circuits;
pub mod client;
pub mod common;
pub mod contract;
pub mod crash;
pub mod desktops;
pub mod director;
pub mod geometry;
pub mod graphql;
pub mod hue;
pub mod lap_archive;
pub mod lap_log;
pub mod laps;
pub mod lights;
pub mod lights_task;
pub mod model;
pub mod multiviewer;
pub mod on_top;
pub mod openf1;
pub mod panic_log;
pub mod passes;
pub mod phone;
pub mod phone_task;
pub mod pit_topics;
pub mod pits;
pub mod placement;
pub mod positions;
pub mod profile_windows;
pub mod profiles;
pub mod publish;
pub mod quali;
pub mod session;
pub mod shortcuts;
pub mod storage;
pub mod sync;
pub mod timeline;
pub mod timing;
pub mod tyres;
pub mod weekend;
pub mod weekend_fetch;
pub mod window_menu;
pub mod windows;
pub mod zoom;

use client::{EventSink, Shared, SharedState};
use serde_json::Value;
use sync::{SyncStatus, Syncer};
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

/// Of je "even weg" bent, en zo ja sinds wanneer (voor een venster dat net opent).
#[tauri::command]
fn away_status(away: tauri::State<'_, away::Away>) -> away::AwayStatus {
    away.status()
}

/// De knop "Even weg" / "Terug" in de vensters: hetzelfde als de sneltoets.
#[tauri::command]
fn toggle_away(app: AppHandle) {
    shortcuts::run(&app, shortcuts::Action::Away);
}

/// Instellingen voor het automatisch gelijkzetten.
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

/// Toont of verbergt een overlay-venster. Andere labels worden geweigerd, zodat
/// het configuratievenster niet per ongeluk verdwijnt.
/// Async, omdat een venster maken niet op de hoofddraad mag wachten.
#[tauri::command]
async fn set_overlay_visible(app: AppHandle, label: String, visible: bool) -> Result<(), String> {
    overlay_visible(app, label, visible)
}

fn overlay_visible(app: AppHandle, label: String, visible: bool) -> Result<(), String> {
    if !windows::is_overlay(&label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    if visible {
        placement::ensure_window(&app, &label)?;
    }
    // Een venster dat nog nooit is geopend, bestaat niet en is dus al dicht.
    let Some(window) = app.get_webview_window(&label) else {
        return if visible { Err(format!("window not found: {label}")) } else { Ok(()) };
    };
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
    overlays_changed(&app);
    Ok(())
}

/// Toont een overlay weer op zijn plek, zonder plaatsmodus: voor de sneltoets die
/// overlays verbergt en terugzet. Bewust anders dan `overlay_visible(true)`, dat een
/// venster opent om het te plaatsen.
pub(crate) fn show_overlay_quietly(app: &AppHandle, label: &str) -> Result<(), String> {
    if !windows::is_overlay(label) {
        return Err(format!("unknown overlay window: {label}"));
    }
    placement::ensure_window(app, label)?;
    let window = app.get_webview_window(label).ok_or_else(|| format!("window not found: {label}"))?;
    window.show().map_err(|e| e.to_string())?;
    let _ = app.emit("overlay-visibility", serde_json::json!({ "label": label, "visible": true }));
    overlays_changed(app);
    Ok(())
}

/// Seintje voor de verbinding met MultiViewer, die zonder zichtbare overlay of lampen
/// rustiger aan doet (zie `client::Demand`).
struct OverlayWake(std::sync::Arc<tokio::sync::Notify>);

/// Na het tonen of verbergen van een overlay: de verbinding kijkt meteen opnieuw.
pub(crate) fn overlays_changed(app: &AppHandle) {
    if let Some(wake) = app.try_state::<OverlayWake>() {
        wake.0.notify_one();
    }
}

/// Of er minstens één overlay zichtbaar is.
fn any_overlay_visible(app: &AppHandle) -> bool {
    windows::OVERLAYS.iter().any(|label| {
        app.get_webview_window(label)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false)
    })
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

/// De open onboards in MultiViewer, en welke het regisseurscherm is.
#[tauri::command]
async fn director_screens(director: tauri::State<'_, director::Director>) -> Result<Vec<director::Screen>, String> {
    director.screens().await
}

/// Maakt deze onboard het regisseurscherm.
#[tauri::command]
fn director_choose(director: tauri::State<'_, director::Director>, id: String) {
    director.choose(id);
}

/// Zet de onboard van deze coureur op het regisseurscherm.
#[tauri::command]
async fn director_cut(
    director: tauri::State<'_, director::Director>,
    syncer: tauri::State<'_, Syncer>,
    tla: String,
) -> Result<director::Cut, String> {
    director.cut(&syncer, &tla).await
}

/// De duur van de crashmelding uit de instellingen; geldt voor nieuwe meldingen.
#[tauri::command]
fn set_crash_display_seconds(seconds: u64) {
    crash::set_display_seconds(seconds);
}

/// Het sectorvenster toont de auto's op de kaart, of niet meer.
#[tauri::command]
fn set_car_positions(wanted: bool) {
    positions::set_wanted(wanted);
}

/// Wacht heel even tot de lampen terug zijn (als Companion ze veranderd had).
fn put_lights_back(app: &AppHandle) {
    let lights = app.state::<lights_task::Lights>().inner().clone();
    tauri::async_runtime::block_on(lights.close());
}

/// Start de app opnieuw, na het installeren van een update. Eerst bewaren de
/// vensters die nog niet zijn vastgezet hun plek, net als bij Stop.
#[tauri::command]
fn restart_app(app: AppHandle) {
    placement::save_all_placing(&app);
    put_lights_back(&app);
    app.restart();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Zoekt en installeert updates, alleen op verzoek van het configuratievenster
        // (capabilities/config.json). Adres en sleutel staan in tauri.conf.json.
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Alleen het venster van macOS om een plek of bestand te kiezen, bij exporteren
        // en importeren; aangeroepen vanuit Rust (backup.rs), niet vanuit de pagina's.
        .plugin(tauri_plugin_dialog::init())
        // Globale sneltoetsen (shortcuts.rs); welke toetsen, zegt het configuratievenster.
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
            // Alleen macOS heeft een menubalk los van de vensters; elders zou het
            // menu in elke overlay verschijnen.
            if cfg!(target_os = "macos") {
                app.set_menu(app_menu::build(app.handle())?)?;
            }
            placement::restore(app.handle());
            placement::catch_clicks(app.handle());
            window_menu::restore(app.handle());
            profile_windows::restore(app.handle());
            zoom::restore(app.handle());
            placement::show_config(app.handle());
            let sink = TauriSink(app.handle().clone());
            let shared = app.state::<SharedState>().inner().clone();
            let syncer = app.state::<Syncer>().inner().clone();
            // Logboek van de sprongen: ~/Library/Logs/<app>/jumps.log op macOS.
            if let Ok(dir) = app.path().app_log_dir() {
                syncer.set_log_path(dir.join("jumps.log"));
                // Crasht Companion zelf, dan staat in crash.log waar en waarom.
                panic_log::install(dir.join("crash.log"));
                // Meting van de lopende rondetijd op het afvalbord.
                lap_log::set_path(dir.join("laptimer.log"));
            }
            // Weekendgeheugen (long runs, bandensets): opnieuw op te halen, dus in de cache.
            if let Ok(dir) = app.path().app_cache_dir() {
                weekend_fetch::set_path(dir.join("weekend.json"));
            }
            let visible_app = app.handle().clone();
            lights_task::restore(app.handle());
            let lights = app.state::<lights_task::Lights>().inner().clone();
            let lights_need = lights.clone();
            let phone = app.state::<phone_task::Phone>().inner().clone();
            let demand = client::Demand {
                need: Box::new(move || client::Need {
                    // Een telefoon die meekijkt heeft hetzelfde nodig als een overlay.
                    overlay: phone.watching() || any_overlay_visible(&visible_app),
                    lights: lights_need.wants_live(),
                    crashes: lights_need.wants_crashes(),
                }),
                wake: app.state::<OverlayWake>().0.clone(),
                idle_interval: client::IDLE_INTERVAL,
            };
            // De lampen (Philips Hue) volgen dezelfde gegevens, los van de vensters.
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
            away_status,
            toggle_away,
            restart_app,
            shortcuts::set_shortcuts,
            app_menu::set_menu_texts,
            set_crash_display_seconds,
            set_car_positions,
            set_sync_config,
            sync_status,
            sync_now,
            jump_to,
            jump_back,
            director_screens,
            director_choose,
            director_cut,
            set_overlay_visible,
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
            backup::read_settings_files,
            backup::save_backup,
            backup::open_backup,
            backup::apply_backup,
            lights_task::set_lights_config,
            lights_task::lights_status,
            lights_task::lights_find,
            lights_task::lights_pair,
            lights_task::lights_forget,
            lights_task::lights_rooms,
            lights_task::lights_preview,
            phone_task::phone_status,
            phone_task::phone_enable,
            phone_task::phone_unpair
        ])
        .build(tauri::generate_context!())
        .expect("fout bij het starten van de applicatie")
        // Ook bij stoppen buiten het menu om (Dock, uitloggen) de plekken bewaren.
        .run(|app, event| {
            if let RunEvent::Exit = event {
                placement::save_all_placing(app);
                // En de lampen terug: je kamer mag niet rood blijven.
                put_lights_back(app);
            }
        });
}
