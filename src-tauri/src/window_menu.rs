//! The right-click menu of every window: Reload and "Always on top". It replaces
//! the default menu of the web view, to which nothing can be added.
//! The rules are in `on_top.rs`.

use crate::on_top::{self, Action, Choices};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// What the user chose per window.
#[derive(Default)]
pub struct OnTop(Mutex<Choices>);

fn lock(state: &OnTop) -> MutexGuard<'_, Choices> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("always-on-top.json"))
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
    // On top is the same level for all windows; then the last one to come to the front
    // wins, and that is often an overlay. The settings window goes one level higher.
    if on && label == crate::windows::CONFIG {
        raise_above_overlays(&window);
    }
}

/// macOS: puts the settings window one level above the level "on top" just gave.
/// Note: Tauri (tao) does not put "on top" at Apple's level 3 but at level 5, so a
/// fixed level 4 was below the overlays. That is why we read the level and add one
/// to it; that way it stays right if tao ever changes it. Menus and notifications of
/// macOS are much higher still (24 and up).
#[cfg(target_os = "macos")]
fn raise_above_overlays(window: &WebviewWindow) {
    let target = window.clone();
    // After `set_always_on_top`, which goes through the same queue on the main thread; so
    // the level we read here is that of "on top", as the overlays have it too.
    let result = window.run_on_main_thread(move || {
        let Ok(ns_window) = target.ns_window() else { return };
        if ns_window.is_null() {
            return;
        }
        // SAFETY: a valid NSWindow of this window, on the main thread.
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

/// macOS: leaves a window on the desktop where it is, even if another desktop is
/// showing there (see `on_top::own_desktop`).
fn keep_on_own_desktop(window: &WebviewWindow) {
    change_desktop_behaviour(window, on_top::own_desktop);
}

/// Shows a window that the user opens. If it was closed, it appears on the desktop that
/// is showing now, not on that of the previous time; after that it stays there.
pub(crate) fn show_on_active_desktop(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible().unwrap_or(false) {
        return window.show();
    }
    change_desktop_behaviour(window, on_top::active_desktop);
    let result = window.show();
    // Only fix it in place a little later: straight afterwards, the window stays on its old
    // desktop (measured on macOS 27; 50 ms was enough there).
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        keep_on_own_desktop(&window);
    });
    result
}

/// This is how long macOS gets to bring a window that opens to the active desktop.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(250);

/// Adjusts the desktop behaviour, after what is already in the queue on the main thread.
#[cfg(target_os = "macos")]
fn change_desktop_behaviour(window: &WebviewWindow, change: fn(usize) -> usize) {
    let target = window.clone();
    let result = window.run_on_main_thread(move || {
        let Ok(ns_window) = target.ns_window() else { return };
        if ns_window.is_null() {
            return;
        }
        // SAFETY: a valid NSWindow of this window, on the main thread.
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

/// At start: applies the saved choices to the windows again.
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
    // The settings window: the user's choice, on top by default (and then
    // above the overlays). Also without a saved choice, because the level has to go up.
    apply(app, crate::windows::CONFIG, on_top::effective(&choices, crate::windows::CONFIG));
    *lock(&app.state::<OnTop>()) = choices;
}

/// Applies the saved choice to a window that has just been created.
pub fn apply_saved(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        keep_on_own_desktop(&window);
    }
    let on = on_top::effective(&lock(&app.state::<OnTop>()), label);
    apply(app, label, on);
}

/// Which windows are on top?
#[tauri::command]
pub fn on_top_state(state: tauri::State<'_, OnTop>) -> Choices {
    on_top::all(&lock(&state))
}

/// Turns "on top" for a window explicitly on or off, from the settings window.
/// Does the same as the menu item, but with a fixed value instead of a toggle.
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

/// "Switch driver" for a My driver window: the drivers per team, like
/// "Switch Stream" in MultiViewer. The page supplies the list.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DriverMenu {
    title: String,
    /// Racing number of the driver shown now; empty if there is none.
    current: String,
    groups: Vec<DriverGroup>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DriverGroup {
    team: String,
    cars: Vec<DriverChoice>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DriverChoice {
    number: String,
    text: String,
}

const DRIVER_PREFIX: &str = "driver-menu";

fn driver_menu_id(label: &str, number: &str) -> String {
    format!("{DRIVER_PREFIX}:{label}:{number}")
}

/// Only for My driver windows and a valid car number.
fn parse_driver_menu_id(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix(DRIVER_PREFIX)?.strip_prefix(':')?;
    let (label, number) = rest.split_once(':')?;
    let slot = label.strip_prefix("driver")?;
    let valid_label = !slot.is_empty() && slot.len() <= 2 && slot.bytes().all(|b| b.is_ascii_digit());
    let valid_number = !number.is_empty() && number.len() <= 3 && number.bytes().all(|b| b.is_ascii_digit());
    (valid_label && valid_number).then_some((label, number))
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DriverPicked {
    label: String,
    number: String,
}

fn driver_submenu(app: &AppHandle, label: &str, drivers: &DriverMenu) -> tauri::Result<Submenu<tauri::Wry>> {
    let submenu = Submenu::with_id(app, format!("{DRIVER_PREFIX}-sub:{label}"), &drivers.title, true)?;
    for (i, group) in drivers.groups.iter().enumerate() {
        if i > 0 {
            submenu.append(&PredefinedMenuItem::separator(app)?)?;
        }
        // The team name as a heading: grey, cannot be chosen.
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

/// Shows the menu at the mouse pointer. The page gives the texts in the chosen language.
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
        let reload = MenuItem::with_id(app, on_top::menu_id(Action::Reload, label), &reload_text, true, None::<&str>)?;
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

/// Carries out the chosen menu item. Other menus (of macOS itself) are ignored.
pub fn handle(app: &AppHandle, id: &str) {
    // A driver was chosen: the window itself changes the setting.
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
                && let Err(e) = window.reload()
            {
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
            "",
            "driver-menu",
            "driver-menu:driver1",
            "driver-menu:driver1:",
            "driver-menu:crash:44",
            "driver-menu:driver:44",
            "driver-menu:driver1:4x",
            "driver-menu:driver1:1234",
            "driver-menu-sub:driver1",
            "window-menu:reload:driver1",
            "driver-menu:driverx:4",
        ] {
            assert_eq!(parse_driver_menu_id(id), None, "{id}");
        }
    }
}
