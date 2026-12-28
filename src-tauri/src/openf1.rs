//! Lap times from the OpenF1 archive (api.openf1.org, open source), for replays. MultiViewer
//! only gives the last lap time; if you jump forward, the laps in between are missing. OpenF1
//! has them, free from about 30 minutes after the session. We only ask for them in a replay
//! and only if laps are missing: usually three requests per session, at most five if OpenF1
//! knows it under another number.
//!
//! Every question of the app goes through `OpenF1`, also those for the weekend and the
//! spoiler-free jump, so that together they stay within what OpenF1 allows.
//!
//! What we send: only the session number (or year, circuit and session name). No data about
//! the user.

use crate::common::http_client;
use crate::laps::{LapRecord, Source};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const DEFAULT_URL: &str = "https://api.openf1.org/v1";
/// For the answer to one question; waiting for a turn does not count.
const TIMEOUT: Duration = Duration::from_secs(15);
/// Between the start of two questions. OpenF1 allows 3 per second; this leaves room for one that
/// takes longer to get there than the next.
const SPACING: Duration = Duration::from_millis(500);
/// A question that fails for a passing reason is asked once more after this time.
const SECOND_TRY: Duration = Duration::from_secs(2);
/// We expect the archive this long after the planned end of the session.
const READY_AFTER_END_MS: i64 = 60 * 60 * 1000;

/// A session in OpenF1 terms.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionRef {
    pub key: Option<u64>,
    pub year: Option<i32>,
    pub circuit_key: Option<u64>,
    pub name: String,
}

pub fn session_ref(state: &Value) -> Option<SessionRef> {
    let info = state.get("SessionInfo")?;
    let key = match info.get("Key") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    };
    let year = info.get("StartDate").and_then(Value::as_str).and_then(|d| d.get(..4)).and_then(|y| y.parse().ok());
    let circuit_key = info.pointer("/Meeting/Circuit/Key").and_then(Value::as_u64);
    let name = info.get("Name").and_then(Value::as_str).unwrap_or("").to_string();
    (key.is_some() || (year.is_some() && circuit_key.is_some() && !name.is_empty())).then_some(SessionRef {
        key,
        year,
        circuit_key,
        name,
    })
}

/// Has the session been over for an hour (planned end)? Then it is a replay and it is in the
/// archive. So we never ask for the laps of a session that is live.
pub fn archive_ready(state: &Value, now_ms: i64) -> bool {
    let info = state.get("SessionInfo");
    let end = info.and_then(|i| i.get("EndDate")).and_then(Value::as_str);
    let offset = info.and_then(|i| i.get("GmtOffset")).and_then(Value::as_str).unwrap_or("00:00:00");
    match end.and_then(|e| local_to_utc_ms(e, offset)) {
        Some(end_ms) => now_ms > end_ms + READY_AFTER_END_MS,
        None => false,
    }
}

/// "2026-08-23T17:00:00" local time with offset "02:00:00" → ms since 1970 (UTC).
pub(crate) fn local_to_utc_ms(local: &str, offset: &str) -> Option<i64> {
    let (date, time) = local.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>());
    let (y, m, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut t = time.split(':').map(|p| p.split('.').next().unwrap_or("0").parse::<i64>());
    let (hh, mm, ss) = (t.next()?.ok()?, t.next()?.ok()?, t.next().unwrap_or(Ok(0)).ok()?);
    let (sign, off) = match offset.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, offset.trim_start_matches('+')),
    };
    let mut o = off.split(':').map(|p| p.parse::<i64>());
    let (oh, om) = (o.next()?.ok()?, o.next().unwrap_or(Ok(0)).ok()?);
    let days = days_from_civil(y, m, day);
    let local_s = days * 86_400 + hh * 3600 + mm * 60 + ss;
    Some((local_s - sign * (oh * 3600 + om * 60)) * 1000)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Laps under Safety Car, VSC or red flag, from `/race_control`.
pub fn neutral_laps(rows: &Value) -> BTreeSet<u32> {
    let mut laps = BTreeSet::new();
    let mut from: Option<u32> = None;
    let mut last = 0;
    for r in rows.as_array().into_iter().flatten() {
        let Some(lap) = r.get("lap_number").and_then(Value::as_u64).map(|l| l as u32) else { continue };
        last = last.max(lap);
        let m = r.get("message").and_then(Value::as_str).unwrap_or("").to_uppercase();
        let flag = r.get("flag").and_then(Value::as_str).unwrap_or("");
        // Older seasons write "VIRTUAL SAFETY CAR DEPLOYED", 2026 "VSC DEPLOYED".
        if m.contains("SAFETY CAR DEPLOYED") || m.contains("VSC DEPLOYED") || flag == "RED" {
            from.get_or_insert(lap);
        }
        let ends = m.contains("SAFETY CAR IN THIS LAP")
            || m.contains("SAFETY CAR ENDING")
            || m.contains("VSC ENDING")
            || m.contains("RESUME")
            || m.contains("RESTART")
            || (flag == "GREEN" && from.is_some() && m.contains("TRACK CLEAR"));
        if ends && let Some(start) = from.take() {
            laps.extend(start..=lap);
        }
    }
    // Still going on at the end: the race finished that way.
    if let Some(start) = from {
        laps.extend(start..=last);
    }
    laps
}

struct ArchiveStint {
    number: u32,
    start: u32,
    end: Option<u32>,
    compound: String,
    age_at_start: Option<u32>,
}

/// Makes laps for the lap memory from `/laps`, `/stints` and `/race_control`.
pub fn records(laps: &Value, stint_rows: &Value, control: &Value) -> Vec<(String, LapRecord)> {
    let neutral = neutral_laps(control);
    let mut stints: BTreeMap<String, Vec<ArchiveStint>> = BTreeMap::new();
    for s in stint_rows.as_array().into_iter().flatten() {
        let (Some(driver), Some(number), Some(start)) = (
            s.get("driver_number").and_then(Value::as_u64),
            s.get("stint_number").and_then(Value::as_u64),
            s.get("lap_start").and_then(Value::as_u64),
        ) else {
            continue;
        };
        stints.entry(driver.to_string()).or_default().push(ArchiveStint {
            number: number as u32,
            start: start as u32,
            end: s.get("lap_end").and_then(Value::as_u64).map(|e| e as u32),
            compound: s.get("compound").and_then(Value::as_str).unwrap_or("").to_uppercase(),
            age_at_start: s.get("tyre_age_at_start").and_then(Value::as_u64).map(|a| a as u32),
        });
    }
    for list in stints.values_mut() {
        list.sort_by_key(|s| s.number);
    }
    let mut out = Vec::new();
    for l in laps.as_array().into_iter().flatten() {
        let (Some(driver), Some(lap)) =
            (l.get("driver_number").and_then(Value::as_u64), l.get("lap_number").and_then(Value::as_u64))
        else {
            continue;
        };
        let (driver, lap) = (driver.to_string(), lap as u32);
        let list = stints.get(&driver);
        let stint = list.and_then(|v| v.iter().find(|s| s.start <= lap && s.end.is_none_or(|e| lap <= e)));
        // Last lap of a stint that is followed by another one: the in lap.
        let pit_in =
            stint.is_some_and(|s| s.end == Some(lap) && list.is_some_and(|v| v.iter().any(|o| o.number > s.number)));
        let sector = |k: &str| l.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0);
        let time = l.get("lap_duration").and_then(Value::as_f64).filter(|v| *v > 0.0);
        let start = l.get("date_start").and_then(Value::as_str).and_then(crate::weekend_fetch::utc_ms);
        out.push((
            driver,
            LapRecord {
                lap,
                time,
                sectors: [sector("duration_sector_1"), sector("duration_sector_2"), sector("duration_sector_3")],
                compound: stint.map(|s| s.compound.clone()).unwrap_or_default(),
                new: stint.and_then(|s| s.age_at_start).map(|a| a == 0),
                stint: stint.map(|s| s.number.saturating_sub(1) as usize),
                tyre_age: stint.and_then(|s| s.age_at_start.map(|a| a + lap + 1 - s.start)),
                position: None,
                interval: None,
                pit_in,
                pit_out: l.get("is_pit_out_lap").and_then(Value::as_bool).unwrap_or(false),
                neutralised: neutral.contains(&lap),
                yellow: false,
                source: Source::Archive,
                end_ms: start.zip(time).map(|(start, time)| start + (time * 1000.0) as i64),
            },
        ));
    }
    out
}

/// Hands out turns with some time in between, in the order in which they are asked for.
#[derive(Debug, Default)]
struct Turns {
    next: Mutex<Option<Instant>>,
}

impl Turns {
    /// Takes the next turn; gives how long to wait for it. Does not wait itself.
    fn take(&self, now: Instant, spacing: Duration) -> Duration {
        let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        let turn = next.map_or(now, |n| n.max(now));
        *next = Some(turn + spacing);
        turn - now
    }
}

struct Failure {
    reason: String,
    /// Can be over in a moment; a refusal is not.
    passing: bool,
}

impl Failure {
    fn connection(e: reqwest::Error) -> Failure {
        Failure { reason: e.to_string(), passing: true }
    }
}

/// The one way to OpenF1. Copies share their turns. Waiting happens in the task that asks, so
/// always ask in the background and never in the polling loop.
#[derive(Clone)]
pub struct OpenF1 {
    http: reqwest::Client,
    base: String,
    timeout: Duration,
    spacing: Duration,
    second_try: Option<Duration>,
    turns: Arc<Turns>,
}

impl OpenF1 {
    /// The one that the whole app shares: `COMPANION_OPENF1_URL` or the real address.
    pub fn shared() -> OpenF1 {
        static SHARED: OnceLock<OpenF1> = OnceLock::new();
        SHARED
            .get_or_init(|| {
                OpenF1::new(&std::env::var("COMPANION_OPENF1_URL").unwrap_or_else(|_| DEFAULT_URL.to_string()))
            })
            .clone()
    }

    /// One with turns of its own (tests).
    pub fn new(base: &str) -> OpenF1 {
        OpenF1 {
            http: http_client(TIMEOUT),
            base: base.trim_end_matches('/').to_string(),
            timeout: TIMEOUT,
            spacing: SPACING,
            second_try: Some(SECOND_TRY),
            turns: Arc::default(),
        }
    }

    /// For when someone is waiting for the answer: the same turns, but giving up after `timeout`
    /// and without a second try.
    pub fn impatient(self, timeout: Duration) -> OpenF1 {
        OpenF1 { timeout, second_try: None, ..self }
    }

    /// A shorter wait before the second try (tests).
    pub fn with_second_try(self, wait: Duration) -> OpenF1 {
        OpenF1 { second_try: Some(wait), ..self }
    }

    /// Less time between two questions, so that a test does not have to wait.
    pub fn with_spacing(self, spacing: Duration) -> OpenF1 {
        OpenF1 { spacing, ..self }
    }

    /// Asks one question, such as `laps?session_key=1`, when it is its turn. One hiccup must not
    /// cost the minutes that the callers wait after an error.
    pub(crate) async fn get(&self, question: &str) -> Result<Value, String> {
        match (self.ask(question).await, self.second_try) {
            (Err(e), Some(wait)) if e.passing => {
                tokio::time::sleep(wait).await;
                self.ask(question).await
            }
            (answer, _) => answer,
        }
        .map_err(|e| e.reason)
    }

    async fn ask(&self, question: &str) -> Result<Value, Failure> {
        tokio::time::sleep(self.turns.take(Instant::now(), self.spacing)).await;
        let request = self.http.get(format!("{}/{question}", self.base)).timeout(self.timeout);
        let response = request.send().await.map_err(Failure::connection)?;
        let status = response.status();
        // OpenF1 answers 404 if there is nothing (yet).
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(Value::Array(Vec::new()));
        }
        if !status.is_success() {
            let passing = status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS;
            return Err(Failure { reason: format!("HTTP {status}"), passing });
        }
        let body: Value = response.json().await.map_err(Failure::connection)?;
        Ok(if body.is_array() { body } else { Value::Array(Vec::new()) })
    }
}

fn is_empty(v: &Value) -> bool {
    v.as_array().is_none_or(Vec::is_empty)
}

/// All race control messages of a session (for spoiler-free jumping, timeline.rs). If
/// MultiViewer's session number does not work, we search by year, circuit and name.
pub async fn race_control(openf1: &OpenF1, session: &SessionRef) -> Result<Value, String> {
    let mut rows = Value::Array(Vec::new());
    if let Some(k) = session.key {
        rows = openf1.get(&format!("race_control?session_key={k}")).await?;
    }
    if is_empty(&rows)
        && let (Some(year), Some(circuit)) = (session.year, session.circuit_key)
        && !session.name.is_empty()
    {
        let name: String = session.name.chars().map(|c| if c == ' ' { '+' } else { c }).collect();
        let found = openf1.get(&format!("sessions?year={year}&circuit_key={circuit}&session_name={name}")).await?;
        let other = found.as_array().and_then(|a| a.first()).and_then(|s| s.get("session_key")).and_then(Value::as_u64);
        if let Some(k) = other.filter(|k| Some(*k) != session.key) {
            rows = openf1.get(&format!("race_control?session_key={k}")).await?;
        }
    }
    Ok(rows)
}

/// Fetches the laps of a session. `Ok(vec![])`: nothing in the archive (yet).
pub async fn fetch(openf1: &OpenF1, session: &SessionRef) -> Result<Vec<(String, LapRecord)>, String> {
    let mut key = session.key;
    let mut laps = Value::Array(Vec::new());
    if let Some(k) = key {
        laps = openf1.get(&format!("laps?session_key={k}")).await?;
    }
    // Different number at OpenF1: look up the session by year, circuit and name.
    if is_empty(&laps)
        && let (Some(year), Some(circuit)) = (session.year, session.circuit_key)
        && !session.name.is_empty()
    {
        let name: String = session.name.chars().map(|c| if c == ' ' { '+' } else { c }).collect();
        let found = openf1.get(&format!("sessions?year={year}&circuit_key={circuit}&session_name={name}")).await?;
        let other = found.as_array().and_then(|a| a.first()).and_then(|s| s.get("session_key")).and_then(Value::as_u64);
        if other.is_some() && other != key {
            key = other;
            laps = openf1.get(&format!("laps?session_key={}", key.unwrap_or_default())).await?;
        }
    }
    let Some(k) = key else { return Ok(Vec::new()) };
    if is_empty(&laps) {
        return Ok(Vec::new());
    }
    let stints = openf1.get(&format!("stints?session_key={k}")).await?;
    let control = openf1.get(&format!("race_control?session_key={k}")).await?;
    Ok(records(&laps, &stints, &control))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn everyone_waits_for_the_same_turns() {
        let turns = Turns::default();
        let start = Instant::now();
        let ms = Duration::from_millis;
        let take = |at: u64| turns.take(start + ms(at), ms(500));
        // Three questions at the same moment, one shortly after, and one when it has long been quiet.
        assert_eq!([take(0), take(0), take(0)], [ms(0), ms(500), ms(1000)]);
        assert_eq!(take(700), ms(800));
        assert_eq!(take(9000), ms(0));
        // Time without questions is not saved up.
        assert_eq!(take(9100), ms(400));
    }

    #[test]
    fn openf1_never_gets_more_than_three_questions_in_a_second() {
        assert!(SPACING * 3 > Duration::from_secs(1));
    }

    #[test]
    fn laps_become_records_with_tyres_and_pit_laps() {
        let laps = json!([
            { "driver_number": 16, "lap_number": 1, "lap_duration": null, "is_pit_out_lap": false },
            { "driver_number": 16, "lap_number": 2, "lap_duration": 81.234, "date_start": "2026-08-23T13:00:00.500000+00:00", "duration_sector_1": 30.1,
              "duration_sector_2": 25.0, "duration_sector_3": 26.134, "is_pit_out_lap": false },
            { "driver_number": 16, "lap_number": 3, "lap_duration": 99.0, "is_pit_out_lap": false },
            { "driver_number": 16, "lap_number": 4, "lap_duration": 102.0, "is_pit_out_lap": true },
            { "driver_number": 16, "lap_number": 5, "lap_duration": 80.0, "is_pit_out_lap": false }
        ]);
        let stints = json!([
            { "driver_number": 16, "stint_number": 1, "lap_start": 1, "lap_end": 3, "compound": "MEDIUM", "tyre_age_at_start": 0 },
            { "driver_number": 16, "stint_number": 2, "lap_start": 4, "lap_end": 5, "compound": "HARD", "tyre_age_at_start": 3 }
        ]);
        let control = json!([
            { "lap_number": 5, "message": "VSC DEPLOYED", "flag": null },
            { "lap_number": 5, "message": "VSC ENDING", "flag": null }
        ]);
        let r = records(&laps, &stints, &control);
        assert_eq!(r.len(), 5);
        let get = |lap: u32| &r.iter().find(|(_, x)| x.lap == lap).unwrap().1;
        assert_eq!(r[0].0, "16");
        assert_eq!(get(1).time, None);
        assert_eq!(get(2).time, Some(81.234));
        assert_eq!(get(2).end_ms.map(|at| at % 100_000), Some(81_234));
        assert_eq!(get(2).sectors, [Some(30.1), Some(25.0), Some(26.134)]);
        assert_eq!(get(2).compound, "MEDIUM");
        assert_eq!(get(2).stint, Some(0));
        assert_eq!(get(2).new, Some(true));
        assert_eq!(get(2).tyre_age, Some(2));
        assert!(get(2).clean());
        assert!(get(3).pit_in, "last lap of stint 1");
        assert!(get(4).pit_out);
        assert_eq!(get(4).stint, Some(1));
        assert_eq!(get(4).new, Some(false));
        assert_eq!(get(4).tyre_age, Some(4));
        assert!(!get(5).pit_in, "last stint: no in lap");
        assert!(get(5).neutralised);
    }

    #[test]
    fn safety_car_periods_cover_every_lap_in_between() {
        let rows = json!([
            { "lap_number": 10, "message": "SAFETY CAR DEPLOYED", "flag": null },
            { "lap_number": 13, "message": "SAFETY CAR IN THIS LAP", "flag": null },
            { "lap_number": 30, "message": "RED FLAG", "flag": "RED" },
            { "lap_number": 31, "message": "RACE WILL RESUME", "flag": null },
            { "lap_number": null, "message": "SAFETY CAR DEPLOYED", "flag": null }
        ]);
        let laps: Vec<u32> = neutral_laps(&rows).into_iter().collect();
        assert_eq!(laps, vec![10, 11, 12, 13, 30, 31]);
    }

    #[test]
    fn the_archive_is_only_asked_an_hour_after_the_session() {
        let state = json!({ "SessionInfo": { "EndDate": "2026-08-23T17:00:00", "GmtOffset": "02:00:00" } });
        // 17:00 in Zandvoort = 15:00 UTC.
        let end = local_to_utc_ms("2026-08-23T15:00:00", "00:00:00").unwrap();
        assert_eq!(end, 1_787_497_200_000);
        assert!(!archive_ready(&state, end + 30 * 60 * 1000));
        assert!(archive_ready(&state, end + 61 * 60 * 1000));
        let west = json!({ "SessionInfo": { "EndDate": "2026-06-14T16:00:00", "GmtOffset": "-04:00:00" } });
        let west_end = local_to_utc_ms("2026-06-14T20:00:00", "00:00:00").unwrap();
        assert!(!archive_ready(&west, west_end + 59 * 60 * 1000));
        assert!(archive_ready(&west, west_end + 61 * 60 * 1000));
        assert!(!archive_ready(&json!({}), end * 2));
    }

    #[test]
    fn the_session_is_named_by_key_or_by_year_circuit_and_name() {
        let state = json!({ "SessionInfo": { "Key": 11353, "Name": "Race", "StartDate": "2026-08-23T15:00:00",
            "Meeting": { "Circuit": { "Key": 55 } } } });
        let s = session_ref(&state).unwrap();
        assert_eq!(s, SessionRef { key: Some(11353), year: Some(2026), circuit_key: Some(55), name: "Race".into() });
        assert!(session_ref(&json!({ "SessionInfo": { "Name": "Race" } })).is_none());
    }

    #[test]
    fn a_race_that_ends_behind_the_safety_car_is_neutral_to_the_flag() {
        let rows = json!([
            { "lap_number": 50, "message": "SAFETY CAR DEPLOYED", "flag": null },
            { "lap_number": 53, "message": "CHEQUERED FLAG", "flag": "CHEQUERED" }
        ]);
        assert_eq!(neutral_laps(&rows).into_iter().collect::<Vec<u32>>(), [50, 51, 52, 53]);
    }
}
