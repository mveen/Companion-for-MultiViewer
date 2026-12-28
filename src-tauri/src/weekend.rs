//! Weekend memory: the long runs from the free practice sessions. For the window "Long runs"
//! and the line in "My driver" with the pace from practice. Without Tauri and the network, so
//! it can be checked with `cargo test`; fetching from OpenF1 is in `weekend_fetch`.
//!
//! Where it comes from:
//! - the session that is running in MultiViewer now: the lap memory (`laps`), so built up
//!   live while you watch, and in a replay only up to the moment shown;
//! - earlier sessions of the same weekend: OpenF1, free from about half an hour after the end
//!   of a session. F1's own archive has required a login since December 2026 (tested 18-22
//!   Dec).
//!
//! In a replay we never show sessions that started after the session shown (spoilers).

use crate::common::{median, round3};
use crate::laps::{LapMemory, LapRecord, Stint};
use crate::tyres::slope;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// This many laps that count make a stint a long run.
pub const MIN_RUN_LAPS: usize = 6;
/// A lap more than this many seconds from the median of the stint does not count (cool-down
/// lap, mistake, traffic, or a fast lap in between).
const OFF_PACE_S: f64 = 3.0;
/// This many counting laps in the current stint: "doing a long run now".
const RUNNING_MIN: usize = 3;
/// Dry tyres, in the order of the windows.
pub const DRY: [&str; 3] = ["SOFT", "MEDIUM", "HARD"];

/// One lap of a long run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RunLap {
    /// Lap number in the session.
    pub lap: u32,
    pub time: f64,
    /// After fuel correction: as if the car were as heavy as on the first lap of the run.
    pub corrected: f64,
    /// Counts for average and wear. If not: yellow flag or far off the pace.
    pub counted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LongRun {
    /// Name of the session as F1 writes it ("Practice 2").
    pub session: String,
    pub compound: String,
    pub new: Option<bool>,
    /// Age of the set at the start of the run (including laps from earlier sessions).
    pub start_age: Option<u32>,
    pub laps: Vec<RunLap>,
    /// Laps that count.
    pub count: u32,
    /// Average of the counting laps, after fuel correction.
    pub average: f64,
    /// Seconds per lap slower because of wear (after fuel correction).
    pub wear: Option<f64>,
}

/// Usable laps of a stint: time known, no pit lane, no Safety Car, and seen completely (or
/// from the archive).
fn usable(r: &LapRecord) -> bool {
    r.clean()
}

/// Which laps of a stint count: not under yellow and close to the median.
fn counted_flags(laps: &[&LapRecord]) -> Vec<bool> {
    let times: Vec<f64> = laps.iter().filter(|r| !r.yellow).filter_map(|r| r.time).collect();
    let Some(mid) = median(&times) else { return vec![false; laps.len()] };
    laps.iter().map(|r| !r.yellow && r.time.is_some_and(|t| (t - mid).abs() <= OFF_PACE_S)).collect()
}

/// Turns a stint into a long run, if enough laps count.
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
            Some(RunLap {
                lap: r.lap,
                time: t,
                corrected: round3(t + fuel * f64::from(r.lap - first_lap)),
                counted: *c,
            })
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

/// Groups laps by stint (in order) with only usable laps.
fn by_stint<'a>(laps: &[&'a LapRecord]) -> Vec<Vec<&'a LapRecord>> {
    let mut groups: BTreeMap<(usize, String), Vec<&LapRecord>> = BTreeMap::new();
    for r in laps.iter().copied().filter(|r| usable(r)) {
        // Without a stint number: by tyre, so that it still belongs somewhere.
        groups.entry((r.stint.unwrap_or(usize::MAX), r.compound.clone())).or_default().push(r);
    }
    let mut out: Vec<Vec<&LapRecord>> = groups.into_values().collect();
    for g in &mut out {
        g.sort_by_key(|r| r.lap);
    }
    out.sort_by_key(|g| g.first().map_or(0, |r| r.lap));
    out
}

/// All long runs of one driver in one session.
pub fn find_runs(session: &str, laps: &[&LapRecord], fuel: f64) -> Vec<LongRun> {
    by_stint(laps).iter().filter_map(|g| run_of(session, g, fuel)).collect()
}

/// A driver who is doing a long run now (only in the current session).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub number: String,
    pub compound: String,
    /// Counting laps so far.
    pub laps: u32,
    /// Average so far, after fuel correction.
    pub average: f64,
}

/// Is the driver doing a long run in their current stint? `stint`: the current stint.
pub fn running(number: &str, laps: &[&LapRecord], stint: usize, in_pit: bool, fuel: f64) -> Option<Running> {
    if in_pit {
        return None;
    }
    let current: Vec<&LapRecord> = laps.iter().copied().filter(|r| r.stint == Some(stint) && usable(r)).collect();
    let flags = counted_flags(&current);
    // The last lap must count: anyone who has just driven a cool-down lap is not doing a run.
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

/// Kind of session in the weekend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "SessionKind"))]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Practice,
    Qualifying,
    Sprint,
    Race,
}

impl Kind {
    /// From the name ("Practice 1", "Sprint Qualifying", "Sprint Shootout", "Race").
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

/// What we know about a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "SessionState"))]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Not in the archive yet (session in progress or just over).
    Waiting,
    /// The session that is running in MultiViewer now.
    Live,
    /// From the archive.
    Archive,
    /// The archive has nothing (or fetching does not succeed).
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Driver {
    pub tla: String,
    pub name: String,
    pub team: String,
    /// Without #, as F1 gives it.
    pub colour: String,
}

/// One session of the weekend as the archive gave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub key: u64,
    pub name: String,
    pub kind: Kind,
    /// Start and end in ms since 1970 (UTC).
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub state: State,
    #[serde(default)]
    pub runs: BTreeMap<String, Vec<LongRun>>,
    #[serde(default)]
    pub drivers: BTreeMap<String, Driver>,
    /// Best time per sector of each driver; `None` if it was stored before Companion kept these.
    #[serde(default)]
    pub best_sectors: Option<BestSectors>,
}

/// Per racing number the best time in each sector.
pub type BestSectors = BTreeMap<String, [f64; 3]>;

/// The whole weekend, as it is stored on disk.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    pub meeting: Option<u64>,
    pub sessions: Vec<Session>,
    /// Best sectors that Companion saw itself: OpenF1 is closed around a live session.
    #[serde(default)]
    pub watched: Vec<Watched>,
}

/// A practice or qualifying session that was shown in MultiViewer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watched {
    pub meeting: u64,
    pub key: u64,
    pub start_ms: i64,
    pub best_sectors: BestSectors,
}

impl Store {
    /// Reads the file; on an error or a different format, an empty weekend.
    pub fn from_json(text: &str) -> Store {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn session_mut(&mut self, key: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.key == key)
    }

    /// Keeps what was seen of a session, of one weekend. `false`: nothing new.
    pub fn watch(&mut self, seen: Watched) -> bool {
        if seen.best_sectors.is_empty() || self.watched.contains(&seen) {
            return false;
        }
        self.watched.retain(|w| w.meeting == seen.meeting && w.key != seen.key);
        self.watched.push(seen);
        true
    }

    /// The best sectors of the last practice or qualifying session before this one that we know. The
    /// archive goes before what we saw ourselves, which can be half a session.
    pub fn sectors_before(&self, meeting: u64, current: u64, start_ms: Option<i64>) -> Option<&BestSectors> {
        let archive = self.sessions.iter().filter(|_| self.meeting == Some(meeting));
        let start = start_ms.or_else(|| archive.clone().find(|s| s.key == current)?.start_ms)?;
        let watched = self.watched.iter().filter(|w| w.meeting == meeting).map(|w| (w.start_ms, &w.best_sectors));
        let archived = archive
            .filter(|s| matches!(s.kind, Kind::Practice | Kind::Qualifying))
            .filter_map(|s| Some((s.start_ms?, s.best_sectors.as_ref()?)));
        // The last one wins if two start together: the archive.
        watched.chain(archived).filter(|(at, _)| *at < start).max_by_key(|(at, _)| *at).map(|(_, best)| best)
    }

    /// New list of sessions from the archive: known data stays.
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
                    s.drivers = o.drivers;
                    s.best_sectors = o.best_sectors;
                }
                s
            })
            .collect();
        merged.sort_by_key(|s| s.start_ms.unwrap_or(i64::MAX));
        self.sessions = merged;
    }
}

/// What the windows receive.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub key: u64,
    pub name: String,
    pub kind: Kind,
    pub state: State,
    /// For `Waiting`: from when the archive is expected to have it (ms, UTC).
    pub ready_ms: Option<i64>,
    pub runs: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DriverWeekend {
    pub number: String,
    pub tla: String,
    pub name: String,
    pub team: String,
    /// Without "#", as F1 sends it.
    pub colour: String,
    pub runs: Vec<LongRun>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WeekendBoard {
    /// The session that is running in MultiViewer now.
    pub current: Option<u64>,
    pub current_kind: Option<Kind>,
    pub fuel_per_lap: f64,
    pub sessions: Vec<SessionSummary>,
    pub drivers: Vec<DriverWeekend>,
    pub running: Vec<Running>,
}

/// The current session, from MultiViewer.
pub struct Now<'a> {
    /// The weekend it belongs to.
    pub meeting: u64,
    pub key: u64,
    pub name: String,
    pub start_ms: Option<i64>,
    pub memory: &'a LapMemory,
    /// Per racing number: stints from `TimingAppData`, in the pits, attributes.
    pub cars: Vec<NowCar>,
}

pub struct NowCar {
    pub number: String,
    pub stints: Vec<Stint>,
    pub in_pit: bool,
    pub driver: Driver,
}

/// We expect a session at OpenF1 this long after the end (free after about 30 minutes).
pub const READY_AFTER_END_MS: i64 = 45 * 60 * 1000;

/// Builds the board: earlier sessions from the archive, the current session live.
pub fn board(store: &Store, now: Option<&Now>, fuel: f64, now_ms: i64) -> WeekendBoard {
    let current = now.map(|n| n.key);
    let current_start = now
        .and_then(|n| n.start_ms.or_else(|| store.sessions.iter().find(|s| s.key == n.key).and_then(|s| s.start_ms)));
    // The store can still hold the previous weekend, as long as OpenF1 does not answer.
    let same_weekend = now.is_none_or(|n| store.meeting == Some(n.meeting));
    // Only sessions that started before the one shown (no spoilers in a replay).
    let earlier: Vec<&Session> = store
        .sessions
        .iter()
        .filter(|s| same_weekend && Some(s.key) != current)
        .filter(|s| match (s.start_ms, current_start) {
            (Some(a), Some(b)) => a < b,
            _ => true,
        })
        .collect();
    let mut drivers: BTreeMap<String, DriverWeekend> = BTreeMap::new();
    let mut summaries: Vec<SessionSummary> = Vec::new();
    let entry = |drivers: &mut BTreeMap<String, DriverWeekend>, number: &str, info: Option<&Driver>| {
        let d = drivers.entry(number.to_string()).or_insert_with(|| DriverWeekend {
            number: number.to_string(),
            tla: String::new(),
            name: String::new(),
            team: String::new(),
            colour: String::new(),
            runs: Vec::new(),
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
    running_now.sort_by(|a, b| a.average.total_cmp(&b.average));
    // Anyone who is on a run now belongs here too: the window gets their name from here.
    let drivers = drivers
        .into_values()
        .filter(|d| !d.runs.is_empty() || running_now.iter().any(|r| r.number == d.number))
        .collect();
    WeekendBoard { current, current_kind, fuel_per_lap: fuel, sessions: summaries, drivers, running: running_now }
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
            end_ms: None,
        }
    }

    /// A practice session: out lap, 2 fast laps with a cool-down lap, then a run of 9 laps.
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
        // After a cool-down lap no longer a run.
        let mut cooled = laps.clone();
        cooled.push(lap(16, 100.0, 1, "MEDIUM"));
        let refs: Vec<&LapRecord> = cooled.iter().collect();
        assert!(running("44", &refs, 1, false, 0.0).is_none());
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
            drivers: BTreeMap::new(),
            best_sectors: None,
        }
    }

    #[test]
    fn the_best_sectors_come_from_the_last_session_before_this_one() {
        let mut store = Store::default();
        let list = [(1, "Practice 1"), (2, "Sprint Qualifying"), (3, "Sprint"), (4, "Qualifying"), (5, "Practice 3")];
        store.set_sessions(7, list.iter().map(|(key, name)| session(*key, name, *key as i64)).collect());
        for s in &mut store.sessions {
            s.best_sectors = Some(BestSectors::from([("44".to_string(), [s.key as f64; 3])]));
        }
        assert_eq!(store.sectors_before(7, 4, None).unwrap()["44"][0], 2.0);
        assert_eq!(store.sectors_before(7, 2, None).unwrap()["44"][0], 1.0);
        assert_eq!(store.sectors_before(7, 1, None), None);
        assert_eq!(store.sectors_before(8, 4, None), None, "another weekend");
    }

    #[test]
    fn a_session_we_saw_helps_when_the_archive_is_closed() {
        let seen = |meeting: u64, key: u64, time: f64| Watched {
            meeting,
            key,
            start_ms: key as i64,
            best_sectors: BestSectors::from([("44".to_string(), [time; 3])]),
        };
        let mut store = Store::default();
        assert!(store.watch(seen(7, 1, 30.0)));
        assert!(!store.watch(seen(7, 1, 30.0)), "nothing new");
        assert!(store.watch(seen(7, 1, 29.0)));
        assert!(store.watch(seen(7, 4, 28.0)));
        let before = |store: &Store, key: i64| store.sectors_before(7, 4, Some(key)).map(|best| best["44"][0]);
        assert_eq!(before(&store, 4), Some(29.0), "not the session itself");
        assert_eq!(before(&store, 1), None, "nor what came later");
        // The archive has the whole session.
        store.set_sessions(7, vec![session(1, "Practice 3", 1)]);
        assert_eq!(before(&store, 4), Some(29.0));
        store.sessions[0].best_sectors = Some(BestSectors::from([("44".to_string(), [27.0; 3])]));
        assert_eq!(before(&store, 4), Some(27.0));
        // Next weekend.
        assert!(store.watch(seen(8, 9, 31.0)));
        assert_eq!(store.watched.len(), 1);
    }

    #[test]
    fn later_sessions_are_never_shown_in_a_replay() {
        let laps = practice();
        let refs: Vec<&LapRecord> = laps.iter().collect();
        let mut store = Store::default();
        store.set_sessions(
            1,
            vec![
                session(10, "Practice 1", 0),
                session(11, "Practice 2", 10_000_000),
                session(12, "Practice 3", 20_000_000),
            ],
        );
        for key in [10, 12] {
            let s = store.session_mut(key).unwrap();
            s.state = State::Archive;
            s.runs.insert("44".into(), find_runs(&s.name.clone(), &refs, 0.0));
        }
        let memory = LapMemory::default();
        let now = Now {
            meeting: 1,
            key: 11,
            name: "Practice 2".into(),
            start_ms: Some(10_000_000),
            memory: &memory,
            cars: vec![],
        };
        let b = board(&store, Some(&now), 0.0, 30_000_000);
        let names: Vec<&str> = b.sessions.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Practice 1", "Practice 2"]);
        assert_eq!(b.drivers.len(), 1);
        assert_eq!(b.drivers[0].runs.len(), 1);
        assert_eq!(b.drivers[0].runs[0].session, "Practice 1");
        assert_eq!(b.sessions[1].state, State::Live);
        // The next weekend, while OpenF1 cannot be reached: nothing of this one.
        let next = Now { meeting: 2, key: 20, start_ms: Some(900_000_000), ..now };
        let b = board(&store, Some(&next), 0.0, 900_000_000);
        assert_eq!(b.sessions.len(), 1);
        assert!(b.drivers.is_empty());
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

    #[test]
    fn the_practice_that_is_on_now_adds_its_own_runs() {
        let state = serde_json::json!({ "SessionInfo": { "Path": "p" }, "TimingData": { "Lines": { "44": { "NumberOfLaps": 15 } } } });
        let mut memory = LapMemory::default();
        memory.update(&state, crate::model::TrackState::AllClear, None);
        memory.merge_archive("p", practice().into_iter().map(|l| ("44".to_string(), l)).collect());
        let stint = |compound: &str| Stint { compound: compound.into(), new: None, start_laps: None, total_laps: None };
        let driver = Driver {
            tla: "HAM".into(),
            name: "Lewis Hamilton".into(),
            team: "Ferrari".into(),
            colour: "E8002D".into(),
        };
        let board = |name: &str| {
            let car = NowCar {
                number: "44".into(),
                stints: vec![stint("SOFT"), stint("MEDIUM")],
                in_pit: false,
                driver: driver.clone(),
            };
            let now = Now { meeting: 1, key: 11, name: name.into(), start_ms: None, memory: &memory, cars: vec![car] };
            board(&Store::default(), Some(&now), 0.0, 0)
        };
        let b = board("Practice 2");
        assert_eq!((b.drivers[0].tla.as_str(), b.drivers[0].runs.len(), b.sessions[0].runs), ("HAM", 1, 1));
        assert_eq!((b.running[0].number.as_str(), b.running[0].laps), ("44", 8));
        // In a race long stints are not practice pace.
        let b = board("Race");
        assert!(b.drivers.is_empty() && b.running.is_empty());
    }
}
