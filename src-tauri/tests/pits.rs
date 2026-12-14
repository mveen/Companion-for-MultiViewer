//! Pitstopbord op een opgenomen race (Zandvoort 2026, ronde 1): een start vanuit
//! de pitstraat is geen pitstop, een echte stop in ronde 1 wel.

use companion_for_multiviewer_lib::pits::{PitLog, Stage};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::Path;

fn states() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/zandvoort-2026-race.jsonl.gz");
    let file = std::fs::File::open(&path).unwrap();
    BufReader::new(GzDecoder::new(file))
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str::<Value>(&l).ok())
        .filter_map(|v| v.get("state").cloned())
        .collect()
}

fn with_pit(state: &Value, car: &str, in_pit: bool) -> Value {
    let mut s = state.clone();
    s["TimingData"]["Lines"][car]["InPit"] = json!(in_pit);
    s
}

/// Auto `car` staat `ms` in de pitstraat en rijdt er dan uit, alles op meting `state`.
fn drive_through(log: &mut PitLog, state: &Value, car: &str, ms: i64) -> companion_for_multiviewer_lib::pits::PitBoard {
    let mut now = 1_000_000;
    for _ in 0..8 {
        now += 250;
        log.update(state, Some(now), false);
    }
    let inside = with_pit(state, car, true);
    for _ in 0..(ms / 250) {
        now += 250;
        log.update(&inside, Some(now), false);
    }
    now += 250;
    log.update(state, Some(now), false)
}

#[test]
fn a_pit_lane_start_in_a_recorded_race_is_not_a_stop() {
    let states = states();
    // Eerste meting: ronde 1 loopt, nog niemand heeft `NumberOfLaps`.
    let start = &states[0];
    assert!(
        start["TimingData"]["Lines"].as_object().unwrap().values().all(|l| l.get("NumberOfLaps").is_none()),
        "opname begint niet meer in ronde 1"
    );
    let mut log = PitLog::default();
    let board = drive_through(&mut log, start, "14", 41_000);
    assert_eq!(board.stops.len(), 1);
    let s = &board.stops[0];
    assert_eq!((s.number.as_str(), s.lap), ("14", 1));
    assert!(s.pit_lane_start, "start vanuit de pitstraat herkend");
    assert_eq!(s.pit_lane, None, "geen pitstraattijd voor een start vanuit de pits");
    assert_eq!(s.loss, None);
    assert!(board.duels.is_empty());
    assert_eq!(board.loss.stops, 0);
}

#[test]
fn a_real_stop_on_lap_1_is_still_a_stop() {
    let states = states();
    // Hier heeft de leider ronde 1 voltooid, auto 87 (P18) nog niet.
    let later = states
        .iter()
        .find(|s| s["TimingData"]["Lines"]["1"].get("NumberOfLaps").is_some())
        .expect("meting na ronde 1 van de leider");
    assert!(later["TimingData"]["Lines"]["87"].get("NumberOfLaps").is_none());
    let mut log = PitLog::default();
    let board = drive_through(&mut log, later, "87", 24_000);
    let s = &board.stops[0];
    assert_eq!((s.number.as_str(), s.lap, s.stage), ("87", 1, Stage::OutLap));
    assert!(!s.pit_lane_start);
    assert_eq!(s.pit_lane, Some(24.0));
}
