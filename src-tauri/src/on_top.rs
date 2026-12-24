//! "Always on top" per window. Pure logic without Tauri, so it can be checked with
//! `cargo test`. All overlay windows are on top by default; the user can
//! turn that off per window. The settings window is also on top by default, and
//! then one level above the overlays (see `window_menu.rs`); that can be turned off too.
//! Only what the user chose is saved.
//!
//! A choice for the settings window from a file from before version 2 does not count:
//! it could not be made knowingly then (on the user's Mac there was a
//! forgotten `"config": false`, 13 Dec), so those windows start on top again.

use crate::windows;
use std::collections::BTreeMap;

pub type Choices = BTreeMap<String, bool>;

const PREFIX: &str = "window-menu";
/// Version of the file; from 2 on, the choice for the settings window counts.
const VERSION_KEY: &str = "version";
const VERSION: u64 = 2;

fn is_known(label: &str) -> bool {
    label == windows::CONFIG || windows::is_overlay(label)
}

pub fn default_for(label: &str) -> bool {
    is_known(label)
}

/// Can the user turn "on top" on and off for this window? For every window.
pub fn is_choosable(label: &str) -> bool {
    is_known(label)
}

/// Is this window on top, given the user's choices?
pub fn effective(choices: &Choices, label: &str) -> bool {
    choices.get(label).copied().unwrap_or_else(|| default_for(label))
}

/// The state of all windows.
pub fn all(choices: &Choices) -> Choices {
    windows::OVERLAYS
        .iter()
        .chain([&windows::CONFIG])
        .map(|label| ((*label).to_string(), effective(choices, label)))
        .collect()
}

/// Reads the saved file. Rubbish gives the default; unknown windows and
/// values that are not yes/no are skipped.
pub fn parse(text: &str) -> Choices {
    let Ok(map) = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(text) else {
        return Choices::new();
    };
    let current = map.get(VERSION_KEY).and_then(|v| v.as_u64()).unwrap_or(1) >= VERSION;
    map.into_iter()
        .filter_map(|(label, value)| {
            let on = value.as_bool()?;
            if label == windows::CONFIG && !current {
                return None;
            }
            is_choosable(&label).then_some((label, on))
        })
        .collect()
}

pub fn serialize(choices: &Choices) -> String {
    let mut map: BTreeMap<String, serde_json::Value> =
        choices.iter().map(|(k, v)| (k.clone(), serde_json::Value::Bool(*v))).collect();
    map.insert(VERSION_KEY.to_string(), serde_json::Value::from(VERSION));
    serde_json::to_string_pretty(&map).unwrap_or_else(|_| "{}".to_string())
}

/// macOS level for the settings window, given the level that "on top" got
/// (5 with tao). Always higher than the overlays, but below macOS's own panels (8),
/// the menu bar (24) and notifications.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn config_level(floating: isize) -> isize {
    const MIN: isize = 4; // above Apple's NSFloatingWindowLevel (3)
    const MAX: isize = 7; // below NSModalPanelWindowLevel (8)
    (floating + 1).clamp(MIN, MAX)
}

/// macOS: how a window behaves with desktops (`NSWindowCollectionBehavior`), such
/// that it stays on its own desktop. To macOS, a window that lies on top is
/// "transient" by default: it does not belong to a fixed desktop, and ends up on the
/// active one when macOS shows it again. "Managed" is the behaviour of an ordinary window.
/// Other properties (such as the one for full screen) stay as they were.
pub fn own_desktop(behaviour: usize) -> usize {
    const MANAGED: usize = 1 << 2;
    (behaviour & !DESKTOP_CHOICES) | MANAGED
}

/// macOS: the behaviour with which a window that opens appears on the active desktop.
pub fn active_desktop(behaviour: usize) -> usize {
    const MOVE_TO_ACTIVE_SPACE: usize = 1 << 1;
    (behaviour & !DESKTOP_CHOICES) | MOVE_TO_ACTIVE_SPACE
}

/// We choose one of these properties: on every desktop, along to the active one,
/// managed, transient and stationary (the lowest five bits).
const DESKTOP_CHOICES: usize = 0b11111;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Reload,
    ToggleOnTop,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Action::Reload => "reload",
            Action::ToggleOnTop => "on-top",
        }
    }
}

/// The name of an item in the right-click menu: it later tells which window
/// and which action are meant.
pub fn menu_id(action: Action, label: &str) -> String {
    format!("{PREFIX}:{}:{label}", action.name())
}

pub fn parse_menu_id(id: &str) -> Option<(Action, &str)> {
    let (prefix, rest) = id.split_once(':')?;
    let (name, label) = rest.split_once(':')?;
    let action = [Action::Reload, Action::ToggleOnTop].into_iter().find(|a| a.name() == name)?;
    let allowed = match action {
        Action::Reload => is_known(label),
        Action::ToggleOnTop => is_choosable(label),
    };
    (prefix == PREFIX && allowed).then_some((action, label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_starts_on_top_including_the_config_window() {
        let none = Choices::new();
        for label in windows::OVERLAYS {
            assert!(effective(&none, label), "{label}");
        }
        assert!(effective(&none, windows::CONFIG));
        assert!(!effective(&none, "other"));
    }

    #[test]
    fn the_defaults_match_tauri_conf() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let list = conf["app"]["windows"].as_array().unwrap();
        assert_eq!(list.len(), windows::OVERLAYS.len() + 1);
        for window in list {
            let label = window["label"].as_str().unwrap();
            let on = window["alwaysOnTop"].as_bool().unwrap_or(false);
            assert_eq!(on, default_for(label), "{label}");
        }
    }

    #[test]
    fn an_old_saved_choice_for_the_config_window_is_ignored() {
        // This is how it was in the file on the user's Mac (13 Dec), from before version 2.
        let choices = parse(r#"{"config":false,"driver1":false,"moments":true}"#);
        assert!(!choices.contains_key("config"));
        assert!(effective(&choices, "config"));
        // Overlays keep their choice.
        assert!(!effective(&choices, "driver1"));
    }

    #[test]
    fn the_config_window_can_be_switched_off_and_that_is_remembered() {
        let mut choices = Choices::new();
        assert!(effective(&choices, "config"));
        // The menu can now turn it on and off.
        assert_eq!(parse_menu_id(&menu_id(Action::ToggleOnTop, "config")), Some((Action::ToggleOnTop, "config")));
        choices.insert("config".to_string(), false);
        assert!(!effective(&choices, "config"));
        assert!(!all(&choices)["config"]);
        // Saved and read again: the choice stays.
        let text = serialize(&choices);
        assert!(text.contains("\"version\": 2"), "{text}");
        let again = parse(&text);
        assert!(!effective(&again, "config"));
        // And on again.
        choices.insert("config".to_string(), true);
        assert!(effective(&parse(&serialize(&choices)), "config"));
    }

    #[test]
    fn a_choice_wins_over_the_default_and_only_for_that_window() {
        let choices = parse(r#"{"sectors":false}"#);
        assert!(!effective(&choices, "sectors"));
        assert!(effective(&choices, "crash"));
        let state = all(&choices);
        assert_eq!(state.len(), windows::OVERLAYS.len() + 1);
        assert!(!state["sectors"]);
    }

    #[test]
    fn the_config_window_goes_above_whatever_level_on_top_gave() {
        // tao 0.38 gives "on top" level 5; the old fixed level 4 was below that.
        assert_eq!(config_level(5), 6);
        assert!(config_level(5) > 5);
        // Apple's own level for floating windows.
        assert_eq!(config_level(3), 4);
        // Never above macOS's panels, menu bar or notifications, not even with odd values.
        assert_eq!(config_level(20), 7);
        assert_eq!(config_level(-1), 4);
    }

    #[test]
    fn a_window_stays_on_its_own_desktop() {
        const MANAGED: usize = 1 << 2;
        assert_eq!(own_desktop(0), MANAGED);
        // Floating along, moving along and being on every desktop are removed.
        assert_eq!(own_desktop(0b11011), MANAGED);
        // The rest stays: here "may be full screen" (1 << 7).
        assert_eq!(own_desktop(1 << 7 | 1 << 3), 1 << 7 | MANAGED);
        assert_eq!(own_desktop(own_desktop(0)), MANAGED);
        // Open on the active desktop, and then stay there.
        assert_eq!(active_desktop(1 << 7 | MANAGED), 1 << 7 | 1 << 1);
        assert_eq!(own_desktop(active_desktop(1 << 7 | MANAGED)), 1 << 7 | MANAGED);
    }

    #[test]
    fn choices_round_trip() {
        let choices = parse(r#"{"radar":false,"racecontrol":true}"#);
        assert_eq!(parse(&serialize(&choices)), choices);
    }

    #[test]
    fn broken_files_never_fail() {
        for text in ["", "kapot", "[]", "null", "5", r#"{"crash":"no"}"#, r#"{"other":false}"#, r#"{"version":2}"#] {
            assert!(parse(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn menu_ids_round_trip_and_foreign_ids_are_ignored() {
        for action in [Action::Reload, Action::ToggleOnTop] {
            for label in ["racecontrol", "sectors", "crash", "radar", "config"] {
                assert_eq!(parse_menu_id(&menu_id(action, label)), Some((action, label)));
            }
        }
        for id in [
            "",
            "quit",
            "window-menu:reload",
            "window-menu:close:crash",
            "window-menu:reload:other",
            "other:reload:crash",
        ] {
            assert_eq!(parse_menu_id(id), None, "{id}");
        }
    }
}
