//! The macOS menu bar, with our own items for Cmd+W and Cmd+Q.
//!
//! The standard macOS item "Close Window" does nothing for windows without a
//! title bar (the overlays), and the standard item "Quit" ends the app without
//! windows that are not locked yet saving their position. That is why we handle both ourselves.
//! "About" does not open a small standard macOS window, but the About view in
//! the settings window: with connections, stored data and licences.
//! "Check for Updates…" looks for a newer version, also when that is turned off at start.
//! The View menu zooms the settings window, with the same keys as MultiViewer.
//!
//! The texts come from the settings window, in the chosen language (`set_menu_texts`).
//! Until that window has loaded, the English from `ENGLISH` is shown.

use crate::shortcuts::{Action, Shortcuts};
use crate::{placement, windows, zoom};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager};

const ABOUT: &str = "app-menu:about";
const UPDATES: &str = "app-menu:check-updates";
const CLOSE: &str = "app-menu:close";
const BRING_BACK: &str = "app-menu:bring-back";
const QUIT: &str = "app-menu:quit";
const ACTUAL_SIZE: &str = "app-menu:actual-size";
const ZOOM_IN: &str = "app-menu:zoom-in";
const ZOOM_OUT: &str = "app-menu:zoom-out";
const EXPORT: &str = "app-menu:export-settings";
const IMPORT: &str = "app-menu:import-settings";
const SHORTCUTS: &str = "app-menu:shortcuts";
/// Menu items for the shortcut actions: this prefix plus the key of the action.
const PLAYBACK: &str = "app-menu:playback:";

/// All menu texts in English. The keys are those of `menu.bar.*` in
/// `src/lib/i18n/locales`; `src/lib/menuTexts.test.ts` checks that they stay the same.
const ENGLISH: &[(&str, &str)] = &[
    ("about", "About {app}"),
    ("checkUpdates", "Check for Updates…"),
    ("services", "Services"),
    ("hide", "Hide {app}"),
    ("hideOthers", "Hide Others"),
    ("quit", "Quit {app}"),
    ("file", "File"),
    ("exportSettings", "Export Settings…"),
    ("importSettings", "Import Settings…"),
    ("edit", "Edit"),
    ("undo", "Undo"),
    ("redo", "Redo"),
    ("cut", "Cut"),
    ("copy", "Copy"),
    ("paste", "Paste"),
    ("selectAll", "Select All"),
    ("view", "View"),
    ("actualSize", "Actual Size"),
    ("zoomIn", "Zoom In"),
    ("zoomOut", "Zoom Out"),
    ("playback", "Playback"),
    ("action.pauseAll", "Pause or Resume All Screens"),
    ("action.skipRedFlag", "Skip Red Flag"),
    ("action.sessionStart", "Jump to Session Start"),
    ("action.back", "Back 10 Seconds"),
    ("action.forward", "Forward 10 Seconds"),
    ("action.return", "Return to Where I Was"),
    ("action.toggleOverlays", "Hide or Show Overlays"),
    ("action.away", "Step Away or I'm Back"),
    ("shortcuts", "Keyboard Shortcuts…"),
    ("window", "Window"),
    ("minimise", "Minimise"),
    ("closeWindow", "Close Window"),
    ("bringBack", "Bring Back Lost Windows"),
];

/// The menu texts in the chosen language, as the settings window gave them.
#[derive(Default)]
pub struct MenuTexts(Mutex<HashMap<String, String>>);

/// The text for a key: in the chosen language, otherwise English, otherwise the key itself.
fn text_of(chosen: &HashMap<String, String>, key: &str, app_name: &str) -> String {
    let text = chosen
        .get(key)
        .map(String::as_str)
        .filter(|t| !t.trim().is_empty())
        .or_else(|| ENGLISH.iter().find(|(k, _)| *k == key).map(|(_, t)| *t))
        .unwrap_or(key);
    text.replace("{app}", app_name)
}

/// Puts the menu bar in another language. It is only rebuilt when something really changes.
#[tauri::command]
pub fn set_menu_texts(app: AppHandle, texts: HashMap<String, String>) {
    {
        let state = app.state::<MenuTexts>();
        let mut known = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if *known == texts {
            return;
        }
        *known = texts;
    }
    refresh(&app);
}

pub fn build(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let name = app.package_info().name.clone();
    let chosen =
        app.try_state::<MenuTexts>().map(|s| s.0.lock().unwrap_or_else(|e| e.into_inner()).clone()).unwrap_or_default();
    let text = |key: &str| text_of(&chosen, key, &name);
    let quit = MenuItem::with_id(app, QUIT, text("quit"), true, Some("CmdOrCtrl+Q"))?;
    let close = MenuItem::with_id(app, CLOSE, text("closeWindow"), true, Some("CmdOrCtrl+W"))?;
    let about = MenuItem::with_id(app, ABOUT, text("about"), true, None::<&str>)?;
    let updates = MenuItem::with_id(app, UPDATES, text("checkUpdates"), true, None::<&str>)?;
    let application = Submenu::with_items(
        app,
        &name,
        true,
        &[
            &about,
            &updates,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, Some(&text("services")))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some(&text("hide")))?,
            &PredefinedMenuItem::hide_others(app, Some(&text("hideOthers")))?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    // Save or restore all settings in one file (backup.rs).
    let file = Submenu::with_items(
        app,
        text("file"),
        true,
        &[
            &MenuItem::with_id(app, EXPORT, text("exportSettings"), true, None::<&str>)?,
            &MenuItem::with_id(app, IMPORT, text("importSettings"), true, None::<&str>)?,
        ],
    )?;
    // Needed to be able to cut and paste in an input field.
    let edit = Submenu::with_items(
        app,
        text("edit"),
        true,
        &[
            &PredefinedMenuItem::undo(app, Some(&text("undo")))?,
            &PredefinedMenuItem::redo(app, Some(&text("redo")))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some(&text("cut")))?,
            &PredefinedMenuItem::copy(app, Some(&text("copy")))?,
            &PredefinedMenuItem::paste(app, Some(&text("paste")))?,
            &PredefinedMenuItem::select_all(app, Some(&text("selectAll")))?,
        ],
    )?;
    // Same order and keys as MultiViewer's View menu.
    let view = Submenu::with_items(
        app,
        text("view"),
        true,
        &[
            &MenuItem::with_id(app, ACTUAL_SIZE, text("actualSize"), true, Some("CmdOrCtrl+0"))?,
            &MenuItem::with_id(app, ZOOM_IN, text("zoomIn"), true, Some("CmdOrCtrl+="))?,
            &MenuItem::with_id(app, ZOOM_OUT, text("zoomOut"), true, Some("CmdOrCtrl+-"))?,
        ],
    )?;
    // The actions of the shortcuts, which can also be chosen with the mouse. The key is shown if
    // it works; the global shortcut catches the press itself (`shortcuts::run` prevents
    // one press from counting twice).
    let known = app.try_state::<Shortcuts>();
    let mut actions = Vec::new();
    for (i, action) in Action::ALL.into_iter().enumerate() {
        if i == 3 || i == 6 || i == 7 {
            actions.push(Box::new(PredefinedMenuItem::separator(app)?) as Box<dyn tauri::menu::IsMenuItem<tauri::Wry>>);
        }
        let key = known.as_ref().and_then(|s| s.text_for(action));
        let id = format!("{PLAYBACK}{}", action.key());
        let label = text(&format!("action.{}", action.key()));
        // A key that the menu does not know must not break the menu: then without a key.
        let item = MenuItem::with_id(app, &id, &label, true, key.as_deref())
            .or_else(|_| MenuItem::with_id(app, &id, &label, true, None::<&str>))?;
        actions.push(Box::new(item));
    }
    actions.push(Box::new(PredefinedMenuItem::separator(app)?));
    actions.push(Box::new(MenuItem::with_id(app, SHORTCUTS, text("shortcuts"), true, None::<&str>)?));
    let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = actions.iter().map(|b| b.as_ref()).collect();
    let playback = Submenu::with_items(app, text("playback"), true, &refs)?;
    let window = Submenu::with_items(
        app,
        text("window"),
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some(&text("minimise")))?,
            &close,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, BRING_BACK, text("bringBack"), true, None::<&str>)?,
        ],
    )?;
    Menu::with_items(app, &[&application, &file, &edit, &view, &playback, &window])
}

/// Rebuilds the menu, after changing the shortcuts.
pub fn refresh(app: &AppHandle) {
    if !cfg!(target_os = "macos") {
        return;
    }
    match build(app) {
        Ok(menu) => {
            if let Err(e) = app.set_menu(menu) {
                eprintln!("[companion] could not update the menu: {e}");
            }
        }
        Err(e) => eprintln!("[companion] could not build the menu: {e}"),
    }
}

/// Closes the window that has the keyboard. An overlay closes as with
/// the Close button; closing the settings window quits the app, as always.
fn close_focused(app: &AppHandle) {
    let Some(window) = app.webview_windows().into_values().find(|w| w.is_focused().unwrap_or(false)) else {
        return;
    };
    let label = window.label().to_string();
    let result = if windows::is_overlay(&label) {
        crate::overlay_visible(app.clone(), label.clone(), false)
    } else {
        window.close().map_err(|e| e.to_string())
    };
    if let Err(e) = result {
        eprintln!("[companion] could not close window {label}: {e}");
    }
}

/// Brings the settings window to the front and lets it handle the `event`:
/// showing the About view, or looking for an update.
fn show_config_with(app: &AppHandle, event: &str) {
    placement::show_config_in_view(app);
    if let Err(e) = app.emit_to(windows::CONFIG, event, ()) {
        eprintln!("[companion] could not send {event} to the configuration window: {e}");
    }
}

/// Carries out About, looking for updates, exporting/importing, zooming, Cmd+W and Cmd+Q.
/// Other menu items are ignored.
pub fn handle(app: &AppHandle, id: &str) {
    match id {
        ABOUT => show_config_with(app, "show-about"),
        UPDATES => show_config_with(app, "check-updates"),
        EXPORT => show_config_with(app, "export-settings"),
        IMPORT => show_config_with(app, "import-settings"),
        SHORTCUTS => show_config_with(app, "show-shortcuts"),
        CLOSE => close_focused(app),
        BRING_BACK => placement::bring_back_lost(app),
        ACTUAL_SIZE => zoom::change(app, zoom::Change::Reset),
        ZOOM_IN => zoom::change(app, zoom::Change::In),
        ZOOM_OUT => zoom::change(app, zoom::Change::Out),
        QUIT => {
            placement::save_all_placing(app);
            app.exit(0);
        }
        _ => {
            if let Some(action) = id.strip_prefix(PLAYBACK).and_then(Action::from_key) {
                crate::shortcuts::run(app, action);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_comes_in_the_chosen_language_and_names_the_app() {
        let dutch =
            HashMap::from([("about".to_string(), "Over {app}".to_string()), ("quit".to_string(), " ".to_string())]);
        assert_eq!(text_of(&dutch, "about", "Companion"), "Over Companion");
        // If a text is missing or empty, English is shown.
        assert_eq!(text_of(&dutch, "quit", "Companion"), "Quit Companion");
        assert_eq!(text_of(&HashMap::new(), "about", "Companion"), "About Companion");
    }

    #[test]
    fn every_action_has_a_menu_text() {
        for action in Action::ALL {
            let key = format!("action.{}", action.key());
            assert!(ENGLISH.iter().any(|(k, _)| *k == key), "{key}");
        }
    }

    #[test]
    fn menu_ids_do_not_clash_with_the_window_menu() {
        for id in [
            ABOUT,
            UPDATES,
            CLOSE,
            BRING_BACK,
            QUIT,
            ACTUAL_SIZE,
            ZOOM_IN,
            ZOOM_OUT,
            EXPORT,
            IMPORT,
            SHORTCUTS,
            PLAYBACK,
        ] {
            assert!(id.starts_with("app-menu:"));
        }
    }
}
