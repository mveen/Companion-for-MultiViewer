//! Haalt de eerdere sessies van het weekend bij OpenF1 (api.openf1.org, open source)
//! voor het weekendgeheugen (`weekend`), en bewaart ze op schijf zodat het niet
//! opnieuw hoeft.
//!
//! Per weekend hooguit één lijst sessies en per sessie: bij een vrije training ronden,
//! stints, race control en coureurs (vier verzoeken), anders alleen de stints (voor de
//! bandensets). Samen ongeveer 15 verzoeken per weekend, 0,4 s uit elkaar (OpenF1 staat
//! 3 per seconde en 30 per minuut toe). Alleen als er een overlay open is.
//!
//! Wat we sturen: alleen het nummer van het weekend en van de sessies. Geen gegevens
//! over de gebruiker.

use crate::openf1;
use crate::weekend::{self, Driver, Kind, READY_AFTER_END_MS, SetUse, Session, State, Store};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Tussen twee verzoeken (OpenF1: hooguit 3 per seconde).
const SPACING: Duration = Duration::from_millis(400);
/// Na een poging pas na deze tijd opnieuw (ook als er nog sessies ontbreken).
const RETRY: Duration = Duration::from_secs(5 * 60);
/// Een sessie die zo lang na het einde nog niet in het archief staat, laten we zitten.
const GIVE_UP_AFTER_END_MS: i64 = 6 * 60 * 60 * 1000;

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Waar het weekend op schijf komt; zonder pad bewaren we niets.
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
}

pub type SharedWeekend = Arc<Mutex<Inner>>;

/// "2026-12-04T09:30:00+00:00" of "...Z" → ms sinds 1970 (UTC).
pub fn utc_ms(text: &str) -> Option<i64> {
    let t = text.trim();
    let (local, offset) = if let Some(stripped) = t.strip_suffix('Z') {
        (stripped, "00:00")
    // `split_at_checked`: een kapotte datum met een teken van meer bytes mag de app niet laten crashen.
    } else if let Some((local, offset)) = t.split_at_checked(19).filter(|(_, o)| o.starts_with(['+', '-'])) {
        (local, offset)
    } else {
        (t, "00:00")
    };
    openf1::local_to_utc_ms(local, offset)
}

/// De lijst sessies van `/sessions?meeting_key=`.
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
                sets: BTreeMap::new(),
                drivers: BTreeMap::new(),
            })
        })
        .collect()
}

/// Coureurs uit `/drivers`.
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

/// Stints uit `/stints`, per coureur op volgorde.
pub fn parse_stints(rows: &Value) -> BTreeMap<String, Vec<SetUse>> {
    let mut list: BTreeMap<String, Vec<(u64, SetUse)>> = BTreeMap::new();
    for r in rows.as_array().into_iter().flatten() {
        let (Some(driver), Some(number)) =
            (r.get("driver_number").and_then(Value::as_u64), r.get("stint_number").and_then(Value::as_u64))
        else {
            continue;
        };
        let start = r.get("tyre_age_at_start").and_then(Value::as_u64).map(|a| a as u32);
        let laps = match (r.get("lap_start").and_then(Value::as_u64), r.get("lap_end").and_then(Value::as_u64)) {
            (Some(a), Some(b)) if b >= a => Some((b - a + 1) as u32),
            _ => None,
        };
        let compound = r.get("compound").and_then(Value::as_str).unwrap_or("").trim().to_uppercase();
        list.entry(driver.to_string()).or_default().push((
            number,
            SetUse {
                compound,
                new: start == Some(0),
                age_start: start,
                age_end: match (start, laps) {
                    (Some(s), Some(l)) => Some(s + l),
                    (s, _) => s,
                },
            },
        ));
    }
    list.into_iter()
        .map(|(k, mut v)| {
            v.sort_by_key(|(n, _)| *n);
            (k, v.into_iter().map(|(_, u)| u).collect())
        })
        .collect()
}

/// Moet er iets opgehaald worden? `current`: de sessie van nu (die doet het rondegeheugen).
pub fn wanted(store: &Store, meeting: u64, current: u64, now_ms: i64) -> bool {
    if store.meeting != Some(meeting) || store.sessions.is_empty() {
        return true;
    }
    let current_start = store.sessions.iter().find(|s| s.key == current).and_then(|s| s.start_ms);
    store.sessions.iter().any(|s| fetchable(s, current, current_start, now_ms))
}

fn fetchable(s: &Session, current: u64, current_start: Option<i64>, now_ms: i64) -> bool {
    if s.key == current || s.state == State::Archive {
        return false;
    }
    if let (Some(a), Some(b)) = (s.start_ms, current_start)
        && a >= b
    {
        return false;
    }
    match s.end_ms {
        Some(end) => now_ms >= end + READY_AFTER_END_MS && (s.state == State::Waiting || now_ms < end + GIVE_UP_AFTER_END_MS),
        None => false,
    }
}

async fn get(http: &reqwest::Client, url: &str) -> Result<Value, String> {
    let response = http.get(url).send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    // OpenF1 antwoordt 404 als er (nog) niets is.
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(Value::Array(Vec::new()));
    }
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
    Ok(if body.is_array() { body } else { Value::Array(Vec::new()) })
}

/// Haalt één sessie op en vult hem in. `Err`: later opnieuw proberen.
async fn fill(http: &reqwest::Client, base: &str, s: &mut Session, fuel: f64) -> Result<(), String> {
    let k = s.key;
    tokio::time::sleep(SPACING).await;
    let stints = get(http, &format!("{base}/stints?session_key={k}")).await?;
    let sets = parse_stints(&stints);
    if s.kind != Kind::Practice {
        s.state = if sets.is_empty() { State::Missing } else { State::Archive };
        s.sets = sets;
        return Ok(());
    }
    tokio::time::sleep(SPACING).await;
    let laps = get(http, &format!("{base}/laps?session_key={k}")).await?;
    if laps.as_array().is_none_or(Vec::is_empty) {
        s.state = State::Missing;
        return Ok(());
    }
    tokio::time::sleep(SPACING).await;
    let control = get(http, &format!("{base}/race_control?session_key={k}")).await?;
    tokio::time::sleep(SPACING).await;
    let drivers = get(http, &format!("{base}/drivers?session_key={k}")).await?;
    let mut per_driver: BTreeMap<String, Vec<crate::laps::LapRecord>> = BTreeMap::new();
    for (number, record) in openf1::records(&laps, &stints, &control) {
        per_driver.entry(number).or_default().push(record);
    }
    s.runs = per_driver
        .iter()
        .map(|(number, list)| {
            let mut refs: Vec<&crate::laps::LapRecord> = list.iter().collect();
            refs.sort_by_key(|r| r.lap);
            (number.clone(), weekend::find_runs(&s.name, &refs, fuel))
        })
        .filter(|(_, runs)| !runs.is_empty())
        .collect();
    s.sets = sets;
    s.drivers = parse_drivers(&drivers);
    s.state = State::Archive;
    Ok(())
}

/// Elke meting: laadt het bestand de eerste keer en start zo nodig het ophalen op de achtergrond.
pub fn tick(w: &SharedWeekend, http: &reqwest::Client, base: &str, meeting: u64, current: u64, now_ms: i64, active: bool) {
    let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
    if !inner.loaded {
        inner.store = load();
        inner.loaded = true;
    }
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
    let (w, http, base) = (w.clone(), http.clone(), base.trim_end_matches('/').to_string());
    tokio::spawn(async move {
        let result = run(&w, &http, &base, meeting, current, now_ms).await;
        let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
        inner.in_flight = false;
        if let Err(reason) = result {
            eprintln!("[companion] cannot get the weekend from OpenF1: {reason}");
        }
        save(&inner.store);
    });
}

async fn run(w: &SharedWeekend, http: &reqwest::Client, base: &str, meeting: u64, current: u64, now_ms: i64) -> Result<(), String> {
    let list = parse_sessions(&get(http, &format!("{base}/sessions?meeting_key={meeting}")).await?);
    if list.is_empty() {
        return Ok(());
    }
    let todo: Vec<Session> = {
        let mut inner = w.lock().unwrap_or_else(|e| e.into_inner());
        inner.store.set_sessions(meeting, list);
        let current_start = inner.store.sessions.iter().find(|s| s.key == current).and_then(|s| s.start_ms);
        inner.store.sessions.iter().filter(|s| fetchable(s, current, current_start, now_ms)).cloned().collect()
    };
    for mut s in todo {
        fill(http, base, &mut s, crate::tyres::FUEL_S_PER_LAP).await?;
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
        // Byte 19 valt hier midden in de "é".
        assert_eq!(utc_ms("2026-12-04T09:30:0é+00:00"), None);
        assert_eq!(utc_ms("ééééééééééééé"), None);
    }

    #[test]
    fn sessions_drivers_and_stints_are_read() {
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
        assert_eq!(d["44"], Driver { tla: "HAM".into(), name: "Lewis Hamilton".into(), team: "Ferrari".into(), colour: "E8002D".into() });

        let st = parse_stints(&json!([
            { "driver_number": 44, "stint_number": 2, "lap_start": 8, "lap_end": 20, "compound": "MEDIUM", "tyre_age_at_start": 3 },
            { "driver_number": 44, "stint_number": 1, "lap_start": 1, "lap_end": 4, "compound": "SOFT", "tyre_age_at_start": 0 }
        ]));
        assert_eq!(st["44"][0], SetUse { compound: "SOFT".into(), new: true, age_start: Some(0), age_end: Some(4) });
        assert_eq!(st["44"][1], SetUse { compound: "MEDIUM".into(), new: false, age_start: Some(3), age_end: Some(16) });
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
        // Tijdens VT2, net na VT1: nog wachten op het archief.
        assert!(!wanted(&store, 1, 10, fp1_end + 10 * 60_000));
        assert!(wanted(&store, 1, 10, fp1_end + hour));
        // Ander weekend: altijd eerst de lijst.
        assert!(wanted(&store, 2, 10, fp1_end));
        store.session_mut(9).unwrap().state = State::Archive;
        // VT3 begint na VT2: in een replay van VT2 niet ophalen (spoilers).
        assert!(!wanted(&store, 1, 10, fp1_end + 48 * hour));
        // Niets in het archief: na 6 uur niet meer proberen.
        store.session_mut(9).unwrap().state = State::Missing;
        assert!(wanted(&store, 1, 10, fp1_end + 2 * hour));
        assert!(!wanted(&store, 1, 10, fp1_end + 7 * hour));
    }

    /// Echte OpenF1-data (netwerk): `cargo test --lib real_weekend -- --ignored --nocapture`.
    /// `COMPANION_MEETING` kiest het weekend; standaard het laatste.
    #[tokio::test]
    #[ignore]
    async fn real_weekend_from_openf1() {
        let base = "https://api.openf1.org/v1";
        let http = reqwest::Client::new();
        let meeting = std::env::var("COMPANION_MEETING").unwrap_or_else(|_| "latest".into());
        let rows = get(&http, &format!("{base}/sessions?meeting_key={meeting}")).await.unwrap();
        let meeting = rows[0]["meeting_key"].as_u64().expect("meeting");
        let list = parse_sessions(&rows);
        let last = list.iter().max_by_key(|s| s.start_ms).unwrap().clone();
        let w: SharedWeekend = Arc::new(Mutex::new(Inner { loaded: true, ..Default::default() }));
        let now = last.end_ms.unwrap() + 2 * 3_600_000;
        run(&w, &http, base, meeting, last.key, now).await.unwrap();
        let inner = w.lock().unwrap();
        let mut total = 0;
        for s in &inner.store.sessions {
            let laps: usize = s.runs.values().flatten().map(|r| r.laps.len()).sum();
            println!("{:<18} {:?} drivers {:>2} runs {:>2} ({laps} laps) sets {:>2}", s.name, s.state, s.drivers.len(),
                s.runs.values().map(Vec::len).sum::<usize>(), s.sets.len());
            if s.kind == Kind::Practice {
                total += s.runs.len();
                let mut best: Vec<(f64, String, &weekend::LongRun)> = s.runs.iter().flat_map(|(n, runs)| runs.iter().map(move |r| (r.average, n.clone(), r))).collect();
                best.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (avg, n, r) in best.iter().take(5) {
                    let tla = s.drivers.get(n).map(|d| d.tla.as_str()).unwrap_or("?");
                    println!("    {tla:<4} {:<7} {:>2}/{:<2} laps  avg {avg:.3}  wear {:?}", r.compound, r.count, r.laps.len(), r.wear.map(|w| (w * 1000.0).round() / 1000.0));
                }
            }
        }
        let board = weekend::board(&inner.store, None, crate::tyres::FUEL_S_PER_LAP, now);
        println!("board: {} drivers, sessions {:?}", board.drivers.len(), board.sessions.iter().map(|s| (&s.name, s.runs)).collect::<Vec<_>>());
        assert!(total > 0, "no long runs found");
    }
}
