//! Where the cars are on track, for the crash detection, the circuit view of the sector window
//! and the running difference in the flying laps window.
//!
//! A separate query to MultiViewer: a MultiViewer that does not know the positions must not
//! hold up the other data. The crash detection has enough with twice a second, the windows want
//! them with every measurement.

use crate::common::utc_seconds;
use crate::multiviewer::{Link, MultiViewer};
use serde::Serialize;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

const QUERY: &str = "{ f1LiveTimingState { Position } }";
/// After an error, only ask again after this time.
const RETRY: Duration = Duration::from_secs(30);
/// How often we ask for the positions if only the crash detection needs them.
const CRASH_EVERY: Duration = Duration::from_millis(500);

/// The measurement waits this long for the positions: normally they arrive well within it, and then
/// they belong to the same moment. A slower answer counts with a later measurement.
const TOGETHER: Duration = Duration::from_millis(100);

static WANTED: AtomicBool = AtomicBool::new(false);
static TIMING: AtomicBool = AtomicBool::new(false);

/// The sector window shows cars on the map (or no longer does).
pub fn set_wanted(wanted: bool) {
    WANTED.store(wanted, Ordering::Relaxed);
}

/// The flying laps window is open (or no longer).
pub fn set_timing(open: bool) {
    TIMING.store(open, Ordering::Relaxed);
}

/// Is the flying laps window open now?
pub fn timing() -> bool {
    TIMING.load(Ordering::Relaxed)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CarPosition {
    pub number: String,
    pub x: i32,
    pub y: i32,
}

/// All cars at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CarPositions {
    /// Track time of the measurement (ms since 1970).
    pub at: i64,
    pub cars: Vec<CarPosition>,
}

/// The measurements in `Position`, oldest first: `{ Position: [{ Timestamp, Entries: { "1": { X, Y } } }] }`.
pub fn samples(position: &Value) -> Vec<CarPositions> {
    let samples = position.get("Position").and_then(Value::as_array);
    let mut all: Vec<CarPositions> = samples.into_iter().flatten().filter_map(sample).collect();
    all.sort_by_key(|s| s.at);
    all
}

fn sample(raw: &Value) -> Option<CarPositions> {
    let at = (utc_seconds(raw.get("Timestamp")?.as_str()?)? * 1000.0).round() as i64;
    let mut cars: Vec<CarPosition> = raw
        .get("Entries")?
        .as_object()?
        .iter()
        .filter_map(|(number, e)| {
            let axis = |name: &str| e.get(name)?.as_f64().filter(|n| n.abs() < 1.0e6).map(|n| n.round() as i32);
            let (x, y) = (axis("X")?, axis("Y")?);
            // Without a signal a car is at 0,0.
            (x != 0 || y != 0).then(|| CarPosition { number: number.clone(), x, y })
        })
        .collect();
    cars.sort_by(|a, b| a.number.cmp(&b.number));
    Some(CarPositions { at, cars })
}

/// Is the sector window showing cars on the map now?
pub fn wanted() -> bool {
    WANTED.load(Ordering::Relaxed)
}

/// Requests the positions, one question at a time and in the background: a slow answer must not
/// hold up the crash alerts and the rest of the measurement.
#[derive(Default)]
pub struct Positions {
    asked: Option<Instant>,
    failed: Option<Instant>,
    pending: Option<JoinHandle<Result<Vec<CarPositions>, ()>>>,
    latest: Option<CarPositions>,
}

impl Positions {
    /// The positions of one answer that arrived since the last call, oldest first; an answer can repeat
    /// earlier ones. `always`: ask with every measurement, not only as often as the crash detection needs.
    pub async fn fetch(&mut self, mv: &MultiViewer, always: bool) -> Vec<CarPositions> {
        let mut wait = Duration::ZERO;
        if self.pending.is_none() {
            if self.failed.is_some_and(|at| at.elapsed() < RETRY)
                || (!always && self.asked.is_some_and(|at| at.elapsed() < CRASH_EVERY))
            {
                return Vec::new();
            }
            self.asked = Some(Instant::now());
            self.pending = Some(tokio::spawn(ask(mv.link())));
            wait = TOGETHER;
        }
        let Some(pending) = self.pending.as_mut() else { return Vec::new() };
        let Ok(answer) = tokio::time::timeout(wait, pending).await else { return Vec::new() };
        self.pending = None;
        let positions = answer.unwrap_or(Err(()));
        self.failed = positions.is_err().then(Instant::now);
        let positions = positions.unwrap_or_default();
        self.latest = positions.last().cloned();
        positions
    }

    /// The last known positions, for the map: they stay while a slow answer is on its way.
    pub fn latest(&self) -> Option<&CarPositions> {
        self.latest.as_ref()
    }

    /// Forgets the positions, also those still on their way: they belong to another moment.
    pub fn reset(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.abort();
        }
        self.latest = None;
        self.asked = None;
    }
}

async fn ask(link: Link) -> Result<Vec<CarPositions>, ()> {
    match link.ask(QUERY).await {
        Ok(body) if body.get("errors").is_none() => {
            Ok(body.pointer("/data/f1LiveTimingState/Position").map(samples).unwrap_or_default())
        }
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn samples_come_in_order_and_cars_without_a_signal_are_left_out() {
        let position = json!({ "Position": [
            { "Timestamp": "2025-08-31T14:10:00.500Z", "Entries": { "16": { "Status": "OnTrack", "X": 1500, "Y": 2700, "Z": 5 } } },
            { "Timestamp": "2025-08-31T14:10:00.1840000Z", "Entries": { "16": { "X": 1, "Y": 1 } } },
        ] });
        let all = samples(&position);
        assert_eq!(all.iter().map(|p| p.at % 1_000).collect::<Vec<_>>(), [184, 500]);
        let p = &all[1];
        assert_eq!(p.cars, [CarPosition { number: "16".into(), x: 1500, y: 2700 }]);

        let odd = json!({ "Position": [{ "Timestamp": "2025-08-31T14:10:00Z",
            "Entries": { "1": { "X": 0, "Y": 0 }, "4": { "X": "a", "Y": 2 }, "81": { "X": -12.6, "Y": 0 }, "5": null } }] });
        assert_eq!(samples(&odd)[0].cars, [CarPosition { number: "81".into(), x: -13, y: 0 }]);
    }

    #[test]
    fn rubbish_gives_nothing() {
        for value in [
            json!(null),
            json!({}),
            json!({ "Position": [] }),
            json!({ "Position": [{ "Entries": {} }] }),
            json!({ "Position": "x" }),
        ] {
            assert_eq!(samples(&value), [], "{value}");
        }
    }
}
