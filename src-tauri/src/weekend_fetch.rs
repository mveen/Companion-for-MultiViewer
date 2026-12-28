//! Fetches the earlier sessions of the weekend from OpenF1 (api.openf1.org, open source) for
//! the weekend memory (`weekend`), and stores them on disk so that it does not have to be
//! done again.
//!
//! Per weekend at most one list of sessions, and per free practice (or sprint qualifying) laps, stints, race control
//! and drivers (four requests). Together 13 requests per weekend if all goes well (OpenF1 allows 30 per
//! minute, and 3 per second: `OpenF1` sees to that). Only if an overlay is open.
//!
//! What we send: only the number of the weekend and of the sessions. No data about the user.

use crate::openf1::{self, OpenF1};
use crate::quali::Quali;
use crate::weekend::{self, BestSectors, Driver, Kind, READY_AFTER_END_MS, Session, State, Store, Watched};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// After an attempt, only try again after this time (even if sessions are still missing).
const RETRY: Duration = Duration::from_secs(5 * 60);
/// What we see ourselves goes to disk at most this often.
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// A session that is still not in the archive this long after the end is left alone.
const GIVE_UP_AFTER_END_MS: i64 = 6 * 60 * 60 * 1000;

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Where the weekend is stored on disk; without a path we store nothing.
pub fn set_path(path: PathBuf) {
    let _ = PATH.set(path);
}

fn load() -> Store {
    PATH.get().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Store::from_json(&t)).unwrap_or_default()
}

fn save(store: &Store) {
    if let (Some(path), Ok(text)) = (PATH.get(), serde_json::to_string(store)) {
        let _ = crate::storage::write_atomic(path, &text);
    }
}

#[derive(Default)]
pub struct Inner {
    loaded: bool,
    pub store: Store,
    in_flight: bool,
    last_attempt: Option<(u64, Instant)>,
    /// Something we saw is not on disk yet.
    unsaved: bool,
    last_save: Option<Instant>,
}

impl Inner {
    fn load_once(&mut self) {
        if !self.loaded {
            self.store = load();
            self.loaded = true;
        }
    }
}

pub type SharedWeekend = Arc<Mutex<Inner>>;

/// "2026-12-04T09:30:00+00:00" or "...Z" → ms since 1970 (UTC).
pub fn utc_ms(text: &str) -> Option<i64> {
    let t = text.trim();
    let (local, offset) = if let Some(stripped) = t.strip_suffix('Z') {
        (stripped, "00:00")
    // `split_at_checked`: a broken date with a character of several bytes must not crash the
    // app.
    } else if let Some((local, offset)) = t.split_at_checked(19).filter(|(_, o)| o.starts_with(['+', '-'])) {
        (local, offset)
    } else {
        (t, "00:00")
    };
    openf1::local_to_utc_ms(local, offset)
}

/// The list of sessions from `/sessions?meeting_key=`.
pub fn parse_sessions(rows: &Value) -> Vec<Session> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let key = r.get("session_key").and_then(Value::as_u64)?;
            let name = r.get("session_name").and_then(Value::as_str)?.to_string();
            Some(Session {
                key,
                kind: Kind::from_name(&name),
                name,
                start_ms: r.get("date_start").and_then(Value::as_str).and_then(utc_ms),
                end_ms: r.get("date_end").and_then(Value::as_str).and_then(utc_ms),
                state: State::Waiting,
                runs: BTreeMap::new(),
                drivers: BTreeMap::new(),
                best_sectors: None,
            })
        })
        .collect()
}

/// Drivers from `/drivers`.
pub fn parse_drivers(rows: &Value) -> BTreeMap<String, Driver> {
    let mut out = BTreeMap::new();
    for r in rows.as_array().into_iter().flatten() {
        let Some(number) = r.get("driver_number").and_then(Value::as_u64) else { continue };
        let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let name = match (text("first_name"), text("last_name")) {
            (f, l) if !f.is_empty() && !l.is_empty() => format!("{f} {l}"),
            _ => text("full_name"),
        };
        out.insert(
            number.to_string(),
            Driver { tla: text("name_acronym"), name, team: text("team_name"), colour: text("team_colour") },
        );
    }
    out
}

/// Does anything need to be fetched? `current`: the current session (the lap memory handles
/// that one).
pub fn wanted(store: &Store, meeting: u64, current: u64, now_ms: i64) -> bool {
    if store.meeting != Some(meeting) || store.sessions.is_empty() {
        return true;
    }
    let now_on = store.sessions.iter().find(|s| s.key == current);
    store.sessions.iter().any(|s| fetchable(s, current, now_on, now_ms))
}

/// Free practice, for the long runs and the best sectors. Before the qualifying of a sprint weekend
/// also the sprint qualifying, for its best sectors.
fn fetchable(s: &Session, current: u64, now_on: Option<&Session>, now_ms: i64) -> bool {
    let useful = s.kind == Kind::Practice
        || (s.kind == Kind::Qualifying && now_on.is_some_and(|now| now.kind == Kind::Qualifying));
    if !useful || s.key == current || (s.state == State::Archive && s.best_sectors.is_some()) {
        return false;
    }
    if let (Some(a), Some(b)) = (s.start_ms, now_on.and_then(|now| now.start_ms))
        && a >= b
    {
        return false;
    }
    match s.end_ms {
        Some(end) => {
            now_ms >= end + READY_AFTER_END_MS && (s.state != State::Missing || now_ms < end + GIVE_UP_AFTER_END_MS)
        }
        None => false,
    }
}

/// The best time in each sector, of the drivers who have all three.
fn best_sectors(laps: &BTreeMap<String, Vec<crate::laps::LapRecord>>) -> BestSectors {
    laps.iter()
        .filter_map(|(number, laps)| {
            let best = |i: usize| laps.iter().filter_map(|lap| lap.sectors[i]).min_by(f64::total_cmp);
            Some((number.clone(), [best(0)?, best(1)?, best(2)?]))
        })
        .collect()
}

/// Fetches one session and fills it in. `Err`: try again later.
async fn fill(openf1: &OpenF1, s: &mut Session, fuel: f64) -> Result<(), String> {
    let k = s.key;
    let stints = openf1.get(&format!("stints?session_key={k}")).await?;
    let laps = openf1.get(&format!("laps?session_key={k}")).await?;
    if laps.as_array().is_none_or(Vec::is_empty) {
        s.state = State::Missing;
        return Ok(());
    }
    let control = openf1.get(&format!("race_control?session_key={k}")).await?;
    let drivers = openf1.get(&format!("drivers?session_key={k}")).await?;
    let mut per_driver: BTreeMap<String, Vec<crate::laps::LapRecord>> = BTreeMap::new();
    for (number, record) in openf1::records(&laps, &stints, &control) {
        per_driver.entry(number).or_default().push(record);
    }
    s.best_sectors = Some(best_sectors(&per_driver));
    let practice = s.kind == Kind::Practice;
    s.runs = per_driver
        .iter()
        .filter(|_| practice)
        .map(|(number, list)| {
            let mut refs: Vec<&crate::laps::LapRecord> = list.iter().collect();
            refs.sort_by_key(|r| r.lap);
            (number.clone(), weekend::find_runs(&s.name, &refs, fuel))
        })
        .filter(|(_, runs)| !runs.is_empty())
        .collect();
    s.drivers = parse_drivers(&drivers);
    s.state = State::Archive;
    Ok(())
}

/// Remembers the best sectors of the practice or qualifying session that is on now.
pub fn watch(w: &SharedWeekend, meeting: u64, key: u64, start_ms: i64, quali: &Quali) {
    let best_sectors = quali
        .cars
        .iter()
        .chain(&quali.out)
        .filter_map(|car| match car.best_sectors {
            [Some(a), Some(b), Some(c)] => Some((car.number.clone(), [a, b, c])),
            _ => None,
        })
        .collect();
    let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
    inner.load_once();
    inner.unsaved |= inner.store.watch(Watched { meeting, key, start_ms, best_sectors });
    if inner.unsaved && inner.last_save.is_none_or(|at| at.elapsed() >= SAVE_EVERY) {
        save(&inner.store);
        inner.unsaved = false;
        inner.last_save = Some(Instant::now());
    }
}

/// Every measurement: loads the file the first time and, if needed, starts fetching in the
/// background.
pub fn tick(w: &SharedWeekend, openf1: &OpenF1, meeting: u64, current: u64, now_ms: i64, active: bool) {
    let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
    inner.load_once();
    if !active || inner.in_flight || !wanted(&inner.store, meeting, current, now_ms) {
        return;
    }
    if let Some((m, at)) = inner.last_attempt
        && m == meeting
        && at.elapsed() < RETRY
    {
        return;
    }
    inner.in_flight = true;
    inner.last_attempt = Some((meeting, Instant::now()));
    drop(inner);
    let (w, openf1) = (w.clone(), openf1.clone());
    tokio::spawn(async move {
        let result = run(&w, &openf1, meeting, current, now_ms).await;
        let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
        inner.in_flight = false;
        if let Err(reason) = result {
            eprintln!("[companion] cannot get the weekend from OpenF1: {reason}");
        }
        save(&inner.store);
    });
}

async fn run(w: &SharedWeekend, openf1: &OpenF1, meeting: u64, current: u64, now_ms: i64) -> Result<(), String> {
    let list = parse_sessions(&openf1.get(&format!("sessions?meeting_key={meeting}")).await?);
    if list.is_empty() {
        return Ok(());
    }
    let todo: Vec<Session> = {
        let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
        inner.store.set_sessions(meeting, list);
        let now_on = inner.store.sessions.iter().find(|s| s.key == current);
        inner.store.sessions.iter().filter(|s| fetchable(s, current, now_on, now_ms)).cloned().collect()
    };
    for mut s in todo {
        fill(openf1, &mut s, crate::tyres::FUEL_S_PER_LAP).await?;
        let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
        if inner.store.meeting == Some(meeting)
            && let Some(slot) = inner.store.session_mut(s.key)
        {
            *slot = s;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn openf1_times_become_utc_milliseconds() {
        assert_eq!(utc_ms("2026-08-23T13:00:00+00:00"), Some(1_787_490_000_000));
        assert_eq!(utc_ms("2026-08-23T15:00:00+02:00"), Some(1_787_490_000_000));
        assert_eq!(utc_ms("2026-08-23T13:00:00Z"), Some(1_787_490_000_000));
        assert_eq!(utc_ms("2026-08-23T13:00:00"), Some(1_787_490_000_000));
        assert_eq!(utc_ms("nonsense"), None);
    }

    #[test]
    fn a_damaged_date_with_a_wide_character_is_refused_without_crashing() {
        // Byte 19 falls in the middle of the "é" here.
        assert_eq!(utc_ms("2026-12-04T09:30:0é+00:00"), None);
        assert_eq!(utc_ms("ééééééééééééé"), None);
    }

    #[test]
    fn sessions_and_drivers_are_read() {
        let s = parse_sessions(&json!([
            { "session_key": 9, "session_name": "Practice 1", "date_start": "2026-08-21T10:30:00+00:00", "date_end": "2026-08-21T11:30:00+00:00" },
            { "session_key": 10, "session_name": "Sprint Qualifying" },
            { "session_name": "no key" }
        ]));
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].kind, Kind::Practice);
        assert_eq!(s[0].end_ms.unwrap() - s[0].start_ms.unwrap(), 3_600_000);
        assert_eq!(s[1].kind, Kind::Qualifying);

        let d = parse_drivers(&json!([{ "driver_number": 44, "name_acronym": "HAM", "first_name": "Lewis",
            "last_name": "Hamilton", "team_name": "Ferrari", "team_colour": "E8002D" }]));
        assert_eq!(
            d["44"],
            Driver {
                tla: "HAM".into(),
                name: "Lewis Hamilton".into(),
                team: "Ferrari".into(),
                colour: "E8002D".into()
            }
        );
    }

    #[test]
    fn only_earlier_finished_sessions_are_fetched() {
        let hour = 3_600_000;
        let mut store = Store::default();
        store.set_sessions(
            1,
            parse_sessions(&json!([
                { "session_key": 9, "session_name": "Practice 1", "date_start": "2026-08-21T10:30:00Z", "date_end": "2026-08-21T11:30:00Z" },
                { "session_key": 10, "session_name": "Practice 2", "date_start": "2026-08-21T14:00:00Z", "date_end": "2026-08-21T15:00:00Z" },
                { "session_key": 11, "session_name": "Practice 3", "date_start": "2026-08-22T10:30:00Z", "date_end": "2026-08-22T11:30:00Z" }
            ])),
        );
        let fp1_end = utc_ms("2026-08-21T11:30:00Z").unwrap();
        // During FP2, just after FP1: keep waiting for the archive.
        assert!(!wanted(&store, 1, 10, fp1_end + 10 * 60_000));
        assert!(wanted(&store, 1, 10, fp1_end + hour));
        // Different weekend: always the list first.
        assert!(wanted(&store, 2, 10, fp1_end));
        store.session_mut(9).unwrap().state = State::Archive;
        // Stored by an older Companion, without the best sectors: once more.
        assert!(wanted(&store, 1, 10, fp1_end + 48 * hour));
        store.session_mut(9).unwrap().best_sectors = Some(BestSectors::new());
        // FP3 starts after FP2: do not fetch it in a replay of FP2 (spoilers).
        assert!(!wanted(&store, 1, 10, fp1_end + 48 * hour));
        // Nothing in the archive: stop trying after 6 hours.
        store.session_mut(9).unwrap().state = State::Missing;
        assert!(wanted(&store, 1, 10, fp1_end + 2 * hour));
        assert!(!wanted(&store, 1, 10, fp1_end + 7 * hour));
        // A qualifying session has no long runs: only fetched before another one.
        let mut store = Store::default();
        store.set_sessions(
            1,
            parse_sessions(&json!([
                { "session_key": 12, "session_name": "Qualifying", "date_start": "2026-08-22T14:00:00Z", "date_end": "2026-08-22T15:00:00Z" },
                { "session_key": 13, "session_name": "Race", "date_start": "2026-08-23T13:00:00Z", "date_end": "2026-08-23T15:00:00Z" }
            ])),
        );
        assert!(!wanted(&store, 1, 13, utc_ms("2026-08-22T15:00:00Z").unwrap() + 2 * hour));
        store.session_mut(13).unwrap().kind = Kind::Qualifying;
        assert!(wanted(&store, 1, 13, utc_ms("2026-08-22T15:00:00Z").unwrap() + 2 * hour));
    }

    /// Real OpenF1 data (network): `cargo test --lib real_weekend -- --ignored --nocapture`.
    /// `COMPANION_MEETING` chooses the weekend; the latest by default.
    #[tokio::test]
    #[ignore]
    async fn real_weekend_from_openf1() {
        let openf1 = OpenF1::shared();
        let meeting = std::env::var("COMPANION_MEETING").unwrap_or_else(|_| "latest".into());
        let rows = openf1.get(&format!("sessions?meeting_key={meeting}")).await.unwrap();
        let meeting = rows[0]["meeting_key"].as_u64().expect("meeting");
        let list = parse_sessions(&rows);
        let last = list.iter().max_by_key(|s| s.start_ms).unwrap().clone();
        let w: SharedWeekend = Arc::new(Mutex::new(Inner { loaded: true, ..Default::default() }));
        let now = last.end_ms.unwrap() + 2 * 3_600_000;
        run(&w, &openf1, meeting, last.key, now).await.unwrap();
        let inner = w.lock().unwrap();
        let mut total = 0;
        for s in &inner.store.sessions {
            let laps: usize = s.runs.values().flatten().map(|r| r.laps.len()).sum();
            println!(
                "{:<18} {:?} drivers {:>2} runs {:>2} ({laps} laps)",
                s.name,
                s.state,
                s.drivers.len(),
                s.runs.values().map(Vec::len).sum::<usize>()
            );
            if s.kind == Kind::Practice {
                total += s.runs.len();
                assert!(s.best_sectors.as_ref().is_some_and(|best| best.len() > 10), "best sectors of {}", s.name);
                let mut best: Vec<(f64, String, &weekend::LongRun)> =
                    s.runs.iter().flat_map(|(n, runs)| runs.iter().map(move |r| (r.average, n.clone(), r))).collect();
                best.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (avg, n, r) in best.iter().take(5) {
                    let tla = s.drivers.get(n).map(|d| d.tla.as_str()).unwrap_or("?");
                    println!(
                        "    {tla:<4} {:<7} {:>2}/{:<2} laps  avg {avg:.3}  wear {:?}",
                        r.compound,
                        r.count,
                        r.laps.len(),
                        r.wear.map(|w| (w * 1000.0).round() / 1000.0)
                    );
                }
            }
        }
        let board = weekend::board(&inner.store, None, crate::tyres::FUEL_S_PER_LAP, now);
        println!(
            "board: {} drivers, sessions {:?}",
            board.drivers.len(),
            board.sessions.iter().map(|s| (&s.name, s.runs)).collect::<Vec<_>>()
        );
        assert!(total > 0, "no long runs found");
    }
}
