//! Tyre wear: for each driver how much time they lose per lap on this set, whether a "cliff"
//! seems to be coming (the times suddenly rise fast), and whether they have already used two
//! dry compounds in a dry race.
//! Without Tauri and the network, so it can be checked with `cargo test`.
//!
//! What counts: clean laps of the current stint (see `LapRecord::clean`), without laps in
//! dirty air (less than `TRAFFIC_S` behind the car ahead) as long as there are enough others.
//! The times are corrected for fuel: a lighter car is slightly faster every lap, which
//! otherwise makes wear look smaller.

use crate::laps::{LapMemory, LapRecord, Stint, stints};
use crate::timing::Field;
use serde::Serialize;
use serde_json::Value;

/// Every lap a car is this many seconds faster because of less fuel (estimate: about 1.3 kg
/// per lap, 0.03 s per kg).
pub const FUEL_S_PER_LAP: f64 = 0.04;
/// Less than this many seconds behind the car ahead: dirty air.
const TRAFFIC_S: f64 = 1.0;
/// This many clean laps before we state a wear figure.
const MIN_LAPS: usize = 4;
/// Cliff: the last 3 laps together rise by at least this many seconds per lap...
const CLIFF_RATE: f64 = 0.4;
/// ... and at least this much more than the wear before them.
const CLIFF_JUMP: f64 = 0.3;
/// Rising: the last 5 laps at least this much more per lap than the whole stint...
const RISING_JUMP: f64 = 0.1;
/// ... and at least this much per lap themselves.
const RISING_RATE: f64 = 0.15;
/// Outliers (mistake, yellow flag) more than this many seconds above the line do not count
/// for the wear. A cliff rises gradually and is not covered by this.
const SPIKE_S: f64 = 2.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "TyreTrend"))]
#[serde(rename_all = "camelCase")]
pub enum Trend {
    /// Still too few clean laps.
    Collecting,
    Steady,
    Rising,
    Cliff,
}

/// The rule of two dry compounds in the race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "TyreRule"))]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    Done,
    Needed,
    /// Driven on intermediates or wet tyres: the rule does not apply.
    Wet,
}

/// One lap in the small chart: this many seconds slower than the fastest clean lap of the
/// stint, after fuel correction.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WearPoint {
    pub lap: u32,
    pub delta: f64,
    /// In dirty air (does not count if there are enough other laps).
    pub traffic: bool,
    /// Belongs to the cliff.
    pub cliff: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TyreRow {
    pub number: String,
    pub tla: String,
    pub name: String,
    pub colour: String,
    pub position: u32,
    pub compound: String,
    pub new: Option<bool>,
    /// Age of the set (including laps from earlier sessions).
    pub age: Option<u32>,
    /// Seconds per lap slower, after fuel correction.
    pub loss: Option<f64>,
    /// Clean laps that `loss` is based on.
    pub clean_laps: u32,
    pub trend: Trend,
    /// For `Rising` and `Cliff`: seconds per lap in the last laps.
    pub trend_rate: Option<f64>,
    pub points: Vec<WearPoint>,
    /// Only in a race (not a sprint).
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TyreBoard {
    pub lap: Option<u32>,
    pub total_laps: Option<u32>,
    /// Race (not a sprint): then the rule of two compounds applies.
    pub rule: bool,
    pub fuel_per_lap: f64,
    pub rows: Vec<TyreRow>,
}

const DRY: [&str; 3] = ["SOFT", "MEDIUM", "HARD"];
const WET: [&str; 2] = ["INTERMEDIATE", "WET"];

/// Main race (not a sprint): only there must two dry compounds be used.
pub fn is_main_race(state: &Value) -> bool {
    let info = state.get("SessionInfo");
    let kind = info.and_then(|i| i.get("Type")).and_then(Value::as_str).unwrap_or("");
    let name = info.and_then(|i| i.get("Name")).and_then(Value::as_str).unwrap_or("");
    kind.eq_ignore_ascii_case("race") && !name.to_lowercase().contains("sprint")
}

pub fn rule_for(stints: &[Stint]) -> Option<Rule> {
    if stints.is_empty() {
        return None;
    }
    if stints.iter().any(|s| WET.contains(&s.compound.as_str())) {
        return Some(Rule::Wet);
    }
    let mut dry: Vec<&str> = stints.iter().map(|s| s.compound.as_str()).filter(|c| DRY.contains(c)).collect();
    dry.sort_unstable();
    dry.dedup();
    Some(if dry.len() >= 2 { Rule::Done } else { Rule::Needed })
}

/// Slope according to Theil-Sen: the median of all slopes between two points. One outlier
/// hardly changes it.
pub fn slope(points: &[(f64, f64)]) -> Option<f64> {
    let mut slopes = Vec::new();
    for (i, a) in points.iter().enumerate() {
        for b in &points[i + 1..] {
            if (b.0 - a.0).abs() > f64::EPSILON {
                slopes.push((b.1 - a.1) / (b.0 - a.0));
            }
        }
    }
    median(&mut slopes)
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    Some(if values.len().is_multiple_of(2) { (values[mid - 1] + values[mid]) / 2.0 } else { values[mid] })
}

/// Line through the points: slope and the point it passes through (median).
fn line(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    let s = slope(points)?;
    let mut offsets: Vec<f64> = points.iter().map(|(x, y)| y - s * x).collect();
    Some((s, median(&mut offsets)?))
}

/// Wear of one stint. `laps`: all laps of the driver so far.
pub fn analyse(laps: &[&LapRecord], stint: usize, fuel: f64) -> (Option<f64>, u32, Trend, Option<f64>, Vec<WearPoint>) {
    let usable: Vec<&LapRecord> = laps.iter().copied().filter(|r| r.stint == Some(stint) && r.clean()).collect();
    if usable.is_empty() {
        return (None, 0, Trend::Collecting, None, Vec::new());
    }
    let first = usable[0].lap;
    // Fuel correction: later in the stint the car is lighter, so add that on.
    let corrected = |r: &LapRecord| r.time.unwrap_or(0.0) + fuel * f64::from(r.lap - first);
    let traffic = |r: &LapRecord| r.interval.is_some_and(|i| i < TRAFFIC_S);
    let free: Vec<&LapRecord> = usable.iter().copied().filter(|r| !traffic(r)).collect();
    let chosen: Vec<&LapRecord> = if free.len() >= MIN_LAPS { free } else { usable.clone() };
    let all: Vec<(f64, f64)> = chosen.iter().map(|r| (f64::from(r.lap), corrected(r))).collect();
    // Outliers removed, measured against the line through everything.
    let fitted: Vec<(f64, f64)> = match line(&all) {
        Some((s, b)) => all.iter().copied().filter(|(x, y)| y - (s * x + b) <= SPIKE_S).collect(),
        None => all.clone(),
    };
    let best = fitted.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let mut points: Vec<WearPoint> = usable
        .iter()
        .map(|r| WearPoint { lap: r.lap, delta: round3(corrected(r) - best), traffic: traffic(r), cliff: false })
        .collect();
    let count = fitted.len() as u32;
    if fitted.len() < MIN_LAPS {
        return (None, count, Trend::Collecting, None, points);
    }
    let loss = slope(&fitted);
    let (mut trend, mut rate) = (Trend::Steady, None);
    // Cliff: the last 3 laps in a row, compared with what came before.
    if fitted.len() >= MIN_LAPS + 3 {
        let (before, last3) = fitted.split_at(fitted.len() - 3);
        let in_a_row = last3[2].0 - last3[0].0 <= 2.0 + f64::EPSILON;
        let rising = last3.windows(2).all(|w| w[1].1 > w[0].1);
        if let (Some(base), Some(recent)) = (slope(before), slope(&fitted[fitted.len() - 4..]))
            && in_a_row
            && rising
            && recent >= CLIFF_RATE
            && recent >= base + CLIFF_JUMP
        {
            trend = Trend::Cliff;
            rate = Some(round3(recent));
            for p in points.iter_mut() {
                if last3.iter().any(|(x, _)| *x == f64::from(p.lap)) {
                    p.cliff = true;
                }
            }
        }
    }
    if trend == Trend::Steady && fitted.len() >= MIN_LAPS + 2 {
        let whole = loss.unwrap_or(0.0);
        if let Some(recent) = slope(&fitted[fitted.len() - 5..])
            && recent >= RISING_RATE
            && recent >= whole + RISING_JUMP
        {
            trend = Trend::Rising;
            rate = Some(round3(recent));
        }
    }
    (loss.map(round3), count, trend, rate, points)
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The board for all drivers, by position.
pub fn board(state: &Value, field: &Field, memory: &LapMemory, fuel: f64) -> TyreBoard {
    let race = is_main_race(state);
    let rows = field
        .cars
        .iter()
        .filter(|c| !c.out)
        .map(|car| {
            let all = stints(state, &car.number);
            let current = all.len().checked_sub(1);
            let laps = memory.laps(&car.number);
            let (loss, clean_laps, trend, trend_rate, points) = match current {
                Some(stint) => analyse(&laps, stint, fuel),
                None => (None, 0, Trend::Collecting, None, Vec::new()),
            };
            let last = all.last();
            TyreRow {
                number: car.number.clone(),
                tla: car.tla.clone(),
                name: car.name.clone(),
                colour: car.colour.clone(),
                position: car.position,
                compound: last.map(|s| s.compound.clone()).unwrap_or_default(),
                new: last.and_then(|s| s.new),
                age: last.and_then(|s| s.total_laps),
                loss,
                clean_laps,
                trend,
                trend_rate,
                points,
                rule: if race { rule_for(&all) } else { None },
            }
        })
        .collect();
    TyreBoard { lap: field.lap, total_laps: field.total_laps, rule: race, fuel_per_lap: fuel, rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::laps::Source;

    fn lap(n: u32, time: f64) -> LapRecord {
        LapRecord {
            lap: n,
            time: Some(time),
            sectors: [None; 3],
            compound: "MEDIUM".into(),
            new: Some(true),
            stint: Some(1),
            tyre_age: Some(n),
            position: Some(2),
            interval: Some(3.0),
            pit_in: false,
            pit_out: false,
            neutralised: false,
            yellow: false,
            source: Source::Seen,
        }
    }

    /// Laps 11 to 10+n with times from `f(i)` (i from 0).
    fn stint(n: u32, f: impl Fn(u32) -> f64) -> Vec<LapRecord> {
        (0..n).map(|i| lap(11 + i, f(i))).collect()
    }

    fn run(laps: &[LapRecord]) -> (Option<f64>, u32, Trend, Option<f64>, Vec<WearPoint>) {
        let refs: Vec<&LapRecord> = laps.iter().collect();
        analyse(&refs, 1, FUEL_S_PER_LAP)
    }

    #[test]
    fn steady_wear_is_measured_after_fuel_correction() {
        // Really 0.04 s per lap slower because of the tyres, 0.04 s faster because of fuel:
        // equal on the clock, after correction +0.04.
        let laps = stint(12, |_| 80.0);
        let (loss, count, trend, _, points) = run(&laps);
        assert_eq!(count, 12);
        assert_eq!(loss, Some(0.04));
        assert_eq!(trend, Trend::Steady);
        assert_eq!(points.len(), 12);
        assert_eq!(points[0].delta, 0.0);
    }

    #[test]
    fn too_few_laps_is_still_collecting() {
        let (loss, count, trend, _, _) = run(&stint(3, |_| 80.0));
        assert_eq!((loss, count, trend), (None, 3, Trend::Collecting));
    }

    #[test]
    fn a_sudden_drop_off_is_a_cliff() {
        // 10 laps of +0.1 s per lap, then 3 laps of +0.6 s per lap.
        let laps = stint(13, |i| if i < 10 { 80.0 + 0.1 * f64::from(i) } else { 80.9 + 0.6 * f64::from(i - 9) });
        let (_, _, trend, rate, points) = run(&laps);
        assert_eq!(trend, Trend::Cliff);
        let rate = rate.unwrap();
        assert!((0.55..0.75).contains(&rate), "{rate}");
        assert_eq!(points.iter().filter(|p| p.cliff).count(), 3);
        assert!(points.last().unwrap().cliff);
    }

    #[test]
    fn one_slow_lap_is_no_cliff_and_does_not_change_the_wear() {
        let laps = stint(12, |i| if i == 10 { 83.5 } else { 80.0 + 0.06 * f64::from(i) });
        let (loss, _, trend, _, _) = run(&laps);
        assert_ne!(trend, Trend::Cliff);
        assert!((loss.unwrap() - 0.1).abs() < 0.01, "{loss:?}");
    }

    #[test]
    fn gradually_faster_wear_is_rising() {
        let laps = stint(14, |i| if i < 8 { 80.0 } else { 80.0 + 0.25 * f64::from(i - 7) });
        let (_, _, trend, rate, _) = run(&laps);
        assert_eq!(trend, Trend::Rising);
        assert!(rate.unwrap() >= 0.25);
    }

    #[test]
    fn traffic_laps_and_other_stints_do_not_count() {
        let mut laps = stint(10, |i| 80.0 + 0.1 * f64::from(i));
        // Two laps stuck behind another car, much slower.
        laps[4].interval = Some(0.6);
        laps[4].time = Some(81.5);
        laps[5].interval = Some(0.5);
        laps[5].time = Some(81.6);
        // Laps of the previous stint and a Safety Car lap.
        let mut old = lap(5, 70.0);
        old.stint = Some(0);
        let mut sc = lap(21, 95.0);
        sc.neutralised = true;
        laps.push(old);
        laps.push(sc);
        let (loss, count, _, _, points) = run(&laps);
        assert_eq!(count, 8);
        assert!((loss.unwrap() - 0.14).abs() < 0.01, "{loss:?}");
        assert_eq!(points.len(), 10, "traffic laps are in the small chart");
        assert_eq!(points.iter().filter(|p| p.traffic).count(), 2);
    }

    #[test]
    fn the_two_compound_rule() {
        let s = |c: &str| Stint { compound: c.into(), new: Some(true), start_laps: Some(0), total_laps: Some(1) };
        assert_eq!(rule_for(&[]), None);
        assert_eq!(rule_for(&[s("MEDIUM")]), Some(Rule::Needed));
        assert_eq!(rule_for(&[s("MEDIUM"), s("MEDIUM")]), Some(Rule::Needed));
        assert_eq!(rule_for(&[s("MEDIUM"), s("HARD")]), Some(Rule::Done));
        assert_eq!(rule_for(&[s("SOFT"), s("INTERMEDIATE")]), Some(Rule::Wet));
    }

    #[test]
    fn only_the_main_race_has_the_rule() {
        let race = serde_json::json!({ "SessionInfo": { "Type": "Race", "Name": "Race" } });
        let sprint = serde_json::json!({ "SessionInfo": { "Type": "Race", "Name": "Sprint" } });
        let quali = serde_json::json!({ "SessionInfo": { "Type": "Qualifying", "Name": "Qualifying" } });
        assert!(is_main_race(&race));
        assert!(!is_main_race(&sprint));
        assert!(!is_main_race(&quali));
    }

    #[test]
    fn the_slope_ignores_one_outlier() {
        let pts = [(1.0, 1.0), (2.0, 2.0), (3.0, 30.0), (4.0, 4.0), (5.0, 5.0)];
        assert_eq!(slope(&pts), Some(1.0));
        assert_eq!(slope(&[(1.0, 1.0)]), None);
    }
}
