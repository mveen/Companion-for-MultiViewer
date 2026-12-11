//! Setups: een naam die de gebruiker kiest ("Laptop + beamer"), met welke
//! overlay-vensters open staan, hun plek en grootte, de schermen van dat moment en
//! optioneel de soort sessie waarvoor de setup vanzelf opent. Pure logica zonder
//! Tauri, dus met `cargo test` te controleren. Het venstergedeelte staat in `profile_windows.rs`.

use crate::geometry::{self, Rect};
use crate::windows;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// De soorten sessie waarvoor een setup vanzelf kan openen.
pub const KINDS: [&str; 3] = ["practice", "qualifying", "race"];

/// Langste naam die we bewaren (tekens).
pub const NAME_MAX: usize = 60;

/// De vensters die open staan, met hun plek en grootte in logische punten.
pub type Layout = BTreeMap<String, Rect>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub name: String,
    /// `practice`, `qualifying`, `race` of niets.
    #[serde(default)]
    pub session: Option<String>,
    pub windows: Layout,
    /// De schermen bij het bewaren, om te zien of deze setup bij de huidige schermen past.
    #[serde(default)]
    pub screens: Vec<Rect>,
}

pub type Setups = Vec<Setup>;

pub fn is_kind(kind: &str) -> bool {
    KINDS.contains(&kind)
}

/// Een naam zonder spaties eromheen en niet te lang. `None` als er niets overblijft.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn find<'a>(setups: &'a [Setup], name: &str) -> Option<&'a Setup> {
    setups.iter().find(|s| same_name(&s.name, name))
}

/// Bewaart een setup. Bestaat de naam al (hoofdletters tellen niet), dan wordt die
/// vervangen op dezelfde plek in de lijst; anders komt hij achteraan.
pub fn upsert(setups: &mut Setups, setup: Setup) {
    match setups.iter_mut().find(|s| same_name(&s.name, &setup.name)) {
        Some(existing) => *existing = setup,
        None => setups.push(setup),
    }
}

pub fn remove(setups: &mut Setups, name: &str) -> bool {
    let before = setups.len();
    setups.retain(|s| !same_name(&s.name, name));
    setups.len() != before
}

/// Zijn dit dezelfde schermen? Volgorde telt niet; een paar punten verschil wel goed.
pub fn same_screens(a: &[Rect], b: &[Rect]) -> bool {
    const TOLERANCE: f64 = 2.0;
    let close = |p: &Rect, q: &Rect| {
        (p.x - q.x).abs() <= TOLERANCE
            && (p.y - q.y).abs() <= TOLERANCE
            && (p.w - q.w).abs() <= TOLERANCE
            && (p.h - q.h).abs() <= TOLERANCE
    };
    !a.is_empty() && a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| close(p, q)))
}

/// Leest het bewaarde bestand. Rommel geeft geen setups; kapotte setups, onbekende
/// vensters, onbekende sessies en dubbele namen worden overgeslagen.
pub fn parse(text: &str) -> Setups {
    let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(text) else {
        return Setups::new();
    };
    let mut setups = Setups::new();
    for value in list {
        let Some(name) = value.get("name").and_then(serde_json::Value::as_str).and_then(clean_name) else {
            continue;
        };
        if find(&setups, &name).is_some() {
            continue;
        }
        let windows: Layout = value
            .get("windows")
            .map(|w| geometry::parse_saved(&w.to_string()))
            .unwrap_or_default()
            .into_iter()
            .filter(|(label, _)| windows::is_overlay(label))
            .collect();
        if windows.is_empty() {
            continue;
        }
        let session = value
            .get("session")
            .and_then(serde_json::Value::as_str)
            .filter(|k| is_kind(k))
            .map(str::to_string);
        let screens = value
            .get("screens")
            .and_then(|v| serde_json::from_value::<Vec<Rect>>(v.clone()).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.x.is_finite() && r.y.is_finite() && r.w > 0.0 && r.h > 0.0)
            .collect();
        setups.push(Setup { name, session, windows, screens });
    }
    setups
}

pub fn serialize(setups: &Setups) -> String {
    serde_json::to_string_pretty(setups).unwrap_or_else(|_| "[]".to_string())
}

/// Wat het configuratievenster van een setup laat zien.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub name: String,
    pub session: Option<String>,
    /// De vensters, in de vaste volgorde.
    pub windows: Vec<String>,
    /// Bewaard met dezelfde schermen als nu.
    pub screens_match: bool,
}

pub fn summary(setups: &[Setup], screens: &[Rect]) -> Vec<Summary> {
    setups
        .iter()
        .map(|s| Summary {
            name: s.name.clone(),
            session: s.session.clone(),
            windows: windows::OVERLAYS
                .iter()
                .filter(|label| s.windows.contains_key(**label))
                .map(|label| (*label).to_string())
                .collect(),
            screens_match: same_screens(&s.screens, screens),
        })
        .collect()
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

/// Welke soort sessie MultiViewer laat zien, en welke sessie precies (`id`), zodat
/// het configuratievenster een profiel één keer per sessie opent en niet bij elke meting.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SessionType {
    /// `practice`, `qualifying` of `race` (zoals `KINDS`).
    pub kind: &'static str,
    pub id: String,
}

/// Leest de soort sessie uit `SessionInfo.Type`. Een sprint is een race en de
/// sprintkwalificatie een kwalificatie. Onbekend of ontbrekend geeft `None`.
pub fn session_type(state: &serde_json::Value) -> Option<SessionType> {
    let info = state.get("SessionInfo")?;
    let kind = match info.get("Type").and_then(serde_json::Value::as_str)? {
        "Practice" => KINDS[0],
        "Qualifying" => KINDS[1],
        "Race" => KINDS[2],
        _ => return None,
    };
    let text = |key: &str| match info.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let id = format!("{}|{}|{}|{}", text("Key"), text("StartDate"), kind, text("Name"));
    Some(SessionType { kind, id })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_type_is_read_and_a_sprint_counts_as_a_race() {
        let read = |info: serde_json::Value| session_type(&serde_json::json!({ "SessionInfo": info }));
        let fp = read(serde_json::json!({"Key": 9550, "Type": "Practice", "Name": "Practice 2", "StartDate": "2026-08-28T15:00:00"}));
        assert_eq!(fp.as_ref().map(|s| s.kind), Some("practice"));
        assert_eq!(fp.unwrap().id, "9550|2026-08-28T15:00:00|practice|Practice 2");
        assert_eq!(read(serde_json::json!({"Type": "Qualifying", "Name": "Sprint Qualifying"})).unwrap().kind, "qualifying");
        assert_eq!(read(serde_json::json!({"Type": "Race", "Name": "Sprint"})).unwrap().kind, "race");
        let fp1 = read(serde_json::json!({"Key": 1, "Type": "Practice", "Name": "Practice 1"})).unwrap();
        let fp2 = read(serde_json::json!({"Key": 2, "Type": "Practice", "Name": "Practice 2"})).unwrap();
        assert_ne!(fp1.id, fp2.id);
    }

    #[test]
    fn unknown_or_missing_session_types_give_nothing() {
        for state in [serde_json::json!({}), serde_json::json!({"SessionInfo": {}}),
                      serde_json::json!({"SessionInfo": {"Type": "Testing"}}),
                      serde_json::json!({"SessionInfo": {"Type": 3}})] {
            assert_eq!(session_type(&state), None, "{state}");
        }
    }

    fn screen() -> Vec<Rect> {
        vec![Rect::new(0.0, 0.0, 1512.0, 982.0)]
    }

    fn setup(name: &str, session: Option<&str>) -> Setup {
        let mut windows = Layout::new();
        windows.insert("sectors".into(), Rect::new(40.0, 60.0, 300.0, 130.0));
        Setup { name: name.into(), session: session.map(str::to_string), windows, screens: screen() }
    }

    #[test]
    fn setups_round_trip_in_their_order() {
        let mut setups = vec![setup("Laptop only", None), setup("Beamer + laptop", Some("race"))];
        setups[1].windows.insert("driver2".into(), Rect::new(410.0, 160.0, 310.0, 440.0));
        assert_eq!(parse(&serialize(&setups)), setups);
    }

    #[test]
    fn broken_files_never_fail() {
        for text in ["", "kapot", "{}", "null", "5", "[5]", r#"[{"name":"x"}]"#, r#"[{"name":"x","windows":{}}]"#,
                     r#"[{"name":"  ","windows":{"sectors":{"x":0,"y":0,"w":300,"h":100}}}]"#,
                     r#"[{"name":"x","windows":{"config":{"x":0,"y":0,"w":300,"h":100}}}]"#,
                     r#"[{"name":"x","windows":{"sectors":{"x":0,"y":0,"w":-3,"h":100}}}]"#] {
            assert!(parse(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn unknown_parts_are_dropped_and_the_rest_is_kept() {
        let text = r#"[{"name":"TV","session":"party","windows":{"quali":{"x":1,"y":2,"w":600,"h":380},"other":{"x":0,"y":0,"w":9,"h":9}},"screens":"x"},
                       {"name":"tv","windows":{"pits":{"x":1,"y":2,"w":600,"h":380}}}]"#;
        let setups = parse(text);
        assert_eq!(setups.len(), 1, "dubbele naam overgeslagen");
        assert_eq!(setups[0].session, None);
        assert_eq!(setups[0].windows.len(), 1);
        assert!(setups[0].screens.is_empty());
    }

    #[test]
    fn saving_a_known_name_replaces_it_in_place() {
        let mut setups = vec![setup("Laptop only", None), setup("TV + laptop", None)];
        upsert(&mut setups, setup("laptop ONLY", Some("race")));
        assert_eq!(setups.len(), 2);
        assert_eq!(setups[0].name, "laptop ONLY");
        assert_eq!(setups[0].session.as_deref(), Some("race"));
        upsert(&mut setups, setup("Beamer", None));
        assert_eq!(setups[2].name, "Beamer");
        assert!(remove(&mut setups, "tv + LAPTOP"));
        assert!(!remove(&mut setups, "nothing"));
        assert_eq!(setups.len(), 2);
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Beamer + laptop \n"), Some("Beamer + laptop".into()));
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(&"x".repeat(100)).unwrap().len(), NAME_MAX);
    }

    #[test]
    fn screens_match_in_any_order_with_a_little_slack() {
        let laptop = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let beamer = Rect::new(1512.0, 0.0, 1920.0, 1080.0);
        assert!(same_screens(&[laptop, beamer], &[Rect::new(1513.0, 0.0, 1920.0, 1080.0), laptop]));
        assert!(!same_screens(&[laptop], &[laptop, beamer]));
        assert!(!same_screens(&[laptop, beamer], &[laptop, Rect::new(1512.0, 0.0, 3440.0, 1440.0)]));
        assert!(!same_screens(&[], &[]));
    }

    #[test]
    fn the_summary_lists_windows_in_window_order_and_whether_screens_match() {
        let mut s = setup("Race", Some("race"));
        s.windows.insert("racecontrol".into(), Rect::new(0.0, 0.0, 900.0, 64.0));
        let list = summary(&[s], &screen());
        assert_eq!(list[0].windows, vec!["racecontrol".to_string(), "sectors".to_string()]);
        assert!(list[0].screens_match);
        assert!(!summary(&list_of(setup("x", None)), &[]).first().unwrap().screens_match);
    }

    fn list_of(s: Setup) -> Vec<Setup> {
        vec![s]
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

}
