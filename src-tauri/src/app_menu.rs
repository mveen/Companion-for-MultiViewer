//! De menubalk van macOS, met eigen regels voor Cmd+W en Cmd+Q.
//!
//! De standaardregel "Sluit venster" van macOS doet niets bij vensters zonder
//! titelbalk (de overlays), en de standaardregel "Stop" beëindigt de app zonder
//! dat nog niet vastgezette vensters hun plek bewaren. Daarom regelen we beide zelf.
//! "About" opent geen klein standaardvenster van macOS, maar de About-weergave in
//! het configuratievenster: met verbindingen, opgeslagen gegevens en licenties.
//! "Check for Updates…" zoekt een nieuwere versie, ook als dat bij de start uit staat.
//! Het menu View zoomt het configuratievenster, met dezelfde toetsen als MultiViewer.

use crate::{placement, windows, zoom};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager};

const ABOUT: &str = "app-menu:about";
const UPDATES: &str = "app-menu:check-updates";
const CLOSE: &str = "app-menu:close";
const QUIT: &str = "app-menu:quit";
const ACTUAL_SIZE: &str = "app-menu:actual-size";
const ZOOM_IN: &str = "app-menu:zoom-in";
const ZOOM_OUT: &str = "app-menu:zoom-out";
const EXPORT: &str = "app-menu:export-settings";
const IMPORT: &str = "app-menu:import-settings";

pub fn build(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let name = app.package_info().name.clone();
    let quit = MenuItem::with_id(app, QUIT, format!("Quit {name}"), true, Some("CmdOrCtrl+Q"))?;
    let close = MenuItem::with_id(app, CLOSE, "Close Window", true, Some("CmdOrCtrl+W"))?;
    let about = MenuItem::with_id(app, ABOUT, about_text(&name), true, None::<&str>)?;
    let updates = MenuItem::with_id(app, UPDATES, "Check for Updates\u{2026}", true, None::<&str>)?;
    let application = Submenu::with_items(
        app,
        &name,
        true,
        &[
            &about,
            &updates,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    // Alle instellingen in één bestand bewaren of terugzetten (backup.rs).
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &MenuItem::with_id(app, EXPORT, "Export Settings\u{2026}", true, None::<&str>)?,
            &MenuItem::with_id(app, IMPORT, "Import Settings\u{2026}", true, None::<&str>)?,
        ],
    )?;
    // Nodig om in een invoerveld te kunnen knippen en plakken.
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    // Zelfde volgorde en toetsen als het menu View van MultiViewer.
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &MenuItem::with_id(app, ACTUAL_SIZE, "Actual Size", true, Some("CmdOrCtrl+0"))?,
            &MenuItem::with_id(app, ZOOM_IN, "Zoom In", true, Some("CmdOrCtrl+="))?,
            &MenuItem::with_id(app, ZOOM_OUT, "Zoom Out", true, Some("CmdOrCtrl+-"))?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[&PredefinedMenuItem::minimize(app, None)?, &close],
    )?;
    Menu::with_items(app, &[&application, &file, &edit, &view, &window])
}

/// Sluit het venster dat het toetsenbord heeft. Een overlay gaat dicht zoals met
/// de knop Close; het configuratievenster sluiten sluit de app, zoals altijd.
fn close_focused(app: &AppHandle) {
    let Some(window) = app
        .webview_windows()
        .into_values()
        .find(|w| w.is_focused().unwrap_or(false))
    else {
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

/// De menuregel, zoals macOS die zelf ook schrijft: "About <app>".
fn about_text(name: &str) -> String {
    format!("About {name}")
}

/// Haalt het configuratievenster naar voren en laat het `event` afhandelen:
/// de About-weergave tonen, of zoeken naar een update.
fn show_config_with(app: &AppHandle, event: &str) {
    let Some(window) = app.get_webview_window(windows::CONFIG) else { return };
    let _ = window.unminimize();
    if let Err(e) = window.show() {
        eprintln!("[companion] could not show the configuration window: {e}");
    }
    let _ = window.set_focus();
    if let Err(e) = app.emit_to(windows::CONFIG, event, ()) {
        eprintln!("[companion] could not send {event} to the configuration window: {e}");
    }
}

/// Voert About, updates zoeken, exporteren/importeren, zoomen, Cmd+W en Cmd+Q uit. Andere menuregels worden genegeerd.
pub fn handle(app: &AppHandle, id: &str) {
    match id {
        ABOUT => show_config_with(app, "show-about"),
        UPDATES => show_config_with(app, "check-updates"),
        EXPORT => show_config_with(app, "export-settings"),
        IMPORT => show_config_with(app, "import-settings"),
        CLOSE => close_focused(app),
        ACTUAL_SIZE => zoom::change(app, zoom::Change::Reset),
        ZOOM_IN => zoom::change(app, zoom::Change::In),
        ZOOM_OUT => zoom::change(app, zoom::Change::Out),
        QUIT => {
            placement::save_all_placing(app);
            app.exit(0);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_about_line_names_the_app() {
        assert_eq!(about_text("Companion for MultiViewer"), "About Companion for MultiViewer");
    }

    #[test]
    fn menu_ids_do_not_clash_with_the_window_menu() {
        for id in [ABOUT, UPDATES, CLOSE, QUIT, ACTUAL_SIZE, ZOOM_IN, ZOOM_OUT, EXPORT, IMPORT] {
            assert!(id.starts_with("app-menu:"));
        }
    }
}
