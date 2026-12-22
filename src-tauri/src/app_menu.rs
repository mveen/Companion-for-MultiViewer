//! De menubalk van macOS, met eigen regels voor Cmd+W en Cmd+Q.
//!
//! De standaardregel "Sluit venster" van macOS doet niets bij vensters zonder
//! titelbalk (de overlays), en de standaardregel "Stop" beëindigt de app zonder
//! dat nog niet vastgezette vensters hun plek bewaren. Daarom regelen we beide zelf.
//! "About" opent geen klein standaardvenster van macOS, maar de About-weergave in
//! het configuratievenster: met verbindingen, opgeslagen gegevens en licenties.
//! "Check for Updates…" zoekt een nieuwere versie, ook als dat bij de start uit staat.
//! Het menu View zoomt het configuratievenster, met dezelfde toetsen als MultiViewer.
//!
//! De teksten komen van het configuratievenster, in de gekozen taal (`set_menu_texts`).
//! Tot dat venster geladen is, staat er het Engels uit `ENGLISH`.

use crate::shortcuts::{Action, Shortcuts};
use crate::{placement, windows, zoom};
use std::collections::HashMap;
use std::sync::Mutex;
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
const SHORTCUTS: &str = "app-menu:shortcuts";
/// Menuregels voor de sneltoetsacties: dit voorvoegsel plus de sleutel van de actie.
const PLAYBACK: &str = "app-menu:playback:";

/// Alle menuteksten in het Engels. De sleutels zijn die van `menu.bar.*` in
/// `src/lib/i18n/locales`; `src/lib/menuTexts.test.ts` controleert dat ze gelijk blijven.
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
];

/// De menuteksten in de gekozen taal, zoals het configuratievenster ze gaf.
#[derive(Default)]
pub struct MenuTexts(Mutex<HashMap<String, String>>);

/// De tekst bij een sleutel: in de gekozen taal, anders Engels, anders de sleutel zelf.
fn text_of(chosen: &HashMap<String, String>, key: &str, app_name: &str) -> String {
    let text = chosen
        .get(key)
        .map(String::as_str)
        .filter(|t| !t.trim().is_empty())
        .or_else(|| ENGLISH.iter().find(|(k, _)| *k == key).map(|(_, t)| *t))
        .unwrap_or(key);
    text.replace("{app}", app_name)
}

/// Zet de menubalk in een andere taal. Alleen bij een echte wijziging wordt hij opnieuw gebouwd.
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
    let chosen = app
        .try_state::<MenuTexts>()
        .map(|s| s.0.lock().unwrap_or_else(|e| e.into_inner()).clone())
        .unwrap_or_default();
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
    // Alle instellingen in één bestand bewaren of terugzetten (backup.rs).
    let file = Submenu::with_items(
        app,
        text("file"),
        true,
        &[
            &MenuItem::with_id(app, EXPORT, text("exportSettings"), true, None::<&str>)?,
            &MenuItem::with_id(app, IMPORT, text("importSettings"), true, None::<&str>)?,
        ],
    )?;
    // Nodig om in een invoerveld te kunnen knippen en plakken.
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
    // Zelfde volgorde en toetsen als het menu View van MultiViewer.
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
    // De acties van de sneltoetsen, ook met de muis te kiezen. De toets staat erbij als
    // hij werkt; de globale sneltoets vangt de druk zelf af (`shortcuts::run` voorkomt
    // dat één druk twee keer telt).
    let known = app.try_state::<Shortcuts>();
    let mut actions = Vec::new();
    for (i, action) in Action::ALL.into_iter().enumerate() {
        if i == 3 || i == 6 || i == 7 {
            actions.push(Box::new(PredefinedMenuItem::separator(app)?) as Box<dyn tauri::menu::IsMenuItem<tauri::Wry>>);
        }
        let key = known.as_ref().and_then(|s| s.text_for(action));
        let id = format!("{PLAYBACK}{}", action.key());
        let label = text(&format!("action.{}", action.key()));
        // Een toets die het menu niet kent, mag het menu niet breken: dan zonder toets.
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
        &[&PredefinedMenuItem::minimize(app, Some(&text("minimise")))?, &close],
    )?;
    Menu::with_items(app, &[&application, &file, &edit, &view, &playback, &window])
}

/// Bouwt het menu opnieuw, na het wijzigen van de sneltoetsen.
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
        SHORTCUTS => show_config_with(app, "show-shortcuts"),
        CLOSE => close_focused(app),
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
        let dutch = HashMap::from([("about".to_string(), "Over {app}".to_string()), ("quit".to_string(), " ".to_string())]);
        assert_eq!(text_of(&dutch, "about", "Companion"), "Over Companion");
        // Ontbreekt een tekst of is hij leeg, dan staat er Engels.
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
        for id in [ABOUT, UPDATES, CLOSE, QUIT, ACTUAL_SIZE, ZOOM_IN, ZOOM_OUT, EXPORT, IMPORT, SHORTCUTS, PLAYBACK] {
            assert!(id.starts_with("app-menu:"));
        }
    }
}
