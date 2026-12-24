//! The state of the track, the session and the connection to MultiViewer.

use super::messages;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// Track status as F1 sends it (codes 1, 2, 4, 5, 6, 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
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

/// What the window needs to show the track information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub track: TrackState,
    pub track_message: String,
    pub session: String,
    /// Safety Car, and Race Control reported "SAFETY CAR IN THIS LAP": it comes in this lap.
    /// F1's track status then still stays "4"; only the message says so.
    pub safety_car_ending: bool,
}

impl Snapshot {
    /// Whether racing is possible. In a race, F1 only sets the session status to "Started"
    /// when the lights go out: on the grid and on the formation lap it is "Inactive", during
    /// an interruption "Aborted". An unknown status counts as underway. Same rule as
    /// `isUnderway` in src/lib/race.ts.
    pub fn underway(&self) -> bool {
        !matches!(self.session.as_str(), "Inactive" | "Aborted")
    }
}

/// State of the connection to MultiViewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConnectionState {
    /// MultiViewer can be reached, but no live timing or replay is running yet.
    WaitingForSession,
    /// Data is being received.
    Connected,
    /// MultiViewer cannot be reached, or an error was received.
    Disconnected { reason: String },
}

fn code_of(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Reads the object `f1LiveTimingState`. Returns `None` if there is no session data.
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
    let track_message = track.and_then(|t| t.get("Message")).and_then(Value::as_str).unwrap_or("").to_string();
    let session_status = session.and_then(|s| s.get("Status")).and_then(Value::as_str).unwrap_or("").to_string();

    let safety_car_ending = track_state == TrackState::SafetyCar && safety_car_in_this_lap(state);
    Some(Snapshot { track: track_state, track_message, session: session_status, safety_car_ending })
}

/// Is the latest message about the (real) Safety Car "SAFETY CAR IN THIS LAP"? Messages about
/// the VSC do not count ("VIRTUAL SAFETY CAR …", since 2026 "VSC …").
pub fn safety_car_in_this_lap(state: &Value) -> bool {
    messages(state)
        .iter()
        .rev()
        .map(|m| m.message.to_uppercase())
        .find(|m| m.contains("SAFETY CAR") && !m.contains("VIRTUAL"))
        .is_some_and(|m| m.contains("IN THIS LAP"))
}

/// Waiting time after a failed attempt: 1, 2, 4, 8 and then at most 10 seconds.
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
        assert!(snap.underway());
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
        assert!(!snap.underway());
    }

    #[test]
    fn no_data_gives_none() {
        assert_eq!(parse_snapshot(&json!({})), None);
        assert_eq!(parse_snapshot(&Value::Null), None);
        assert_eq!(parse_snapshot(&json!({ "TrackStatus": null, "SessionStatus": null })), None);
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
    fn safety_car_ending_comes_from_the_race_control_message() {
        let with = |status: &str, messages: Value| {
            parse_snapshot(&json!({
                "TrackStatus": { "Status": status },
                "SessionStatus": { "Status": "Started" },
                "RaceControlMessages": { "Messages": messages },
            }))
            .unwrap()
            .safety_car_ending
        };
        let deployed =
            json!({ "Utc": "2026-08-30T15:20:00", "Category": "SafetyCar", "Message": "SAFETY CAR DEPLOYED" });
        let in_lap =
            json!({ "Utc": "2026-08-30T15:24:00", "Category": "SafetyCar", "Message": "SAFETY CAR IN THIS LAP" });
        let overtake =
            json!({ "Utc": "2026-08-30T15:23:00", "Category": "Other", "Message": "LAPPED CARS MAY NOW OVERTAKE" });
        assert!(!with("4", json!([deployed])));
        assert!(with("4", json!([deployed, overtake, in_lap])));
        // Real F1 data sometimes delivers messages as a numbered object.
        assert!(with("4", json!({ "0": deployed, "1": in_lap })));
        // A new Safety Car later in the race starts afresh.
        let again = json!({ "Utc": "2026-08-30T15:50:00", "Category": "SafetyCar", "Message": "SAFETY CAR DEPLOYED" });
        assert!(!with("4", json!([deployed, in_lap, again])));
        // Only under the Safety Car itself; a VSC message does not count.
        assert!(!with("1", json!([deployed, in_lap])));
        let vsc =
            json!({ "Utc": "2026-08-30T15:30:00", "Category": "SafetyCar", "Message": "VIRTUAL SAFETY CAR ENDING" });
        assert!(with("4", json!([deployed, in_lap, vsc])));
    }

    #[test]
    fn serializes_for_the_frontend() {
        let snap = Snapshot {
            track: TrackState::VirtualSafetyCar,
            track_message: "VSCDeployed".into(),
            session: "Started".into(),
            safety_car_ending: false,
        };
        assert_eq!(
            serde_json::to_value(&snap).unwrap(),
            json!({ "track": "virtualSafetyCar", "trackMessage": "VSCDeployed", "session": "Started", "safetyCarEnding": false })
        );
        assert_eq!(serde_json::to_value(ConnectionState::Connected).unwrap(), json!({ "kind": "connected" }));
        assert_eq!(
            serde_json::to_value(ConnectionState::Disconnected { reason: "x".into() }).unwrap(),
            json!({ "kind": "disconnected", "reason": "x" })
        );
    }
}
