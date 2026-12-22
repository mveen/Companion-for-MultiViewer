//! Het rechtsklikmenu van elk venster: Reload en "Altijd bovenop". Het vervangt
//! het standaardmenu van de webweergave, waar niets aan toe te voegen is.
//! De rekenregels staan in `on_top.rs`.

use crate::on_top::{self, Action, Choices};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// Wat de gebruiker per venster koos.
#[derive(Default)]
pub struct OnTop(Mutex<Choices>);

fn lock(state: &OnTop) -> MutexGuard<'_, Choices> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_file(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("always-on-top.json"))
}

fn write_file(app: &AppHandle, choices: &Choices) {
    let Some(path) = config_file(app) else { return };
    if let Err(e) = crate::storage::write_atomic(&path, &on_top::serialize(choices)) {
        eprintln!("[companion] could not save always on top: {e}");
    }
}

fn apply(app: &AppHandle, label: &str, on: bool) {
    let Some(window) = app.get_webview_window(label) else { return };
    if let Err(e) = window.set_always_on_top(on) {
        eprintln!("[companion] could not set always on top for {label}: {e}");
        return;
    }
    // Bovenop is voor alle vensters dezelfde laag; dan wint wie het laatst naar voren
    // kwam, en dat is vaak een overlay. Het configuratievenster gaat een laag hoger.
    if on && label == crate::windows::CONFIG {
        raise_above_overlays(&window);
    }
}

/// macOS: zet het configuratievenster één laag boven de laag die "bovenop" net gaf.
/// Let op: Tauri (tao) zet "bovenop" niet op Apple's laag 3 maar op laag 5, dus een
/// vaste laag 4 lag ónder de overlays. Daarom lezen we de laag uit en tellen er één
/// bij op; zo blijft het kloppen als tao dat ooit verandert. Menu's en meldingen van
/// macOS liggen nog veel hoger (24 en hoger).
#[cfg(target_os = "macos")]
fn raise_above_overlays(window: &WebviewWindow) {
    let target = window.clone();
    // Na `set_always_on_top`, dat via dezelfde wachtrij op de hoofddraad loopt; dus
    // de laag die we hier lezen is die van "bovenop", zoals de overlays die ook hebben.
    let result = window.run_on_main_thread(move || {
        let Ok(ns_window) = target.ns_window() else { return };
        if ns_window.is_null() {
            return;
        }
        // SAFETY: een geldig NSWindow van dit venster, op de hoofddraad.
        unsafe {
            let ns_window = &*(ns_window as *const objc2::runtime::AnyObject);
            let floating: isize = objc2::msg_send![ns_window, level];
            let level = on_top::config_level(floating);
            let _: () = objc2::msg_send![ns_window, setLevel: level];
        }
    });
    if let Err(e) = result {
        eprintln!("[companion] could not raise the configuration window: {e}");
    }
}

#[cfg(not(target_os = "macos"))]
fn raise_above_overlays(_window: &WebviewWindow) {}

/// macOS: laat een venster op het bureaublad staan waar het staat, ook als daar een
/// ander bureaublad te zien is (zie `on_top::own_desktop`).
fn keep_on_own_desktop(window: &WebviewWindow) {
    change_desktop_behaviour(window, on_top::own_desktop);
}

/// Toont een venster dat de gebruiker opent. Was het dicht, dan verschijnt het op het
/// bureaublad dat nu te zien is, niet op dat van de vorige keer; daarna blijft het daar.
pub(crate) fn show_on_active_desktop(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible().unwrap_or(false) {
        return window.show();
    }
    change_desktop_behaviour(window, on_top::active_desktop);
    let result = window.show();
    // Pas even later vastzetten: meteen erachteraan blijft het venster op zijn oude
    // bureaublad (gemeten op macOS 27; 50 ms was daar genoeg).
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        keep_on_own_desktop(&window);
    });
    result
}

/// Zo lang krijgt macOS om een venster dat opengaat naar het actieve bureaublad te halen.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(250);

/// Past het bureaubladgedrag aan, na wat er al in de wachtrij op de hoofddraad staat.
#[cfg(target_os = "macos")]
fn change_desktop_behaviour(window: &WebviewWindow, change: fn(usize) -> usize) {
    let target = window.clone();
    let result = window.run_on_main_thread(move || {
        let Ok(ns_window) = target.ns_window() else { return };
        if ns_window.is_null() {
            return;
        }
        // SAFETY: een geldig NSWindow van dit venster, op de hoofddraad.
        unsafe {
            let ns_window = &*(ns_window as *const objc2::runtime::AnyObject);
            let current: usize = objc2::msg_send![ns_window, collectionBehavior];
            let _: () = objc2::msg_send![ns_window, setCollectionBehavior: change(current)];
        }
    });
    if let Err(e) = result {
        eprintln!("[companion] could not set the desktop behaviour of {}: {e}", window.label());
    }
}

#[cfg(not(target_os = "macos"))]
fn change_desktop_behaviour(_window: &WebviewWindow, _change: fn(usize) -> usize) {}

/// Bij het starten: zet de bewaarde keuzes weer op de vensters.
pub fn restore(app: &AppHandle) {
    for window in app.webview_windows().values() {
        keep_on_own_desktop(window);
    }
    let choices = config_file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| on_top::parse(&text))
        .unwrap_or_default();
    for (label, on) in &choices {
        apply(app, label, *on);
    }
    // Het configuratievenster: de keuze van de gebruiker, standaard bovenop (en dan
    // boven de overlays). Ook zonder bewaarde keuze, want de laag moet omhoog.
    apply(app, crate::windows::CONFIG, on_top::effective(&choices, crate::windows::CONFIG));
    *lock(&app.state::<OnTop>()) = choices;
}

/// Zet de bewaarde keuze op een venster dat net is gemaakt.
pub fn apply_saved(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        keep_on_own_desktop(&window);
    }
    let on = on_top::effective(&lock(&app.state::<OnTop>()), label);
    apply(app, label, on);
}

/// Welke vensters staan bovenop?
#[tauri::command]
pub fn on_top_state(state: tauri::State<'_, OnTop>) -> Choices {
    on_top::all(&lock(&state))
}

/// Zet "bovenop" voor een venster expliciet aan of uit, vanuit het configuratievenster.
/// Doet hetzelfde als de menuregel, maar met een vaste waarde in plaats van een wissel.
#[tauri::command]
pub fn set_on_top(app: AppHandle, label: String, on: bool) -> Result<(), String> {
    if !on_top::is_choosable(&label) {
        return Err(format!("on top is not a choice for {label}"));
    }
    let snapshot = {
        let state = app.state::<OnTop>();
        let mut choices = lock(&state);
        choices.insert(label.clone(), on);
        choices.clone()
    };
    apply(&app, &label, on);
    write_file(&app, &snapshot);
    let _ = app.emit("on-top-changed", ());
    Ok(())
}

/// "Switch driver" voor een Mijn coureur-venster: per team de coureurs, zoals
/// "Switch Stream" in MultiViewer. De pagina levert de lijst.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverMenu {
    title: String,
    current: String,
    groups: Vec<DriverGroup>,
}

#[derive(Deserialize)]
pub struct DriverGroup {
    team: String,
    cars: Vec<DriverChoice>,
}

#[derive(Deserialize)]
pub struct DriverChoice {
    number: String,
    text: String,
}

const DRIVER_PREFIX: &str = "driver-menu";

fn driver_menu_id(label: &str, number: &str) -> String {
    format!("{DRIVER_PREFIX}:{label}:{number}")
}

/// Alleen voor Mijn coureur-vensters en een geldig startnummer.
fn parse_driver_menu_id(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix(DRIVER_PREFIX)?.strip_prefix(':')?;
    let (label, number) = rest.split_once(':')?;
    let slot = label.strip_prefix("driver")?;
    let valid_label = !slot.is_empty() && slot.len() <= 2 && slot.bytes().all(|b| b.is_ascii_digit());
    let valid_number =
        !number.is_empty() && number.len() <= 3 && number.bytes().all(|b| b.is_ascii_digit());
    (valid_label && valid_number).then_some((label, number))
}

#[derive(Clone, Serialize)]
struct DriverPicked {
    label: String,
    number: String,
}

fn driver_submenu(
    app: &AppHandle,
    label: &str,
    drivers: &DriverMenu,
) -> tauri::Result<Submenu<tauri::Wry>> {
    let submenu = Submenu::with_id(app, format!("{DRIVER_PREFIX}-sub:{label}"), &drivers.title, true)?;
    for (i, group) in drivers.groups.iter().enumerate() {
        if i > 0 {
            submenu.append(&PredefinedMenuItem::separator(app)?)?;
        }
        // De teamnaam als kopje: grijs, niet te kiezen.
        submenu.append(&MenuItem::new(app, &group.team, false, None::<&str>)?)?;
        for car in &group.cars {
            submenu.append(&CheckMenuItem::with_id(
                app,
                driver_menu_id(label, &car.number),
                &car.text,
                true,
                car.number == drivers.current,
                None::<&str>,
            )?)?;
        }
    }
    Ok(submenu)
}

/// Toont het menu bij de muisaanwijzer. De pagina geeft de teksten in de gekozen taal.
#[tauri::command]
pub async fn show_window_menu(
    window: WebviewWindow,
    reload_text: String,
    on_top_text: String,
    drivers: Option<DriverMenu>,
) -> Result<(), String> {
    let app = window.app_handle();
    let label = window.label();
    let checked = on_top::effective(&lock(&app.state::<OnTop>()), label);
    let build = || -> tauri::Result<Menu<tauri::Wry>> {
        let reload = MenuItem::with_id(
            app,
            on_top::menu_id(Action::Reload, label),
            &reload_text,
            true,
            None::<&str>,
        )?;
        let top = CheckMenuItem::with_id(
            app,
            on_top::menu_id(Action::ToggleOnTop, label),
            &on_top_text,
            true,
            checked,
            None::<&str>,
        )?;
        let switch = match &drivers {
            Some(d) if !d.groups.is_empty() => Some(driver_submenu(app, label, d)?),
            _ => None,
        };
        let separator = PredefinedMenuItem::separator(app)?;
        let mut items: Vec<&dyn IsMenuItem<tauri::Wry>> = Vec::new();
        if let Some(switch) = &switch {
            items.push(switch);
            items.push(&separator);
        }
        items.push(&reload);
        if on_top::is_choosable(label) {
            items.push(&top);
        }
        Menu::with_items(app, &items)
    };
    let menu = build().map_err(|e| e.to_string())?;
    window.popup_menu(&menu).map_err(|e| e.to_string())
}

/// Voert de gekozen menuregel uit. Andere menu's (van macOS zelf) worden genegeerd.
pub fn handle(app: &AppHandle, id: &str) {
    // Een coureur gekozen: het venster zelf past de instelling aan.
    if let Some((label, number)) = parse_driver_menu_id(id) {
        let picked = DriverPicked { label: label.to_string(), number: number.to_string() };
        if let Err(e) = app.emit("driver-picked", picked) {
            eprintln!("[companion] could not switch driver for {label}: {e}");
        }
        return;
    }
    let Some((action, label)) = on_top::parse_menu_id(id) else { return };
    match action {
        Action::Reload => {
            if let Some(window) = app.get_webview_window(label)
                && let Err(e) = window.reload() {
                    eprintln!("[companion] could not reload {label}: {e}");
                }
        }
        Action::ToggleOnTop => {
            let state = app.state::<OnTop>();
            let (on, snapshot) = {
                let mut choices = lock(&state);
                let on = !on_top::effective(&choices, label);
                choices.insert(label.to_string(), on);
                (on, choices.clone())
            };
            apply(app, label, on);
            write_file(app, &snapshot);
            let _ = app.emit("on-top-changed", ());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_menu_ids_round_trip() {
        assert_eq!(parse_driver_menu_id(&driver_menu_id("driver2", "44")), Some(("driver2", "44")));
        assert_eq!(parse_driver_menu_id(&driver_menu_id("driver1", "1")), Some(("driver1", "1")));
    }

    #[test]
    fn foreign_or_broken_driver_menu_ids_are_ignored() {
        for id in [
            "", "driver-menu", "driver-menu:driver1", "driver-menu:driver1:", "driver-menu:crash:44",
            "driver-menu:driver:44", "driver-menu:driver1:4x", "driver-menu:driver1:1234",
            "driver-menu-sub:driver1", "window-menu:reload:driver1", "driver-menu:driverx:4",
        ] {
            assert_eq!(parse_driver_menu_id(id), None, "{id}");
        }
    }
}
