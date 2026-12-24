//! The messages as the race control window shows them: with the drivers and their team colour, and
//! which ones are new.

use super::{MessageKind, classify, messages};
use serde::Serialize;
use serde_json::Value;

/// A driver mentioned in a message, with the team colour from MultiViewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DriverTag {
    pub number: String,
    pub tla: String,
    /// Team colour as "#RRGGBB".
    pub colour: String,
}

fn valid_colour(raw: &str) -> Option<String> {
    let hex = raw.trim().trim_start_matches('#');
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", hex.to_uppercase()))
}

/// Looks for "43 (COL)" in the text and gives the team colour from `DriverList` (key: racing
/// number).
pub fn drivers_in(text: &str, driver_list: Option<&Value>) -> Vec<DriverTag> {
    let Some(Value::Object(list)) = driver_list else {
        return Vec::new();
    };
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut found: Vec<DriverTag> = Vec::new();
    for pair in tokens.windows(2) {
        let number = pair[0];
        let Some(tla) =
            pair[1].trim_end_matches([',', '.', ';', ':']).strip_prefix('(').and_then(|t| t.strip_suffix(')'))
        else {
            continue;
        };
        if number.is_empty()
            || !number.chars().all(|c| c.is_ascii_digit())
            || tla.is_empty()
            || found.iter().any(|d| d.number == number)
        {
            continue;
        }
        let colour =
            list.get(number).and_then(|d| d.get("TeamColour")).and_then(Value::as_str).and_then(valid_colour).or_else(
                || {
                    list.values()
                        .find(|d| d.get("Tla").and_then(Value::as_str) == Some(tla))
                        .and_then(|d| d.get("TeamColour"))
                        .and_then(Value::as_str)
                        .and_then(valid_colour)
                },
            );
        if let Some(colour) = colour {
            found.push(DriverTag { number: number.to_string(), tla: tla.to_string(), colour });
        }
    }
    found
}

/// A message as the race control window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DisplayMessage {
    pub utc: String,
    pub lap: Option<u32>,
    pub message: String,
    pub kind: MessageKind,
    pub drivers: Vec<DriverTag>,
}

/// All messages the window may show, oldest first.
pub fn displayable_messages(state: &Value) -> Vec<DisplayMessage> {
    let driver_list = state.get("DriverList").filter(|v| !v.is_null());
    messages(state)
        .into_iter()
        .filter_map(|m| {
            let kind = classify(&m)?;
            Some(DisplayMessage {
                drivers: drivers_in(&m.message, driver_list),
                utc: m.utc,
                lap: m.lap,
                message: m.message,
                kind,
            })
        })
        .collect()
}

/// How many new messages are passed on at once at most (after a large jump in a replay you
/// would otherwise see dozens of messages one after another).
pub const MAX_NEW_AT_ONCE: usize = 3;

/// Keeps track of which messages have already been seen and passes on only the new ones.
///
/// - The first time (after starting, or after there was no session) everything counts as
///   "already seen": old messages do not appear again.
/// - If you scrub back in a replay, the messages that disappeared are forgotten; they are new
///   again as soon as the replay passes them again.
#[derive(Debug, Default)]
pub struct MessageTracker {
    seen: Option<std::collections::HashSet<String>>,
}

fn key(message: &DisplayMessage) -> String {
    format!("{}|{}", message.utc, message.message)
}

impl MessageTracker {
    /// No session: the next data is a new starting point again.
    pub fn reset(&mut self) {
        self.seen = None;
    }

    pub fn update(&mut self, current: &[DisplayMessage]) -> Vec<DisplayMessage> {
        let keys: std::collections::HashSet<String> = current.iter().map(key).collect();
        let new: Vec<DisplayMessage> = match &self.seen {
            None => Vec::new(),
            Some(seen) => current.iter().filter(|m| !seen.contains(&key(m))).cloned().collect(),
        };
        self.seen = Some(keys);
        let skip = new.len().saturating_sub(MAX_NEW_AT_ONCE);
        new.into_iter().skip(skip).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn driver_list() -> Value {
        json!({
            "43": { "Tla": "COL", "TeamColour": "2293D1" },
            "5": { "Tla": "BOR", "TeamColour": "#52e252" },
            "87": { "Tla": "BEA", "TeamColour": "" },
            "1": "kapot"
        })
    }

    #[test]
    fn finds_drivers_with_team_colour() {
        let list = driver_list();
        let tags = drivers_in("TURN 14 INCIDENT INVOLVING CAR 43 (COL) UNDER INVESTIGATION", Some(&list));
        assert_eq!(tags, vec![DriverTag { number: "43".into(), tla: "COL".into(), colour: "#2293D1".into() }]);
        let tags = drivers_in("CARS 5 (BOR), 43 (COL).", Some(&list));
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].colour, "#52E252");
    }

    #[test]
    fn drivers_without_usable_colour_are_skipped() {
        let list = driver_list();
        assert!(drivers_in("CAR 87 (BEA) NOTED", Some(&list)).is_empty()); // empty colour
        assert!(drivers_in("CAR 99 (XXX) NOTED", Some(&list)).is_empty()); // unknown
        assert!(drivers_in("CAR 43 (COL)", None).is_empty());
        assert!(drivers_in("CAR 43 (COL)", Some(&json!(null))).is_empty());
        assert!(drivers_in("CAR 43 (COL)", Some(&json!([1, 2]))).is_empty());
        assert!(drivers_in("TIME 1:31.500 (LAP)", Some(&list)).is_empty());
    }

    #[test]
    fn driver_is_found_by_tla_when_number_differs() {
        let list = json!({ "43": { "Tla": "COL", "TeamColour": "2293D1" } });
        let tags = drivers_in("CAR 12 (COL) NOTED", Some(&list));
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].number, "12");
        assert_eq!(tags[0].colour, "#2293D1");
    }

    #[test]
    fn same_driver_is_listed_once() {
        let list = driver_list();
        assert_eq!(drivers_in("CAR 43 (COL) AND CAR 43 (COL)", Some(&list)).len(), 1);
    }

    fn feed() -> Value {
        json!({
            "DriverList": driver_list(),
            "RaceControlMessages": { "Messages": [
                { "Utc": "t1", "Lap": 1, "Category": "Flag", "Flag": "YELLOW", "Scope": "Sector", "Sector": 7,
                  "Message": "YELLOW IN TRACK SECTOR 7" },
                { "Utc": "t2", "Lap": 2, "Category": "Other", "SubCategory": "LapTimeDeleted",
                  "Message": "CAR 43 (COL) TIME 1:31.500 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:30:00" },
                { "Utc": "t3", "Lap": 2, "Category": "Flag", "Flag": "CLEAR", "Scope": "Sector", "Sector": 7,
                  "Message": "CLEAR IN TRACK SECTOR 7" }
            ] }
        })
    }

    #[test]
    fn displayable_skips_sector_and_flag_messages() {
        let all = displayable_messages(&feed());
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].kind, MessageKind::LapTimeDeleted);
        assert_eq!(all[0].lap, Some(2));
        assert_eq!(all[0].drivers.len(), 1);
        assert_eq!(all[0].drivers[0].colour, "#2293D1");
    }

    #[test]
    fn displayable_serializes_for_the_frontend() {
        let all = displayable_messages(&feed());
        assert_eq!(
            serde_json::to_value(&all[0]).unwrap(),
            json!({
                "utc": "t2", "lap": 2,
                "message": "CAR 43 (COL) TIME 1:31.500 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:30:00",
                "kind": "lapTimeDeleted",
                "drivers": [{ "number": "43", "tla": "COL", "colour": "#2293D1" }]
            })
        );
    }

    #[test]
    fn displayable_handles_missing_or_empty_data() {
        assert!(displayable_messages(&json!({})).is_empty());
        assert!(displayable_messages(&Value::Null).is_empty());
        assert!(displayable_messages(&json!({ "RaceControlMessages": { "Messages": [] } })).is_empty());
    }

    fn dm(id: &str) -> DisplayMessage {
        DisplayMessage {
            utc: id.into(),
            lap: None,
            message: format!("MESSAGE {id}"),
            kind: MessageKind::Other,
            drivers: vec![],
        }
    }

    fn ids(list: &[DisplayMessage]) -> Vec<String> {
        list.iter().map(|m| m.utc.clone()).collect()
    }

    #[test]
    fn tracker_ignores_what_was_there_at_the_start() {
        let mut t = MessageTracker::default();
        assert!(t.update(&[dm("a"), dm("b")]).is_empty());
        assert!(t.update(&[dm("a"), dm("b")]).is_empty());
    }

    #[test]
    fn tracker_reports_new_messages_in_order() {
        let mut t = MessageTracker::default();
        t.update(&[dm("a")]);
        assert_eq!(ids(&t.update(&[dm("a"), dm("b"), dm("c")])), vec!["b", "c"]);
        assert!(t.update(&[dm("a"), dm("b"), dm("c")]).is_empty());
    }

    #[test]
    fn tracker_limits_a_burst_to_the_most_recent() {
        let mut t = MessageTracker::default();
        t.update(&[]);
        let burst: Vec<DisplayMessage> = ["1", "2", "3", "4", "5"].iter().map(|i| dm(i)).collect();
        assert_eq!(ids(&t.update(&burst)), vec!["3", "4", "5"]);
    }

    #[test]
    fn tracker_forgets_messages_after_seeking_back() {
        let mut t = MessageTracker::default();
        t.update(&[dm("a")]);
        assert_eq!(ids(&t.update(&[dm("a"), dm("b")])), vec!["b"]);
        // Scrubbing back: b does not exist yet.
        assert!(t.update(&[dm("a")]).is_empty());
        // Past b again: new again.
        assert_eq!(ids(&t.update(&[dm("a"), dm("b")])), vec!["b"]);
    }

    #[test]
    fn tracker_starts_over_after_reset() {
        let mut t = MessageTracker::default();
        t.update(&[dm("a")]);
        t.reset();
        assert!(t.update(&[dm("x"), dm("y")]).is_empty());
        assert_eq!(ids(&t.update(&[dm("x"), dm("y"), dm("z")])), vec!["z"]);
    }
}
