//! Reading the messages from Race Control.

use super::{as_text, as_u32};
use serde::Serialize;
use serde_json::Value;

/// A message from Race Control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaceControlMessage {
    pub utc: String,
    pub lap: Option<u32>,
    pub category: String,
    pub sub_category: Option<String>,
    pub message: String,
    pub flag: Option<String>,
    pub scope: Option<String>,
    pub sector: Option<u32>,
}

/// Reads one message. Without text it is not a usable message.
pub fn parse_message_item(item: &Value) -> Option<RaceControlMessage> {
    let message = item.get("Message").and_then(Value::as_str)?.trim();
    if message.is_empty() {
        return None;
    }
    Some(RaceControlMessage {
        utc: as_text(item.get("Utc")).unwrap_or_default(),
        lap: as_u32(item.get("Lap")),
        category: as_text(item.get("Category")).unwrap_or_default(),
        sub_category: as_text(item.get("SubCategory")),
        message: message.to_string(),
        flag: as_text(item.get("Flag")),
        scope: as_text(item.get("Scope")),
        sector: as_u32(item.get("Sector")),
    })
}

/// All usable messages from Race Control, oldest first. `Messages` is a list, but the raw F1
/// feed uses an object with digits as keys; both are read.
pub fn messages(state: &Value) -> Vec<RaceControlMessage> {
    let Some(messages) = state.get("RaceControlMessages").and_then(|m| m.get("Messages")) else {
        return Vec::new();
    };
    match messages {
        Value::Array(items) => items.iter().filter_map(parse_message_item).collect(),
        Value::Object(map) => {
            let mut numbered: Vec<(u64, &Value)> =
                map.iter().filter_map(|(key, value)| key.parse::<u64>().ok().map(|index| (index, value))).collect();
            numbered.sort_by_key(|(index, _)| *index);
            numbered.into_iter().filter_map(|(_, value)| parse_message_item(value)).collect()
        }
        _ => Vec::new(),
    }
}

/// The most recent message from Race Control.
pub fn latest_message(state: &Value) -> Option<RaceControlMessage> {
    messages(state).pop()
}

#[cfg(test)]
mod tests {
    use super::super::sample_messages;
    use super::*;
    use serde_json::json;

    #[test]
    fn latest_message_is_the_last_of_the_list() {
        let m = latest_message(&sample_messages()).expect("message");
        assert_eq!(m.message, "DOUBLE YELLOW IN TRACK SECTOR 7");
        assert_eq!(m.utc, "2026-08-23T12:20:20");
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
        assert_eq!(latest_message(&json!({ "RaceControlMessages": { "Messages": [] } })), None);
        assert_eq!(latest_message(&json!({ "RaceControlMessages": { "Messages": 5 } })), None);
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
        let m = latest_message(&sample_messages()).expect("message");
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            json!({
                "utc": "2026-08-23T12:20:20", "lap": 1, "category": "Flag", "subCategory": null,
                "message": "DOUBLE YELLOW IN TRACK SECTOR 7",
                "flag": "DOUBLE YELLOW", "scope": "Sector", "sector": 7
            })
        );
    }

    #[test]
    fn messages_are_returned_oldest_first() {
        let all = messages(&sample_messages());
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].message, "AWNINGS MAY BE USED");
        assert_eq!(all[2].message, "DOUBLE YELLOW IN TRACK SECTOR 7");
    }
}
