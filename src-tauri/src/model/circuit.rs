//! Which circuit it is, and how many marshal sectors it has.

use super::as_u32;
use serde_json::Value;

/// Which circuit and which year the session has (key for the circuit data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CircuitRef {
    pub key: u32,
    pub year: u32,
}

/// Reads the circuit key and year from `SessionInfo`. `None` if either is missing.
pub fn circuit_ref(state: &Value) -> Option<CircuitRef> {
    let info = state.get("SessionInfo")?;
    let key = as_u32(info.pointer("/Meeting/Circuit/Key"))?;
    let date = info.get("StartDate").and_then(Value::as_str)?;
    let year: u32 = date.get(..4)?.parse().ok()?;
    if key == 0 || !(1950..=2100).contains(&year) {
        return None;
    }
    Some(CircuitRef { key, year })
}

/// Number of marshal sectors in the circuit data: the highest sector number. `None` for an
/// unusable answer (no list, no valid numbers).
pub fn marshal_sector_count(circuit: &Value) -> Option<u32> {
    let highest =
        circuit.get("marshalSectors")?.as_array()?.iter().filter_map(|item| as_u32(item.get("number"))).max()?;
    (1..=200).contains(&highest).then_some(highest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn circuit_ref_reads_key_and_year() {
        let state = json!({ "SessionInfo": {
            "StartDate": "2025-08-29T12:30:00",
            "Meeting": { "Circuit": { "Key": 55, "ShortName": "Zandvoort" } } } });
        assert_eq!(circuit_ref(&state), Some(CircuitRef { key: 55, year: 2025 }));
    }

    #[test]
    fn circuit_ref_is_none_for_missing_or_bad_data() {
        assert_eq!(circuit_ref(&json!({})), None);
        assert_eq!(circuit_ref(&Value::Null), None);
        assert_eq!(circuit_ref(&json!({ "SessionInfo": { "StartDate": "2025-08-29" } })), None);
        assert_eq!(circuit_ref(&json!({ "SessionInfo": { "Meeting": { "Circuit": { "Key": 55 } } } })), None);
        let bad_year = json!({ "SessionInfo": { "StartDate": "abcd-01-01",
            "Meeting": { "Circuit": { "Key": 55 } } } });
        assert_eq!(circuit_ref(&bad_year), None);
        let zero = json!({ "SessionInfo": { "StartDate": "2025-01-01",
            "Meeting": { "Circuit": { "Key": 0 } } } });
        assert_eq!(circuit_ref(&zero), None);
    }

    #[test]
    fn marshal_sector_count_is_the_highest_number() {
        let body = json!({ "marshalSectors": [{ "number": 1 }, { "number": 19 }, { "number": 7 }] });
        assert_eq!(marshal_sector_count(&body), Some(19));
    }

    #[test]
    fn marshal_sector_count_rejects_unusable_answers() {
        assert_eq!(marshal_sector_count(&json!({})), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": [] })), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": "x" })), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": [{ "number": 0 }] })), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": [{ "number": 5000 }] })), None);
    }
}
