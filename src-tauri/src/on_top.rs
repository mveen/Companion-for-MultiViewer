//! "Altijd bovenop" per venster. Pure logica zonder Tauri, dus met `cargo test`
//! te controleren. Alle overlay-vensters staan standaard bovenop; de gebruiker kan
//! dat per venster uitzetten. Het configuratievenster staat standaard ook bovenop, en
//! dan een laag boven de overlays (zie `window_menu.rs`); ook dat is uit te zetten.
//! Alleen wat de gebruiker zelf koos wordt bewaard.
//!
//! Een keuze voor het configuratievenster uit een bestand van vóór versie 2 telt niet:
//! toen kon die niet bewust gemaakt worden (op de Mac van de gebruiker stond er een
//! vergeten `"config": false`, 13 dec), dus die vensters beginnen weer bovenop.

use crate::windows;
use std::collections::BTreeMap;

pub type Choices = BTreeMap<String, bool>;

const PREFIX: &str = "window-menu";
/// Versie van het bestand; vanaf 2 telt de keuze voor het configuratievenster.
const VERSION_KEY: &str = "version";
const VERSION: u64 = 2;

fn is_known(label: &str) -> bool {
    label == windows::CONFIG || windows::is_overlay(label)
}

pub fn default_for(label: &str) -> bool {
    is_known(label)
}

/// Kan de gebruiker "bovenop" voor dit venster aan- en uitzetten? Voor elk venster.
pub fn is_choosable(label: &str) -> bool {
    is_known(label)
}

/// Staat dit venster bovenop, gegeven de keuzes van de gebruiker?
pub fn effective(choices: &Choices, label: &str) -> bool {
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

/// macOS-laag voor het configuratievenster, gegeven de laag die "bovenop" kreeg
/// (bij tao 5). Altijd hoger dan de overlays, maar onder macOS' eigen panelen (8),
/// de menubalk (24) en meldingen.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn config_level(floating: isize) -> isize {
    const MIN: isize = 4; // boven Apple's NSFloatingWindowLevel (3)
    const MAX: isize = 7; // onder NSModalPanelWindowLevel (8)
    (floating + 1).clamp(MIN, MAX)
}

/// macOS: het gedrag van een venster bij bureaubladen (`NSWindowCollectionBehavior`),
/// zo dat het op zijn eigen bureaublad blijft. Een venster dat bovenop ligt, is voor
/// macOS standaard "transient": het hoort niet vast bij een bureaublad, en komt op het
/// actieve terecht als macOS het opnieuw toont. "Managed" is het gedrag van een gewoon venster.
/// Andere eigenschappen (zoals die voor schermvullend) blijven zoals ze waren.
pub fn own_desktop(behaviour: usize) -> usize {
    const MANAGED: usize = 1 << 2;
    (behaviour & !DESKTOP_CHOICES) | MANAGED
}

/// macOS: het gedrag waarmee een venster dat opengaat op het actieve bureaublad verschijnt.
pub fn active_desktop(behaviour: usize) -> usize {
    const MOVE_TO_ACTIVE_SPACE: usize = 1 << 1;
    (behaviour & !DESKTOP_CHOICES) | MOVE_TO_ACTIVE_SPACE
}

/// Van deze eigenschappen kiezen we er één: op elk bureaublad, mee naar het actieve,
/// managed, transient en stationary (de laagste vijf bits).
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
    fn an_old_saved_choice_for_the_config_window_is_ignored() {
        // Zo stond het in het bestand op de Mac van de gebruiker (13 dec), van vóór versie 2.
        let choices = parse(r#"{"config":false,"driver1":false,"moments":true}"#);
        assert!(!choices.contains_key("config"));
        assert!(effective(&choices, "config"));
        // Overlays houden hun keuze.
        assert!(!effective(&choices, "driver1"));
    }

    #[test]
    fn the_config_window_can_be_switched_off_and_that_is_remembered() {
        let mut choices = Choices::new();
        assert!(effective(&choices, "config"));
        // Het menu kan het nu aan- en uitzetten.
        assert_eq!(
            parse_menu_id(&menu_id(Action::ToggleOnTop, "config")),
            Some((Action::ToggleOnTop, "config"))
        );
        choices.insert("config".to_string(), false);
        assert!(!effective(&choices, "config"));
        assert!(!all(&choices)["config"]);
        // Bewaard en weer gelezen: de keuze blijft.
        let text = serialize(&choices);
        assert!(text.contains("\"version\": 2"), "{text}");
        let again = parse(&text);
        assert!(!effective(&again, "config"));
        // En weer aan.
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
    fn a_window_stays_on_its_own_desktop() {
        const MANAGED: usize = 1 << 2;
        assert_eq!(own_desktop(0), MANAGED);
        // Meezweven, meeverhuizen en op elk bureaublad staan gaan eraf.
        assert_eq!(own_desktop(0b11011), MANAGED);
        // De rest blijft: hier "mag schermvullend" (1 << 7).
        assert_eq!(own_desktop(1 << 7 | 1 << 3), 1 << 7 | MANAGED);
        assert_eq!(own_desktop(own_desktop(0)), MANAGED);
        // Openen op het actieve bureaublad, en daarna daar blijven.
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
        for id in ["", "quit", "window-menu:reload", "window-menu:close:crash",
                   "window-menu:reload:other", "other:reload:crash"] {
            assert_eq!(parse_menu_id(id), None, "{id}");
        }
    }
}
