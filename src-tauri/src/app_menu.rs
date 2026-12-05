//! De menubalk van macOS, met eigen regels voor Cmd+W en Cmd+Q.
//!
//! De standaardregel "Sluit venster" van macOS doet niets bij vensters zonder
//! titelbalk (de overlays), en de standaardregel "Stop" beëindigt de app zonder
//! dat nog niet vastgezette vensters hun plek bewaren. Daarom regelen we beide zelf.

use crate::{placement, windows};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager};

const CLOSE: &str = "app-menu:close";
const QUIT: &str = "app-menu:quit";

pub fn build(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let name = app.package_info().name.clone();
    let quit = MenuItem::with_id(app, QUIT, format!("Quit {name}"), true, Some("CmdOrCtrl+Q"))?;
    let close = MenuItem::with_id(app, CLOSE, "Close Window", true, Some("CmdOrCtrl+W"))?;
    let application = Submenu::with_items(
        app,
        &name,
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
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
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[&PredefinedMenuItem::minimize(app, None)?, &close],
    )?;
    Menu::with_items(app, &[&application, &edit, &window])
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
        crate::set_overlay_visible(app.clone(), label.clone(), false)
    } else {
        window.close().map_err(|e| e.to_string())
    };
    if let Err(e) = result {
        eprintln!("[companion] could not close window {label}: {e}");
    }
}

/// Voert Cmd+W en Cmd+Q uit. Andere menuregels worden genegeerd.
pub fn handle(app: &AppHandle, id: &str) {
    match id {
        CLOSE => close_focused(app),
        QUIT => {
            placement::save_all_placing(app);
            app.exit(0);
        }
        _ => {}
    }
}
