//! Rondetijden uit het archief van OpenF1 (api.openf1.org, open source), voor replays.
//! MultiViewer geeft alleen de laatste rondetijd; spring je vooruit, dan ontbreken de
//! ronden ertussen. OpenF1 heeft ze, gratis vanaf ongeveer 30 minuten na de sessie.
//! We vragen het alleen bij een replay en alleen als er ronden ontbreken: hooguit
//! vier verzoeken per sessie (OpenF1 staat er 3 per seconde toe).
//!
//! Wat we sturen: alleen het sessienummer (of jaar, baan en sessienaam). Geen
//! gegevens over de gebruiker.

use crate::laps::{LapRecord, Source};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

pub const DEFAULT_URL: &str = "https://api.openf1.org/v1";
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// Tussen twee verzoeken (OpenF1: hooguit 3 per seconde).
const SPACING: Duration = Duration::from_millis(400);
/// Zo lang na het geplande einde van de sessie verwachten we het archief.
const READY_AFTER_END_MS: i64 = 60 * 60 * 1000;

/// Een sessie in OpenF1-termen.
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

/// Is de sessie al een uur voorbij (gepland einde)? Dan is het een replay en staat
/// ze in het archief. Tijdens een live sessie vragen we OpenF1 dus nooit.
pub fn archive_ready(state: &Value, now_ms: i64) -> bool {
    let info = state.get("SessionInfo");
    let end = info.and_then(|i| i.get("EndDate")).and_then(Value::as_str);
    let offset = info.and_then(|i| i.get("GmtOffset")).and_then(Value::as_str).unwrap_or("00:00:00");
    match end.and_then(|e| local_to_utc_ms(e, offset)) {
        Some(end_ms) => now_ms > end_ms + READY_AFTER_END_MS,
        None => false,
    }
}

/// "2026-08-23T17:00:00" plaatselijke tijd met verschuiving "02:00:00" → ms sinds 1970 (UTC).
fn local_to_utc_ms(local: &str, offset: &str) -> Option<i64> {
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

/// Dagen sinds 1970-01-01 (algoritme van Howard Hinnant).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Ronden onder Safety Car, VSC of rode vlag, uit `/race_control`.
pub fn neutral_laps(rows: &Value) -> BTreeSet<u32> {
    let mut laps = BTreeSet::new();
    let mut from: Option<u32> = None;
    for r in rows.as_array().into_iter().flatten() {
        let Some(lap) = r.get("lap_number").and_then(Value::as_u64).map(|l| l as u32) else { continue };
        let m = r.get("message").and_then(Value::as_str).unwrap_or("").to_uppercase();
        let flag = r.get("flag").and_then(Value::as_str).unwrap_or("");
        // Oudere seizoenen schrijven "VIRTUAL SAFETY CAR DEPLOYED", 2026 "VSC DEPLOYED".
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
    laps
}

struct ArchiveStint {
    number: u32,
    start: u32,
    end: Option<u32>,
    compound: String,
    age_at_start: Option<u32>,
}

/// Maakt rondes voor het rondegeheugen uit `/laps`, `/stints` en `/race_control`.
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
        // Laatste ronde van een stint waarna er nog een komt: de inronde.
        let pit_in = stint.is_some_and(|s| s.end == Some(lap) && list.is_some_and(|v| v.iter().any(|o| o.number > s.number)));
        let sector = |k: &str| l.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0);
        out.push((
            driver,
            LapRecord {
                lap,
                time: l.get("lap_duration").and_then(Value::as_f64).filter(|v| *v > 0.0),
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
            },
        ));
    }
    out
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

fn is_empty(v: &Value) -> bool {
    v.as_array().is_none_or(Vec::is_empty)
}

/// Haalt de ronden van een sessie op. `Ok(vec![])`: (nog) niets in het archief.
pub async fn fetch(http: &reqwest::Client, base: &str, session: &SessionRef) -> Result<Vec<(String, LapRecord)>, String> {
    let base = base.trim_end_matches('/');
    let mut key = session.key;
    let mut laps = Value::Array(Vec::new());
    if let Some(k) = key {
        laps = get(http, &format!("{base}/laps?session_key={k}")).await?;
    }
    // Ander nummer bij OpenF1: zoek de sessie op jaar, baan en naam.
    if is_empty(&laps)
        && let (Some(year), Some(circuit)) = (session.year, session.circuit_key)
        && !session.name.is_empty()
    {
        tokio::time::sleep(SPACING).await;
        let name: String = session.name.chars().map(|c| if c == ' ' { '+' } else { c }).collect();
        let found = get(http, &format!("{base}/sessions?year={year}&circuit_key={circuit}&session_name={name}")).await?;
        let other = found.as_array().and_then(|a| a.first()).and_then(|s| s.get("session_key")).and_then(Value::as_u64);
        if other.is_some() && other != key {
            key = other;
            tokio::time::sleep(SPACING).await;
            laps = get(http, &format!("{base}/laps?session_key={}", key.unwrap_or_default())).await?;
        }
    }
    let Some(k) = key else { return Ok(Vec::new()) };
    if is_empty(&laps) {
        return Ok(Vec::new());
    }
    tokio::time::sleep(SPACING).await;
    let stints = get(http, &format!("{base}/stints?session_key={k}")).await?;
    tokio::time::sleep(SPACING).await;
    let control = get(http, &format!("{base}/race_control?session_key={k}")).await?;
    Ok(records(&laps, &stints, &control))
}

/// De geplande start van de sessie (ms, UTC) uit `SessionInfo`.
pub fn scheduled_start(state: &Value) -> Option<i64> {
    let info = state.get("SessionInfo")?;
    let start = info.get("StartDate").and_then(Value::as_str)?;
    let offset = info.get("GmtOffset").and_then(Value::as_str).unwrap_or("00:00:00");
    local_to_utc_ms(start, offset)
}

/// "2025-11-09T17:03:14.078000+00:00" of "2025-11-09T17:03:14" (UTC) → ms sinds 1970.
pub fn utc_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let text = text.strip_suffix("+00:00").unwrap_or(text);
    crate::crash::utc_seconds(text).map(|s| (s * 1000.0).round() as i64)
}

/// Eén bericht van de wedstrijdleiding: tijd (ms, UTC), categorie en tekst.
pub type ControlLine = (i64, String, String);

/// De berichten van OpenF1 (`race_control`) als `ControlLine`, oudste eerst.
pub fn control_lines(rows: &Value) -> Vec<ControlLine> {
    let mut lines: Vec<ControlLine> = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let at = utc_ms(r.get("date")?.as_str()?)?;
            let category = r.get("category").and_then(Value::as_str).unwrap_or("").to_string();
            Some((at, category, r.get("message")?.as_str()?.to_string()))
        })
        .collect();
    lines.sort_by_key(|l| l.0);
    lines
}

/// Het begin van de sessie volgens de wedstrijdleiding: bij een race het doven van de
/// lichten, niet de opwarmronde.
///
/// - OpenF1 meldt het precies: categorie "SessionStatus", "SESSION STARTED".
/// - De feed van MultiViewer heeft dat bericht niet. Daar is het "GREEN LIGHT - PIT EXIT
///   OPEN" op het moment van de start (zelfde seconde, gezien in São Paulo 2025). Bij een
///   race gaat de pituitgang ook ruim een half uur eerder open (verkenningsronden), dus
///   tellen alleen berichten vanaf vijf minuten vóór de geplande start.
pub fn session_start(lines: &[ControlLine], scheduled: Option<i64>) -> Option<i64> {
    // Nooit ver buiten de geplande sessie (een bericht van een andere dag of sessie).
    let plausible = |at: i64| scheduled.is_none_or(|s| at >= s - 30 * 60_000 && at <= s + 5 * 3_600_000);
    let started = lines
        .iter()
        .find(|(at, category, message)| {
            category.eq_ignore_ascii_case("SessionStatus") && message.to_uppercase().contains("SESSION STARTED") && plausible(*at)
        })
        .map(|l| l.0);
    started.or_else(|| {
        let s = scheduled?;
        lines
            .iter()
            .find(|(at, _, message)| *at >= s - 5 * 60_000 && message.to_uppercase().contains("PIT EXIT OPEN") && plausible(*at))
            .map(|l| l.0)
    })
}

/// De berichten van de wedstrijdleiding van een hele sessie, ook wat in de replay nog
/// moet komen. `Ok(vec![])`: (nog) niets in het archief.
pub async fn race_control(http: &reqwest::Client, base: &str, session: &SessionRef) -> Result<Vec<ControlLine>, String> {
    let base = base.trim_end_matches('/');
    let mut rows = Value::Array(Vec::new());
    if let Some(k) = session.key {
        rows = get(http, &format!("{base}/race_control?session_key={k}")).await?;
    }
    // Ander nummer bij OpenF1: zoek de sessie op jaar, baan en naam.
    if is_empty(&rows)
        && let (Some(year), Some(circuit)) = (session.year, session.circuit_key)
        && !session.name.is_empty()
    {
        tokio::time::sleep(SPACING).await;
        let name: String = session.name.chars().map(|c| if c == ' ' { '+' } else { c }).collect();
        let found = get(http, &format!("{base}/sessions?year={year}&circuit_key={circuit}&session_name={name}")).await?;
        let other = found.as_array().and_then(|a| a.first()).and_then(|s| s.get("session_key")).and_then(Value::as_u64);
        if let Some(k) = other.filter(|k| Some(*k) != session.key) {
            tokio::time::sleep(SPACING).await;
            rows = get(http, &format!("{base}/race_control?session_key={k}")).await?;
        }
    }
    Ok(control_lines(&rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn laps_become_records_with_tyres_and_pit_laps() {
        let laps = json!([
            { "driver_number": 16, "lap_number": 1, "lap_duration": null, "is_pit_out_lap": false },
            { "driver_number": 16, "lap_number": 2, "lap_duration": 81.234, "duration_sector_1": 30.1,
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
        assert_eq!(get(2).sectors, [Some(30.1), Some(25.0), Some(26.134)]);
        assert_eq!(get(2).compound, "MEDIUM");
        assert_eq!(get(2).stint, Some(0));
        assert_eq!(get(2).new, Some(true));
        assert_eq!(get(2).tyre_age, Some(2));
        assert!(get(2).clean());
        assert!(get(3).pit_in, "laatste ronde van stint 1");
        assert!(get(4).pit_out);
        assert_eq!(get(4).stint, Some(1));
        assert_eq!(get(4).new, Some(false));
        assert_eq!(get(4).tyre_age, Some(4));
        assert!(!get(5).pit_in, "laatste stint: geen inronde");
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
    fn the_start_is_session_started_or_the_pit_exit_opening_at_the_start() {
        // São Paulo 2025 (OpenF1, sessie 9869): gepland 14:00 plaatselijk = 17:00 UTC.
        let rows = json!([
            { "date": "2025-11-09T16:20:01+00:00", "category": "Flag", "message": "GREEN LIGHT - PIT EXIT OPEN" },
            { "date": "2025-11-09T16:30:01+00:00", "category": "Other", "message": "PIT EXIT CLOSED" },
            { "date": "2025-11-09T16:57:08+00:00", "category": "Drs", "message": "DRS DISABLED" },
            { "date": "2025-11-09T17:03:14.078000+00:00", "category": "SessionStatus", "message": "SESSION STARTED" },
            { "date": "2025-11-09T17:03:14+00:00", "category": "Flag", "message": "GREEN LIGHT - PIT EXIT OPEN" },
            { "date": "2025-11-09T17:04:58+00:00", "category": "SafetyCar", "message": "SAFETY CAR DEPLOYED" }
        ]);
        let state = json!({ "SessionInfo": { "StartDate": "2025-11-09T14:00:00", "GmtOffset": "-03:00:00" } });
        let scheduled = scheduled_start(&state);
        assert_eq!(scheduled, utc_ms("2025-11-09T17:00:00"));
        let lines = control_lines(&rows);
        assert_eq!(session_start(&lines, scheduled), utc_ms("2025-11-09T17:03:14.078"));
        // Zonder "SESSION STARTED" (de feed van MultiViewer): de pituitgang die bij de
        // start opengaat, niet die van de verkenningsronden.
        let without: Vec<ControlLine> = lines.iter().filter(|l| l.1 != "SessionStatus").cloned().collect();
        assert_eq!(session_start(&without, scheduled), utc_ms("2025-11-09T17:03:14"));
        // Zonder geplande start durven we op de pituitgang niet te gokken.
        assert_eq!(session_start(&without, None), None);
        // Een training: de pituitgang gaat bij de start open, een latere opening na een
        // rode vlag telt niet.
        let practice = vec![
            (utc_ms("2026-06-05T11:30:00").unwrap(), "Flag".to_string(), "GREEN LIGHT - PIT EXIT OPEN".to_string()),
            (utc_ms("2026-06-05T11:50:00").unwrap(), "Other".to_string(), "PIT EXIT CLOSED".to_string()),
            (utc_ms("2026-06-05T12:05:00").unwrap(), "Flag".to_string(), "GREEN LIGHT - PIT EXIT OPEN".to_string()),
        ];
        assert_eq!(session_start(&practice, utc_ms("2026-06-05T11:30:00")), utc_ms("2026-06-05T11:30:00"));
    }
}
