//! Gets what crash detection needs from the MultiViewer data: the drivers, and the speed and revs of
//! each car.

use crate::reading;
use serde_json::{Map, Value};

/// Speed threshold (km/h) in a race under green.
pub const SPEED_LIMIT_RACE: f64 = 30.0;
/// Speed threshold (km/h) in practice, qualifying and under (V)SC.
pub const SPEED_LIMIT_SLOW: f64 = 10.0;
/// Speed (km/h) above which a car is "driving" when recognising lights out.
pub(super) const MOVING_SPEED: f64 = 60.0;

pub(super) fn code_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub(super) fn text(value: Option<&Value>) -> String {
    reading::text(value).trim().to_string()
}

pub(super) fn flag(timing: Option<&Value>, key: &str) -> bool {
    reading::flag(timing.and_then(|t| t.get(key)))
}

/// Team colour as `#RRGGBB`; a neutral grey for rubbish input.
fn color_of(raw: &str) -> String {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_uppercase())
    } else {
        "#808080".to_string()
    }
}

pub(super) struct Driver {
    pub(super) number: String,
    pub(super) name: String,
    pub(super) tla: String,
    pub(super) color: String,
}

/// All drivers from `DriverList`, sorted by number (for a fixed order).
pub(super) fn drivers(state: &Value) -> Vec<Driver> {
    let Some(Value::Object(list)) = state.get("DriverList") else {
        return Vec::new();
    };
    let mut result: Vec<Driver> = list
        .iter()
        .filter(|(key, _)| !key.starts_with('_'))
        .filter_map(|(key, value)| {
            let info = value.as_object()?;
            let number = match info.get("RacingNumber") {
                Some(v) => code_of(Some(v)),
                None => key.clone(),
            };
            let number = if number.is_empty() { key.clone() } else { number };
            let tla = text(info.get("Tla"));
            let first = text(info.get("FirstName"));
            let last = text(info.get("LastName"));
            let name = if !first.is_empty() && !last.is_empty() {
                format!("{first} {}", last.to_uppercase())
            } else if !tla.is_empty() {
                tla.clone()
            } else {
                number.clone()
            };
            Some(Driver { number, name, tla, color: color_of(&text(info.get("TeamColour"))) })
        })
        .collect();
    result.sort_by(|a, b| match (a.number.parse::<u32>(), b.number.parse::<u32>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.number.cmp(&b.number),
    });
    result
}

/// The newest entry from `CarData.Entries` (highest `Utc`; without a time: the last one).
pub(super) fn latest_cars(state: &Value) -> Option<(&Map<String, Value>, Option<String>)> {
    let entries = state.get("CarData")?.get("Entries")?.as_array()?;
    let best = entries.iter().filter(|e| e.get("Cars").map(Value::is_object).unwrap_or(false)).max_by(|a, b| {
        let ua = a.get("Utc").and_then(Value::as_str).unwrap_or("");
        let ub = b.get("Utc").and_then(Value::as_str).unwrap_or("");
        ua.cmp(ub)
    })?;
    let cars = best.get("Cars")?.as_object()?;
    let utc = best.get("Utc").and_then(Value::as_str).map(str::to_string);
    Some((cars, utc))
}

/// Channel 0 = revs, 2 = speed (km/h). Can be an object with digits as
/// keys or a list.
pub(super) fn channel(cars: &Map<String, Value>, number: &str, index: usize) -> Option<f64> {
    let channels = cars.get(number)?.get("Channels")?;
    let value = match channels {
        Value::Object(map) => map.get(&index.to_string()),
        Value::Array(items) => items.get(index),
        _ => None,
    }?;
    value.as_f64().filter(|v| v.is_finite())
}

/// Speed threshold for this session and track status.
pub fn speed_limit(session_type: &str, track_code: &str) -> f64 {
    let kind = session_type.trim().to_lowercase();
    // Unknown session type: be careful (low threshold, fewer alerts).
    if kind != "race" || matches!(track_code, "4" | "6" | "7") { SPEED_LIMIT_SLOW } else { SPEED_LIMIT_RACE }
}

/// Is the field driving round (at least 6 cars outside the pit lane, half of them above
/// `MOVING_SPEED` and hardly any standing still)? Then it is not a start or grid.
pub(super) fn field_is_moving(state: &Value, cars: &Map<String, Value>) -> bool {
    let lines = state.get("TimingData").and_then(|t| t.get("Lines"));
    let (mut total, mut stopped, mut moving) = (0usize, 0usize, 0usize);
    for driver in drivers(state) {
        if flag(lines.and_then(|l| l.get(&driver.number)), "InPit") {
            continue;
        }
        let Some(speed) = channel(cars, &driver.number, 2) else { continue };
        total += 1;
        if speed <= SPEED_LIMIT_SLOW {
            stopped += 1;
        }
        if speed > MOVING_SPEED {
            moving += 1;
        }
    }
    let share = |count: usize| count as f64 / total.max(1) as f64;
    total >= 6 && share(moving) >= 0.5 && share(stopped) <= 0.15
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use serde_json::json;

    #[test]
    fn thresholds_depend_on_session_and_track() {
        assert_eq!(speed_limit("Race", "1"), 30.0);
        assert_eq!(speed_limit("Race", "2"), 30.0);
        assert_eq!(speed_limit("Race", "4"), 10.0);
        assert_eq!(speed_limit("Race", "6"), 10.0);
        assert_eq!(speed_limit("Race", "7"), 10.0);
        assert_eq!(speed_limit("Qualifying", "1"), 10.0);
        assert_eq!(speed_limit("Practice", "1"), 10.0);
        assert_eq!(speed_limit("", "1"), 10.0);
        assert_eq!(speed_limit(" race ", "1"), 30.0);

        // 20 km/h: too slow in a race under green, but not under the safety car.
        let mut green = Rig::race();
        assert_eq!(green.ticks(4, &[car("1", 20.0)]).len(), 1);
        let mut sc = Rig::race();
        sc.track = "4";
        assert!(sc.ticks(20, &[car("1", 20.0)]).is_empty());
        let mut quali = Rig::new("Started", "Qualifying", "1");
        quali.ticks(45, &[car("1", 200.0)]);
        assert!(quali.ticks(20, &[car("1", 20.0)]).is_empty());
        assert_eq!(quali.ticks(4, &[car("1", 5.0)]).len(), 1);
    }

    #[test]
    fn a_yes_written_as_text_counts() {
        let timing = json!({ "InPit": "true", "PitOut": false, "Retired": "false" });
        assert!(flag(Some(&timing), "InPit"));
        assert!(!flag(Some(&timing), "PitOut") && !flag(Some(&timing), "Retired") && !flag(None, "InPit"));
    }

    #[test]
    fn uses_the_newest_entry_by_time() {
        let mut rig = Rig::race();
        for i in 0..4 {
            let utc_old = format!("a{i}");
            let utc_new = format!("b{i}");
            let mut s = state("Started", "Race", "1", &utc_new, &stopped_one());
            let old = state("Started", "Race", "1", &utc_old, &[car("1", 250.0), car("44", 250.0)]);
            // New entry comes first, old one after it: the newest (highest Utc) counts.
            let mut entries = s["CarData"]["Entries"].as_array().unwrap().clone();
            entries.push(old["CarData"]["Entries"][0].clone());
            s["CarData"]["Entries"] = Value::Array(entries);
            rig.now += STEP_MS;
            rig.det.update(&s, rig.now);
        }
        // In each measurement the old entry (a) came after the new one (b): b is the newest.
        assert_eq!(rig.det.alerts().len(), 1);
    }

    #[test]
    fn channels_can_also_be_a_list() {
        let mut rig = Rig::race();
        for i in 0..4 {
            let s = json!({
                "DriverList": driver_list(&[car("1", 0.0)]),
                "CarData": { "Entries": [ { "Utc": format!("z{i}"),
                    "Cars": { "1": { "Channels": [10500, 0, 0, 5] } } } ] },
                "SessionStatus": { "Status": "Started" },
                "SessionInfo": { "Type": "Race" },
                "TrackStatus": { "Status": "1" }
            });
            rig.now += STEP_MS;
            rig.det.update(&s, rig.now);
        }
        assert_eq!(rig.det.alerts().len(), 1);
    }

    #[test]
    fn names_fall_back_to_tla_and_number_and_colors_are_checked() {
        let mut rig = Rig::race();
        let alerts = rig.ticks(4, &[car("63", 0.0)]);
        assert_eq!(alerts[0].name, "RUS");
        assert_eq!(alerts[0].color, "#808080");

        assert_eq!(color_of("#abcdef"), "#ABCDEF");
        assert_eq!(color_of(" 3671c6 "), "#3671C6");
        assert_eq!(color_of("12345"), "#808080");
        assert_eq!(color_of("zzzzzz"), "#808080");
        assert_eq!(color_of(""), "#808080");
    }
}
