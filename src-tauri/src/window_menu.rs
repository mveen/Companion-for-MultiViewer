//! Het rechtsklikmenu van elk venster: Reload en "Altijd bovenop". Het vervangt
//! het standaardmenu van de webweergave, waar niets aan toe te voegen is.
//! De rekenregels staan in `on_top.rs`.

use crate::on_top::{self, Action, Choices};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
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
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, on_top::serialize(choices)) {
        eprintln!("[companion] could not save always on top: {e}");
    }
}

fn apply(app: &AppHandle, label: &str, on: bool) {
    if let Some(window) = app.get_webview_window(label) {
        if let Err(e) = window.set_always_on_top(on) {
            eprintln!("[companion] could not set always on top for {label}: {e}");
        }
    }
}

/// Bij het starten: zet de bewaarde keuzes weer op de vensters.
pub fn restore(app: &AppHandle) {
    let choices = config_file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| on_top::parse(&text))
        .unwrap_or_default();
    for (label, on) in &choices {
        apply(app, label, *on);
    }
    *lock(&app.state::<OnTop>()) = choices;
}

/// Zet de bewaarde keuze op een venster dat net is gemaakt.
pub fn apply_saved(app: &AppHandle, label: &str) {
    let on = on_top::effective(&lock(&app.state::<OnTop>()), label);
    apply(app, label, on);
}

/// Welke vensters staan bovenop?
#[tauri::command]
pub fn on_top_state(state: tauri::State<'_, OnTop>) -> Choices {
    on_top::all(&lock(&state))
}

/// Toont het menu bij de muisaanwijzer. De pagina geeft de teksten in de gekozen taal.
#[tauri::command]
pub async fn show_window_menu(
    window: WebviewWindow,
    reload_text: String,
    on_top_text: String,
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
        Menu::with_items(app, &[&reload, &top])
    };
    let menu = build().map_err(|e| e.to_string())?;
    window.popup_menu(&menu).map_err(|e| e.to_string())
}

/// Voert de gekozen menuregel uit. Andere menu's (van macOS zelf) worden genegeerd.
pub fn handle(app: &AppHandle, id: &str) {
    let Some((action, label)) = on_top::parse_menu_id(id) else { return };
    match action {
        Action::Reload => {
            if let Some(window) = app.get_webview_window(label) {
                if let Err(e) = window.reload() {
                    eprintln!("[companion] could not reload {label}: {e}");
                }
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
