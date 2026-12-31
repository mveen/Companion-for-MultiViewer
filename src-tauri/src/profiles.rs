//! Setups: a name chosen by the user ("Laptop + beamer"), with which
//! overlay windows are open, their position and size, if wanted MultiViewer's video windows, the screens at that moment and
//! optionally the kind of session for which the setup opens by itself. Pure logic without
//! Tauri, so it can be checked with `cargo test`. The window part is in `profile_windows.rs`.

use crate::geometry::{self, Rect};
use crate::player_layout::{self, SavedPlayer};
use crate::windows;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The kinds of session for which a setup can open by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SetupKind {
    Practice,
    Qualifying,
    Race,
}

impl SetupKind {
    const ALL: [SetupKind; 3] = [SetupKind::Practice, SetupKind::Qualifying, SetupKind::Race];

    /// As the settings window and the file with setups write it.
    pub fn name(self) -> &'static str {
        match self {
            SetupKind::Practice => "practice",
            SetupKind::Qualifying => "qualifying",
            SetupKind::Race => "race",
        }
    }

    pub fn from_name(name: &str) -> Option<SetupKind> {
        SetupKind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// Longest name we save (characters).
pub const NAME_MAX: usize = 60;

/// The windows that are open, with their position and size in logical points.
pub type Layout = BTreeMap<String, Rect>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub name: String,
    /// `practice`, `qualifying`, `race` or nothing.
    #[serde(default)]
    pub session: Option<String>,
    pub windows: Layout,
    /// The screens at the time of saving, to see whether this setup fits the current screens.
    #[serde(default)]
    pub screens: Vec<Rect>,
    /// MultiViewer's video windows. Empty: this setup leaves them alone.
    #[serde(default)]
    pub players: Vec<SavedPlayer>,
}

pub type Setups = Vec<Setup>;

pub fn is_kind(kind: &str) -> bool {
    SetupKind::from_name(kind).is_some()
}

/// A name without spaces around it and not too long. `None` if nothing is left.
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

/// Saves a setup. If the name already exists (capitals do not count), that one is
/// replaced in the same place in the list; otherwise it is added at the end.
pub fn upsert(setups: &mut Setups, setup: Setup) {
    match setups.iter_mut().find(|s| same_name(&s.name, &setup.name)) {
        Some(existing) => *existing = setup,
        None => setups.push(setup),
    }
}

/// The list with the open windows (`layout`) saved under this name; an existing name is replaced.
/// Without a name or without windows: the error for the settings window.
pub fn saved(
    setups: &[Setup],
    name: &str,
    session: Option<String>,
    layout: Layout,
    screens: Vec<Rect>,
    players: Vec<SavedPlayer>,
) -> Result<Setups, String> {
    let name = clean_name(name).ok_or("noName")?;
    if layout.is_empty() {
        return Err("noWindows".to_string());
    }
    let mut setups = setups.to_vec();
    upsert(&mut setups, Setup { name, session: session.filter(|k| is_kind(k)), windows: layout, screens, players });
    Ok(setups)
}

pub fn remove(setups: &mut Setups, name: &str) -> bool {
    let before = setups.len();
    setups.retain(|s| !same_name(&s.name, name));
    setups.len() != before
}

/// Are these the same screens? Order does not count; a few points of difference are fine.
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

/// Reads the saved file. Rubbish gives no setups; broken setups, unknown
/// windows, unknown sessions and duplicate names are skipped.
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
        let session =
            value.get("session").and_then(serde_json::Value::as_str).filter(|k| is_kind(k)).map(str::to_string);
        let screens = value
            .get("screens")
            .and_then(|v| serde_json::from_value::<Vec<Rect>>(v.clone()).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.x.is_finite() && r.y.is_finite() && r.w > 0.0 && r.h > 0.0)
            .collect();
        let players = player_layout::parse(value.get("players"));
        setups.push(Setup { name, session, windows, screens, players });
    }
    setups
}

/// Is this a list of setups at all? Single odd ones are skipped by `parse`.
pub fn is_list(text: &str) -> bool {
    serde_json::from_str::<Vec<serde_json::Value>>(text).is_ok()
}

pub fn serialize(setups: &Setups) -> String {
    serde_json::to_string_pretty(setups).unwrap_or_else(|_| "[]".to_string())
}

/// What the settings window shows of a setup.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "SetupSummary"))]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub name: String,
    pub session: Option<SetupKind>,
    /// The windows, in the fixed order.
    pub windows: Vec<String>,
    /// The feeds and drivers of MultiViewer's video windows.
    pub players: Vec<String>,
    /// Saved with the same screens as now.
    pub screens_match: bool,
}

pub fn summary(setups: &[Setup], screens: &[Rect]) -> Vec<Summary> {
    setups
        .iter()
        .map(|s| Summary {
            name: s.name.clone(),
            session: s.session.as_deref().and_then(SetupKind::from_name),
            windows: windows::OVERLAYS
                .iter()
                .filter(|label| s.windows.contains_key(**label))
                .map(|label| (*label).to_string())
                .collect(),
            players: s.players.iter().map(|p| p.name().to_string()).collect(),
            screens_match: same_screens(&s.screens, screens),
        })
        .collect()
}

/// What happens to a window when you open a profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Show at this position.
    Show(Rect),
    /// Show, but the saved position is not (or no longer) on a screen: put it on the
    /// active screen at the default position.
    ShowOnActiveScreen,
    /// This window does not belong to the profile: close it.
    Hide,
}

/// Per overlay window what has to happen, in the fixed order of `OVERLAYS`.
/// A position only counts if it is mostly on one of the screens.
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

/// Which kind of session MultiViewer shows, and exactly which session (`id`), so that
/// the settings window opens a profile once per session and not at every measurement.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SessionType {
    pub kind: SetupKind,
    pub id: String,
}

/// Reads the kind of session from `SessionInfo.Type`. A sprint is a race and
/// sprint qualifying is a qualifying session. Unknown or missing gives `None`.
pub fn session_type(state: &serde_json::Value) -> Option<SessionType> {
    let info = state.get("SessionInfo")?;
    let kind = match info.get("Type").and_then(serde_json::Value::as_str)? {
        "Practice" => SetupKind::Practice,
        "Qualifying" => SetupKind::Qualifying,
        "Race" => SetupKind::Race,
        _ => return None,
    };
    let text = |key: &str| match info.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let id = format!("{}|{}|{}|{}", text("Key"), text("StartDate"), kind.name(), text("Name"));
    Some(SessionType { kind, id })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_windows_are_saved_under_a_name() {
        let layout = || Layout::from([("pits".to_string(), Rect::new(1.0, 2.0, 300.0, 200.0))]);
        let save = |list: &[Setup], name, session: &str| {
            saved(list, name, Some(session.to_string()), layout(), vec![], vec![])
        };
        assert_eq!(save(&[], "  ", "race").unwrap_err(), "noName");
        assert_eq!(saved(&[], "Home", None, Layout::new(), vec![], vec![]).unwrap_err(), "noWindows");
        let one = save(&[], " Home ", "race").unwrap();
        assert_eq!((one[0].name.as_str(), one[0].session.as_deref()), ("Home", Some("race")));
        // The same name again replaces it; an unknown kind of session does not count.
        let again = save(&one, "HOME", "sprint").unwrap();
        assert_eq!((again.len(), again[0].session.as_deref()), (1, None));
    }

    #[test]
    fn the_session_type_is_read_and_a_sprint_counts_as_a_race() {
        let read = |info: serde_json::Value| session_type(&serde_json::json!({ "SessionInfo": info }));
        let fp = read(
            serde_json::json!({"Key": 9550, "Type": "Practice", "Name": "Practice 2", "StartDate": "2026-08-28T15:00:00"}),
        );
        assert_eq!(fp.as_ref().map(|s| s.kind), Some(SetupKind::Practice));
        assert_eq!(fp.unwrap().id, "9550|2026-08-28T15:00:00|practice|Practice 2");
        assert_eq!(
            read(serde_json::json!({"Type": "Qualifying", "Name": "Sprint Qualifying"})).unwrap().kind,
            SetupKind::Qualifying
        );
        assert_eq!(read(serde_json::json!({"Type": "Race", "Name": "Sprint"})).unwrap().kind, SetupKind::Race);
        let fp1 = read(serde_json::json!({"Key": 1, "Type": "Practice", "Name": "Practice 1"})).unwrap();
        let fp2 = read(serde_json::json!({"Key": 2, "Type": "Practice", "Name": "Practice 2"})).unwrap();
        assert_ne!(fp1.id, fp2.id);
    }

    #[test]
    fn a_kind_has_one_name_in_the_file_and_in_the_windows() {
        for kind in SetupKind::ALL {
            assert_eq!(SetupKind::from_name(kind.name()), Some(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.name());
        }
        assert_eq!(SetupKind::from_name("sprint"), None);
    }

    #[test]
    fn unknown_or_missing_session_types_give_nothing() {
        for state in [
            serde_json::json!({}),
            serde_json::json!({"SessionInfo": {}}),
            serde_json::json!({"SessionInfo": {"Type": "Testing"}}),
            serde_json::json!({"SessionInfo": {"Type": 3}}),
        ] {
            assert_eq!(session_type(&state), None, "{state}");
        }
    }

    fn screen() -> Vec<Rect> {
        vec![Rect::new(0.0, 0.0, 1512.0, 982.0)]
    }

    fn setup(name: &str, session: Option<&str>) -> Setup {
        let mut windows = Layout::new();
        windows.insert("sectors".into(), Rect::new(40.0, 60.0, 300.0, 130.0));
        Setup { name: name.into(), session: session.map(str::to_string), windows, screens: screen(), players: vec![] }
    }

    #[test]
    fn setups_round_trip_in_their_order() {
        let mut setups = vec![setup("Laptop only", None), setup("Beamer + laptop", Some("race"))];
        setups[1].windows.insert("driver2".into(), Rect::new(410.0, 160.0, 310.0, 440.0));
        let ver = serde_json::json!([{ "tla": "VER", "place": { "x": 0, "y": 0, "w": 640, "h": 360 } }]);
        setups[1].players = player_layout::parse(Some(&ver));
        assert_eq!(summary(&setups, &[])[1].players, ["VER"]);
        assert_eq!(parse(&serialize(&setups)), setups);
    }

    #[test]
    fn broken_files_never_fail() {
        for text in [
            "",
            "kapot",
            "{}",
            "null",
            "5",
            "[5]",
            r#"[{"name":"x"}]"#,
            r#"[{"name":"x","windows":{}}]"#,
            r#"[{"name":"  ","windows":{"sectors":{"x":0,"y":0,"w":300,"h":100}}}]"#,
            r#"[{"name":"x","windows":{"config":{"x":0,"y":0,"w":300,"h":100}}}]"#,
            r#"[{"name":"x","windows":{"sectors":{"x":0,"y":0,"w":-3,"h":100}}}]"#,
        ] {
            assert!(parse(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn unknown_parts_are_dropped_and_the_rest_is_kept() {
        let text = r#"[{"name":"TV","session":"party","windows":{"quali":{"x":1,"y":2,"w":600,"h":380},"other":{"x":0,"y":0,"w":9,"h":9}},"screens":"x"},
                       {"name":"tv","windows":{"pits":{"x":1,"y":2,"w":600,"h":380}}}]"#;
        let setups = parse(text);
        assert_eq!(setups.len(), 1, "duplicate name skipped");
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
