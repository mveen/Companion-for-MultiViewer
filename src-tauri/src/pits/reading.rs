//! Gets what the pit stop board needs from the MultiViewer data: gaps, stints and official times.

use crate::reading::{number, text};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn seconds(value: Option<&Value>) -> Option<f64> {
    let v = match value? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().trim_start_matches('+').parse().ok()?,
        _ => return None,
    };
    (v.is_finite() && v > 0.0).then_some(v)
}

/// "+12.345" → 12.345; the leader ("LAP 57", empty) → 0; a lap down ("1L") → `None`.
pub fn leader_gap(raw: &str, position: u32) -> Option<f64> {
    if position == 1 {
        return Some(0.0);
    }
    let v: f64 = raw.trim().strip_prefix('+')?.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// Official times, per (racing number, lap): (pit lane, stationary).
pub(super) type Official = BTreeMap<(String, u32), (Option<f64>, Option<f64>)>;

pub(super) fn official_times(state: &Value) -> Official {
    let mut out = Official::new();
    fn walk(v: &Value, out: &mut Official, depth: u8) {
        if depth > 6 {
            return;
        }
        match v {
            Value::Object(map) => {
                let racing = text(map.get("RacingNumber"));
                if let (false, Some(lap)) = (racing.is_empty(), number(map.get("Lap"))) {
                    let lane = seconds(map.get("PitLaneTime")).or_else(|| seconds(map.get("Duration")));
                    let still = seconds(map.get("PitStopTime"));
                    if lane.is_some() || still.is_some() {
                        let e = out.entry((racing.to_string(), lap)).or_default();
                        e.0 = lane.or(e.0);
                        e.1 = still.or(e.1);
                    }
                    return;
                }
                for child in map.values() {
                    walk(child, out, depth + 1);
                }
            }
            Value::Array(items) => items.iter().for_each(|c| walk(c, out, depth + 1)),
            _ => {}
        }
    }
    for key in ["PitLaneTimeCollection", "PitStopSeries"] {
        if let Some(v) = state.get(key) {
            walk(v, &mut out, 0);
        }
    }
    out
}

pub(super) fn session_key(state: &Value) -> String {
    let info = state.get("SessionInfo");
    format!(
        "{}|{}|{}",
        number(info.and_then(|i| i.pointer("/Meeting/Circuit/Key"))).unwrap_or(0),
        text(info.and_then(|i| i.get("StartDate"))),
        text(info.and_then(|i| i.get("Name"))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_to_the_leader_are_read() {
        assert_eq!(leader_gap("+12.345", 3), Some(12.345));
        assert_eq!(leader_gap("LAP 57", 1), Some(0.0));
        assert_eq!(leader_gap("", 1), Some(0.0));
        assert_eq!(leader_gap("1L", 12), None);
        assert_eq!(leader_gap("", 12), None);
    }
}
