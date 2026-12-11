//! Vensterprofielen: per soort sessie (vrije training, kwalificatie, race) welke
//! overlay-vensters open staan, met hun plek en grootte. Pure logica zonder Tauri,
//! dus met `cargo test` te controleren. Het venstergedeelte staat in `profile_windows.rs`.

use crate::geometry::{self, Rect};
use crate::windows;
use std::collections::BTreeMap;

/// De vaste profielen, in de volgorde van het configuratievenster.
pub const KINDS: [&str; 3] = ["practice", "qualifying", "race"];

/// De vensters die open staan, met hun plek en grootte in logische punten.
pub type Layout = BTreeMap<String, Rect>;
pub type Profiles = BTreeMap<String, Layout>;

pub fn is_kind(kind: &str) -> bool {
    KINDS.contains(&kind)
}

/// Leest het bewaarde bestand. Rommel geeft geen profielen; onbekende profielen,
/// onbekende vensters en kapotte maten worden overgeslagen.
pub fn parse(text: &str) -> Profiles {
    let Ok(map) = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(text) else {
        return Profiles::new();
    };
    map.into_iter()
        .filter(|(kind, _)| is_kind(kind))
        .filter_map(|(kind, value)| {
            let layout: Layout = geometry::parse_saved(&value.to_string())
                .into_iter()
                .filter(|(label, _)| windows::is_overlay(label))
                .collect();
            // Een profiel zonder vensters bestaat niet: dat is "nog niet bewaard".
            (!layout.is_empty()).then_some((kind, layout))
        })
        .collect()
}

pub fn serialize(profiles: &Profiles) -> String {
    serde_json::to_string_pretty(profiles).unwrap_or_else(|_| "{}".to_string())
}

/// Wat er met een venster gebeurt als je een profiel opent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Tonen op deze plek.
    Show(Rect),
    /// Tonen, maar de bewaarde plek valt niet (meer) op een scherm: op het
    /// actieve scherm op de standaardplek zetten.
    ShowOnActiveScreen,
    /// Dit venster hoort niet bij het profiel: sluiten.
    Hide,
}

/// Per overlay-venster wat er moet gebeuren, in de vaste volgorde van `OVERLAYS`.
/// Een plek telt alleen als die grotendeels op een van de schermen valt.
pub fn plan(layout: &Layout, monitors: &[Rect]) -> Vec<(&'static str, Step)> {
    windows::OVERLAYS
        .iter()
        .map(|label| {
            let step = match layout.get(*label) {
                None => Step::Hide,
                Some(rect) => {
                    let (min_w, min_h) = windows::min_size(label);
                    match geometry::clamp_rect(*rect, min_w, min_h) {
                        Some(usable) if geometry::visible_enough(&usable, monitors) => Step::Show(usable),
                        _ => Step::ShowOnActiveScreen,
                    }
                }
            };
            (*label, step)
        })
        .collect()
}

/// Per profiel de vensters die erin zitten (in de vaste volgorde), voor het
/// configuratievenster. Profielen die nog niet bewaard zijn, staan erin als lege lijst.
pub fn summary(profiles: &Profiles) -> BTreeMap<String, Vec<String>> {
    KINDS
        .iter()
        .map(|kind| {
            let labels = profiles
                .get(*kind)
                .map(|layout| {
                    windows::OVERLAYS
                        .iter()
                        .filter(|label| layout.contains_key(**label))
                        .map(|label| (*label).to_string())
                        .collect()
                })
                .unwrap_or_default();
            ((*kind).to_string(), labels)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Vec<Rect> {
        vec![Rect::new(0.0, 0.0, 1512.0, 982.0)]
    }

    #[test]
    fn profiles_round_trip() {
        let mut layout = Layout::new();
        layout.insert("sectors".into(), Rect::new(40.0, 60.0, 300.0, 130.0));
        layout.insert("driver2".into(), Rect::new(410.0, 160.0, 310.0, 440.0));
        let mut profiles = Profiles::new();
        profiles.insert("race".into(), layout);
        assert_eq!(parse(&serialize(&profiles)), profiles);
    }

    #[test]
    fn broken_files_never_fail() {
        for text in ["", "kapot", "[]", "null", "5", r#"{"race":5}"#, r#"{"race":{}}"#,
                     r#"{"party":{"sectors":{"x":0,"y":0,"w":300,"h":100}}}"#,
                     r#"{"race":{"config":{"x":0,"y":0,"w":300,"h":100}}}"#,
                     r#"{"race":{"sectors":{"x":0,"y":0,"w":-3,"h":100}}}"#] {
            assert!(parse(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn unknown_parts_are_dropped_and_the_rest_is_kept() {
        let text = r#"{"qualifying":{"quali":{"x":1,"y":2,"w":600,"h":380},"other":{"x":0,"y":0,"w":9,"h":9}},"x":{}}"#;
        let profiles = parse(text);
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles["qualifying"].len(), 1);
        assert_eq!(profiles["qualifying"]["quali"], Rect::new(1.0, 2.0, 600.0, 380.0));
    }

    #[test]
    fn opening_shows_the_saved_windows_and_closes_the_others() {
        let mut layout = Layout::new();
        layout.insert("battles".into(), Rect::new(520.0, 220.0, 620.0, 300.0));
        let steps = plan(&layout, &screen());
        assert_eq!(steps.len(), windows::OVERLAYS.len());
        for (label, step) in steps {
            if label == "battles" {
                assert_eq!(step, Step::Show(Rect::new(520.0, 220.0, 620.0, 300.0)));
            } else {
                assert_eq!(step, Step::Hide, "{label}");
            }
        }
    }

    #[test]
    fn a_window_on_a_disconnected_screen_comes_back_on_the_active_screen() {
        let mut layout = Layout::new();
        layout.insert("radar".into(), Rect::new(2000.0, 100.0, 480.0, 600.0));
        let steps = plan(&layout, &screen());
        assert!(steps.contains(&("radar", Step::ShowOnActiveScreen)));
    }

    #[test]
    fn a_too_small_window_grows_to_its_minimum() {
        let mut layout = Layout::new();
        layout.insert("radar".into(), Rect::new(10.0, 10.0, 50.0, 50.0));
        let steps = plan(&layout, &screen());
        assert!(steps.contains(&("radar", Step::Show(Rect::new(10.0, 10.0, 280.0, 280.0)))));
    }

    #[test]
    fn the_summary_lists_every_profile_in_window_order() {
        let mut layout = Layout::new();
        layout.insert("pits".into(), Rect::new(0.0, 0.0, 400.0, 300.0));
        layout.insert("racecontrol".into(), Rect::new(0.0, 0.0, 900.0, 64.0));
        let mut profiles = Profiles::new();
        profiles.insert("race".into(), layout);
        let s = summary(&profiles);
        assert_eq!(s.len(), 3);
        assert!(s["practice"].is_empty());
        assert!(s["qualifying"].is_empty());
        assert_eq!(s["race"], vec!["racecontrol".to_string(), "pits".to_string()]);
    }
}
