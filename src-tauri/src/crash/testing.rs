//! Only for the tests: made-up cars, and a rig that plays measurements.

use super::{CrashAlert, CrashDetector};
use serde_json::{Value, json};

pub(super) const STEP_MS: u64 = 250;

#[derive(Clone)]
pub(super) struct Car {
    pub(super) num: &'static str,
    pub(super) rpm: f64,
    pub(super) speed: f64,
    pub(super) in_pit: bool,
    pub(super) pit_out: bool,
    pub(super) retired: bool,
    pub(super) stopped: bool,
    /// Sends nothing any more: throttle and brake on 104.
    pub(super) lost: bool,
}

pub(super) fn car(num: &'static str, speed: f64) -> Car {
    Car { num, rpm: 10_500.0, speed, in_pit: false, pit_out: false, retired: false, stopped: false, lost: false }
}

pub(super) fn driver_list(cars: &[Car]) -> Value {
    let mut list = serde_json::Map::new();
    for c in cars {
        let entry = match c.num {
            "1" => json!({ "RacingNumber": "1", "Tla": "VER", "FirstName": "Max",
                           "LastName": "Verstappen", "TeamColour": "3671C6" }),
            "44" => json!({ "RacingNumber": "44", "Tla": "HAM", "FirstName": "Lewis",
                            "LastName": "Hamilton", "TeamColour": "27F4D2" }),
            "63" => json!({ "RacingNumber": "63", "Tla": "RUS", "FirstName": "",
                            "LastName": "", "TeamColour": "kapot" }),
            n => json!({ "RacingNumber": n, "Tla": format!("D{n}"), "FirstName": "Driver",
                         "LastName": format!("number {n}"), "TeamColour": "808080" }),
        };
        list.insert(c.num.to_string(), entry);
    }
    Value::Object(list)
}

pub(super) fn state(status: &str, kind: &str, track: &str, utc: &str, cars: &[Car]) -> Value {
    state_with_messages(status, kind, track, utc, cars, &[])
}

pub(super) fn state_with_messages(
    status: &str,
    kind: &str,
    track: &str,
    utc: &str,
    cars: &[Car],
    messages: &[Value],
) -> Value {
    let mut channels = serde_json::Map::new();
    let mut lines = serde_json::Map::new();
    for c in cars {
        let pedal = if c.lost { 104 } else { 0 };
        channels.insert(
            c.num.to_string(),
            json!({ "Channels": { "0": c.rpm, "2": c.speed, "3": 5, "4": pedal, "5": pedal } }),
        );
        lines.insert(
            c.num.to_string(),
            json!({ "InPit": c.in_pit, "PitOut": c.pit_out,
                    "Retired": c.retired, "Stopped": c.stopped }),
        );
    }
    json!({
        "DriverList": driver_list(cars),
        "CarData": { "Entries": [ { "Utc": utc, "Cars": channels } ] },
        "TimingData": { "Lines": lines },
        "RaceControlMessages": { "Messages": messages },
        "SessionStatus": { "Status": status },
        "SessionInfo": { "Type": kind },
        "TrackStatus": { "Status": track, "Message": "x" }
    })
}

/// Plays measurements, 250 ms apart, with unique timestamps.
pub(super) struct Rig {
    pub(super) det: CrashDetector,
    pub(super) now: u64,
    pub(super) n: u32,
    pub(super) status: &'static str,
    pub(super) kind: &'static str,
    pub(super) track: &'static str,
    pub(super) messages: Vec<Value>,
}

/// Timestamp of measurement `n` (250 ms per measurement, from 15:00:00).
pub(super) fn iso(n: u32) -> String {
    let total_ms = u64::from(n) * 250;
    let (s, ms) = (total_ms / 1000, total_ms % 1000);
    format!("2026-08-23T{:02}:{:02}:{:02}.{:03}Z", 15 + s / 3600, (s / 60) % 60, s % 60, ms)
}

impl Rig {
    pub(super) fn new(status: &'static str, kind: &'static str, track: &'static str) -> Self {
        Rig { det: CrashDetector::default(), now: 0, n: 0, status, kind, track, messages: Vec::new() }
    }
    /// A running race whose start grace period is already over.
    pub(super) fn race() -> Self {
        let mut rig = Rig::new("Started", "Race", "1");
        for _ in 0..45 {
            rig.tick(&[car("1", 250.0), car("44", 250.0), car("63", 250.0)]);
        }
        rig
    }
    pub(super) fn tick(&mut self, cars: &[Car]) -> Vec<CrashAlert> {
        self.now += STEP_MS;
        self.n += 1;
        let s = state_with_messages(self.status, self.kind, self.track, &iso(self.n), cars, &self.messages);
        self.det.update(&s, self.now)
    }
    pub(super) fn ticks(&mut self, count: u32, cars: &[Car]) -> Vec<CrashAlert> {
        let mut last = Vec::new();
        for _ in 0..count {
            last = self.tick(cars);
        }
        last
    }
}

pub(super) fn stopped_one() -> Vec<Car> {
    vec![car("1", 0.0), car("44", 250.0)]
}

pub(super) fn field_with_stopped(stopped: &[&'static str]) -> Vec<Car> {
    ["1", "2", "3", "4", "5", "6", "7", "8"]
        .iter()
        .map(|n| car(n, if stopped.contains(n) { 0.0 } else { 250.0 }))
        .collect()
}

/// A measurement that is `secs` seconds further on in measurement time (jump when seeking).
pub(super) fn jump_forward(rig: &mut Rig, secs: u32) {
    rig.n += secs * 4;
}
