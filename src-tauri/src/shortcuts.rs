//! Global shortcuts: they also work when MultiViewer or another program is in
//! front. The keys themselves are in the settings of the settings window
//! (`companion.settings`, so also in a backup); that window passes them on at start-up
//! and after every change with `set_shortcuts`.
//!
//! On macOS the plugin uses `RegisterEventHotKey`: that needs no permission for
//! Accessibility or Input Monitoring. If another program already has the same
//! combination, registering fails and the user sees that in the settings.

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::sync::{Skip, Syncer};

/// What a shortcut does. The names are the keys in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "ShortcutAction"))]
#[serde(rename_all = "camelCase")]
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

/// This many seconds per press on back or forward.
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
}

/// Result of registering one shortcut, for the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Registration {
    /// Works.
    Ok,
    /// Switched off (no key chosen).
    Off,
    /// Not a valid key combination (or without Control, Option or Command).
    Invalid,
    /// The same combination is already used by another action above.
    Duplicate,
    /// macOS did not grant it: another program is probably already using it.
    Taken,
}

/// Reads a key combination the way the settings store it ("Control+Alt+Space").
/// A combination without Control, Option or Command would make normal typing impossible
/// (only Shift+letter for example) and is refused; F keys are allowed on their own.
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
        Code::F1
            | Code::F2
            | Code::F3
            | Code::F4
            | Code::F5
            | Code::F6
            | Code::F7
            | Code::F8
            | Code::F9
            | Code::F10
            | Code::F11
            | Code::F12
            | Code::F13
            | Code::F14
            | Code::F15
            | Code::F16
            | Code::F17
            | Code::F18
            | Code::F19
            | Code::F20
    );
    (shortcut.mods.intersects(strong) || function_key).then_some(shortcut)
}

/// Which keys have to be registered, and what is the matter with the rest. Without Tauri, tested.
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

/// What is registered now, and the last moment per action (against firing twice via
/// shortcut and menu).
#[derive(Default)]
pub struct Shortcuts {
    bound: Mutex<HashMap<u32, Action>>,
    /// For each action the key as in the settings, for the menu.
    texts: Mutex<BTreeMap<Action, String>>,
    lead_in: std::sync::atomic::AtomicU32,
    last: Mutex<HashMap<Action, Instant>>,
    /// Overlays hidden with the shortcut, to be able to put them back.
    hidden: Mutex<Hidden>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shortcuts {
    /// Key for the menu, if it works.
    pub fn text_for(&self, action: Action) -> Option<String> {
        lock(&self.texts).get(&action).cloned()
    }
}

/// The plugin, with the handling of a press on a registered key.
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

/// Registers the shortcuts from the settings. `lead_in`: seconds before the end of
/// the red flag or the start of the session. Returns for each action whether it worked.
#[tauri::command]
pub fn set_shortcuts(
    app: AppHandle,
    shortcuts: HashMap<String, String>,
    lead_in: u32,
) -> BTreeMap<String, Registration> {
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

/// Carries out an action (from a shortcut or the menu). The windows hear how it went
/// via the event `shortcut`; if it fails, the macOS alert sound plays, because
/// Companion is often not in front at that moment.
pub fn run(app: &AppHandle, action: Action) {
    let state = app.state::<Shortcuts>();
    {
        // Shortcut and menu item can both fire on one press: once is enough.
        let mut last = lock(&state.last);
        let now = Instant::now();
        if last.get(&action).is_some_and(|t| now.duration_since(*t) < Duration::from_millis(300)) {
            return;
        }
        last.insert(action, now);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = perform(&app, action).await
            && e != "cancelled"
        {
            beep();
        }
    });
}

/// How an action went (event `shortcut`).
#[derive(Clone, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ShortcutNews {
    action: Action,
    #[serde(flatten)]
    news: News,
}

#[derive(Clone, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "ShortcutState"))]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum News {
    Running,
    /// What it did, if that is not always the same ("paused", "shown").
    Done {
        detail: Option<&'static str>,
    },
    Failed {
        error: String,
    },
}

/// Does the action and tells the windows how it went; also for the phone, which shows the
/// answer itself (`phone_task`).
pub async fn perform(app: &AppHandle, action: Action) -> Result<Option<&'static str>, String> {
    let lead_in = app.state::<Shortcuts>().lead_in.load(std::sync::atomic::Ordering::SeqCst);
    let syncer = app.state::<Syncer>().inner().clone();
    let _ = app.emit("shortcut", ShortcutNews { action, news: News::Running });
    let result: Result<Option<&'static str>, String> = match action {
        Action::PauseAll => syncer.pause_all().await.map(|paused| Some(if paused { "paused" } else { "resumed" })),
        Action::Back => syncer.step(-STEP_SECONDS).await.map(|()| None),
        Action::Forward => syncer.step(STEP_SECONDS).await.map(|()| None),
        Action::Return => syncer.back().await.map(|()| None),
        Action::SkipRedFlag | Action::SessionStart => {
            let kind = if action == Action::SkipRedFlag { Skip::RedFlag } else { Skip::SessionStart };
            // Pressed again during the search: stop.
            if syncer.cancel_search() {
                Ok(Some("cancelling"))
            } else {
                syncer.skip(kind, lead_in).await.map(|()| None)
            }
        }
        Action::ToggleOverlays => toggle_overlays(app).map(Some),
        Action::Away => Ok(Some(toggle_away(app))),
    };
    let _ = app.emit("sync", syncer.status());
    let news = match &result {
        Ok(detail) => News::Done { detail: *detail },
        Err(e) => News::Failed { error: e.clone() },
    };
    let _ = app.emit("shortcut", ShortcutNews { action, news });
    if let Err(e) = &result {
        eprintln!("[companion] shortcut {}: {e}", action.key());
    }
    result
}

/// The overlays that the shortcut has hidden.
#[derive(Default)]
struct Hidden(Vec<String>);

impl Hidden {
    fn add(&mut self, label: &str) {
        self.forget(label);
        self.0.push(label.to_string());
    }

    fn forget(&mut self, label: &str) {
        self.0.retain(|l| l != label);
    }
}

/// Opened or closed in another way: then the shortcut no longer has to put it back.
pub(crate) fn forget_hidden(app: &AppHandle, label: &str) {
    lock(&app.state::<Shortcuts>().hidden).forget(label);
}

/// Hides all visible overlays, or puts the overlays hidden with the shortcut back,
/// in their place and without placement mode.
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
            lock(&state.hidden).add(label);
        }
        return Ok("hidden");
    }
    let hidden = lock(&state.hidden).0.clone();
    if hidden.is_empty() {
        return Err("noOverlays".to_string());
    }
    // One window that does not open must not hold up the others.
    let mut result = Ok("shown");
    for label in &hidden {
        match crate::show_overlay_quietly(app, label) {
            Ok(()) => lock(&state.hidden).forget(label),
            Err(e) => result = Err(e),
        }
    }
    result
}

/// Marks "stepping away", or closes that period. The time is the track time shown:
/// preferably that of the leading player, otherwise the last one seen, otherwise the clock.
fn toggle_away(app: &AppHandle) -> &'static str {
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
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

/// The macOS alert sound.
fn beep() {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "AppKit", kind = "framework")]
        unsafe extern "C" {
            fn NSBeep();
        }
        // SAFETY: NSBeep has no arguments and may be called from any thread.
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
        let (keep, result) =
            plan(&wanted(&[("pauseAll", ""), ("back", "Control+Alt+Nonsense"), ("forward", "Shift+KeyA")]));
        assert!(keep.is_empty());
        assert_eq!(result["pauseAll"], Registration::Off);
        assert_eq!(result["back"], Registration::Invalid);
        // Only Shift: then you can no longer type a capital A.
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
    fn the_settings_window_hears_how_an_action_went() {
        let sent = |news| serde_json::to_value(ShortcutNews { action: Action::Back, news }).unwrap();
        assert_eq!(sent(News::Running), serde_json::json!({ "action": "back", "state": "running" }));
        assert_eq!(
            sent(News::Done { detail: None }),
            serde_json::json!({ "action": "back", "state": "done", "detail": null })
        );
        assert_eq!(
            sent(News::Failed { error: "live".into() }),
            serde_json::json!({ "action": "back", "state": "failed", "error": "live" })
        );
    }

    #[test]
    fn keys_round_trip() {
        for a in Action::ALL {
            assert_eq!(Action::from_key(a.key()), Some(a));
            assert_eq!(serde_json::to_value(a).unwrap(), a.key(), "the windows know it under the same name");
        }
        assert_eq!(Action::from_key("nope"), None);
    }

    #[test]
    fn hiding_again_keeps_what_was_hidden_before() {
        let mut hidden = Hidden::default();
        for label in ["battles", "pits", "radar"] {
            hidden.add(label);
        }
        // Opened by hand, and hidden with the shortcut again; another one closed by hand.
        hidden.forget("pits");
        hidden.add("pits");
        hidden.forget("radar");
        assert_eq!(hidden.0, ["battles", "pits"]);
    }
}
