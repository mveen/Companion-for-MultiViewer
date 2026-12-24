//! Lap memory: every lap of this session for each driver, with lap time, sectors, tyre,
//! position and what happened during the lap (pits, Safety Car, yellow). Shared by the tyre
//! wear window and the weekend memory. Without Tauri and the network, so it can be checked
//! with `cargo test`.
//!
//! MultiViewer only gives the current state (the last lap time), so the memory builds up
//! while you watch. Measured on the Mac (18 Dec 2026): after every jump in time MultiViewer
//! gives exactly the state of that moment, and going back to the same point gives the same
//! state. That is why we throw nothing away on scrubbing back: `laps` gives only the laps
//! that had already been driven at the moment shown, and "back to where you were" has
//! everything again at once. After a jump forward the laps in between are missing; those can
//! come from the archive (`merge_archive`, OpenF1).

use crate::model::TrackState;
use crate::quali::lap_seconds;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// We still take over lap time and sectors for this many measurements after the finish line
/// (about 2 s): they can arrive one measurement later than the number of laps.
const REFRESH: u8 = 8;

/// Where a lap comes from. The higher, the more reliable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Only the end seen (start of watching or after a jump): we do not know what happened
    /// during the lap.
    Partial,
    /// From the archive (OpenF1): time, pits and Safety Car known, position and gap not.
    Archive,
    /// The whole lap seen.
    Seen,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LapRecord {
    pub lap: u32,
    /// Lap time in seconds.
    pub time: Option<f64>,
    pub sectors: [Option<f64>; 3],
    /// SOFT, MEDIUM, HARD, INTERMEDIATE, WET (as F1 writes it).
    pub compound: String,
    /// New set at the start of the stint.
    pub new: Option<bool>,
    /// Place of the stint in `TimingAppData.Stints` (0 = starting tyres).
    pub stint: Option<usize>,
    /// Age of the tyres at the end of the lap, including laps from earlier sessions.
    pub tyre_age: Option<u32>,
    pub position: Option<u32>,
    /// Seconds to the car ahead at the end of the lap.
    pub interval: Option<f64>,
    /// The lap ended in the pit lane.
    pub pit_in: bool,
    /// The lap started in the pit lane.
    pub pit_out: bool,
    /// Safety Car, VSC or red flag during the lap.
    pub neutralised: bool,
    /// Yellow flag somewhere on the circuit during the lap.
    pub yellow: bool,
    pub source: Source,
}

impl LapRecord {
    /// Usable for comparing pace: time known, no pits, no Safety Car, not the first lap and
    /// the whole lap seen (or from the archive).
    pub fn clean(&self) -> bool {
        self.time.is_some()
            && self.lap > 1
            && !self.pit_in
            && !self.pit_out
            && !self.neutralised
            && self.source != Source::Partial
    }
}

#[derive(Default, Clone, Copy)]
struct Flags {
    pit_in: bool,
    pit_out: bool,
    neutralised: bool,
    yellow: bool,
}

#[derive(Default)]
struct CarMemory {
    laps: BTreeMap<u32, LapRecord>,
    /// Number of laps at the previous measurement.
    last: Option<u32>,
    /// The lap in progress has been followed from the finish line.
    watched: bool,
    flags: Flags,
    /// Measurements in which the last lap is still being updated.
    refresh: u8,
}

/// A stint as in `TimingAppData`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stint {
    pub compound: String,
    pub new: Option<bool>,
    /// Age at the start of the stint.
    pub start_laps: Option<u32>,
    /// Age now.
    pub total_laps: Option<u32>,
}

/// All stints of a driver, in order. A list or an object with digits as keys.
pub fn stints(state: &Value, car: &str) -> Vec<Stint> {
    let raw = state.pointer(&format!("/TimingAppData/Lines/{car}/Stints"));
    let items: Vec<&Value> = match raw {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(map)) => {
            let mut v: Vec<(u32, &Value)> =
                map.iter().filter_map(|(k, v)| k.parse::<u32>().ok().map(|i| (i, v))).collect();
            v.sort_by_key(|(i, _)| *i);
            v.into_iter().map(|(_, v)| v).collect()
        }
        _ => Vec::new(),
    };
    items
        .into_iter()
        .map(|s| Stint {
            compound: text(s.get("Compound")).trim().to_uppercase(),
            new: match s.get("New") {
                Some(Value::Bool(b)) => Some(*b),
                Some(Value::String(t)) if t == "true" => Some(true),
                Some(Value::String(t)) if t == "false" => Some(false),
                _ => None,
            },
            start_laps: number(s.get("StartLaps")),
            total_laps: number(s.get("TotalLaps")),
        })
        .collect()
}

/// The lap memory of one session.
#[derive(Default)]
pub struct LapMemory {
    session: Option<String>,
    cars: BTreeMap<String, CarMemory>,
}

impl LapMemory {
    /// The session the memory belongs to (`SessionInfo.Path`, otherwise the key).
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// Processes one measurement. `track`: the current track status.
    pub fn update(&mut self, state: &Value, track: TrackState) {
        let Some(session) = session_id(state) else { return };
        if self.session.as_deref() != Some(session.as_str()) {
            self.cars.clear();
            self.session = Some(session);
        }
        let Some(lines) = state.pointer("/TimingData/Lines").and_then(Value::as_object) else { return };
        let neutral = matches!(
            track,
            TrackState::SafetyCar | TrackState::Red | TrackState::VirtualSafetyCar | TrackState::VirtualSafetyCarEnding
        );
        let yellow = track == TrackState::Yellow;
        for (num, line) in lines {
            let laps = number(line.get("NumberOfLaps")).unwrap_or(0);
            let in_pit = flag(line.get("InPit"));
            let pit_out = flag(line.get("PitOut"));
            let now = Flags { pit_in: in_pit, pit_out, neutralised: neutral, yellow };
            let car = self.cars.entry(num.clone()).or_default();
            match car.last {
                None => {
                    car.watched = false;
                    car.flags = now;
                }
                Some(prev) if laps == prev => {
                    // Still in the pits from the stop at the start of the lap: that belongs
                    // to the out lap. Entering the pits only later: this is an in lap (or a
                    // drive-through penalty).
                    if !car.flags.pit_out {
                        car.flags.pit_in |= in_pit;
                    }
                    car.flags.pit_out |= pit_out;
                    car.flags.neutralised |= neutral;
                    car.flags.yellow |= yellow;
                    if car.refresh > 0 {
                        car.refresh -= 1;
                        refresh(car, laps, line);
                    }
                }
                Some(prev) if laps == prev + 1 => {
                    let mut f = car.flags;
                    f.pit_in |= in_pit;
                    f.neutralised |= neutral;
                    f.yellow |= yellow;
                    let source = if car.watched { Source::Seen } else { Source::Partial };
                    let record = record(state, num, line, laps, f, source);
                    store(car, record);
                    // Over the line in the pit lane: the next lap starts in the pits.
                    car.flags = Flags { pit_in: false, pit_out: in_pit || pit_out, neutralised: neutral, yellow };
                    car.watched = true;
                    car.refresh = REFRESH;
                }
                Some(prev) => {
                    // Jumped. Forward: the last lap is in the state, but we do not know what
                    // happened during that lap. Back: throw nothing away.
                    if laps > prev && laps > 0 {
                        let record = record(state, num, line, laps, now, Source::Partial);
                        store(car, record);
                        car.refresh = REFRESH;
                    } else {
                        car.refresh = 0;
                    }
                    car.watched = false;
                    car.flags = now;
                }
            }
            car.last = Some(laps);
        }
    }

    /// The laps of a driver that had already been driven at the moment shown.
    pub fn laps(&self, number: &str) -> Vec<&LapRecord> {
        let Some(car) = self.cars.get(number) else { return Vec::new() };
        let upto = car.last.unwrap_or(0);
        car.laps.range(..=upto).map(|(_, r)| r).collect()
    }

    /// Racing numbers with laps.
    pub fn numbers(&self) -> impl Iterator<Item = &String> {
        self.cars.keys()
    }

    /// Laps from the archive of the same session. Only fills in what we did not see ourselves
    /// (or only half saw).
    pub fn merge_archive(&mut self, session: &str, records: Vec<(String, LapRecord)>) {
        if self.session.as_deref() != Some(session) {
            return;
        }
        for (number, mut r) in records {
            r.source = Source::Archive;
            let car = self.cars.entry(number).or_default();
            match car.laps.get_mut(&r.lap) {
                Some(old) if old.source == Source::Seen => {}
                Some(old) => {
                    // The archive does not know position and gap; keep those from
                    // MultiViewer.
                    r.position = r.position.or(old.position);
                    r.interval = r.interval.or(old.interval);
                    *old = r;
                }
                None => {
                    car.laps.insert(r.lap, r);
                }
            }
        }
    }

    /// Laps without a time: the archive can help here.
    pub fn has_gaps(&self) -> bool {
        self.cars.values().any(|car| {
            let upto = car.last.unwrap_or(0);
            (2..=upto).any(|lap| car.laps.get(&lap).is_none_or(|r| r.time.is_none() || r.source == Source::Partial))
        })
    }
}

fn store(car: &mut CarMemory, record: LapRecord) {
    match car.laps.get(&record.lap) {
        // Already known better (for example seen completely before): keep it, only fill in
        // the time.
        Some(old) if old.source > record.source => {
            if old.time.is_none() && record.time.is_some() {
                let mut kept = old.clone();
                kept.time = record.time;
                kept.sectors = record.sectors;
                car.laps.insert(record.lap, kept);
            }
        }
        _ => {
            car.laps.insert(record.lap, record);
        }
    }
}

/// Takes over a lap time or sector that arrived one measurement later.
fn refresh(car: &mut CarMemory, lap: u32, line: &Value) {
    let Some(r) = car.laps.get_mut(&lap) else { return };
    if let Some(t) = lap_seconds(text(line.pointer("/LastLapTime/Value"))) {
        r.time = Some(t);
    }
    let sectors = sectors(line);
    // Only as long as the new lap has no sector of its own yet.
    if sectors.iter().all(Option::is_some) {
        r.sectors = sectors;
    }
}

fn record(state: &Value, num: &str, line: &Value, lap: u32, f: Flags, source: Source) -> LapRecord {
    let all = stints(state, num);
    let last = all.last();
    LapRecord {
        lap,
        time: lap_seconds(text(line.pointer("/LastLapTime/Value"))),
        sectors: sectors(line),
        compound: last.map(|s| s.compound.clone()).unwrap_or_default(),
        new: last.and_then(|s| s.new),
        stint: all.len().checked_sub(1),
        tyre_age: last.and_then(|s| s.total_laps),
        position: number(line.get("Position")),
        interval: interval(line),
        pit_in: f.pit_in,
        pit_out: f.pit_out,
        neutralised: f.neutralised,
        yellow: f.yellow,
        source,
    }
}

fn sectors(line: &Value) -> [Option<f64>; 3] {
    let get = |i: usize| {
        let s = match line.get("Sectors") {
            Some(Value::Array(a)) => a.get(i),
            Some(Value::Object(m)) => m.get(&i.to_string()),
            _ => None,
        };
        text(s.and_then(|s| s.get("Value"))).trim().parse::<f64>().ok().filter(|v| *v > 0.0 && *v < 300.0)
    };
    [get(0), get(1), get(2)]
}

fn interval(line: &Value) -> Option<f64> {
    let raw = text(line.pointer("/IntervalToPositionAhead/Value"));
    let v: f64 = raw.trim().strip_prefix('+')?.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// Identifier of the session, so as not to mix in laps of another session.
pub fn session_id(state: &Value) -> Option<String> {
    let info = state.get("SessionInfo")?;
    let path = text(info.get("Path"));
    if !path.is_empty() {
        return Some(path.to_string());
    }
    match info.get("Key") {
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or("")
}

fn number(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn flag(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// One car (number 16) with `laps` laps, last lap time `last`.
    fn state(laps: u32, last: &str, in_pit: bool, stints: Value) -> Value {
        json!({
            "SessionInfo": { "Path": "2026/x/Race/", "Type": "Race" },
            "TimingData": { "Lines": { "16": {
                "Position": "2", "NumberOfLaps": laps, "InPit": in_pit, "PitOut": false,
                "LastLapTime": { "Value": last },
                "IntervalToPositionAhead": { "Value": "+1.234" },
                "Sectors": [ { "Value": "30.1" }, { "Value": "31.2" }, { "Value": "29.9" } ]
            } } },
            "TimingAppData": { "Lines": { "16": { "Stints": stints } } }
        })
    }

    fn medium(total: u32) -> Value {
        json!([{ "Compound": "MEDIUM", "New": "true", "StartLaps": 0, "TotalLaps": total }])
    }

    /// Drives lap `from+1` to `to`, 4 measurements each lap.
    fn drive(m: &mut LapMemory, from: u32, to: u32) {
        for lap in from..=to {
            for _ in 0..4 {
                m.update(&state(lap, &format!("1:3{}.000", lap % 10), false, medium(lap)), TrackState::AllClear);
            }
        }
    }

    #[test]
    fn whole_laps_are_seen_and_the_first_is_partial() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 9);
        let laps = m.laps("16");
        assert_eq!(laps.iter().map(|r| r.lap).collect::<Vec<_>>(), vec![6, 7, 8, 9]);
        // Lap 6: only the end seen (we started during lap 6).
        assert_eq!(laps[0].source, Source::Partial);
        assert!(!laps[0].clean());
        assert_eq!(laps[1].source, Source::Seen);
        assert!(laps[1].clean());
        assert_eq!(laps[1].time, Some(97.0));
        assert_eq!(laps[1].compound, "MEDIUM");
        assert_eq!(laps[1].stint, Some(0));
        assert_eq!(laps[1].interval, Some(1.234));
        assert_eq!(laps[1].sectors, [Some(30.1), Some(31.2), Some(29.9)]);
    }

    #[test]
    fn rewinding_keeps_the_laps_and_going_back_restores_them() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 20);
        assert_eq!(m.laps("16").len(), 15);
        // Ten laps back: only what had already been driven then.
        drive(&mut m, 10, 10);
        assert_eq!(m.laps("16").last().unwrap().lap, 10);
        // Back to where you were: everything again, still seen completely.
        drive(&mut m, 20, 20);
        let laps = m.laps("16");
        assert_eq!(laps.len(), 15);
        assert!(laps.iter().filter(|r| r.lap > 6).all(|r| r.source == Source::Seen));
    }

    #[test]
    fn a_jump_forward_leaves_a_gap_that_the_archive_fills() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 8);
        drive(&mut m, 30, 32);
        let laps: Vec<u32> = m.laps("16").iter().map(|r| r.lap).collect();
        assert_eq!(laps, vec![6, 7, 8, 30, 31, 32]);
        assert_eq!(m.laps("16")[3].source, Source::Partial);
        assert!(m.has_gaps());
        let archive: Vec<(String, LapRecord)> = (2..=40)
            .map(|lap| {
                let mut r = m.laps("16")[1].clone();
                r.lap = lap;
                r.time = Some(90.0);
                r.position = None;
                ("16".to_string(), r)
            })
            .collect();
        m.merge_archive("2026/x/Race/", archive);
        let laps = m.laps("16");
        assert_eq!(laps.len(), 31, "laps 2 to 32");
        // What we saw ourselves stays, the jump is filled in, the future stays hidden.
        assert_eq!(laps.iter().find(|r| r.lap == 7).unwrap().source, Source::Seen);
        let thirty = laps.iter().find(|r| r.lap == 30).unwrap();
        assert_eq!(thirty.source, Source::Archive);
        assert_eq!(thirty.position, Some(2), "position from MultiViewer stays");
        let mut other = (*thirty).clone();
        other.time = Some(1.0);
        assert!(!m.has_gaps());
        // Another archive (different session) is ignored.
        m.merge_archive("2025/y/Race/", vec![("16".into(), other)]);
        assert_eq!(m.laps("16").iter().find(|r| r.lap == 30).unwrap().time, Some(90.0));
    }

    #[test]
    fn pit_laps_and_safety_car_are_marked() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 7);
        // Lap 8 ends in the pit lane.
        m.update(&state(7, "1:37.000", true, medium(7)), TrackState::AllClear);
        m.update(&state(8, "1:58.000", true, medium(8)), TrackState::AllClear);
        let two = json!([{ "Compound": "MEDIUM", "New": "true", "StartLaps": 0, "TotalLaps": 8 },
                         { "Compound": "HARD", "New": "true", "StartLaps": 0, "TotalLaps": 0 }]);
        m.update(&state(8, "1:58.000", true, two.clone()), TrackState::AllClear);
        m.update(&state(8, "1:58.000", false, two.clone()), TrackState::AllClear);
        m.update(&state(9, "1:59.000", false, two.clone()), TrackState::SafetyCar);
        m.update(&state(10, "1:50.000", false, two.clone()), TrackState::AllClear);
        m.update(&state(11, "1:30.000", false, two), TrackState::AllClear);
        let laps = m.laps("16");
        let get = |lap: u32| laps.iter().find(|r| r.lap == lap).unwrap();
        assert!(get(8).pit_in && !get(8).pit_out);
        assert_eq!(get(8).compound, "MEDIUM");
        assert!(get(9).pit_out && !get(9).pit_in);
        assert_eq!(get(9).stint, Some(1));
        assert_eq!(get(9).compound, "HARD");
        assert!(get(10).neutralised, "Safety Car at the start of lap 10");
        assert!(get(11).clean());
    }

    #[test]
    fn a_new_session_starts_empty() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 9);
        let mut other = state(3, "1:40.000", false, medium(3));
        other["SessionInfo"]["Path"] = json!("2026/y/Race/");
        m.update(&other, TrackState::AllClear);
        assert!(m.laps("16").is_empty());
        assert_eq!(m.session(), Some("2026/y/Race/"));
    }

    #[test]
    fn stints_are_read_as_list_or_numbered_object() {
        let s = json!({ "TimingAppData": { "Lines": { "1": { "Stints": {
            "1": { "Compound": "HARD", "New": "false", "StartLaps": 3, "TotalLaps": "9" },
            "0": { "Compound": "soft", "New": true, "TotalLaps": 12 } } } } } });
        let list = stints(&s, "1");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].compound, "SOFT");
        assert_eq!(list[0].new, Some(true));
        assert_eq!(list[1].new, Some(false));
        assert_eq!(list[1].start_laps, Some(3));
        assert_eq!(list[1].total_laps, Some(9));
        assert!(stints(&s, "2").is_empty());
    }
}
