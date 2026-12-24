//! Only for the tests: made-up cars, and measurements that follow each other.

use super::{PitBoard, PitLog, SAMPLE_DELAY};
use serde_json::{Value, json};

/// One car in a race: (number, position, laps, gap to leader, in pit, stints).
pub(super) struct Car<'a> {
    pub(super) num: &'a str,
    pub(super) pos: u32,
    pub(super) laps: u32,
    pub(super) gap: &'a str,
    pub(super) in_pit: bool,
    pub(super) stints: Value,
}

pub(super) fn car<'a>(num: &'a str, pos: u32, laps: u32, gap: &'a str) -> Car<'a> {
    Car {
        num,
        pos,
        laps,
        gap,
        in_pit: false,
        stints: json!([{ "Compound": "MEDIUM", "New": "true", "TotalLaps": laps }]),
    }
}

pub(super) fn state(cars: &[Car]) -> Value {
    let mut lines = serde_json::Map::new();
    let mut apps = serde_json::Map::new();
    let mut list = serde_json::Map::new();
    for c in cars {
        lines.insert(
            c.num.into(),
            json!({ "Position": c.pos.to_string(), "NumberOfLaps": c.laps, "GapToLeader": c.gap, "InPit": c.in_pit }),
        );
        apps.insert(c.num.into(), json!({ "Stints": c.stints }));
        list.insert(
            c.num.into(),
            json!({ "Tla": format!("T{}", c.num), "LastName": format!("Driver{}", c.num), "TeamColour": "FF8000" }),
        );
    }
    json!({
        "SessionInfo": { "Type": "Race", "Name": "Race", "StartDate": "2026-03-08T04:00:00" },
        "DriverList": list,
        "TimingData": { "Lines": lines },
        "TimingAppData": { "Lines": apps },
    })
}

/// Runs a few measurements, so that the gap after the finish line is recorded.
pub(super) fn tick(log: &mut PitLog, cars: &[Car], now: &mut i64) -> PitBoard {
    let mut board = PitBoard::default();
    for _ in 0..=SAMPLE_DELAY {
        *now += 250;
        board = log.update(&state(cars), Some(*now), false);
    }
    board
}
