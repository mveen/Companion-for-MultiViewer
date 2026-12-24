//! The field (all drivers), the lap history and the list of moments. Without Tauri and the
//! network, so it can be checked with `cargo test`.

use crate::common::utc_seconds;
use crate::crash::CrashAlert;
use crate::model::{DriverTag, MessageKind, RaceControlMessage, classify, drivers_in, messages};
use crate::quali::lap_seconds;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// We record the gap this many measurements after the finish line (about 1 second).
const SAMPLE_DELAY: u8 = 4;
/// This many laps of history per driver.
const HISTORY: usize = 8;
/// Margin for a detected stop relative to the track time shown.
const VISIBLE_SLACK_MS: i64 = 5_000;

/// The gap on starting a lap.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LapGap {
    pub lap: u32,
    pub gap: Option<f64>,
    /// Racing number of the car directly ahead.
    pub ahead: String,
    /// Safety Car, VSC, red flag or pit visit during this lap.
    pub disturbed: bool,
    /// Official lap time of this lap in seconds, if there is one.
    pub time: Option<f64>,
    /// Tyre compound this lap was driven on.
    pub compound: String,
}

/// A completed sector: time, tyre and whether there was anything unusual in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SectorRun {
    /// The lap the sector was in (1 = first lap).
    pub lap: u32,
    /// 0, 1 or 2 (S1, S2, S3).
    pub sector: u8,
    pub time: f64,
    pub compound: String,
    /// In or out of the pit lane during this sector (pit exit falls in S1, pit entry in S3).
    pub pit: bool,
    /// Safety Car, VSC or red flag during this sector, or not seen completely.
    pub neutral: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Car {
    pub number: String,
    pub tla: String,
    pub name: String,
    pub team: String,
    pub colour: String,
    pub position: u32,
    /// Seconds to the car ahead; `None` for the leader or when a lap down.
    pub gap: Option<f64>,
    /// Seconds behind the leader; `None` for the leader and for anyone a lap down.
    pub gap_to_leader: Option<f64>,
    pub laps: u32,
    pub in_pit: bool,
    pub out: bool,
    /// Stationary on the track (crash detection), even if F1 does not report the car as
    /// stopped yet.
    pub stopped: bool,
    pub compound: String,
    pub tyre_age: Option<u32>,
    /// Last official lap time in seconds (`LastLapTime`).
    pub last_lap: Option<f64>,
    pub history: Vec<LapGap>,
    /// The most recently completed sectors, oldest first.
    pub sectors: Vec<SectorRun>,
    /// Raw sector values from `TimingData` (only for keeping track).
    #[serde(skip)]
    pub sector_raw: [String; 3],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// Race or sprint: only then do gaps and battles have a meaning.
    pub race: bool,
    pub lap: Option<u32>,
    pub total_laps: Option<u32>,
    /// Sorted by position.
    pub cars: Vec<Car>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MomentTag {
    Stop,
    Flag,
    SafetyCar,
    Check,
    Penalty,
    Served,
    /// Seen by the app itself: a car passes another one on the track.
    Overtake,
    Other,
}

/// Something to scrub back to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    pub id: String,
    /// Track time in milliseconds since 1970.
    pub at: i64,
    pub lap: Option<u32>,
    pub tag: MomentTag,
    pub text: String,
    /// Seen by the app itself (stationary car), not reported by Race Control.
    pub detected: bool,
    pub drivers: Vec<DriverTag>,
    /// For an overtake: the place that the overtaking car gained.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub position: Option<u32>,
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

fn item(value: Option<&Value>, i: usize) -> Option<&Value> {
    match value? {
        Value::Array(items) => items.get(i),
        Value::Object(map) => map.get(&i.to_string()),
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

/// "+0.345" → 0.345. Laps ("+1 LAP", "1L", "LAP 12") and empty give `None`.
pub fn parse_gap(raw: &str) -> Option<f64> {
    let v: f64 = raw.trim().strip_prefix('+')?.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// The last stint: compound and age in laps. A list or an object with digits.
fn tyres(line: Option<&Value>) -> (String, Option<u32>) {
    let last = match line.and_then(|l| l.get("Stints")) {
        Some(Value::Array(items)) => items.last(),
        Some(Value::Object(map)) => map
            .iter()
            .filter_map(|(k, v)| k.parse::<u32>().ok().map(|i| (i, v)))
            .max_by_key(|(i, _)| *i)
            .map(|(_, v)| v),
        _ => None,
    };
    match last {
        Some(s) => (text(s.get("Compound")).to_uppercase(), number(s.get("TotalLaps"))),
        None => (String::new(), None),
    }
}

/// Reads the drivers by position, without history.
pub fn parse_field(state: &Value) -> Field {
    let lines = state.pointer("/TimingData/Lines").and_then(Value::as_object);
    let drivers = state.get("DriverList");
    let apps = state.pointer("/TimingAppData/Lines");
    let mut cars: Vec<Car> = lines
        .into_iter()
        .flatten()
        .filter_map(|(num, line)| {
            let position = number(line.get("Position"))?;
            let d = drivers.and_then(|l| l.get(num));
            let get = |key: &str| text(d.and_then(|d| d.get(key))).to_string();
            let colour = get("TeamColour");
            let name = format!("{} {}", get("FirstName"), get("LastName")).trim().to_string();
            let (compound, tyre_age) = tyres(apps.and_then(|a| a.get(num)));
            Some(Car {
                number: num.clone(),
                tla: get("Tla"),
                name,
                team: get("TeamName"),
                colour: if colour.len() == 6 && colour.chars().all(|c| c.is_ascii_hexdigit()) {
                    format!("#{colour}")
                } else {
                    String::new()
                },
                position,
                gap: parse_gap(text(line.pointer("/IntervalToPositionAhead/Value"))),
                gap_to_leader: parse_gap(text(line.get("GapToLeader"))),
                laps: number(line.get("NumberOfLaps")).unwrap_or(0),
                in_pit: flag(line.get("InPit")) || flag(line.get("PitOut")),
                out: flag(line.get("Retired")) || flag(line.get("Stopped")),
                stopped: false,
                compound,
                tyre_age,
                last_lap: lap_seconds(text(line.pointer("/LastLapTime/Value"))),
                history: Vec::new(),
                sectors: Vec::new(),
                sector_raw: std::array::from_fn(|i| {
                    text(item(line.get("Sectors"), i).and_then(|s| s.get("Value"))).trim().to_string()
                }),
            })
        })
        .collect();
    cars.sort_by(|a, b| a.position.cmp(&b.position).then_with(|| a.number.cmp(&b.number)));
    Field {
        race: text(state.pointer("/SessionInfo/Type")).eq_ignore_ascii_case("race"),
        lap: number(state.pointer("/LapCount/CurrentLap")),
        total_laps: number(state.pointer("/LapCount/TotalLaps")),
        cars,
    }
}

/// We remember this many sectors per driver (four laps).
const SECTOR_HISTORY: usize = 12;

#[derive(Default)]
struct Progress {
    laps: u32,
    disturbed: bool,
    pending: Option<(u32, bool, u8)>,
    history: Vec<LapGap>,
    /// Raw sector values last seen.
    raw: [String; 3],
    /// Since the previous sector: been in the pits / neutralised or not seen.
    sector_pit: bool,
    sector_neutral: bool,
    sectors: Vec<SectorRun>,
}

impl Progress {
    /// Recognising a new sector time: a different, non-empty value from last time.
    fn track_sectors(&mut self, car: &Car, neutralised: bool, first: bool) {
        self.sector_pit |= car.in_pit;
        self.sector_neutral |= neutralised || first;
        // More than one new sector at once: scrubbed or missed measurements, so not to be
        // trusted.
        let changed = (0..3).filter(|&i| car.sector_raw[i] != self.raw[i] && !car.sector_raw[i].is_empty()).count();
        let jumped = changed > 1;
        for i in 0..3 {
            let raw = &car.sector_raw[i];
            if *raw == self.raw[i] {
                continue;
            }
            self.raw[i] = raw.clone();
            if first || raw.is_empty() {
                continue;
            }
            let Some(time) = lap_seconds(raw).filter(|t| *t < 300.0) else { continue };
            // S3 completes the lap, which has then already been counted; S1 and S2 are in the
            // lap in progress. The lap counter and S3 do not always arrive in the same
            // answer: S3 belongs to the lap of the S2 just before it.
            let lap = match (i, self.sectors.last()) {
                (2, Some(prev)) if prev.sector == 1 && prev.lap >= car.laps => prev.lap,
                (2, _) => car.laps.max(1),
                _ => car.laps + 1,
            };
            self.sectors.retain(|s| !(s.lap == lap && usize::from(s.sector) == i));
            self.sectors.push(SectorRun {
                lap,
                sector: i as u8,
                time,
                compound: car.compound.clone(),
                pit: self.sector_pit,
                neutral: self.sector_neutral || jumped,
            });
            let excess = self.sectors.len().saturating_sub(SECTOR_HISTORY);
            self.sectors.drain(..excess);
            // The next sector starts now: only what happens from here on counts.
            self.sector_pit = car.in_pit;
            self.sector_neutral = neutralised;
        }
    }
}

/// Remembers the gap at every lap for each driver. On scrubbing back, the laps that are still
/// "to come" disappear.
#[derive(Default)]
pub struct LapTracker {
    cars: BTreeMap<String, Progress>,
}

impl LapTracker {
    pub fn reset(&mut self) {
        self.cars.clear();
    }

    /// `neutralised`: Safety Car, VSC or red flag is in force now.
    pub fn update(&mut self, field: &mut Field, neutralised: bool) {
        for i in 0..field.cars.len() {
            let ahead = if i > 0 { field.cars[i - 1].number.clone() } else { String::new() };
            let car = &mut field.cars[i];
            let first = !self.cars.contains_key(&car.number);
            let p = self.cars.entry(car.number.clone()).or_default();
            if first {
                p.laps = car.laps;
                // We have not seen the lap in progress completely.
                p.disturbed = true;
            }
            if car.laps < p.laps {
                p.history.retain(|h| h.lap <= car.laps);
                p.sectors.retain(|s| s.lap <= car.laps);
                p.sector_neutral = true;
                p.pending = None;
                p.disturbed = true;
                p.laps = car.laps;
            }
            p.disturbed |= neutralised || car.in_pit;
            if car.laps > p.laps {
                // More than one lap at once: scrubbed forward, so not comparable.
                let jumped = car.laps > p.laps + 1;
                p.pending = Some((car.laps, p.disturbed || jumped, SAMPLE_DELAY));
                p.laps = car.laps;
                p.disturbed = neutralised || car.in_pit;
            }
            if let Some((lap, disturbed, left)) = p.pending {
                if left == 0 {
                    p.history.retain(|h| h.lap < lap);
                    // The same time as the previous lap: the new one has not arrived yet.
                    let time = car.last_lap.filter(|t| p.history.last().and_then(|h| h.time) != Some(*t));
                    let compound = car.compound.clone();
                    p.history.push(LapGap { lap, gap: car.gap, ahead, disturbed, time, compound });
                    let excess = p.history.len().saturating_sub(HISTORY);
                    p.history.drain(..excess);
                    p.pending = None;
                } else {
                    p.pending = Some((lap, disturbed, left - 1));
                }
            }
            p.track_sectors(car, neutralised, first);
            car.history = p.history.clone();
            car.sectors = p.sectors.clone();
        }
    }
}

fn tag_of(m: &RaceControlMessage) -> Option<MomentTag> {
    use MessageKind::*;
    let flag = m.flag.as_deref().unwrap_or("").to_uppercase();
    let upper = m.message.to_uppercase();
    if upper.contains("PENALTY SERVED") {
        return Some(MomentTag::Served);
    }
    if m.category == "SafetyCar" {
        return Some(MomentTag::SafetyCar);
    }
    if flag == "RED" || flag == "DOUBLE YELLOW" || flag == "CHEQUERED" {
        return Some(MomentTag::Flag);
    }
    Some(match classify(m)? {
        CarStopped | Spun | OffTrack => MomentTag::Stop,
        FlagBlackOrange | FlagBlackWhite => MomentTag::Flag,
        IncidentNoted
        | IncidentUnderInvestigation
        | IncidentNoFurtherInvestigation
        | IncidentNoFurtherAction
        | IncidentInvestigationAfterSession => MomentTag::Check,
        TimePenalty | StopGoPenalty | DriveThroughPenalty => MomentTag::Penalty,
        SafetyCarPitLane | SafetyCarStartFinish => MomentTag::SafetyCar,
        _ => MomentTag::Other,
    })
}

/// All moments of this session. The log also remembers what lies "in the future" again after
/// scrubbing back; `visible` gives only what had already happened at the moment shown. A
/// different session starts with an empty list.
#[derive(Default)]
pub struct MomentLog {
    session: String,
    moments: Vec<Moment>,
    ids: HashSet<String>,
    crashes: HashSet<u64>,
}

impl MomentLog {
    /// Returns `true` if the list changed.
    pub fn update(&mut self, state: &Value, crashes: &[CrashAlert], track_ms: Option<i64>) -> bool {
        let info = state.get("SessionInfo");
        let session = format!(
            "{}|{}|{}",
            number(info.and_then(|i| i.pointer("/Meeting/Circuit/Key"))).unwrap_or(0),
            text(info.and_then(|i| i.get("StartDate"))),
            text(info.and_then(|i| i.get("Name"))),
        );
        let mut changed = false;
        if session != self.session {
            changed = !self.moments.is_empty();
            self.moments.clear();
            self.ids.clear();
            self.session = session;
        }
        let drivers = state.get("DriverList").filter(|v| !v.is_null());
        for m in messages(state) {
            let id = format!("{}|{}", m.utc, m.message);
            if self.ids.contains(&id) {
                continue;
            }
            let (Some(tag), Some(seconds)) = (tag_of(&m), utc_seconds(&m.utc)) else { continue };
            self.ids.insert(id.clone());
            self.moments.push(Moment {
                id,
                at: (seconds * 1000.0) as i64,
                lap: m.lap,
                tag,
                drivers: drivers_in(&m.message, drivers),
                text: m.message,
                detected: false,
                position: None,
            });
            changed = true;
        }
        for c in crashes {
            if !self.crashes.insert(c.id) {
                continue;
            }
            let Some(at) = track_ms else { continue };
            // After scrubbing back, the detection sees the same car stop again.
            let known = self
                .moments
                .iter()
                .any(|m| m.detected && (m.at - at).abs() < 90_000 && m.drivers.iter().any(|d| d.number == c.number));
            if known {
                continue;
            }
            self.moments.push(Moment {
                id: format!("stop|{at}|{}", c.number),
                at,
                lap: number(state.pointer("/LapCount/CurrentLap")),
                tag: MomentTag::Stop,
                text: c.name.clone(),
                detected: true,
                drivers: vec![DriverTag { number: c.number.clone(), tla: c.tla.clone(), colour: c.color.clone() }],
                position: None,
            });
            changed = true;
        }
        if changed {
            self.moments.sort_by_key(|m| m.at);
        }
        changed
    }

    /// Adds a moment seen by the app itself (an overtake). A moment that is already there,
    /// for example seen again after scrubbing back, does not count again.
    pub fn add(&mut self, moment: Moment) -> bool {
        if !self.ids.insert(moment.id.clone()) {
            return false;
        }
        self.moments.push(moment);
        self.moments.sort_by_key(|m| m.at);
        true
    }

    /// Oldest first.
    pub fn moments(&self) -> &[Moment] {
        &self.moments
    }

    /// The moments up to the moment that MultiViewer shows now, oldest first.
    ///
    /// After scrubbing back, MultiViewer leaves later messages out of the live timing; we
    /// then leave them out too. A stop we detected ourselves counts if it was not on a later
    /// lap and (if the clock is known) not after the track time shown.
    pub fn visible(&self, state: &Value, track_ms: Option<i64>) -> Vec<Moment> {
        let shown: HashSet<String> = messages(state).into_iter().map(|m| format!("{}|{}", m.utc, m.message)).collect();
        let lap = number(state.pointer("/LapCount/CurrentLap"));
        self.moments
            .iter()
            .filter(|m| {
                if !m.detected {
                    return shown.contains(&m.id);
                }
                let lap_ok = match (m.lap, lap) {
                    (Some(at), Some(now)) => at <= now,
                    _ => true,
                };
                lap_ok && track_ms.is_none_or(|now| m.at <= now + VISIBLE_SLACK_MS)
            })
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state(laps: u32, gap: &str) -> Value {
        json!({
            "SessionInfo": { "Type": "Race", "Name": "Race", "StartDate": "2026-03-08T04:00:00" },
            "LapCount": { "CurrentLap": laps, "TotalLaps": 58 },
            "DriverList": {
                "1": { "Tla": "VER", "FirstName": "Max", "LastName": "Verstappen", "TeamName": "Red Bull", "TeamColour": "3671C6" },
                "4": { "Tla": "NOR", "TeamColour": "FF8000" }
            },
            "TimingData": { "Lines": {
                "1": { "Position": "2", "NumberOfLaps": laps, "IntervalToPositionAhead": { "Value": gap } },
                "4": { "Position": "1", "NumberOfLaps": laps, "IntervalToPositionAhead": { "Value": "LAP 9" } }
            } },
            "TimingAppData": { "Lines": {
                "1": { "Stints": [ { "Compound": "SOFT", "TotalLaps": 20 }, { "Compound": "HARD", "TotalLaps": 3 } ] },
                "4": { "Stints": { "0": { "Compound": "MEDIUM", "TotalLaps": "9" } } }
            } }
        })
    }

    fn run(t: &mut LapTracker, laps: u32, gap: &str, sc: bool) -> Field {
        let mut field = Field::default();
        for _ in 0..=SAMPLE_DELAY {
            field = parse_field(&state(laps, gap));
            t.update(&mut field, sc);
        }
        field
    }

    #[test]
    fn gaps_are_read_and_lap_counts_are_not() {
        assert_eq!(parse_gap("+0.345"), Some(0.345));
        for raw in ["", "LAP 12", "+1 LAP", "1L", "-0.2"] {
            assert_eq!(parse_gap(raw), None, "{raw}");
        }
    }

    #[test]
    fn the_field_is_sorted_with_tyres_and_names() {
        let f = parse_field(&state(5, "+1.5"));
        assert!(f.race);
        assert_eq!((f.lap, f.total_laps), (Some(5), Some(58)));
        assert_eq!(f.cars[0].number, "4");
        assert_eq!(f.cars[0].compound, "MEDIUM");
        assert_eq!(f.cars[0].tyre_age, Some(9));
        assert_eq!(f.cars[1].name, "Max Verstappen");
        assert_eq!(f.cars[1].compound, "HARD");
        assert_eq!(f.cars[1].gap, Some(1.5));
        assert_eq!(f.cars[1].colour, "#3671C6");
    }

    #[test]
    fn a_gap_is_stored_per_lap_and_rewinding_drops_later_laps() {
        let mut t = LapTracker::default();
        run(&mut t, 5, "+2.0", false);
        run(&mut t, 6, "+1.8", false);
        run(&mut t, 7, "+1.5", false);
        let f = run(&mut t, 8, "+1.2", false);
        let h = &f.cars[1].history;
        assert_eq!(h.iter().map(|h| h.lap).collect::<Vec<_>>(), [6, 7, 8]);
        // The first lap after starting was not seen completely.
        assert_eq!(h.iter().map(|h| h.disturbed).collect::<Vec<_>>(), [true, false, false]);
        assert_eq!(h[2].gap, Some(1.2));
        assert_eq!(h[2].ahead, "4");
        let back = run(&mut t, 6, "+1.8", false);
        assert_eq!(back.cars[1].history.len(), 1);
    }

    #[test]
    fn a_safety_car_marks_the_lap_as_disturbed() {
        let mut t = LapTracker::default();
        run(&mut t, 5, "+2.0", false);
        run(&mut t, 6, "+2.0", false);
        run(&mut t, 6, "+0.9", true);
        let f = run(&mut t, 7, "+0.8", false);
        assert!(f.cars[1].history.last().unwrap().disturbed);
        let g = run(&mut t, 8, "+0.7", false);
        assert!(!g.cars[1].history.last().unwrap().disturbed);
    }

    #[test]
    fn each_lap_keeps_its_time_and_tyre_and_a_time_that_did_not_change_is_left_out() {
        let mut t = LapTracker::default();
        let lap = |laps: u32, time: &str| {
            let mut s = state(laps, "+1.0");
            s["TimingData"]["Lines"]["1"]["LastLapTime"] = json!({ "Value": time });
            s
        };
        let mut f = Field::default();
        for (laps, time) in [(4, "1:36.000"), (5, "1:35.100"), (6, "1:34.800"), (7, "1:34.800")] {
            let s = lap(laps, time);
            for _ in 0..=SAMPLE_DELAY {
                f = parse_field(&s);
                t.update(&mut f, false);
            }
        }
        assert_eq!(f.cars[1].last_lap, Some(94.8));
        let h = &f.cars[1].history;
        assert_eq!(h.iter().map(|h| h.time).collect::<Vec<_>>(), [Some(95.1), Some(94.8), None]);
        assert!(h.iter().all(|h| h.compound == "HARD"));
    }

    /// One measurement of car 1: laps, sector values, in the pits, compound.
    fn sector_poll(t: &mut LapTracker, laps: u32, sectors: [&str; 3], pit: bool, compound: &str, sc: bool) -> Field {
        let mut s = state(laps, "+1.0");
        s["TimingData"]["Lines"]["1"]["Sectors"] =
            json!(sectors.iter().map(|v| json!({ "Value": v })).collect::<Vec<_>>());
        s["TimingData"]["Lines"]["1"]["InPit"] = json!(pit);
        s["TimingAppData"]["Lines"]["1"] = json!({ "Stints": [ { "Compound": compound, "TotalLaps": 1 } ] });
        let mut f = parse_field(&s);
        t.update(&mut f, sc);
        f
    }

    fn runs(f: &Field) -> Vec<(u32, u8, f64, String, bool, bool)> {
        f.cars[1].sectors.iter().map(|s| (s.lap, s.sector, s.time, s.compound.clone(), s.pit, s.neutral)).collect()
    }

    #[test]
    fn sectors_are_kept_with_their_lap_tyre_and_pit_visit() {
        let mut t = LapTracker::default();
        // First measurement: half seen, does not count.
        sector_poll(&mut t, 10, ["30.100", "", ""], false, "MEDIUM", false);
        sector_poll(&mut t, 10, ["30.100", "31.000", ""], false, "MEDIUM", false);
        // In the pits during S3 (in lap), then over the line in the pit lane.
        sector_poll(&mut t, 10, ["30.100", "31.000", ""], true, "MEDIUM", false);
        // S3 arrives one measurement before the lap counter.
        sector_poll(&mut t, 10, ["30.100", "31.000", "35.500"], true, "MEDIUM", false);
        sector_poll(&mut t, 11, ["30.100", "31.000", "35.500"], true, "INTERMEDIATE", false);
        // Out lap: S1 with pit exit, S2 and S3 clean.
        sector_poll(&mut t, 11, ["38.200", "31.000", "35.500"], false, "INTERMEDIATE", false);
        sector_poll(&mut t, 11, ["38.200", "29.800", "35.500"], false, "INTERMEDIATE", false);
        let f = sector_poll(&mut t, 12, ["38.200", "29.800", "29.100"], false, "INTERMEDIATE", false);
        let m = "MEDIUM".to_string();
        let i = "INTERMEDIATE".to_string();
        assert_eq!(
            runs(&f),
            [
                (11, 1, 31.0, m.clone(), false, true),
                (11, 2, 35.5, m, true, false),
                (12, 0, 38.2, i.clone(), true, false),
                (12, 1, 29.8, i.clone(), false, false),
                (12, 2, 29.1, i, false, false),
            ]
        );
    }

    #[test]
    fn a_safety_car_marks_the_sector_and_rewinding_drops_later_sectors() {
        let mut t = LapTracker::default();
        sector_poll(&mut t, 10, ["", "", ""], false, "SOFT", false);
        sector_poll(&mut t, 10, ["", "", ""], false, "SOFT", true);
        sector_poll(&mut t, 10, ["30.100", "", ""], false, "SOFT", false);
        let f = sector_poll(&mut t, 10, ["30.100", "30.900", ""], false, "SOFT", false);
        assert_eq!(f.cars[1].sectors.iter().map(|s| s.neutral).collect::<Vec<_>>(), [true, false]);
        let back = sector_poll(&mut t, 8, ["30.000", "30.900", "29.000"], false, "SOFT", false);
        // Lap 10's sectors are gone; what shows after the jump counts as not fully seen.
        assert!(back.cars[1].sectors.iter().all(|s| s.lap <= 9 && s.neutral));
    }

    fn with_messages(messages: Value) -> Value {
        let mut s = state(5, "+1.0");
        s["RaceControlMessages"] = json!({ "Messages": messages });
        s
    }

    #[test]
    fn moments_survive_rewinding_and_a_new_session_clears_them() {
        let red = json!({ "Utc": "2026-03-08T04:10:00", "Category": "Flag", "Flag": "RED", "Message": "RED FLAG" });
        let pen = json!({ "Utc": "2026-03-08T04:05:00", "Category": "Other", "SubCategory": "TimePenalty", "Message": "5 SECOND TIME PENALTY FOR CAR 1 (VER)" });
        let blue = json!({ "Utc": "2026-03-08T04:06:00", "Category": "Flag", "Flag": "BLUE", "Message": "BLUE FLAG" });
        let mut log = MomentLog::default();
        assert!(log.update(&with_messages(json!([red, pen, blue])), &[], None));
        assert_eq!(log.moments().iter().map(|m| m.tag).collect::<Vec<_>>(), [MomentTag::Penalty, MomentTag::Flag]);
        assert_eq!(log.moments()[0].drivers[0].tla, "VER");
        assert!(!log.update(&with_messages(json!([pen])), &[], None));
        assert_eq!(log.moments().len(), 2);
        let mut other = with_messages(json!([]));
        other["SessionInfo"]["Name"] = json!("Sprint");
        assert!(log.update(&other, &[], None));
        assert!(log.moments().is_empty());
    }

    #[test]
    fn after_rewinding_only_the_moments_until_then_are_visible() {
        let early = json!({ "Utc": "2026-03-08T04:05:00", "Lap": 3, "Category": "Flag", "Flag": "DOUBLE YELLOW", "Message": "DOUBLE YELLOW IN TRACK SECTOR 4" });
        let late = json!({ "Utc": "2026-03-08T04:30:00", "Lap": 20, "Category": "SafetyCar", "Mode": "SAFETY CAR", "Status": "DEPLOYED", "Message": "SAFETY CAR DEPLOYED" });
        let alert = CrashAlert {
            id: 1,
            number: "1".into(),
            name: "Max VERSTAPPEN".into(),
            tla: "VER".into(),
            color: "#3671C6".into(),
        };
        let mut log = MomentLog::default();
        let mut ahead = with_messages(json!([early, late]));
        ahead["LapCount"] = json!({ "CurrentLap": 20, "TotalLaps": 52 });
        let crash_at = 1_772_944_000_000; // 2026-03-08T04:26:40Z
        log.update(&ahead, &[alert], Some(crash_at));
        assert_eq!(log.visible(&ahead, Some(crash_at)).len(), log.moments().len());
        let all = log.moments().len();
        assert!(all >= 2, "vooraf: {:?}", log.moments());

        // Back to lap 3: MultiViewer no longer shows the late message.
        let mut back = with_messages(json!([early]));
        back["LapCount"] = json!({ "CurrentLap": 3, "TotalLaps": 52 });
        let early_ms = 1_772_942_700_000; // 2026-03-08T04:05:00Z
        assert!(!log.update(&back, &[], Some(early_ms + 10_000)));
        let seen = log.visible(&back, Some(early_ms + 10_000));
        assert!(seen.iter().all(|m| m.at <= early_ms + 10_000), "{seen:?}");
        assert!(seen.iter().all(|m| !m.detected));

        // Forward again: everything is back, without duplicate lines.
        assert!(!log.update(&ahead, &[], Some(crash_at)));
        assert_eq!(log.visible(&ahead, Some(crash_at)).len(), all);
    }

    #[test]
    fn a_detected_stop_becomes_one_moment() {
        let alert = |id| CrashAlert {
            id,
            number: "1".into(),
            name: "Max VERSTAPPEN".into(),
            tla: "VER".into(),
            color: "#3671C6".into(),
        };
        let mut log = MomentLog::default();
        let s = with_messages(json!([]));
        assert!(log.update(&s, &[alert(1)], Some(1_000_000)));
        assert!(!log.update(&s, &[alert(1)], Some(1_000_250)));
        assert!(!log.update(&s, &[alert(2)], Some(1_010_000)), "same stop after scrubbing back");
        assert_eq!(log.moments().len(), 1);
    }
}
