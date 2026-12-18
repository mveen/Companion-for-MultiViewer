//! Globale sneltoetsen: ze werken ook als MultiViewer of een ander programma voorop
//! staat. De toetsen zelf staan in de instellingen van het configuratievenster
//! (`companion.settings`, dus ook in een backup); dat venster geeft ze bij het starten
//! en na elke wijziging door met `set_shortcuts`.
//!
//! Op macOS gebruikt de plugin `RegisterEventHotKey`: daar is geen toestemming voor
//! Toegankelijkheid of Invoermonitoring voor nodig. Heeft een ander programma dezelfde
//! combinatie al, dan mislukt het vastleggen en ziet de gebruiker dat in de instellingen.

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::sync::{Skip, Syncer};

/// Wat een sneltoets doet. De namen zijn de sleutels in de instellingen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    PauseAll,
    SkipRedFlag,
    SessionStart,
    Back,
    Forward,
    Return,
    ToggleOverlays,
    Away,
}

/// Zoveel seconden per druk op terug of vooruit.
pub const STEP_SECONDS: f64 = 10.0;

impl Action {
    pub const ALL: [Action; 8] = [
        Action::PauseAll,
        Action::SkipRedFlag,
        Action::SessionStart,
        Action::Back,
        Action::Forward,
        Action::Return,
        Action::ToggleOverlays,
        Action::Away,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Action::PauseAll => "pauseAll",
            Action::SkipRedFlag => "skipRedFlag",
            Action::SessionStart => "sessionStart",
            Action::Back => "back",
            Action::Forward => "forward",
            Action::Return => "return",
            Action::ToggleOverlays => "toggleOverlays",
            Action::Away => "away",
        }
    }

    pub fn from_key(key: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.key() == key)
    }

    /// Menuregel in het menu Playback (Brits Engels, zoals de rest van de app).
    pub fn menu_text(self) -> &'static str {
        match self {
            Action::PauseAll => "Pause or Resume All Screens",
            Action::SkipRedFlag => "Skip Red Flag",
            Action::SessionStart => "Jump to Session Start",
            Action::Back => "Back 10 Seconds",
            Action::Forward => "Forward 10 Seconds",
            Action::Return => "Return to Where I Was",
            Action::ToggleOverlays => "Hide or Show Overlays",
            Action::Away => "Step Away or I'm Back",
        }
    }
}

/// Uitkomst van het vastleggen van één sneltoets, voor de instellingen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Registration {
    /// Werkt.
    Ok,
    /// Uitgezet (geen toets gekozen).
    Off,
    /// Geen geldige toetscombinatie (of zonder Control, Option of Command).
    Invalid,
    /// Dezelfde combinatie staat al bij een andere actie hierboven.
    Duplicate,
    /// macOS gaf hem niet: waarschijnlijk gebruikt een ander programma hem al.
    Taken,
}

/// Leest een toetscombinatie zoals de instellingen die bewaren ("Control+Alt+Space").
/// Een combinatie zonder Control, Option of Command zou gewoon typen onmogelijk maken
/// (alleen Shift+letter bijvoorbeeld) en wordt geweigerd; F-toetsen mogen wel los.
pub fn parse(text: &str) -> Option<Shortcut> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let shortcut = Shortcut::from_str(text).ok()?;
    use tauri_plugin_global_shortcut::{Code, Modifiers};
    let strong = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    let function_key = matches!(
        shortcut.key,
        Code::F1 | Code::F2 | Code::F3 | Code::F4 | Code::F5 | Code::F6 | Code::F7 | Code::F8 | Code::F9
            | Code::F10 | Code::F11 | Code::F12 | Code::F13 | Code::F14 | Code::F15 | Code::F16 | Code::F17
            | Code::F18 | Code::F19 | Code::F20
    );
    (shortcut.mods.intersects(strong) || function_key).then_some(shortcut)
}

/// Welke toetsen vastgelegd moeten worden, en wat er met de rest is. Zonder Tauri, getest.
pub fn plan(wanted: &HashMap<String, String>) -> (Vec<(Action, Shortcut)>, BTreeMap<String, Registration>) {
    let mut keep = Vec::new();
    let mut result = BTreeMap::new();
    let mut used: Vec<u32> = Vec::new();
    for action in Action::ALL {
        let text = wanted.get(action.key()).map(String::as_str).unwrap_or("");
        let outcome = if text.trim().is_empty() {
            Registration::Off
        } else {
            match parse(text) {
                None => Registration::Invalid,
                Some(s) if used.contains(&s.id()) => Registration::Duplicate,
                Some(s) => {
                    used.push(s.id());
                    keep.push((action, s));
                    Registration::Ok
                }
            }
        };
        result.insert(action.key().to_string(), outcome);
    }
    (keep, result)
}

/// Wat er nu vastligt, en het laatste moment per actie (tegen dubbel afgaan via
/// sneltoets én menu).
#[derive(Default)]
pub struct Shortcuts {
    bound: Mutex<HashMap<u32, Action>>,
    /// Per actie de toets zoals in de instellingen, voor het menu.
    texts: Mutex<BTreeMap<Action, String>>,
    lead_in: std::sync::atomic::AtomicU32,
    last: Mutex<HashMap<Action, Instant>>,
    /// Overlays die met de sneltoets verborgen zijn, om ze terug te kunnen zetten.
    hidden: Mutex<Vec<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shortcuts {
    /// Toets voor het menu, als die werkt.
    pub fn text_for(&self, action: Action) -> Option<String> {
        lock(&self.texts).get(&action).cloned()
    }
}

/// De plugin, met de afhandeling van een druk op een vastgelegde toets.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let action = lock(&app.state::<Shortcuts>().bound).get(&shortcut.id()).copied();
            if let Some(action) = action {
                run(app, action);
            }
        })
        .build()
}

/// Legt de sneltoetsen uit de instellingen vast. `lead_in`: seconden vóór het einde van
/// de rode vlag of de start van de sessie. Geeft per actie terug of het lukte.
#[tauri::command]
pub fn set_shortcuts(app: AppHandle, shortcuts: HashMap<String, String>, lead_in: u32) -> BTreeMap<String, Registration> {
    let state = app.state::<Shortcuts>();
    state.lead_in.store(lead_in.min(600), std::sync::atomic::Ordering::SeqCst);
    let manager = app.global_shortcut();
    if let Err(e) = manager.unregister_all() {
        eprintln!("[companion] could not release the shortcuts: {e}");
    }
    let (keep, mut result) = plan(&shortcuts);
    let mut bound = HashMap::new();
    let mut texts = BTreeMap::new();
    for (action, shortcut) in keep {
        match manager.register(shortcut) {
            Ok(()) => {
                bound.insert(shortcut.id(), action);
                texts.insert(action, shortcuts.get(action.key()).cloned().unwrap_or_default());
            }
            Err(e) => {
                eprintln!("[companion] shortcut {} for {} not available: {e}", shortcut.into_string(), action.key());
                result.insert(action.key().to_string(), Registration::Taken);
            }
        }
    }
    *lock(&state.bound) = bound;
    *lock(&state.texts) = texts;
    crate::app_menu::refresh(&app);
    result
}

/// Voert een actie uit (vanuit een sneltoets of het menu). De vensters horen hoe het afliep
/// via het event `shortcut`; mislukt het, dan klinkt het waarschuwingsgeluid van macOS,
/// want vaak staat Companion op dat moment niet voorop.
pub fn run(app: &AppHandle, action: Action) {
    let state = app.state::<Shortcuts>();
    {
        // Sneltoets en menuregel kunnen allebei afgaan op één druk: één keer is genoeg.
        let mut last = lock(&state.last);
        let now = Instant::now();
        if last.get(&action).is_some_and(|t| now.duration_since(*t) < Duration::from_millis(300)) {
            return;
        }
        last.insert(action, now);
    }
    let lead_in = state.lead_in.load(std::sync::atomic::Ordering::SeqCst);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let syncer = app.state::<Syncer>().inner().clone();
        let _ = app.emit("shortcut", serde_json::json!({ "action": action.key(), "state": "running" }));
        let result: Result<Option<&str>, String> = match action {
            Action::PauseAll => syncer.pause_all().await.map(|paused| Some(if paused { "paused" } else { "resumed" })),
            Action::Back => syncer.step(-STEP_SECONDS).await.map(|()| None),
            Action::Forward => syncer.step(STEP_SECONDS).await.map(|()| None),
            Action::Return => syncer.back().await.map(|()| None),
            Action::SkipRedFlag | Action::SessionStart => {
                let kind = if action == Action::SkipRedFlag { Skip::RedFlag } else { Skip::SessionStart };
                // Nog eens drukken tijdens het zoeken: stoppen.
                if syncer.cancel_search() {
                    Ok(Some("cancelling"))
                } else {
                    syncer.skip(kind, lead_in).await.map(|()| None)
                }
            }
            Action::ToggleOverlays => toggle_overlays(&app).map(Some),
            Action::Away => Ok(Some(toggle_away(&app))),
        };
        let _ = app.emit("sync", syncer.status());
        let payload = match &result {
            Ok(detail) => serde_json::json!({ "action": action.key(), "state": "done", "detail": detail }),
            Err(e) => serde_json::json!({ "action": action.key(), "state": "failed", "error": e }),
        };
        let _ = app.emit("shortcut", payload);
        if let Err(e) = result {
            eprintln!("[companion] shortcut {}: {e}", action.key());
            if e != "cancelled" {
                beep();
            }
        }
    });
}

/// Verbergt alle zichtbare overlays, of zet de met de sneltoets verborgen overlays terug,
/// op hun plek en zonder plaatsmodus.
fn toggle_overlays(app: &AppHandle) -> Result<&'static str, String> {
    let shown: Vec<String> = crate::windows::OVERLAYS
        .iter()
        .filter(|l| app.get_webview_window(l).and_then(|w| w.is_visible().ok()).unwrap_or(false))
        .map(|l| (*l).to_string())
        .collect();
    let state = app.state::<Shortcuts>();
    if !shown.is_empty() {
        for label in &shown {
            crate::overlay_visible(app.clone(), label.clone(), false)?;
        }
        *lock(&state.hidden) = shown;
        return Ok("hidden");
    }
    let hidden = std::mem::take(&mut *lock(&state.hidden));
    if hidden.is_empty() {
        return Err("noOverlays".to_string());
    }
    for label in &hidden {
        crate::show_overlay_quietly(app, label)?;
    }
    Ok("shown")
}

/// Markeert "even weg", of sluit die periode af. De tijd is de getoonde baantijd:
/// liefst die van de leidende speler, anders de laatst geziene, anders de klok.
fn toggle_away(app: &AppHandle) -> &'static str {
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let track = app.state::<Syncer>().track_hint().now().or_else(crate::away::last_track).unwrap_or(wall);
    let shared = app.state::<crate::client::SharedState>().lock().unwrap_or_else(|e| e.into_inner()).clone();
    let seen = crate::away::Seen {
        field: shared.field.as_ref(),
        moments: &shared.moments,
        stops: shared.pits.as_ref().map_or(&[][..], |p| &p.stops),
    };
    let status = app.state::<crate::away::Away>().toggle(track, wall, seen);
    let _ = app.emit("away", &status);
    match status.state {
        crate::away::AwayState::Back => "back",
        _ => "away",
    }
}

/// Het waarschuwingsgeluid van macOS.
fn beep() {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "AppKit", kind = "framework")]
        unsafe extern "C" {
            fn NSBeep();
        }
        // SAFETY: NSBeep heeft geen argumenten en mag vanaf elke draad.
        unsafe { NSBeep() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(a, b)| ((*a).to_string(), (*b).to_string())).collect()
    }

    #[test]
    fn the_default_keys_are_valid_and_distinct() {
        let (keep, result) = plan(&wanted(&[
            ("pauseAll", "Control+Alt+Space"),
            ("skipRedFlag", "Control+Alt+KeyR"),
            ("sessionStart", "Control+Alt+KeyG"),
            ("back", "Control+Alt+ArrowLeft"),
            ("forward", "Control+Alt+ArrowRight"),
            ("return", "Control+Alt+KeyB"),
            ("toggleOverlays", "Control+Alt+KeyO"),
            ("away", "Control+Alt+KeyA"),
        ]));
        assert_eq!(keep.len(), 8);
        assert!(result.values().all(|r| *r == Registration::Ok), "{result:?}");
    }

    #[test]
    fn empty_is_off_and_garbage_is_invalid() {
        let (keep, result) = plan(&wanted(&[("pauseAll", ""), ("back", "Control+Alt+Nonsense"), ("forward", "Shift+KeyA")]));
        assert!(keep.is_empty());
        assert_eq!(result["pauseAll"], Registration::Off);
        assert_eq!(result["back"], Registration::Invalid);
        // Alleen Shift: dan kun je geen hoofdletter A meer typen.
        assert_eq!(result["forward"], Registration::Invalid);
        assert_eq!(result["return"], Registration::Off);
    }

    #[test]
    fn function_keys_may_stand_alone() {
        assert!(parse("F5").is_some());
        assert!(parse("KeyA").is_none());
        assert!(parse("Super+Shift+KeyP").is_some());
    }

    #[test]
    fn the_same_combination_twice_keeps_the_first() {
        let (keep, result) = plan(&wanted(&[("pauseAll", "Control+Alt+Space"), ("return", "control+alt+space")]));
        assert_eq!(keep.len(), 1);
        assert_eq!(keep[0].0, Action::PauseAll);
        assert_eq!(result["return"], Registration::Duplicate);
    }

    #[test]
    fn keys_round_trip() {
        for a in Action::ALL {
            assert_eq!(Action::from_key(a.key()), Some(a));
        }
        assert_eq!(Action::from_key("nope"), None);
    }
}
