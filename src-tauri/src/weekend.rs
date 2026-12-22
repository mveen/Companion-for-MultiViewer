//! Weekendgeheugen: de long runs uit de vrije trainingen en de bandensets die elke
//! coureur dit weekend al gebruikte. Voor het venster "Long runs" en twee regels in
//! "My driver" (tempo uit de trainingen en banden die nog over zijn).
//! Zonder Tauri en netwerk, dus met `cargo test` te controleren; het ophalen bij
//! OpenF1 staat in `weekend_fetch`.
//!
//! Waar het vandaan komt:
//! - de sessie die nu in MultiViewer draait: het rondegeheugen (`laps`), dus live
//!   opgebouwd terwijl je kijkt en in een replay alleen tot het getoonde moment;
//! - eerdere sessies van hetzelfde weekend: OpenF1, gratis vanaf ongeveer een half
//!   uur na het einde van een sessie. F1's eigen archief vraagt sinds december 2026
//!   om een login (getest 18-22 dec).
//!
//! In een replay tonen we nooit sessies die na de getoonde sessie begonnen (spoilers).

use crate::laps::{LapMemory, LapRecord, Stint};
use crate::tyres::slope;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Zoveel ronden die meetellen maken een stint tot long run.
pub const MIN_RUN_LAPS: usize = 6;
/// Een ronde meer dan zoveel seconden van de mediaan van de stint telt niet mee
/// (afkoelronde, fout, verkeer, of juist een snelle ronde tussendoor).
const OFF_PACE_S: f64 = 3.0;
/// Zoveel meetellende ronden in de huidige stint: "rijdt nu een long run".
const RUNNING_MIN: usize = 3;
/// Droge banden, in de volgorde van de vensters.
pub const DRY: [&str; 3] = ["SOFT", "MEDIUM", "HARD"];

/// Eén ronde van een long run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunLap {
    /// Rondenummer in de sessie.
    pub lap: u32,
    pub time: f64,
    /// Na brandstofcorrectie: alsof de auto even zwaar was als in de eerste ronde van de run.
    pub corrected: f64,
    /// Telt mee voor gemiddelde en slijtage. Zo niet: gele vlag of ver van het tempo.
    pub counted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LongRun {
    /// Naam van de sessie zoals F1 hem schrijft ("Practice 2").
    pub session: String,
    pub compound: String,
    pub new: Option<bool>,
    /// Leeftijd van de set bij het begin van de run (ook ronden uit eerdere sessies).
    pub start_age: Option<u32>,
    pub laps: Vec<RunLap>,
    /// Ronden die meetellen.
    pub count: u32,
    /// Gemiddelde van de meetellende ronden, na brandstofcorrectie.
    pub average: f64,
    /// Seconden per ronde trager door slijtage (na brandstofcorrectie).
    pub wear: Option<f64>,
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let mid = v.len() / 2;
    Some(if v.len().is_multiple_of(2) { (v[mid - 1] + v[mid]) / 2.0 } else { v[mid] })
}

/// Bruikbare ronden van een stint: tijd bekend, geen pitstraat, geen Safety Car,
/// en helemaal gezien (of uit het archief).
fn usable(r: &LapRecord) -> bool {
    r.clean()
}

/// Welke ronden van een stint meetellen: niet onder geel en dicht bij de mediaan.
fn counted_flags(laps: &[&LapRecord]) -> Vec<bool> {
    let times: Vec<f64> = laps.iter().filter(|r| !r.yellow).filter_map(|r| r.time).collect();
    let Some(mid) = median(&times) else { return vec![false; laps.len()] };
    laps.iter().map(|r| !r.yellow && r.time.is_some_and(|t| (t - mid).abs() <= OFF_PACE_S)).collect()
}

/// Maakt van een stint een long run, als er genoeg ronden meetellen.
fn run_of(session: &str, laps: &[&LapRecord], fuel: f64) -> Option<LongRun> {
    let flags = counted_flags(laps);
    let first_idx = flags.iter().position(|c| *c)?;
    let last_idx = flags.iter().rposition(|c| *c)?;
    let span = &laps[first_idx..=last_idx];
    let span_flags = &flags[first_idx..=last_idx];
    let count = span_flags.iter().filter(|c| **c).count();
    if count < MIN_RUN_LAPS {
        return None;
    }
    let first_lap = span[0].lap;
    let run_laps: Vec<RunLap> = span
        .iter()
        .zip(span_flags)
        .filter_map(|(r, c)| {
            let t = r.time?;
            Some(RunLap { lap: r.lap, time: t, corrected: round3(t + fuel * f64::from(r.lap - first_lap)), counted: *c })
        })
        .collect();
    let points: Vec<(f64, f64)> =
        run_laps.iter().filter(|l| l.counted).map(|l| (f64::from(l.lap), l.corrected)).collect();
    let average = points.iter().map(|p| p.1).sum::<f64>() / points.len() as f64;
    let head = span[0];
    Some(LongRun {
        session: session.to_string(),
        compound: head.compound.clone(),
        new: head.new,
        start_age: head.tyre_age.map(|a| a.saturating_sub(1)),
        laps: run_laps,
        count: count as u32,
        average: round3(average),
        wear: slope(&points).map(round3),
    })
}

/// Groepeert ronden per stint (op volgorde) met alleen bruikbare ronden.
fn by_stint<'a>(laps: &[&'a LapRecord]) -> Vec<Vec<&'a LapRecord>> {
    let mut groups: BTreeMap<(usize, String), Vec<&LapRecord>> = BTreeMap::new();
    for r in laps.iter().copied().filter(|r| usable(r)) {
        // Zonder stintnummer: op band, zodat het toch ergens bij hoort.
        groups.entry((r.stint.unwrap_or(usize::MAX), r.compound.clone())).or_default().push(r);
    }
    let mut out: Vec<Vec<&LapRecord>> = groups.into_values().collect();
    for g in &mut out {
        g.sort_by_key(|r| r.lap);
    }
    out.sort_by_key(|g| g.first().map_or(0, |r| r.lap));
    out
}

/// Alle long runs van één coureur in één sessie.
pub fn find_runs(session: &str, laps: &[&LapRecord], fuel: f64) -> Vec<LongRun> {
    by_stint(laps).iter().filter_map(|g| run_of(session, g, fuel)).collect()
}

/// Een coureur die nu een long run rijdt (alleen in de sessie van nu).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub number: String,
    pub compound: String,
    /// Meetellende ronden tot nu.
    pub laps: u32,
    /// Gemiddelde tot nu, na brandstofcorrectie.
    pub average: f64,
}

/// Rijdt de coureur in zijn huidige stint een long run? `stint`: de stint van nu.
pub fn running(number: &str, laps: &[&LapRecord], stint: usize, in_pit: bool, fuel: f64) -> Option<Running> {
    if in_pit {
        return None;
    }
    let current: Vec<&LapRecord> = laps.iter().copied().filter(|r| r.stint == Some(stint) && usable(r)).collect();
    let flags = counted_flags(&current);
    // De laatste ronde moet meetellen: wie net een afkoelronde reed, rijdt geen run.
    if !flags.last().copied().unwrap_or(false) {
        return None;
    }
    let first = current.iter().zip(&flags).find(|(_, c)| **c)?.0.lap;
    let times: Vec<f64> = current
        .iter()
        .zip(&flags)
        .filter(|(_, c)| **c)
        .filter_map(|(r, _)| r.time.map(|t| t + fuel * f64::from(r.lap - first)))
        .collect();
    if times.len() < RUNNING_MIN {
        return None;
    }
    Some(Running {
        number: number.to_string(),
        compound: current.last().map(|r| r.compound.clone()).unwrap_or_default(),
        laps: times.len() as u32,
        average: round3(times.iter().sum::<f64>() / times.len() as f64),
    })
}

/// Eén keer dat een set werd gebruikt (één stint).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetUse {
    pub compound: String,
    /// Nieuw gemonteerd (F1: `New`, OpenF1: leeftijd 0 bij het begin).
    pub new: bool,
    pub age_start: Option<u32>,
    pub age_end: Option<u32>,
}

impl SetUse {
    pub fn from_stint(s: &Stint) -> SetUse {
        let new = s.new.unwrap_or(false) || s.start_laps == Some(0);
        SetUse { compound: s.compound.clone(), new, age_start: s.start_laps, age_end: s.total_laps }
    }
}

/// Een set die de coureur dit weekend gebruikte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TyreSet {
    pub compound: String,
    /// Ronden erop (ook ronden uit eerdere sessies).
    pub laps: u32,
    /// Dit weekend nieuw gemonteerd gezien. `false`: al gebruikt voordat we het zagen.
    pub seen_new: bool,
}

/// Maakt van alle stints van het weekend (op volgorde) de lijst sets. F1 geeft sets
/// geen nummer: een gebruikte set herkennen we aan band en leeftijd.
pub fn sets(uses: &[SetUse]) -> Vec<TyreSet> {
    let mut out: Vec<TyreSet> = Vec::new();
    for u in uses {
        if u.compound.is_empty() {
            continue;
        }
        let end = u.age_end.or(u.age_start).unwrap_or(0);
        if u.new {
            out.push(TyreSet { compound: u.compound.clone(), laps: end, seen_new: true });
            continue;
        }
        let start = u.age_start.unwrap_or(0);
        // Dezelfde band met precies die leeftijd, anders de dichtstbijzijnde jongere.
        let pick = out
            .iter()
            .enumerate()
            .filter(|(_, s)| s.compound == u.compound && s.laps <= start)
            .max_by_key(|(_, s)| s.laps)
            .map(|(i, _)| i);
        match pick {
            Some(i) => out[i].laps = out[i].laps.max(end),
            None => out.push(TyreSet { compound: u.compound.clone(), laps: end, seen_new: false }),
        }
    }
    out
}

/// Soort sessie in het weekend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Practice,
    Qualifying,
    Sprint,
    Race,
}

impl Kind {
    /// Uit de naam ("Practice 1", "Sprint Qualifying", "Sprint Shootout", "Race").
    pub fn from_name(name: &str) -> Kind {
        let n = name.to_lowercase();
        if n.contains("practice") {
            Kind::Practice
        } else if n.contains("qualifying") || n.contains("shootout") {
            Kind::Qualifying
        } else if n.contains("sprint") {
            Kind::Sprint
        } else {
            Kind::Race
        }
    }
}

/// Wat we van een sessie weten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Nog niet in het archief (sessie bezig of net voorbij).
    Waiting,
    /// De sessie die nu in MultiViewer draait.
    Live,
    /// Uit het archief.
    Archive,
    /// Het archief heeft niets (of het ophalen lukt niet).
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Driver {
    pub tla: String,
    pub name: String,
    pub team: String,
    /// Zonder #, zoals F1 het geeft.
    pub colour: String,
}

/// Eén sessie van het weekend zoals het archief hem gaf.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub key: u64,
    pub name: String,
    pub kind: Kind,
    /// Begin en einde in ms sinds 1970 (UTC).
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub state: State,
    #[serde(default)]
    pub runs: BTreeMap<String, Vec<LongRun>>,
    #[serde(default)]
    pub sets: BTreeMap<String, Vec<SetUse>>,
    #[serde(default)]
    pub drivers: BTreeMap<String, Driver>,
}

/// Het hele weekend, zoals het op schijf staat.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    pub meeting: Option<u64>,
    pub sessions: Vec<Session>,
}

impl Store {
    /// Leest het bestand; bij een fout of ander formaat een leeg weekend.
    pub fn from_json(text: &str) -> Store {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn session_mut(&mut self, key: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.key == key)
    }

    /// Nieuwe lijst sessies van het archief: bekende gegevens blijven.
    pub fn set_sessions(&mut self, meeting: u64, list: Vec<Session>) {
        if self.meeting != Some(meeting) {
            self.meeting = Some(meeting);
            self.sessions.clear();
        }
        let mut old: BTreeMap<u64, Session> = self.sessions.drain(..).map(|s| (s.key, s)).collect();
        let mut merged: Vec<Session> = list
            .into_iter()
            .map(|mut s| {
                if let Some(o) = old.remove(&s.key) {
                    s.state = o.state;
                    s.runs = o.runs;
                    s.sets = o.sets;
                    s.drivers = o.drivers;
                }
                s
            })
            .collect();
        merged.sort_by_key(|s| s.start_ms.unwrap_or(i64::MAX));
        self.sessions = merged;
    }
}

/// Wat de vensters krijgen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub key: u64,
    pub name: String,
    pub kind: Kind,
    pub state: State,
    /// Bij `Waiting`: vanaf wanneer het archief hem verwacht (ms, UTC).
    pub ready_ms: Option<i64>,
    pub runs: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverWeekend {
    pub number: String,
    pub tla: String,
    pub name: String,
    pub team: String,
    pub colour: String,
    pub runs: Vec<LongRun>,
    pub sets: Vec<TyreSet>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekendBoard {
    /// De sessie die nu in MultiViewer draait.
    pub current: Option<u64>,
    pub current_kind: Option<Kind>,
    /// Een sprintweekend (voor de bandenallocatie).
    pub sprint: bool,
    pub fuel_per_lap: f64,
    pub sessions: Vec<SessionSummary>,
    pub drivers: Vec<DriverWeekend>,
    pub running: Vec<Running>,
}

/// De sessie van nu, uit MultiViewer.
pub struct Now<'a> {
    pub key: u64,
    pub name: String,
    pub start_ms: Option<i64>,
    pub memory: &'a LapMemory,
    /// Per startnummer: stints uit `TimingAppData`, in de pits, kenmerken.
    pub cars: Vec<NowCar>,
}

pub struct NowCar {
    pub number: String,
    pub stints: Vec<Stint>,
    pub in_pit: bool,
    pub driver: Driver,
}

/// Zo lang na het einde verwacht OpenF1 een sessie (gratis na ongeveer 30 minuten).
pub const READY_AFTER_END_MS: i64 = 45 * 60 * 1000;

/// Bouwt het bord: eerdere sessies uit het archief, de sessie van nu live.
pub fn board(store: &Store, now: Option<&Now>, fuel: f64, now_ms: i64) -> WeekendBoard {
    let current = now.map(|n| n.key);
    let current_start = now.and_then(|n| {
        n.start_ms.or_else(|| store.sessions.iter().find(|s| s.key == n.key).and_then(|s| s.start_ms))
    });
    // Alleen sessies die voor de getoonde begonnen (geen spoilers in een replay).
    let earlier: Vec<&Session> = store
        .sessions
        .iter()
        .filter(|s| Some(s.key) != current)
        .filter(|s| match (s.start_ms, current_start) {
            (Some(a), Some(b)) => a < b,
            _ => true,
        })
        .collect();
    let mut drivers: BTreeMap<String, DriverWeekend> = BTreeMap::new();
    let mut uses: BTreeMap<String, Vec<SetUse>> = BTreeMap::new();
    let mut summaries: Vec<SessionSummary> = Vec::new();
    let entry = |drivers: &mut BTreeMap<String, DriverWeekend>, number: &str, info: Option<&Driver>| {
        let d = drivers.entry(number.to_string()).or_insert_with(|| DriverWeekend {
            number: number.to_string(),
            tla: String::new(),
            name: String::new(),
            team: String::new(),
            colour: String::new(),
            runs: Vec::new(),
            sets: Vec::new(),
        });
        if let Some(i) = info {
            if !i.tla.is_empty() {
                d.tla = i.tla.clone();
            }
            if !i.name.is_empty() {
                d.name = i.name.clone();
            }
            if !i.team.is_empty() {
                d.team = i.team.clone();
            }
            if !i.colour.is_empty() {
                d.colour = i.colour.clone();
            }
        }
    };
    for s in &earlier {
        for (number, info) in &s.drivers {
            entry(&mut drivers, number, Some(info));
        }
        for (number, runs) in &s.runs {
            entry(&mut drivers, number, None);
            if let Some(d) = drivers.get_mut(number) {
                d.runs.extend(runs.iter().cloned());
            }
        }
        for (number, list) in &s.sets {
            uses.entry(number.clone()).or_default().extend(list.iter().cloned());
        }
        let ready = s.end_ms.map(|e| e + READY_AFTER_END_MS);
        let state = match s.state {
            State::Waiting | State::Missing if ready.is_some_and(|r| now_ms < r) => State::Waiting,
            other => other,
        };
        summaries.push(SessionSummary {
            key: s.key,
            name: s.name.clone(),
            kind: s.kind,
            state,
            ready_ms: if state == State::Waiting { ready } else { None },
            runs: s.runs.values().map(|r| r.len() as u32).sum(),
        });
    }
    let mut running_now = Vec::new();
    let mut current_kind = None;
    if let Some(n) = now {
        let kind = Kind::from_name(&n.name);
        current_kind = Some(kind);
        let mut count = 0;
        for car in &n.cars {
            entry(&mut drivers, &car.number, Some(&car.driver));
            uses.entry(car.number.clone()).or_default().extend(car.stints.iter().map(SetUse::from_stint));
            if kind != Kind::Practice {
                continue;
            }
            let laps = n.memory.laps(&car.number);
            let runs = find_runs(&n.name, &laps, fuel);
            count += runs.len() as u32;
            if let Some(d) = drivers.get_mut(&car.number) {
                d.runs.extend(runs);
            }
            if let Some(stint) = car.stints.len().checked_sub(1)
                && let Some(r) = running(&car.number, &laps, stint, car.in_pit, fuel)
            {
                running_now.push(r);
            }
        }
        summaries.push(SessionSummary {
            key: n.key,
            name: n.name.clone(),
            kind,
            state: State::Live,
            ready_ms: None,
            runs: count,
        });
    }
    for (number, list) in &uses {
        if let Some(d) = drivers.get_mut(number) {
            d.sets = sets(list);
        }
    }
    let sprint = store.sessions.iter().any(|s| s.kind == Kind::Sprint)
        || now.is_some_and(|n| Kind::from_name(&n.name) == Kind::Sprint || n.name.to_lowercase().contains("sprint"));
    running_now.sort_by(|a, b| a.average.total_cmp(&b.average));
    WeekendBoard {
        current,
        current_kind,
        sprint,
        fuel_per_lap: fuel,
        sessions: summaries,
        drivers: drivers.into_values().filter(|d| !d.runs.is_empty() || !d.sets.is_empty()).collect(),
        running: running_now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::laps::Source;

    fn lap(n: u32, t: f64, stint: usize, compound: &str) -> LapRecord {
        LapRecord {
            lap: n,
            time: Some(t),
            sectors: [None, None, None],
            compound: compound.into(),
            new: Some(stint == 0),
            stint: Some(stint),
            tyre_age: Some(n),
            position: None,
            interval: None,
            pit_in: false,
            pit_out: false,
            neutralised: false,
            yellow: false,
            source: Source::Archive,
        }
    }

    /// Een VT-sessie: uitronde, 2 snelle ronden met afkoelronde, dan een run van 9 ronden.
    fn practice() -> Vec<LapRecord> {
        let mut v = vec![];
        let mut out = lap(2, 95.0, 0, "SOFT");
        out.pit_out = true;
        v.push(out);
        v.push(lap(3, 76.0, 0, "SOFT"));
        v.push(lap(4, 98.0, 0, "SOFT"));
        let mut inlap = lap(5, 77.0, 0, "SOFT");
        inlap.pit_in = true;
        v.push(inlap);
        let mut out2 = lap(6, 96.0, 1, "MEDIUM");
        out2.pit_out = true;
        v.push(out2);
        for (i, t) in [79.6, 79.5, 79.6, 79.7, 79.7, 79.8, 85.0, 79.9, 80.0].iter().enumerate() {
            v.push(lap(7 + i as u32, *t, 1, "MEDIUM"));
        }
        v
    }

    #[test]
    fn a_long_run_is_found_and_slow_laps_are_shown_but_not_counted() {
        let laps = practice();
        let refs: Vec<&LapRecord> = laps.iter().collect();
        let runs = find_runs("Practice 2", &refs, 0.0);
        assert_eq!(runs.len(), 1, "the soft stint is too short and too uneven");
        let r = &runs[0];
        assert_eq!(r.compound, "MEDIUM");
        assert_eq!(r.session, "Practice 2");
        assert_eq!(r.laps.len(), 9);
        assert_eq!(r.count, 8);
        assert!(!r.laps[6].counted, "85.0 is a lap in traffic");
        assert!((r.average - 79.725).abs() < 0.001, "{}", r.average);
        let wear = r.wear.unwrap();
        assert!(wear > 0.03 && wear < 0.08, "{wear}");
    }

    #[test]
    fn fuel_correction_makes_later_laps_slower() {
        let laps = practice();
        let refs: Vec<&LapRecord> = laps.iter().collect();
        let plain = find_runs("P", &refs, 0.0)[0].wear.unwrap();
        let fuelled = find_runs("P", &refs, 0.04)[0].wear.unwrap();
        assert!((fuelled - plain - 0.04).abs() < 0.01, "{plain} {fuelled}");
    }

    #[test]
    fn too_few_laps_is_no_long_run() {
        let laps: Vec<LapRecord> = (2..7).map(|n| lap(n, 80.0, 0, "HARD")).collect();
        let refs: Vec<&LapRecord> = laps.iter().collect();
        assert!(find_runs("P", &refs, 0.0).is_empty());
    }

    #[test]
    fn yellow_laps_do_not_count() {
        let mut laps: Vec<LapRecord> = (2..9).map(|n| lap(n, 80.0, 0, "HARD")).collect();
        laps[3].yellow = true;
        let refs: Vec<&LapRecord> = laps.iter().collect();
        let runs = find_runs("P", &refs, 0.0);
        assert_eq!(runs[0].count, 6);
        assert!(!runs[0].laps[3].counted);
    }

    #[test]
    fn a_driver_on_a_run_now_is_shown_until_he_pits() {
        let laps = practice();
        let refs: Vec<&LapRecord> = laps.iter().collect();
        let r = running("44", &refs, 1, false, 0.0).unwrap();
        assert_eq!(r.laps, 8);
        assert_eq!(r.compound, "MEDIUM");
        assert!(running("44", &refs, 1, true, 0.0).is_none());
        // Na een afkoelronde geen run meer.
        let mut cooled = laps.clone();
        cooled.push(lap(16, 100.0, 1, "MEDIUM"));
        let refs: Vec<&LapRecord> = cooled.iter().collect();
        assert!(running("44", &refs, 1, false, 0.0).is_none());
    }

    #[test]
    fn sets_are_followed_over_the_weekend() {
        let u = |c: &str, new: bool, a: u32, b: u32| SetUse { compound: c.into(), new, age_start: Some(a), age_end: Some(b) };
        let uses = vec![
            u("SOFT", true, 0, 4),   // FP1
            u("MEDIUM", true, 0, 12), // FP2
            u("SOFT", false, 4, 7),  // FP3: de soft van FP1 weer
            u("SOFT", true, 0, 3),   // Q1
            u("HARD", false, 2, 9),  // nooit nieuw gezien
        ];
        let s = sets(&uses);
        assert_eq!(s.len(), 4);
        assert_eq!(s[0], TyreSet { compound: "SOFT".into(), laps: 7, seen_new: true });
        assert_eq!(s[1].laps, 12);
        assert_eq!(s[2], TyreSet { compound: "SOFT".into(), laps: 3, seen_new: true });
        assert_eq!(s[3], TyreSet { compound: "HARD".into(), laps: 9, seen_new: false });
    }

    #[test]
    fn session_kinds_are_read_from_their_names() {
        assert_eq!(Kind::from_name("Practice 1"), Kind::Practice);
        assert_eq!(Kind::from_name("Sprint Qualifying"), Kind::Qualifying);
        assert_eq!(Kind::from_name("Sprint Shootout"), Kind::Qualifying);
        assert_eq!(Kind::from_name("Sprint"), Kind::Sprint);
        assert_eq!(Kind::from_name("Qualifying"), Kind::Qualifying);
        assert_eq!(Kind::from_name("Race"), Kind::Race);
    }

    fn session(key: u64, name: &str, start: i64) -> Session {
        Session {
            key,
            name: name.into(),
            kind: Kind::from_name(name),
            start_ms: Some(start),
            end_ms: Some(start + 3_600_000),
            state: State::Waiting,
            runs: BTreeMap::new(),
            sets: BTreeMap::new(),
            drivers: BTreeMap::new(),
        }
    }

    #[test]
    fn later_sessions_are_never_shown_in_a_replay() {
        let laps = practice();
        let refs: Vec<&LapRecord> = laps.iter().collect();
        let mut store = Store::default();
        store.set_sessions(1, vec![session(10, "Practice 1", 0), session(11, "Practice 2", 10_000_000), session(12, "Practice 3", 20_000_000)]);
        for key in [10, 12] {
            let s = store.session_mut(key).unwrap();
            s.state = State::Archive;
            s.runs.insert("44".into(), find_runs(&s.name.clone(), &refs, 0.0));
        }
        let memory = LapMemory::default();
        let now = Now { key: 11, name: "Practice 2".into(), start_ms: Some(10_000_000), memory: &memory, cars: vec![] };
        let b = board(&store, Some(&now), 0.0, 30_000_000);
        let names: Vec<&str> = b.sessions.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Practice 1", "Practice 2"]);
        assert_eq!(b.drivers.len(), 1);
        assert_eq!(b.drivers[0].runs.len(), 1);
        assert_eq!(b.drivers[0].runs[0].session, "Practice 1");
        assert_eq!(b.sessions[1].state, State::Live);
    }

    #[test]
    fn a_session_waits_for_the_archive_after_it_ends() {
        let mut store = Store::default();
        store.set_sessions(1, vec![session(10, "Practice 1", 0)]);
        let b = board(&store, None, 0.0, 3_600_000 + 60_000);
        assert_eq!(b.sessions[0].state, State::Waiting);
        assert_eq!(b.sessions[0].ready_ms, Some(3_600_000 + READY_AFTER_END_MS));
    }

    #[test]
    fn new_session_lists_keep_what_was_fetched_and_a_new_meeting_starts_empty() {
        let mut store = Store::default();
        store.set_sessions(1, vec![session(10, "Practice 1", 0)]);
        store.session_mut(10).unwrap().state = State::Archive;
        store.set_sessions(1, vec![session(10, "Practice 1", 0), session(11, "Practice 2", 5)]);
        assert_eq!(store.sessions[0].state, State::Archive);
        assert_eq!(store.sessions.len(), 2);
        store.set_sessions(2, vec![session(20, "Practice 1", 0)]);
        assert_eq!(store.sessions.len(), 1);
        assert_eq!(store.sessions[0].state, State::Waiting);
        let text = serde_json::to_string(&store).unwrap();
        assert_eq!(Store::from_json(&text), store);
        assert_eq!(Store::from_json("nonsense"), Store::default());
    }
}
