//! De tijdlijn van een hele sessie, voor spoilervrij springen: naar de start van de
//! sessie en over een rode vlag heen. Uit het archief van OpenF1 (api.openf1.org, open
//! source), dat Companion ook voor de rondetijden gebruikt.
//!
//! Companion ziet in MultiViewer alleen de gegevens tot het moment in beeld. Om te weten
//! wanneer de race begint of de rode vlag eindigt, moest het vroeger vooruit kijken, en
//! dat zag je in beeld (spoilers). OpenF1 heeft alle race control-berichten van de hele
//! sessie, ook "SESSION STARTED" (bij een race: het doven van de lichten), "SESSION
//! ABORTED" (rode vlag) en weer "SESSION STARTED" (herstart), tot op de milliseconde.
//! (Het archief van F1 zelf, livetiming.formula1.com, geeft sinds december 2026 401.)
//!
//! Alleen gevraagd als je zelf op de toets (of het menu) drukt, en alleen met het
//! sessienummer (of jaar, baan en sessienaam). Geen gegevens over de gebruiker.

use serde_json::Value;
use std::time::Duration;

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

/// "2026-08-23T13:05:28.123Z", "2026-11-08T17:03:21.863000+00:00" of zonder zone → ms (UTC).
fn utc_ms(v: Option<&Value>) -> Option<i64> {
    let text = v?.as_str()?.trim();
    let text = text.strip_suffix("+00:00").unwrap_or(text);
    crate::crash::utc_seconds(text).map(|s| (s * 1000.0).round() as i64)
}

/// De sessiestatus uit de berichten ("SESSION STARTED", "SESSION ABORTED", ...), op tijd.
pub fn status_from(messages: &[(i64, String)]) -> Vec<Status> {
    messages
        .iter()
        .filter_map(|(at, text)| {
            let t = text.to_uppercase();
            let session = match t.trim() {
                "SESSION STARTED" | "SESSION RESUMED" => "Started",
                "SESSION ABORTED" | "SESSION SUSPENDED" => "Aborted",
                "SESSION FINISHED" | "SESSION ENDED" => "Finished",
                _ => return None,
            };
            Some(Status { at: *at, track: None, session: Some(session.to_string()) })
        })
        .collect()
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
        .filter_map(|m| {
            let at = utc_ms(m.get("Utc").or_else(|| m.get("date")))?;
            let text = m.get("Message").or_else(|| m.get("message"))?.as_str()?;
            Some((at, text.trim().to_string()))
        })
        .collect();
    out.sort_by_key(|m| m.0);
    out
}

/// Eerste moment waarop de sessie "Started" was (niet ruim vóór de geplande start).
pub fn first_started(status: &[Status], scheduled: Option<i64>) -> Option<i64> {
    status
        .iter()
        .filter(|s| scheduled.is_none_or(|t| s.at >= t - BEFORE_SCHEDULE_MS))
        .find(|s| s.session.as_deref() == Some("Started"))
        .map(|s| s.at)
}

/// De start van de sessie: "SESSION STARTED" als OpenF1 dat heeft. Anders bij een race het
/// bericht "RACE START", of anders het eerste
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
        // "SESSION STARTED" (OpenF1) is het moment zelf: dat gaat voor als het eerder is.
        .map(|at| started.map_or(at, |s| s.min(at)))
        .or(started)
}

/// Einde van de rode vlag die `now` (ms) aan de gang is: de sessie was onderbroken
/// ("Aborted") en begint weer ("Started"). `None` als er nu geen onderbreking loopt, of
/// als de sessie niet meer verder ging.
pub fn red_flag_end(status: &[Status], now: i64) -> Option<i64> {
    let list: Vec<&Status> = status.iter().filter(|s| s.session.is_some()).collect();
    let red = list.iter().rposition(|s| s.at <= now + NOW_SLACK_MS && s.session.as_deref() == Some("Aborted"))?;
    let end = list[red + 1..].iter().find(|s| s.session.as_deref() != Some("Aborted"))?;
    (end.at > now - NOW_SLACK_MS && end.session.as_deref() == Some("Started")).then_some(end.at)
}

/// Haalt alle race control-berichten van deze sessie bij OpenF1.
pub async fn fetch(http: &reqwest::Client, base: &str, session: &crate::openf1::SessionRef) -> Result<Archive, String> {
    let rows = crate::openf1::race_control(http, base, session).await?;
    let messages = parse_messages(&rows);
    if messages.is_empty() {
        return Err("emptyArchive".to_string());
    }
    Ok(Archive { status: status_from(&messages), messages })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T0: i64 = 1_787_490_000_000; // 2026-08-23T13:00:00Z

    fn msgs(list: &[(i64, &str)]) -> Vec<(i64, String)> {
        list.iter().map(|(t, m)| (*t, (*m).to_string())).collect()
    }

    #[test]
    fn reads_openf1_rows_and_multiviewer_messages() {
        let openf1 = json!([
            { "date": "2026-11-08T17:03:22+00:00", "category": "Other", "message": "RACE START" },
            { "date": "2026-11-08T17:03:21.863000+00:00", "category": "SessionStatus", "message": "SESSION STARTED" }
        ]);
        let m = parse_messages(&openf1);
        assert_eq!(m[0].1, "SESSION STARTED");
        assert_eq!(m[1].0 - m[0].0, 137);
        let mv = json!({ "Messages": { "0": { "Utc": "2026-08-23T13:03:29", "Message": "RACE START" } } });
        assert_eq!(parse_messages(&mv).len(), 1);
        assert!(parse_messages(&Value::Null).is_empty());
    }

    #[test]
    fn the_race_starts_when_the_session_starts_not_at_the_reconnaissance_laps() {
        // Zoals São Paulo 2026: pitstraat open 43 min vóór de start, lichten uit om 17:03:21.863.
        let lights = T0 + 3 * 60_000 + 21_863;
        let m = msgs(&[
            (T0 - 43 * 60_000, "GREEN LIGHT - PIT EXIT OPEN"),
            (T0 - 50 * 60_000, "OVERTAKE DISABLED"),
            (lights, "SESSION STARTED"),
            (lights + 137, "RACE START"),
        ]);
        let status = status_from(&m);
        let started = first_started(&status, Some(T0));
        assert_eq!(started, Some(lights));
        assert_eq!(session_start(&m, started, Some(T0)), Some(lights));
        // Zonder "SESSION STARTED" (berichten tot nu in MultiViewer): het eerste startbericht na het schema.
        let only = msgs(&[(T0 - 43 * 60_000, "GREEN LIGHT - PIT EXIT OPEN"), (T0 + 192_000, "GREEN LIGHT - PIT EXIT OPEN")]);
        assert_eq!(session_start(&only, None, Some(T0)), Some(T0 + 192_000));
        // "STANDING START" is een aankondiging, geen start.
        assert_eq!(session_start(&msgs(&[(T0 - 60_000, "STANDING START")]), Some(T0 + 1_000), Some(T0)), Some(T0 + 1_000));
        assert_eq!(session_start(&[], None, Some(T0)), None);
    }

    #[test]
    fn a_red_flag_ends_when_the_session_starts_again() {
        // Zoals Melbourne 2026, kwalificatie: twee onderbrekingen.
        let m = msgs(&[
            (T0, "SESSION STARTED"),
            (T0 + 10 * 60_000, "SESSION ABORTED"),
            (T0 + 10 * 60_000 + 500, "RED FLAG"),
            (T0 + 19 * 60_000, "SESSION STARTED"),
            (T0 + 26 * 60_000, "SESSION FINISHED"),
            (T0 + 62 * 60_000, "SESSION ABORTED"),
        ]);
        let status = status_from(&m);
        assert_eq!(red_flag_end(&status, T0 + 12 * 60_000), Some(T0 + 19 * 60_000));
        // Net vóór de onderbreking volgens onze klok.
        assert_eq!(red_flag_end(&status, T0 + 10 * 60_000 - 3_000), Some(T0 + 19 * 60_000));
        // Groen: geen lopende rode vlag.
        assert_eq!(red_flag_end(&status, T0 + 22 * 60_000), None);
        // Nog geen herstart bekend.
        assert_eq!(red_flag_end(&status, T0 + 63 * 60_000), None);
    }
}
