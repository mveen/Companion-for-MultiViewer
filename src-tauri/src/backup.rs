//! Alle instellingen in één bestand bewaren (exporteren) en terugzetten (importeren).
//!
//! De webpagina maakt en controleert het bestand (`src/lib/backup.ts`); deze kant
//! leest en schrijft alleen de instellingenbestanden uit de lijst hieronder, en
//! opent het venster van macOS om een plek of bestand te kiezen. Een naam die niet
//! in de lijst staat, wordt nooit geschreven.

use crate::{placement, profile_windows, storage, window_menu, windows, zoom};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

/// De instellingenbestanden in de map Application Support die in een backup gaan.
/// De logboeken horen er niet bij: die zijn geen instelling.
pub const FILES: [&str; 5] = [
    "window-positions.json",
    "window-setups.json",
    "always-on-top.json",
    "zoom.json",
    "config-window.json",
];

/// Groter is geen backup van Companion (een echte is een paar kB).
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

pub fn is_known(name: &str) -> bool {
    FILES.contains(&name)
}

/// Controleert wat er teruggezet gaat worden, voordat er iets wordt geschreven:
/// alleen bekende namen, geldige JSON en niet te groot. Alles of niets.
pub fn check(files: &BTreeMap<String, String>) -> Result<(), String> {
    let mut total = 0;
    for (name, text) in files {
        if !is_known(name) {
            return Err(format!("unknown settings file: {name}"));
        }
        total += text.len();
        if total > MAX_BYTES {
            return Err("backup too large".into());
        }
        if serde_json::from_str::<serde_json::Value>(text).is_err() {
            return Err(format!("damaged settings file: {name}"));
        }
    }
    Ok(())
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|e| e.to_string())
}

/// De instellingenbestanden zoals ze nu zijn; een bestand dat (nog) niet bestaat ontbreekt.
#[tauri::command]
pub fn read_settings_files(app: AppHandle) -> Result<BTreeMap<String, String>, String> {
    // Eerst bewaren wat nog alleen in het geheugen staat (vensters in de plaatsmodus,
    // de grootte van dit venster), zodat de backup is wat je nu ziet.
    placement::save_all_placing(&app);
    let dir = folder(&app)?;
    let mut out = BTreeMap::new();
    for name in FILES {
        if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
            out.insert(name.to_string(), text);
        }
    }
    Ok(out)
}

/// Vraagt waar de backup moet komen en schrijft hem daar. Geeft de bestandsnaam
/// terug, of niets als de gebruiker annuleerde.
#[tauri::command]
pub async fn save_backup(app: AppHandle, text: String, suggested: String, filter: String) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file().add_filter(filter, &["json"]).set_file_name(suggested);
    if let Some(window) = app.get_webview_window(windows::CONFIG) {
        dialog = dialog.set_parent(&window);
    }
    let Some(chosen) = dialog.blocking_save_file() else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    storage::write_atomic(&path, &text).map_err(|e| e.to_string())?;
    Ok(Some(file_name(&path)))
}

#[derive(Serialize)]
pub struct Opened {
    name: String,
    text: String,
}

/// Vraagt welke backup geopend moet worden en leest hem. Verandert nog niets.
#[tauri::command]
pub async fn open_backup(app: AppHandle, filter: String) -> Result<Option<Opened>, String> {
    let mut dialog = app.dialog().file().add_filter(filter, &["json"]);
    if let Some(window) = app.get_webview_window(windows::CONFIG) {
        dialog = dialog.set_parent(&window);
    }
    let Some(chosen) = dialog.blocking_pick_file() else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size as usize > MAX_BYTES {
        return Err("tooLarge".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|_| "notBackup".to_string())?;
    Ok(Some(Opened { name: file_name(&path), text }))
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Zet de instellingenbestanden uit een backup terug en past ze meteen toe, zonder
/// herstart. Een bestand dat niet in de backup zit, wordt verwijderd (dan geldt de
/// standaard), zodat je precies terugkrijgt wat je exporteerde. De overlay-vensters
/// laden daarna opnieuw; het configuratievenster doet dat zelf.
#[tauri::command]
pub async fn apply_backup(app: AppHandle, files: BTreeMap<String, String>) -> Result<(), String> {
    check(&files)?;
    let dir = folder(&app)?;
    // Vensters in de plaatsmodus zouden bij het vastzetten hun huidige plek bewaren,
    // over de teruggezette heen: zet die modus uit zonder te bewaren.
    placement::cancel_all_placing(&app);
    for name in FILES {
        let path = dir.join(name);
        match files.get(name) {
            Some(text) => storage::write_atomic(&path, text).map_err(|e| e.to_string())?,
            None => match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.to_string()),
            },
        }
    }
    // Dezelfde stappen als bij het starten, nu met de teruggezette bestanden.
    placement::restore(&app);
    window_menu::restore(&app);
    for label in windows::OVERLAYS {
        if app.get_webview_window(label).is_some() {
            window_menu::apply_saved(&app, label);
        }
    }
    profile_windows::restore(&app);
    let _ = app.emit("setups-changed", ());
    zoom::reapply(&app);
    placement::show_config(&app);
    for label in windows::OVERLAYS {
        if let Some(window) = app.get_webview_window(label)
            && let Err(e) = window.reload() {
                eprintln!("[companion] could not reload {label}: {e}");
            }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn accepts_known_files_with_valid_json() {
        assert!(check(&files(&[("zoom.json", r#"{"config":1.1}"#), ("window-setups.json", "[]")])).is_ok());
        assert!(check(&BTreeMap::new()).is_ok());
    }

    #[test]
    fn refuses_names_outside_the_list() {
        for name in ["../evil.json", "crash.log", "/tmp/x.json", "Zoom.json", "zoom.json/"] {
            assert!(check(&files(&[(name, "{}")])).is_err(), "{name}");
        }
    }

    #[test]
    fn refuses_damaged_or_huge_contents() {
        assert!(check(&files(&[("zoom.json", "{not json")])).is_err());
        let big = format!("\"{}\"", "x".repeat(MAX_BYTES));
        assert!(check(&files(&[("zoom.json", &big)])).is_err());
    }
}
