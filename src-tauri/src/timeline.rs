//! The timeline of a whole session, for spoiler-free jumping: to the start of the
//! session and past a red flag. From the archive of OpenF1 (api.openf1.org, open
//! source), which Companion also uses for the lap times.
//!
//! In MultiViewer, Companion only sees the data up to the moment on screen. To know
//! when the race starts or the red flag ends, it used to have to look ahead, and you
//! saw that on screen (spoilers). OpenF1 has all race control messages of the whole
//! session, including "SESSION STARTED" (in a race: the lights going out), "SESSION
//! ABORTED" (red flag) and "SESSION STARTED" again (restart), to the millisecond.
//! (F1's own archive, livetiming.formula1.com, has returned 401 since December 2026.)
//!
//! Only requested when you press the key (or use the menu) yourself, and only with the
//! session number (or year, circuit and session name). No data about the user.

use serde_json::Value;
use std::time::Duration;

pub const TIMEOUT: Duration = Duration::from_secs(10);
/// In a race the pit lane also opens about 40 minutes before the start (reconnaissance laps):
/// messages from before the scheduled start minus this margin do not count as a start.
const BEFORE_SCHEDULE_MS: i64 = 5 * 60_000;
/// The session status "Started" sometimes comes just after the first green light.
const BEFORE_STARTED_MS: i64 = 60_000;
/// Our estimate of "now" can be a few seconds off that of the archive.
const NOW_SLACK_MS: i64 = 10_000;

/// One entry from the status series: track status or session status from `at` (ms, UTC).
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub at: i64,
    pub track: Option<String>,
    pub session: Option<String>,
}

/// What Companion needs from the archive.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Archive {
    pub status: Vec<Status>,
    /// Race control messages: time (ms, UTC) and text.
    pub messages: Vec<(i64, String)>,
}

/// "2026-08-23T13:05:28.123Z", "2026-11-08T17:03:20.500000+00:00" or without a zone → ms (UTC).
fn utc_ms(v: Option<&Value>) -> Option<i64> {
    let text = v?.as_str()?.trim();
    let text = text.strip_suffix("+00:00").unwrap_or(text);
    crate::crash::utc_seconds(text).map(|s| (s * 1000.0).round() as i64)
}

/// The session status from the messages ("SESSION STARTED", "SESSION ABORTED", ...), by time.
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

/// Race control messages (archive or MultiViewer), sorted by time.
pub fn parse_messages(value: &Value) -> Vec<(i64, String)> {
    let list = value.get("Messages").unwrap_or(value);
    let items: Vec<Value> = match list {
        Value::Array(a) => a.clone(),
        // MultiViewer sometimes gives them as an object with numbers as keys.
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

/// First moment when the session was "Started" (not well before the scheduled start).
pub fn first_started(status: &[Status], scheduled: Option<i64>) -> Option<i64> {
    status
        .iter()
        .filter(|s| scheduled.is_none_or(|t| s.at >= t - BEFORE_SCHEDULE_MS))
        .find(|s| s.session.as_deref() == Some("Started"))
        .map(|s| s.at)
}

/// The start of the session: "SESSION STARTED" if OpenF1 has it. Otherwise in a race the
/// message "RACE START" or "SPRINT START", or else the first
/// "GREEN LIGHT - PIT EXIT OPEN" (that comes about ten seconds after the lights go out);
/// in practice and qualifying that message is the start of the session. Messages from
/// well before the start (pit lane open for the reconnaissance laps) do not count.
/// Without a suitable message: the moment the session status became "Started".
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
        // "SESSION STARTED" (OpenF1) is the moment itself: it takes priority if it is earlier.
        .map(|at| started.map_or(at, |s| s.min(at)))
        .or(started)
}

/// End of the red flag in progress at `now` (ms): the session was suspended
/// ("Aborted") and starts again ("Started"). `None` if there is no suspension now, or
/// if the session never resumed.
pub fn red_flag_end(status: &[Status], now: i64) -> Option<i64> {
    let list: Vec<&Status> = status.iter().filter(|s| s.session.is_some()).collect();
    let red = list.iter().rposition(|s| s.at <= now + NOW_SLACK_MS && s.session.as_deref() == Some("Aborted"))?;
    let end = list[red + 1..].iter().find(|s| s.session.as_deref() != Some("Aborted"))?;
    (end.at > now - NOW_SLACK_MS && end.session.as_deref() == Some("Started")).then_some(end.at)
}

/// Fetches all race control messages of this session from OpenF1.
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
            { "date": "2026-11-08T17:03:20.500000+00:00", "category": "SessionStatus", "message": "SESSION STARTED" }
        ]);
        let m = parse_messages(&openf1);
        assert_eq!(m[0].1, "SESSION STARTED");
        assert_eq!(m[1].0 - m[0].0, 1_500);
        let mv = json!({ "Messages": { "0": { "Utc": "2026-08-23T13:03:29", "Message": "RACE START" } } });
        assert_eq!(parse_messages(&mv).len(), 1);
        assert!(parse_messages(&Value::Null).is_empty());
    }

    #[test]
    fn the_race_starts_when_the_session_starts_not_at_the_reconnaissance_laps() {
        // The pit lane opens long before the start, and the lights go out a few minutes late.
        let lights = T0 + 3 * 60_000 + 20_500;
        let m = msgs(&[
            (T0 - 43 * 60_000, "GREEN LIGHT - PIT EXIT OPEN"),
            (T0 - 50 * 60_000, "OVERTAKE DISABLED"),
            (lights, "SESSION STARTED"),
            (lights + 1_500, "RACE START"),
        ]);
        let status = status_from(&m);
        let started = first_started(&status, Some(T0));
        assert_eq!(started, Some(lights));
        assert_eq!(session_start(&m, started, Some(T0)), Some(lights));
        // Without "SESSION STARTED" (messages so far in MultiViewer): the first start message
        // after the scheduled time.
        let only =
            msgs(&[(T0 - 43 * 60_000, "GREEN LIGHT - PIT EXIT OPEN"), (T0 + 192_000, "GREEN LIGHT - PIT EXIT OPEN")]);
        assert_eq!(session_start(&only, None, Some(T0)), Some(T0 + 192_000));
        // "STANDING START" is an announcement, not a start.
        assert_eq!(
            session_start(&msgs(&[(T0 - 60_000, "STANDING START")]), Some(T0 + 1_000), Some(T0)),
            Some(T0 + 1_000)
        );
        assert_eq!(session_start(&[], None, Some(T0)), None);
    }

    #[test]
    fn a_red_flag_ends_when_the_session_starts_again() {
        // Like Melbourne 2026, qualifying: two suspensions.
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
        // Just before the suspension according to our clock.
        assert_eq!(red_flag_end(&status, T0 + 10 * 60_000 - 3_000), Some(T0 + 19 * 60_000));
        // Green: no red flag in progress.
        assert_eq!(red_flag_end(&status, T0 + 22 * 60_000), None);
        // No restart known yet.
        assert_eq!(red_flag_end(&status, T0 + 63 * 60_000), None);
    }
}
