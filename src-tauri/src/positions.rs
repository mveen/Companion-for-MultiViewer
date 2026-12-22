//! Waar de auto's op de baan zijn, voor de circuitweergave van het sectorvenster.
//!
//! Een losse vraag aan MultiViewer, alleen zolang het venster erom vraagt: de rest van
//! Companion heeft de posities niet nodig, en een MultiViewer die ze niet kent mag de
//! andere gegevens niet tegenhouden.

use crate::crash::utc_seconds;
use crate::multiviewer::MultiViewer;
use serde::Serialize;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const QUERY: &str = "{ f1LiveTimingState { Position } }";
/// Na een fout pas na deze tijd opnieuw vragen.
const RETRY: Duration = Duration::from_secs(30);

static WANTED: AtomicBool = AtomicBool::new(false);

/// Het sectorvenster toont auto's op de kaart (of niet meer).
pub fn set_wanted(wanted: bool) {
    WANTED.store(wanted, Ordering::Relaxed);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarPosition {
    pub number: String,
    pub x: i32,
    pub y: i32,
}

/// Alle auto's op één moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarPositions {
    /// Baantijd van de meting (ms sinds 1970).
    pub at: i64,
    pub cars: Vec<CarPosition>,
}

/// De nieuwste meting in `Position`: `{ Position: [{ Timestamp, Entries: { "1": { X, Y } } }] }`.
pub fn newest(position: &Value) -> Option<CarPositions> {
    let samples = position.get("Position")?.as_array()?;
    let (at, entries) = samples
        .iter()
        .filter_map(|s| {
            let at = utc_seconds(s.get("Timestamp")?.as_str()?)?;
            Some(((at * 1000.0).round() as i64, s.get("Entries")?.as_object()?))
        })
        .max_by_key(|(at, _)| *at)?;
    let mut cars: Vec<CarPosition> = entries
        .iter()
        .filter_map(|(number, e)| {
            let axis = |name: &str| e.get(name)?.as_f64().filter(|n| n.abs() < 1.0e6).map(|n| n.round() as i32);
            let (x, y) = (axis("X")?, axis("Y")?);
            // Zonder signaal staat een auto op 0,0.
            (x != 0 || y != 0).then(|| CarPosition { number: number.clone(), x, y })
        })
        .collect();
    cars.sort_by(|a, b| a.number.cmp(&b.number));
    Some(CarPositions { at, cars })
}

/// Vraagt de posities op zolang iemand ze wil zien.
#[derive(Default)]
pub struct Positions {
    failed: Option<Instant>,
}

impl Positions {
    pub async fn fetch(&mut self, mv: &MultiViewer) -> Option<CarPositions> {
        if !WANTED.load(Ordering::Relaxed) || self.failed.is_some_and(|at| at.elapsed() < RETRY) {
            return None;
        }
        match mv.ask(QUERY).await {
            Ok(body) if body.get("errors").is_none() => {
                self.failed = None;
                newest(body.pointer("/data/f1LiveTimingState/Position")?)
            }
            _ => {
                self.failed = Some(Instant::now());
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_newest_sample_counts_and_cars_without_a_signal_are_left_out() {
        let position = json!({ "Position": [
            { "Timestamp": "2025-08-31T14:12:25.584Z", "Entries": { "16": { "Status": "OnTrack", "X": 1537, "Y": 2714, "Z": 5 } } },
            { "Timestamp": "2025-08-31T14:12:25.1840000Z", "Entries": { "16": { "X": 1, "Y": 1 } } },
        ] });
        let p = newest(&position).unwrap();
        assert_eq!(p.at % 100_000, 45_584);
        assert_eq!(p.cars, [CarPosition { number: "16".into(), x: 1537, y: 2714 }]);

        let odd = json!({ "Position": [{ "Timestamp": "2025-08-31T14:12:25Z",
            "Entries": { "1": { "X": 0, "Y": 0 }, "4": { "X": "a", "Y": 2 }, "81": { "X": -12.6, "Y": 0 }, "5": null } }] });
        assert_eq!(newest(&odd).unwrap().cars, [CarPosition { number: "81".into(), x: -13, y: 0 }]);
    }

    #[test]
    fn rubbish_gives_nothing() {
        for value in [json!(null), json!({}), json!({ "Position": [] }), json!({ "Position": [{ "Entries": {} }] }), json!({ "Position": "x" })] {
            assert_eq!(newest(&value), None, "{value}");
        }
    }
}
