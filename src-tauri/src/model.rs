//! Pure logica zonder Tauri of netwerk: leest MultiViewer-gegevens en bepaalt
//! de status. Hierdoor is alles hier met `cargo test` te controleren.

use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// Baanstatus zoals F1 die doorgeeft (codes 1, 2, 4, 5, 6, 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackState {
    AllClear,
    Yellow,
    SafetyCar,
    Red,
    VirtualSafetyCar,
    VirtualSafetyCarEnding,
    Unknown,
}

impl TrackState {
    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "1" => TrackState::AllClear,
            "2" => TrackState::Yellow,
            "4" => TrackState::SafetyCar,
            "5" => TrackState::Red,
            "6" => TrackState::VirtualSafetyCar,
            "7" => TrackState::VirtualSafetyCarEnding,
            _ => TrackState::Unknown,
        }
    }
}

/// Wat het venster nodig heeft om de baaninfo te tonen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub track: TrackState,
    pub track_message: String,
    pub session: String,
}

/// Een bericht van de wedstrijdleiding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaceControlMessage {
    pub utc: String,
    pub lap: Option<u32>,
    pub category: String,
    pub message: String,
    pub flag: Option<String>,
    pub scope: Option<String>,
    pub sector: Option<u32>,
}

/// Toestand van de verbinding met MultiViewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConnectionState {
    /// MultiViewer bereikbaar, maar er loopt nog geen live timing of replay.
    WaitingForSession,
    /// Gegevens worden ontvangen.
    Connected,
    /// MultiViewer niet bereikbaar of foutmelding ontvangen.
    Disconnected { reason: String },
}

fn code_of(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Leest het object `f1LiveTimingState`. Geeft `None` als er geen sessiegegevens zijn.
pub fn parse_snapshot(state: &Value) -> Option<Snapshot> {
    let track = state.get("TrackStatus").filter(|v| !v.is_null());
    let session = state.get("SessionStatus").filter(|v| !v.is_null());
    if track.is_none() && session.is_none() {
        return None;
    }

    let track_state = track
        .and_then(|t| t.get("Status"))
        .and_then(code_of)
        .map(|code| TrackState::from_code(&code))
        .unwrap_or(TrackState::Unknown);
    let track_message = track
        .and_then(|t| t.get("Message"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let session_status = session
        .and_then(|s| s.get("Status"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    Some(Snapshot {
        track: track_state,
        track_message,
        session: session_status,
    })
}

fn as_u32(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

fn as_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_string)
}

/// Leest één bericht. Zonder tekst is het geen bruikbaar bericht.
pub fn parse_message_item(item: &Value) -> Option<RaceControlMessage> {
    let message = item.get("Message").and_then(Value::as_str)?.trim();
    if message.is_empty() {
        return None;
    }
    Some(RaceControlMessage {
        utc: as_text(item.get("Utc")).unwrap_or_default(),
        lap: as_u32(item.get("Lap")),
        category: as_text(item.get("Category")).unwrap_or_default(),
        message: message.to_string(),
        flag: as_text(item.get("Flag")),
        scope: as_text(item.get("Scope")),
        sector: as_u32(item.get("Sector")),
    })
}

/// Het meest recente bericht van de wedstijdleiding.
/// `Messages` is een lijst, maar de ruwe F1-feed gebruikt een object met
/// cijfers als sleutels; beide worden gelezen.
pub fn latest_message(state: &Value) -> Option<RaceControlMessage> {
    let messages = state.get("RaceControlMessages")?.get("Messages")?;
    match messages {
        Value::Array(items) => items.iter().rev().find_map(parse_message_item),
        Value::Object(map) => map
            .iter()
            .filter_map(|(key, value)| key.parse::<u64>().ok().map(|index| (index, value)))
            .max_by_key(|(index, _)| *index)
            .and_then(|(_, value)| parse_message_item(value)),
        _ => None,
    }
}

/// Wachttijd na een mislukte poging: 1, 2, 4, 8 en daarna maximaal 10 seconden.
pub fn backoff(attempt: u32) -> Duration {
    let secs = 1u64 << attempt.min(4);
    Duration::from_secs(secs.min(10))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn known_codes_map_to_states() {
        assert_eq!(TrackState::from_code("1"), TrackState::AllClear);
        assert_eq!(TrackState::from_code("2"), TrackState::Yellow);
        assert_eq!(TrackState::from_code("4"), TrackState::SafetyCar);
        assert_eq!(TrackState::from_code("5"), TrackState::Red);
        assert_eq!(TrackState::from_code("6"), TrackState::VirtualSafetyCar);
        assert_eq!(TrackState::from_code("7"), TrackState::VirtualSafetyCarEnding);
    }

    #[test]
    fn unknown_or_empty_codes_are_unknown() {
        assert_eq!(TrackState::from_code("3"), TrackState::Unknown);
        assert_eq!(TrackState::from_code(""), TrackState::Unknown);
        assert_eq!(TrackState::from_code("abc"), TrackState::Unknown);
        assert_eq!(TrackState::from_code(" 2 "), TrackState::Yellow);
    }

    #[test]
    fn parses_full_state() {
        let state = json!({
            "TrackStatus": { "Status": "4", "Message": "SCDeployed" },
            "SessionStatus": { "Status": "Started" }
        });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::SafetyCar);
        assert_eq!(snap.track_message, "SCDeployed");
        assert_eq!(snap.session, "Started");
    }

    #[test]
    fn accepts_numeric_status() {
        let state = json!({ "TrackStatus": { "Status": 5 } });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::Red);
        assert_eq!(snap.track_message, "");
        assert_eq!(snap.session, "");
    }

    #[test]
    fn only_session_gives_unknown_track() {
        let state = json!({ "SessionStatus": { "Status": "Inactive" } });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::Unknown);
        assert_eq!(snap.session, "Inactive");
    }

    #[test]
    fn no_data_gives_none() {
        assert_eq!(parse_snapshot(&json!({})), None);
        assert_eq!(parse_snapshot(&Value::Null), None);
        assert_eq!(
            parse_snapshot(&json!({ "TrackStatus": null, "SessionStatus": null })),
            None
        );
    }

    #[test]
    fn malformed_fields_do_not_panic() {
        let state = json!({ "TrackStatus": "kapot", "SessionStatus": 12 });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::Unknown);
        assert_eq!(snap.session, "");
    }

    #[test]
    fn backoff_grows_and_is_capped() {
        let secs: Vec<u64> = (0..8).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 10, 10, 10, 10]);
        assert_eq!(backoff(u32::MAX).as_secs(), 10);
    }

    #[test]
    fn serializes_for_the_frontend() {
        let snap = Snapshot {
            track: TrackState::VirtualSafetyCar,
            track_message: "VSCDeployed".into(),
            session: "Started".into(),
        };
        assert_eq!(
            serde_json::to_value(&snap).unwrap(),
            json!({ "track": "virtualSafetyCar", "trackMessage": "VSCDeployed", "session": "Started" })
        );
        assert_eq!(
            serde_json::to_value(ConnectionState::Connected).unwrap(),
            json!({ "kind": "connected" })
        );
        assert_eq!(
            serde_json::to_value(ConnectionState::Disconnected { reason: "x".into() }).unwrap(),
            json!({ "kind": "disconnected", "reason": "x" })
        );
    }

    // Echte berichten, zoals MultiViewer ze teruggaf.
    fn real_messages() -> Value {
        json!({ "RaceControlMessages": { "Messages": [
            { "Utc": "2026-08-23T12:12:06", "Lap": 1, "Category": "Other",
              "Message": "AWNINGS MAY BE USED", "SubCategory": "AwningsAllowed" },
            { "Utc": "2026-08-23T12:30:20", "Lap": 1, "Category": "Flag", "Flag": "YELLOW",
              "Scope": "Sector", "Sector": 14, "Message": "YELLOW IN TRACK SECTOR 14" },
            { "Utc": "2026-08-23T12:30:39", "Lap": 1, "Category": "Flag", "Flag": "DOUBLE YELLOW",
              "Scope": "Sector", "Sector": 7, "Message": "DOUBLE YELLOW IN TRACK SECTOR 7" }
        ] } })
    }

    #[test]
    fn latest_message_is_the_last_of_the_list() {
        let m = latest_message(&real_messages()).expect("message");
        assert_eq!(m.message, "DOUBLE YELLOW IN TRACK SECTOR 7");
        assert_eq!(m.utc, "2026-08-23T12:30:39");
        assert_eq!(m.lap, Some(1));
        assert_eq!(m.category, "Flag");
        assert_eq!(m.flag.as_deref(), Some("DOUBLE YELLOW"));
        assert_eq!(m.scope.as_deref(), Some("Sector"));
        assert_eq!(m.sector, Some(7));
    }

    #[test]
    fn message_without_optional_fields() {
        let state = json!({ "RaceControlMessages": { "Messages": [
            { "Message": "AWNINGS MAY BE USED" }
        ] } });
        let m = latest_message(&state).expect("message");
        assert_eq!(m.message, "AWNINGS MAY BE USED");
        assert_eq!(m.utc, "");
        assert_eq!(m.lap, None);
        assert_eq!(m.flag, None);
        assert_eq!(m.sector, None);
    }

    #[test]
    fn trailing_unusable_items_are_skipped() {
        let state = json!({ "RaceControlMessages": { "Messages": [
            { "Message": "FIRST" },
            { "Message": "   " },
            { "Lap": 3 },
            "kapot",
            null
        ] } });
        assert_eq!(latest_message(&state).expect("message").message, "FIRST");
    }

    #[test]
    fn object_with_numeric_keys_uses_the_highest_number() {
        let state = json!({ "RaceControlMessages": { "Messages": {
            "9": { "Message": "NINE" },
            "10": { "Message": "TEN" },
            "2": { "Message": "TWO" }
        } } });
        assert_eq!(latest_message(&state).expect("message").message, "TEN");
    }

    #[test]
    fn no_messages_gives_none() {
        assert_eq!(latest_message(&json!({})), None);
        assert_eq!(latest_message(&Value::Null), None);
        assert_eq!(latest_message(&json!({ "RaceControlMessages": null })), None);
        assert_eq!(
            latest_message(&json!({ "RaceControlMessages": { "Messages": [] } })),
            None
        );
        assert_eq!(
            latest_message(&json!({ "RaceControlMessages": { "Messages": 5 } })),
            None
        );
    }

    #[test]
    fn huge_or_negative_numbers_do_not_panic() {
        let state = json!({ "RaceControlMessages": { "Messages": [
            { "Message": "X", "Lap": -1, "Sector": 99999999999u64 }
        ] } });
        let m = latest_message(&state).expect("message");
        assert_eq!(m.lap, None);
        assert_eq!(m.sector, None);
    }

    #[test]
    fn message_serializes_for_the_frontend() {
        let m = latest_message(&real_messages()).expect("message");
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            json!({
                "utc": "2026-08-23T12:30:39", "lap": 1, "category": "Flag",
                "message": "DOUBLE YELLOW IN TRACK SECTOR 7",
                "flag": "DOUBLE YELLOW", "scope": "Sector", "sector": 7
            })
        );
    }
}
