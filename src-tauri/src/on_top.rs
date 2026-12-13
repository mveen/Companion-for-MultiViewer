//! "Altijd bovenop" per venster. Pure logica zonder Tauri, dus met `cargo test`
//! te controleren. Alle overlay-vensters staan standaard bovenop; de gebruiker kan
//! dat per overlay uitzetten. Het configuratievenster staat áltijd bovenop, een laag
//! boven de overlays (zie `window_menu.rs`): daar is geen keuze voor, en een oude
//! bewaarde keuze ervoor wordt genegeerd. Alleen wat de gebruiker zelf koos wordt bewaard.

use crate::windows;
use std::collections::BTreeMap;

pub type Choices = BTreeMap<String, bool>;

const PREFIX: &str = "window-menu";

fn is_known(label: &str) -> bool {
    label == windows::CONFIG || windows::is_overlay(label)
}

pub fn default_for(label: &str) -> bool {
    is_known(label)
}

/// Kan de gebruiker "bovenop" voor dit venster uitzetten? Alleen voor overlays.
pub fn is_choosable(label: &str) -> bool {
    windows::is_overlay(label)
}

/// Staat dit venster bovenop, gegeven de keuzes van de gebruiker?
pub fn effective(choices: &Choices, label: &str) -> bool {
    if label == windows::CONFIG {
        return true;
    }
    choices.get(label).copied().unwrap_or_else(|| default_for(label))
}

/// De toestand van alle vensters.
pub fn all(choices: &Choices) -> Choices {
    windows::OVERLAYS
        .iter()
        .chain([&windows::CONFIG])
        .map(|label| ((*label).to_string(), effective(choices, label)))
        .collect()
}

/// Leest het bewaarde bestand. Rommel geeft de standaard; onbekende vensters en
/// waarden die geen ja/nee zijn worden overgeslagen.
pub fn parse(text: &str) -> Choices {
    let Ok(map) = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(text) else {
        return Choices::new();
    };
    map.into_iter()
        .filter_map(|(label, value)| {
            let on = value.as_bool()?;
            is_choosable(&label).then_some((label, on))
        })
        .collect()
}

pub fn serialize(choices: &Choices) -> String {
    serde_json::to_string_pretty(choices).unwrap_or_else(|_| "{}".to_string())
}

/// macOS-laag voor het configuratievenster, gegeven de laag die "bovenop" kreeg
/// (bij tao 5). Altijd hoger dan de overlays, maar onder macOS' eigen panelen (8),
/// de menubalk (24) en meldingen.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn config_level(floating: isize) -> isize {
    const MIN: isize = 4; // boven Apple's NSFloatingWindowLevel (3)
    const MAX: isize = 7; // onder NSModalPanelWindowLevel (8)
    (floating + 1).clamp(MIN, MAX)
}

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

/// De naam van een regel in het rechtsklikmenu: die vertelt later welk venster
/// en welke actie bedoeld zijn.
pub fn menu_id(action: Action, label: &str) -> String {
    format!("{PREFIX}:{}:{label}", action.name())
}

pub fn parse_menu_id(id: &str) -> Option<(Action, &str)> {
    let (prefix, rest) = id.split_once(':')?;
    let (name, label) = rest.split_once(':')?;
    let action = [Action::Reload, Action::ToggleOnTop]
        .into_iter()
        .find(|a| a.name() == name)?;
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
    fn the_config_window_is_always_on_top_even_with_an_old_saved_choice() {
        // Zo stond het in het bestand op de Mac van de gebruiker (13 dec).
        let choices = parse(r#"{"config":false,"driver1":false,"moments":true}"#);
        assert!(!choices.contains_key("config"));
        assert!(effective(&choices, "config"));
        // Ook als de keuze er toch in zit.
        let forced: Choices = [("config".to_string(), false)].into_iter().collect();
        assert!(effective(&forced, "config"));
        assert!(all(&forced)["config"]);
        // Het menu kan het niet meer uitzetten, wel herladen.
        assert_eq!(parse_menu_id(&menu_id(Action::ToggleOnTop, "config")), None);
        assert_eq!(parse_menu_id(&menu_id(Action::Reload, "config")), Some((Action::Reload, "config")));
        // Overlays houden hun keuze.
        assert!(!effective(&choices, "driver1"));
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
        // tao 0.38 geeft "bovenop" laag 5; de oude vaste laag 4 lag daaronder.
        assert_eq!(config_level(5), 6);
        assert!(config_level(5) > 5);
        // Apple's eigen laag voor zwevende vensters.
        assert_eq!(config_level(3), 4);
        // Nooit boven macOS' panelen, menubalk of meldingen, ook niet bij rare waarden.
        assert_eq!(config_level(20), 7);
        assert_eq!(config_level(-1), 4);
    }

    #[test]
    fn choices_round_trip() {
        let choices = parse(r#"{"radar":false,"racecontrol":true}"#);
        assert_eq!(parse(&serialize(&choices)), choices);
    }

    #[test]
    fn broken_files_never_fail() {
        for text in ["", "kapot", "[]", "null", "5", r#"{"crash":"no"}"#, r#"{"other":false}"#] {
            assert!(parse(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn menu_ids_round_trip_and_foreign_ids_are_ignored() {
        for action in [Action::Reload, Action::ToggleOnTop] {
            for label in ["racecontrol", "sectors", "crash", "radar"] {
                assert_eq!(parse_menu_id(&menu_id(action, label)), Some((action, label)));
            }
        }
        for id in ["", "quit", "window-menu:reload", "window-menu:close:crash",
                   "window-menu:reload:other", "other:reload:crash"] {
            assert_eq!(parse_menu_id(id), None, "{id}");
        }
    }
}
