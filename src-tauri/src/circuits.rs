//! The shape of the circuit and its marshal sectors, from MultiViewer's circuit data.

use crate::common::http_client;
use crate::model::{marshal_sector_count, CircuitRef};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Circuit data from MultiViewer itself (same source as FastF1 uses). One request per circuit.
const DEFAULT_CIRCUIT_URL: &str = "https://api.multiviewer.app/api/v1/circuits";
const CIRCUIT_TIMEOUT: Duration = Duration::from_secs(10);
/// After a failed attempt, only try again after this time.
const CIRCUIT_RETRY: Duration = Duration::from_secs(30);

/// Address of the circuit data: `COMPANION_CIRCUIT_URL` or the default address.
pub fn base_url() -> String {
    std::env::var("COMPANION_CIRCUIT_URL").unwrap_or_else(|_| DEFAULT_CIRCUIT_URL.to_string())
}

/// Circuits where race control numbers the marshal sectors differently from MultiViewer's
/// circuit data: key, from which year, and race control's number of sectors.
/// Found on 22 Dec 2026 by comparing all flags of 2023-2026 (OpenF1) with where the cars
/// were standing still at the time. Where the boundaries really are is not known.
const RENUMBERED: [(u32, u32, u32); 2] = [
    (46, 2026, 29), // Suzuka: flag in 21, car in MultiViewer's sector 14
    (70, 2025, 30), // Yas Marina: flag in 21, car in MultiViewer's sector 13
];

/// A point on the circuit, in the unit of the car positions (0.1 m).
pub type Point = [i32; 2];

/// The circuit as the sector window draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackShape {
    /// F1 key of the circuit.
    pub key: u32,
    /// One lap, in driving direction; the last point connects to the first.
    pub points: Vec<Point>,
    /// Where each marshal sector begins: the first is sector 1, and so on. Empty if race
    /// control's numbers do not belong to this circuit data.
    pub sectors: Vec<Point>,
    /// The circuit is this many degrees anticlockwise on the official map. Unrotated, north is
    /// up (compared with real map coordinates for ten circuits on 22 Dec 2026).
    pub rotation: i32,
}

/// With fewer points it is not a recognisable circuit.
const MIN_POINTS: usize = 50;
const MAX_POINTS: usize = 5_000;

fn coordinate(v: &Value) -> Option<i32> {
    v.as_f64().filter(|n| n.abs() < 1.0e6).map(|n| n.round() as i32)
}

/// The circuit shape from the circuit data. `None` if anything is missing: then the window
/// shows blocks.
pub fn track_shape(key: u32, circuit: &Value) -> Option<TrackShape> {
    let axis = |name: &str| circuit.get(name)?.as_array()?.iter().map(coordinate).collect::<Option<Vec<i32>>>();
    let (xs, ys) = (axis("x")?, axis("y")?);
    if xs.len() != ys.len() || !(MIN_POINTS..=MAX_POINTS).contains(&xs.len()) {
        return None;
    }
    let points: Vec<Point> = xs.into_iter().zip(ys).map(|(x, y)| [x, y]).collect();
    let count = marshal_sector_count(circuit)?;
    let markers = circuit.get("marshalSectors")?.as_array()?;
    let sectors = (1..=count)
        .map(|n| {
            let marker = markers.iter().find(|m| m.get("number").and_then(Value::as_u64) == Some(n.into()))?;
            let at = |axis: &str| marker.pointer(&format!("/trackPosition/{axis}")).and_then(coordinate);
            Some([at("x")?, at("y")?])
        })
        .collect::<Option<Vec<Point>>>()?;
    let rotation = circuit.get("rotation").and_then(coordinate).unwrap_or(0);
    Some(TrackShape { key, points, sectors, rotation })
}

/// What we know about a circuit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Circuit {
    /// Number of marshal sectors.
    pub sectors: u32,
    pub shape: Option<TrackShape>,
}

impl Circuit {
    /// If the highest sector number race control mentioned does not fit the circuit data,
    /// the places are no longer right. One extra sector is more common (Miami,
    /// Silverstone); the other numbers are right there.
    pub fn matching(mut self, highest: u32) -> Self {
        if highest > self.sectors + 1 {
            self.forget_places();
        }
        self
    }

    fn forget_places(&mut self) {
        if let Some(shape) = &mut self.shape {
            shape.sectors.clear();
        }
    }
}

/// A circuit from MultiViewer's circuit data.
fn read_circuit(circuit: CircuitRef, body: &Value) -> Option<Circuit> {
    let sectors = marshal_sector_count(body)?;
    let mut known = Circuit { sectors, shape: track_shape(circuit.key, body) };
    if let Some((_, _, count)) =
        RENUMBERED.iter().find(|(key, from, _)| *key == circuit.key && circuit.year >= *from)
    {
        known.sectors = *count;
        known.forget_places();
    }
    Some(known)
}

/// The circuits, fetched once and remembered after that.
#[derive(Default)]
struct Cache {
    known: HashMap<CircuitRef, Circuit>,
    in_flight: Option<CircuitRef>,
    last_attempt: Option<(CircuitRef, Instant)>,
}

async fn fetch_circuit(
    http: &reqwest::Client,
    base: &str,
    circuit: CircuitRef,
) -> Result<Circuit, String> {
    let url = format!("{}/{}/{}", base.trim_end_matches('/'), circuit.key, circuit.year);
    let response = http.get(&url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
    read_circuit(circuit, &body).ok_or_else(|| "no marshal sectors in the answer".to_string())
}

pub struct Circuits {
    http: reqwest::Client,
    base: String,
    cache: Arc<Mutex<Cache>>,
}

impl Circuits {
    pub fn new(base: String) -> Self {
        Circuits { http: http_client(CIRCUIT_TIMEOUT), base, cache: Arc::default() }
    }

    /// The circuit, if it is already known. If not, we fetch it in the background. Does not
    /// block the 250 ms measurement; after an error a new attempt follows after 30 s.
    pub fn get(&self, wanted: CircuitRef) -> Option<Circuit> {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(circuit) = c.known.get(&wanted) {
            return Some(circuit.clone());
        }
        let just_tried = c.last_attempt.is_some_and(|(last, at)| last == wanted && at.elapsed() < CIRCUIT_RETRY);
        if c.in_flight.is_some() || just_tried {
            return None;
        }
        c.in_flight = Some(wanted);
        c.last_attempt = Some((wanted, Instant::now()));
        drop(c);
        let (cache, http, base) = (self.cache.clone(), self.http.clone(), self.base.clone());
        tokio::spawn(async move {
            let result = fetch_circuit(&http, &base, wanted).await;
            let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
            c.in_flight = None;
            match result {
                Ok(circuit) => {
                    c.known.insert(wanted, circuit);
                }
                Err(reason) => eprintln!(
                    "[companion] cannot get circuit {} ({}): {reason}",
                    wanted.key, wanted.year
                ),
            }
        });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A round circuit with four sectors, in the format of MultiViewer's circuit data.
    fn body() -> Value {
        let angle = |i: usize| i as f64 * std::f64::consts::TAU / 60.0;
        let x: Vec<f64> = (0..60).map(|i| 1000.4 * angle(i).cos()).collect();
        let y: Vec<f64> = (0..60).map(|i| 1000.4 * angle(i).sin()).collect();
        // Deliberately not in order.
        let sectors: Vec<Value> = [3, 1, 4, 2]
            .iter()
            .map(|n| json!({ "number": n, "trackPosition": { "x": *n as f64 * 10.6, "y": -1.2 } }))
            .collect();
        json!({ "x": x, "y": y, "rotation": 92.0, "marshalSectors": sectors })
    }

    #[test]
    fn a_renumbered_circuit_keeps_its_shape_but_not_the_places_of_the_sectors() {
        let read = |key, year| read_circuit(CircuitRef { key, year }, &body()).unwrap();
        let suzuka = read(46, 2026);
        assert_eq!(suzuka.sectors, 29);
        let shape = suzuka.shape.unwrap();
        assert_eq!((shape.points.len(), shape.sectors.len()), (60, 0));
        // Before that the numbers were still right.
        for (key, year) in [(46, 2024), (70, 2024), (55, 2026)] {
            let circuit = read(key, year);
            assert_eq!((circuit.sectors, circuit.shape.unwrap().sectors.len()), (4, 4));
        }
    }

    #[test]
    fn a_sector_far_beyond_the_circuit_data_means_the_numbers_do_not_match() {
        let circuit = read_circuit(CircuitRef { key: 55, year: 2026 }, &body()).unwrap();
        let places = |highest| circuit.clone().matching(highest).shape.unwrap().sectors.len();
        assert_eq!([0, 4, 5, 6].map(places), [4, 4, 4, 0]);
    }

    #[test]
    fn the_shape_has_whole_numbers_and_sectors_in_order() {
        let shape = track_shape(55, &body()).unwrap();
        assert_eq!((shape.key, shape.points.len(), shape.rotation), (55, 60, 92));
        assert_eq!(shape.points[0], [1000, 0]);
        assert_eq!(shape.sectors, [[11, -1], [21, -1], [32, -1], [42, -1]]);
    }

    #[test]
    fn an_incomplete_answer_gives_no_shape() {
        let change = |path: &str, value: Value| {
            let mut b = body();
            *b.pointer_mut(path).unwrap() = value;
            track_shape(55, &b)
        };
        assert_eq!(track_shape(55, &json!({})), None);
        assert_eq!(change("/x", json!([1, 2, 3])), None);
        assert_eq!(change("/x/5", Value::Null), None);
        assert_eq!(change("/marshalSectors/0/trackPosition", Value::Null), None);
        // Sector 2 is missing.
        assert_eq!(change("/marshalSectors/3/number", json!(9)), None);
        // Without a rotation the circuit remains usable.
        assert_eq!(change("/rotation", Value::Null).unwrap().rotation, 0);
    }
}
