//! Bandenslijtage: per coureur hoeveel tijd hij per ronde verliest op deze set,
//! of er een "cliff" lijkt te komen (de tijden lopen ineens hard op), en of hij in
//! een droge race al twee soorten droge banden heeft gebruikt.
//! Zonder Tauri en netwerk, dus met `cargo test` te controleren.
//!
//! Wat meetelt: schone ronden van de huidige stint (zie `LapRecord::clean`), zonder
//! ronden in de vuile lucht (minder dan `TRAFFIC_S` achter de auto ervoor) zolang er
//! genoeg andere zijn. De tijden worden gecorrigeerd voor brandstof: een lichtere
//! auto is elke ronde iets sneller, waardoor slijtage anders kleiner lijkt.

use crate::laps::{LapMemory, LapRecord, Stint, stints};
use crate::timing::Field;
use serde::Serialize;
use serde_json::Value;

/// Elke ronde is een auto zoveel seconden sneller door minder brandstof (schatting:
/// ongeveer 1,3 kg per ronde, 0,03 s per kg).
pub const FUEL_S_PER_LAP: f64 = 0.04;
/// Minder dan zoveel seconden achter de auto ervoor: vuile lucht.
const TRAFFIC_S: f64 = 1.0;
/// Zoveel schone ronden voordat we een slijtage noemen.
const MIN_LAPS: usize = 4;
/// Cliff: de laatste 3 ronden lopen samen met minstens zoveel seconden per ronde op...
const CLIFF_RATE: f64 = 0.4;
/// ... en minstens zoveel meer dan de slijtage ervoor.
const CLIFF_JUMP: f64 = 0.3;
/// Oplopend: de laatste 5 ronden minstens zoveel per ronde meer dan de hele stint...
const RISING_JUMP: f64 = 0.1;
/// ... en zelf minstens zoveel per ronde.
const RISING_RATE: f64 = 0.15;
/// Uitschieters (fout, gele vlag) meer dan zoveel seconden boven de lijn tellen niet mee
/// voor de slijtage. Een cliff loopt geleidelijk op en valt hier niet onder.
const SPIKE_S: f64 = 2.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trend {
    /// Nog te weinig schone ronden.
    Collecting,
    Steady,
    Rising,
    Cliff,
}

/// De regel van twee droge bandensoorten in de race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    Done,
    Needed,
    /// Op intermediates of regenbanden gereden: de regel geldt niet.
    Wet,
}

/// Eén ronde in het grafiekje: zoveel seconden trager dan de snelste schone ronde
/// van de stint, na brandstofcorrectie.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WearPoint {
    pub lap: u32,
    pub delta: f64,
    /// In de vuile lucht (telt niet mee als er genoeg andere ronden zijn).
    pub traffic: bool,
    /// Hoort bij de cliff.
    pub cliff: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TyreRow {
    pub number: String,
    pub tla: String,
    pub name: String,
    pub colour: String,
    pub position: u32,
    pub compound: String,
    pub new: Option<bool>,
    /// Leeftijd van de set (ook ronden uit eerdere sessies).
    pub age: Option<u32>,
    /// Seconden per ronde trager, na brandstofcorrectie.
    pub loss: Option<f64>,
    /// Schone ronden waarop `loss` berust.
    pub clean_laps: u32,
    pub trend: Trend,
    /// Bij `Rising` en `Cliff`: seconden per ronde in de laatste ronden.
    pub trend_rate: Option<f64>,
    pub points: Vec<WearPoint>,
    /// Alleen in een race (geen sprint).
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TyreBoard {
    pub lap: Option<u32>,
    pub total_laps: Option<u32>,
    /// Race (geen sprint): dan geldt de regel van twee soorten.
    pub rule: bool,
    pub fuel_per_lap: f64,
    pub rows: Vec<TyreRow>,
}

const DRY: [&str; 3] = ["SOFT", "MEDIUM", "HARD"];
const WET: [&str; 2] = ["INTERMEDIATE", "WET"];

/// Hoofdrace (geen sprint): alleen daar moeten twee droge soorten gebruikt worden.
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

/// Helling volgens Theil-Sen: de mediaan van alle hellingen tussen twee punten.
/// Eén uitschieter verandert hem nauwelijks.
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

/// Lijn door de punten: helling en het punt waar hij doorheen gaat (mediaan).
fn line(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    let s = slope(points)?;
    let mut offsets: Vec<f64> = points.iter().map(|(x, y)| y - s * x).collect();
    Some((s, median(&mut offsets)?))
}

/// Slijtage van één stint. `laps`: alle ronden van de coureur tot nu.
pub fn analyse(laps: &[&LapRecord], stint: usize, fuel: f64) -> (Option<f64>, u32, Trend, Option<f64>, Vec<WearPoint>) {
    let usable: Vec<&LapRecord> = laps.iter().copied().filter(|r| r.stint == Some(stint) && r.clean()).collect();
    if usable.is_empty() {
        return (None, 0, Trend::Collecting, None, Vec::new());
    }
    let first = usable[0].lap;
    // Brandstofcorrectie: later in de stint is de auto lichter, dus tel dat erbij op.
    let corrected = |r: &LapRecord| r.time.unwrap_or(0.0) + fuel * f64::from(r.lap - first);
    let traffic = |r: &LapRecord| r.interval.is_some_and(|i| i < TRAFFIC_S);
    let free: Vec<&LapRecord> = usable.iter().copied().filter(|r| !traffic(r)).collect();
    let chosen: Vec<&LapRecord> = if free.len() >= MIN_LAPS { free } else { usable.clone() };
    let all: Vec<(f64, f64)> = chosen.iter().map(|r| (f64::from(r.lap), corrected(r))).collect();
    // Uitschieters eruit, gemeten tegen de lijn door alles.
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
    // Cliff: de laatste 3 ronden achter elkaar, vergeleken met wat ervoor kwam.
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

/// Het bord voor alle coureurs, op positie.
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

    /// Ronde 11 t/m 10+n met tijden uit `f(i)` (i vanaf 0).
    fn stint(n: u32, f: impl Fn(u32) -> f64) -> Vec<LapRecord> {
        (0..n).map(|i| lap(11 + i, f(i))).collect()
    }

    fn run(laps: &[LapRecord]) -> (Option<f64>, u32, Trend, Option<f64>, Vec<WearPoint>) {
        let refs: Vec<&LapRecord> = laps.iter().collect();
        analyse(&refs, 1, FUEL_S_PER_LAP)
    }

    #[test]
    fn steady_wear_is_measured_after_fuel_correction() {
        // Echt 0,04 s per ronde trager door de banden, 0,04 s sneller door brandstof:
        // op de klok gelijk, na correctie +0,04.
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
        // 10 ronden +0,1 s per ronde, daarna 3 ronden +0,6 s per ronde.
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
        // Twee ronden vast achter een andere auto, veel trager.
        laps[4].interval = Some(0.6);
        laps[4].time = Some(81.5);
        laps[5].interval = Some(0.5);
        laps[5].time = Some(81.6);
        // Ronden van de vorige stint en een Safety Car-ronde.
        let mut old = lap(5, 70.0);
        old.stint = Some(0);
        let mut sc = lap(21, 95.0);
        sc.neutralised = true;
        laps.push(old);
        laps.push(sc);
        let (loss, count, _, _, points) = run(&laps);
        assert_eq!(count, 8);
        assert!((loss.unwrap() - 0.14).abs() < 0.01, "{loss:?}");
        assert_eq!(points.len(), 10, "verkeersronden wel in het grafiekje");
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
