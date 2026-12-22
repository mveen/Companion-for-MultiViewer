//! Het openbare archief van F1 (livetiming.formula1.com/static), voor spoilervrij
//! springen: naar de start van de sessie en over een rode vlag heen.
//!
//! Companion ziet in MultiViewer alleen de gegevens tot het moment in beeld. Om te weten
//! wanneer de race begint of de rode vlag eindigt, moest het vroeger vooruit kijken, en
//! dat zag je in beeld (spoilers). Het archief heeft de hele sessie: de sessie- en
//! baanstatus met tijdstip (`SessionData.json`, dezelfde bron als FastF1) en alle race
//! control-berichten (`RaceControlMessages.json`).
//!
//! Alleen gevraagd als je zelf op de toets (of het menu) drukt, en alleen met het pad van
//! de sessie uit MultiViewer (bijvoorbeeld `2026/2026-08-23_Dutch_Grand_Prix/2026-08-23_Race/`).
//! Geen gegevens over de gebruiker.

use serde_json::Value;
use std::time::Duration;

pub const DEFAULT_URL: &str = "https://livetiming.formula1.com/static";
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// Bij een race opent de pitstraat ook al zo'n 40 minuten voor de start (verkenningsronden):
/// berichten van vóór de geplande start min deze marge tellen niet als start.
const BEFORE_SCHEDULE_MS: i64 = 5 * 60_000;
/// De sessiestatus "Started" komt soms net na het eerste groene licht.
const BEFORE_STARTED_MS: i64 = 60_000;
/// Onze schatting van "nu" kan een paar seconden naast die van het archief liggen.
const NOW_SLACK_MS: i64 = 10_000;

/// Eén regel uit de statusreeks: baanstatus of sessiestatus vanaf `at` (ms, UTC).
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub at: i64,
    pub track: Option<String>,
    pub session: Option<String>,
}

/// Wat Companion uit het archief nodig heeft.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Archive {
    pub status: Vec<Status>,
    /// Race control-berichten: tijdstip (ms, UTC) en tekst.
    pub messages: Vec<(i64, String)>,
}

/// "2026-08-23T13:05:28.123Z" → ms sinds 1970.
fn utc_ms(v: Option<&Value>) -> Option<i64> {
    crate::crash::utc_seconds(v?.as_str()?).map(|s| (s * 1000.0).round() as i64)
}

/// JSON uit het archief: de bestanden beginnen met een BOM.
fn parse(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).ok()
}

/// `StatusSeries` uit `SessionData.json`, op tijd gesorteerd.
pub fn parse_status(text: &str) -> Vec<Status> {
    let mut out: Vec<Status> = parse(text)
        .and_then(|v| v.get("StatusSeries").cloned())
        .and_then(|s| s.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|e| {
            let text = |k: &str| e.get(k).and_then(Value::as_str).map(|s| s.trim().to_string());
            let s = Status { at: utc_ms(e.get("Utc"))?, track: text("TrackStatus"), session: text("SessionStatus") };
            (s.track.is_some() || s.session.is_some()).then_some(s)
        })
        .collect();
    out.sort_by_key(|s| s.at);
    out
}

/// Race control-berichten (archief of MultiViewer), op tijd gesorteerd.
pub fn parse_messages(value: &Value) -> Vec<(i64, String)> {
    let list = value.get("Messages").unwrap_or(value);
    let items: Vec<Value> = match list {
        Value::Array(a) => a.clone(),
        // MultiViewer geeft ze soms als object met nummers als sleutel.
        Value::Object(o) => o.values().cloned().collect(),
        _ => Vec::new(),
    };
    let mut out: Vec<(i64, String)> = items
        .iter()
        .filter_map(|m| Some((utc_ms(m.get("Utc"))?, m.get("Message")?.as_str()?.trim().to_string())))
        .collect();
    out.sort_by_key(|m| m.0);
    out
}

/// Eerste moment waarop de sessie "Started" was.
pub fn first_started(status: &[Status]) -> Option<i64> {
    status.iter().find(|s| s.session.as_deref() == Some("Started")).map(|s| s.at)
}

/// De start van de sessie. Bij een race het bericht "RACE START", of anders het eerste
/// "GREEN LIGHT - PIT EXIT OPEN" (dat komt zo'n tien seconden na het doven van de lichten);
/// bij training en kwalificatie is dat bericht het begin van de sessie. Berichten van
/// ruim vóór de start (pitstraat open voor de verkenningsronden) tellen niet.
/// Zonder passend bericht: het moment dat de sessiestatus "Started" werd.
pub fn session_start(messages: &[(i64, String)], started: Option<i64>, scheduled: Option<i64>) -> Option<i64> {
    let not_before = started.map(|s| s - BEFORE_STARTED_MS).or(scheduled.map(|s| s - BEFORE_SCHEDULE_MS));
    messages
        .iter()
        .filter(|(at, _)| not_before.is_none_or(|nb| *at >= nb))
        .find(|(_, text)| {
            let t = text.to_uppercase();
            t.contains("RACE START") || t.contains("SPRINT START") || t.contains("PIT EXIT OPEN")
        })
        .map(|(at, _)| *at)
        .or(started)
}

/// Einde van de rode vlag die `now` (ms) aan de gang is: de eerste andere baanstatus erna.
/// `None` als het archief op dit moment geen rode vlag kent, of nog geen einde.
pub fn red_flag_end(status: &[Status], now: i64) -> Option<i64> {
    let track: Vec<&Status> = status.iter().filter(|s| s.track.is_some()).collect();
    let red = track.iter().rposition(|s| s.at <= now + NOW_SLACK_MS && s.track.as_deref() == Some("Red"))?;
    // Was het daarna, maar vóór nu, alweer groen? Dan is dit niet de lopende rode vlag.
    let end = track[red + 1..].iter().find(|s| s.track.as_deref() != Some("Red"))?;
    (end.at > now - NOW_SLACK_MS).then_some(end.at)
}

/// Haalt de statusreeks en de race control-berichten van deze sessie.
pub async fn fetch(http: &reqwest::Client, base: &str, path: &str) -> Result<Archive, String> {
    let path = path.trim().trim_start_matches('/');
    // Alleen een pad zoals MultiViewer het geeft: jaar/meeting/sessie/.
    let safe = path.ends_with('/')
        && path.len() < 200
        && path.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.'))
        && !path.contains("..");
    if !safe {
        return Err("noArchivePath".to_string());
    }
    let get = |file: &str| {
        let url = format!("{}/{path}{file}", base.trim_end_matches('/'));
        async move {
            let response = http.get(&url).send().await.map_err(|e| e.to_string())?;
            if !response.status().is_success() {
                return Err(format!("HTTP {}", response.status()));
            }
            response.text().await.map_err(|e| e.to_string())
        }
    };
    let status = parse_status(&get("SessionData.json").await?);
    // Zonder berichten kan het nog steeds (sessiestatus, rode vlag).
    let messages = match get("RaceControlMessages.json").await {
        Ok(text) => parse(&text).map(|v| parse_messages(&v)).unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    if status.is_empty() && messages.is_empty() {
        return Err("emptyArchive".to_string());
    }
    Ok(Archive { status, messages })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T0: i64 = 1_787_490_000_000; // 2026-08-23T13:00:00Z

    fn at(s: &str) -> i64 {
        utc_ms(Some(&json!(s))).unwrap()
    }

    #[test]
    fn reads_the_status_series_with_its_bom() {
        let text = "\u{feff}{\"Series\":[],\"StatusSeries\":[{\"Utc\":\"2026-08-23T13:05:28.5Z\",\"TrackStatus\":\"Red\"},{\"Utc\":\"2026-08-23T12:58:00Z\",\"SessionStatus\":\"Started\"},{\"Utc\":\"x\",\"TrackStatus\":\"Red\"}]}";
        let s = parse_status(text);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].session.as_deref(), Some("Started"));
        assert_eq!(s[1].at, at("2026-08-23T13:05:28.5Z"));
        assert!(parse_status("kapot").is_empty());
    }

    #[test]
    fn the_race_starts_at_race_start_or_the_first_pit_exit_after_the_schedule() {
        let msgs = vec![
            (T0 - 40 * 60_000, "GREEN LIGHT - PIT EXIT OPEN".to_string()), // verkenningsronden
            (T0 - 3 * 60_000, "OVERTAKE DISABLED".to_string()),
            (T0 + 3 * 60_000 + 12_000, "GREEN LIGHT - PIT EXIT OPEN".to_string()),
            (T0 + 50 * 60_000, "GREEN LIGHT - PIT EXIT OPEN".to_string()), // na een rode vlag
        ];
        assert_eq!(session_start(&msgs, None, Some(T0)), Some(T0 + 3 * 60_000 + 12_000));
        assert_eq!(session_start(&msgs, Some(T0 + 3 * 60_000), Some(T0)), Some(T0 + 3 * 60_000 + 12_000));
        let mut with_start = msgs.clone();
        with_start.push((T0 + 3 * 60_000, "RACE START".to_string()));
        with_start.sort_by_key(|m| m.0);
        assert_eq!(session_start(&with_start, None, Some(T0)), Some(T0 + 3 * 60_000));
        // "STANDING START" is een aankondiging, geen start.
        let only = vec![(T0 - 60_000, "STANDING START".to_string())];
        assert_eq!(session_start(&only, Some(T0 + 1_000), Some(T0)), Some(T0 + 1_000));
        assert_eq!(session_start(&[], None, Some(T0)), None);
    }

    #[test]
    fn the_red_flag_ends_at_the_next_track_status() {
        let s = |m: i64, t: &str| Status { at: T0 + m * 60_000, track: Some(t.to_string()), session: None };
        let status = vec![
            s(0, "AllClear"),
            s(5, "Red"),
            Status { at: T0 + 6 * 60_000, track: None, session: Some("Aborted".into()) },
            s(40, "SCDeployed"),
            s(70, "Red"),
        ];
        assert_eq!(red_flag_end(&status, T0 + 10 * 60_000), Some(T0 + 40 * 60_000));
        // Net vóór de rode vlag volgens onze klok, al rood volgens het archief.
        assert_eq!(red_flag_end(&status, T0 + 5 * 60_000 - 3_000), Some(T0 + 40 * 60_000));
        // Groen: geen lopende rode vlag.
        assert_eq!(red_flag_end(&status, T0 + 50 * 60_000), None);
        // De laatste rode vlag heeft (nog) geen einde.
        assert_eq!(red_flag_end(&status, T0 + 75 * 60_000), None);
    }

    #[test]
    fn messages_from_multiviewer_or_the_archive() {
        let arr = json!({ "Messages": [{ "Utc": "2026-08-23T13:03:41", "Message": "PIT EXIT OPEN" }, { "Utc": "2026-08-23T13:03:29", "Message": "RACE START" }] });
        let obj = json!({ "Messages": { "0": { "Utc": "2026-08-23T13:03:29", "Message": "RACE START" } } });
        assert_eq!(parse_messages(&arr)[0].1, "RACE START");
        assert_eq!(parse_messages(&obj).len(), 1);
        assert!(parse_messages(&Value::Null).is_empty());
    }
}
