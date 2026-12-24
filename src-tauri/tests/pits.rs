//! Pit stop board on the made-up race (`tools/made-up-recordings.mjs`, lap 1): a start from
//! the pit lane is not a pit stop, a real stop in lap 1 is.

use companion_for_multiviewer_lib::pits::{PitLog, Stage};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::Path;

/// Two cars of the race: the leader, and one so far back that it is still in lap 1 when the leader is not.
const LEADER: &str = "28";
const BACKMARKER: &str = "51";

fn states() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/made-up-race.jsonl.gz");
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

/// Car `car` is in the pit lane for `ms` and then drives out, all at measurement `state`.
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
    // First measurement: lap 1 is under way, nobody has `NumberOfLaps` yet.
    let start = &states[0];
    assert!(
        start["TimingData"]["Lines"].as_object().unwrap().values().all(|l| l.get("NumberOfLaps").is_none()),
        "recording no longer starts in lap 1"
    );
    let mut log = PitLog::default();
    let board = drive_through(&mut log, start, BACKMARKER, 41_000);
    assert_eq!(board.stops.len(), 1);
    let s = &board.stops[0];
    assert_eq!((s.number.as_str(), s.lap), (BACKMARKER, 1));
    assert!(s.pit_lane_start, "start from the pit lane recognised");
    assert_eq!(s.pit_lane, None, "no pit lane time for a start from the pits");
    assert_eq!(s.loss, None);
    assert!(board.duels.is_empty());
    assert_eq!(board.loss.stops, 0);
}

#[test]
fn a_real_stop_on_lap_1_is_still_a_stop() {
    let states = states();
    // Here the leader has completed lap 1, the backmarker has not yet.
    let later = states
        .iter()
        .find(|s| s["TimingData"]["Lines"][LEADER].get("NumberOfLaps").is_some())
        .expect("measurement after lap 1 of the leader");
    assert!(later["TimingData"]["Lines"][BACKMARKER].get("NumberOfLaps").is_none());
    let mut log = PitLog::default();
    let board = drive_through(&mut log, later, BACKMARKER, 24_000);
    let s = &board.stops[0];
    assert_eq!((s.number.as_str(), s.lap, s.stage), (BACKMARKER, 1, Stage::OutLap));
    assert!(!s.pit_lane_start);
    assert_eq!(s.pit_lane, Some(24.0));
}
