//! Wat Companion van MultiViewer verwacht (het "contract").
//!
//! Na een update van MultiViewer kan een onderdeel van `f1LiveTimingState`
//! anders heten of anders zijn opgebouwd. Zonder controle worden vensters dan
//! stil leeg. Deze module zegt welke verwachte onderdelen ontbreken, zodat het
//! instellingenvenster dat duidelijk kan melden.
//!
//! Alleen onderdelen die er tijdens elke lopende sessie horen te zijn worden
//! gecontroleerd. `LapCount` (niet in de kwalificatie), `TimingAppData` en
//! `ExtrapolatedClock` kunnen terecht even ontbreken en tellen dus niet mee.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Een onderdeel dat ontbreekt of een onverwachte vorm heeft.
/// De namen gaan ongewijzigd naar het instellingenvenster (vertaalsleutels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Issue {
    /// MultiViewer weigert de vraag zelf (GraphQL-fout): het schema is veranderd.
    Query,
    TrackStatus,
    SessionStatus,
    /// Baan, soort sessie en startdatum.
    SessionInfo,
    Drivers,
    Timing,
    CarData,
    RaceControl,
    /// Beste sectortijden (alleen nodig voor het afvalbord).
    TimingStats,
    /// De klok van Live Timing (`liveTimingClock`).
    Clock,
}

fn present(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| !v.is_null())
}

fn is_text_or_number(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::String(_) | Value::Number(_)))
}

/// Zijn er sessiegegevens? Ook als `TrackStatus` en `SessionStatus` zelf
/// ontbreken: dan is juist dat het probleem.
pub fn has_session(state: &Value) -> bool {
    ["TrackStatus", "SessionStatus", "SessionInfo", "DriverList", "TimingData"]
        .iter()
        .any(|k| present(state.get(*k)).is_some())
}

/// Wat er in deze ene meting niet klopt. Leeg als alles er is.
pub fn check(state: &Value) -> Vec<Issue> {
    let mut issues = Vec::new();
    if !has_session(state) {
        return issues;
    }
    if !is_text_or_number(state.pointer("/TrackStatus/Status")) {
        issues.push(Issue::TrackStatus);
    }
    if !state.pointer("/SessionStatus/Status").is_some_and(Value::is_string) {
        issues.push(Issue::SessionStatus);
    }
    let info_ok = state.pointer("/SessionInfo/Meeting/Circuit/Key").is_some_and(Value::is_u64)
        && state.pointer("/SessionInfo/Type").is_some_and(Value::is_string)
        && state.pointer("/SessionInfo/StartDate").is_some_and(Value::is_string);
    if !info_ok {
        issues.push(Issue::SessionInfo);
    }
    let drivers_ok = state
        .get("DriverList")
        .and_then(Value::as_object)
        .is_some_and(|m| m.values().any(|d| d.get("Tla").is_some_and(Value::is_string)));
    if !drivers_ok {
        issues.push(Issue::Drivers);
    }
    let timing_ok = state
        .pointer("/TimingData/Lines")
        .and_then(Value::as_object)
        .is_some_and(|m| m.values().any(|l| is_text_or_number(l.get("Position"))));
    if !timing_ok {
        issues.push(Issue::Timing);
    }
    let cars_ok = state
        .pointer("/CarData/Entries")
        .and_then(Value::as_array)
        .is_some_and(|e| e.iter().any(|e| e.get("Cars").is_some_and(Value::is_object) && e.get("Utc").is_some_and(Value::is_string)));
    if !cars_ok {
        issues.push(Issue::CarData);
    }
    if !state.pointer("/RaceControlMessages/Messages").is_some_and(|m| m.is_array() || m.is_object()) {
        issues.push(Issue::RaceControl);
    }
    issues
}

/// Hoe lang iets moet ontbreken voordat het gemeld wordt. Bij het openen van
/// een replay komen de onderdelen niet allemaal tegelijk binnen.
pub const GRACE: Duration = Duration::from_secs(10);

/// Houdt bij sinds wanneer iets ontbreekt, en meldt het pas na `GRACE`.
#[derive(Debug, Default)]
pub struct Watch {
    since: BTreeMap<Issue, Instant>,
}

impl Watch {
    /// Verwerkt de problemen van deze meting; geeft terug wat lang genoeg aanhoudt.
    pub fn update(&mut self, now: Instant, current: &[Issue]) -> Vec<Issue> {
        self.since.retain(|issue, _| current.contains(issue));
        for issue in current {
            self.since.entry(*issue).or_insert(now);
        }
        self.since
            .iter()
            .filter(|(_, at)| now.duration_since(**at) >= GRACE)
            .map(|(issue, _)| *issue)
            .collect()
    }

    pub fn reset(&mut self) {
        self.since.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn full() -> Value {
        json!({
            "TrackStatus": { "Status": "1", "Message": "AllClear" },
            "SessionStatus": { "Status": "Started" },
            "SessionInfo": { "Type": "Race", "StartDate": "2026-08-23T15:00:00", "Meeting": { "Circuit": { "Key": 55 } } },
            "DriverList": { "1": { "Tla": "NOR" } },
            "TimingData": { "Lines": { "1": { "Position": "1" } } },
            "CarData": { "Entries": [{ "Utc": "2026-08-23T13:04:15Z", "Cars": {} }] },
            "RaceControlMessages": { "Messages": [] }
        })
    }

    #[test]
    fn complete_data_has_no_issues() {
        assert!(check(&full()).is_empty());
    }

    #[test]
    fn no_session_is_not_an_issue() {
        assert!(check(&json!({ "TrackStatus": null, "SessionStatus": null })).is_empty());
        assert!(check(&Value::Null).is_empty());
    }

    #[test]
    fn renamed_topic_is_reported() {
        let mut s = full();
        let o = s.as_object_mut().unwrap();
        let drivers = o.remove("DriverList").unwrap();
        o.insert("Drivers".into(), drivers);
        assert_eq!(check(&s), vec![Issue::Drivers]);
    }

    #[test]
    fn changed_shape_is_reported() {
        let mut s = full();
        s["TimingData"]["Lines"] = json!([{ "Position": "1" }]);
        s["SessionInfo"]["Meeting"]["Circuit"]["Key"] = json!("55");
        assert_eq!(check(&s), vec![Issue::SessionInfo, Issue::Timing]);
    }

    #[test]
    fn missing_track_and_session_status_still_counts_as_a_session() {
        let mut s = full();
        s.as_object_mut().unwrap().remove("TrackStatus");
        s.as_object_mut().unwrap().remove("SessionStatus");
        assert_eq!(check(&s), vec![Issue::TrackStatus, Issue::SessionStatus]);
    }

    #[test]
    fn watch_waits_for_the_grace_period() {
        let mut w = Watch::default();
        let t0 = Instant::now();
        assert!(w.update(t0, &[Issue::Drivers]).is_empty());
        assert!(w.update(t0 + GRACE / 2, &[Issue::Drivers]).is_empty());
        assert_eq!(w.update(t0 + GRACE, &[Issue::Drivers]), vec![Issue::Drivers]);
        // Weer terug: meteen weg, en de teller begint opnieuw.
        assert!(w.update(t0 + GRACE * 2, &[]).is_empty());
        assert!(w.update(t0 + GRACE * 2, &[Issue::Drivers]).is_empty());
    }
}
