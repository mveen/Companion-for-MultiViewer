//! How much session time is left.

use serde_json::Value;

/// "01:58:00" (possibly with a fraction) as milliseconds.
fn duration_ms(text: &str) -> Option<i64> {
    let mut parts = text.trim().split(':');
    let hours: u32 = parts.next()?.parse().ok()?;
    let minutes: u32 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || hours > 99 || minutes > 59 || !(0.0..60.0).contains(&seconds) {
        return None;
    }
    Some(i64::from(hours * 3600 + minutes * 60) * 1000 + (seconds * 1000.0).round() as i64)
}

pub(crate) fn as_millis(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// Remaining session time in whole seconds (rounded up).
///
/// `ExtrapolatedClock` says how much time was left at moment `Utc`. If the clock is running
/// (`Extrapolating`), we subtract what has elapsed in the session since then. That moment
/// comes from MultiViewer's `liveTimingClock`, so that pausing and scrubbing in a replay are
/// right. `now_ms` is the clock of this computer (since 1970). `None` if it cannot be
/// determined reliably: then we show nothing.
pub fn session_remaining(state: &Value, now_ms: u64) -> Option<u32> {
    let clock = state.get("ExtrapolatedClock")?;
    let remaining = duration_ms(clock.get("Remaining")?.as_str()?)?;
    let left = if clock.get("Extrapolating").and_then(Value::as_bool)? {
        let since = crate::common::utc_seconds(clock.get("Utc")?.as_str()?)? * 1000.0;
        let player = state.get("liveTimingClock")?;
        let track = as_millis(player.get("trackTime"))?;
        let track_now = if player.get("paused").and_then(Value::as_bool)? {
            track
        } else {
            track + (now_ms as f64 - as_millis(player.get("systemTime"))?).max(0.0)
        };
        remaining - (track_now - since).max(0.0) as i64
    } else {
        remaining
    };
    u32::try_from((left.max(0) + 999) / 1000).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A clock as MultiViewer gives it in a replay, with made-up moments.
    fn clock_state(extrapolating: bool, paused: bool) -> Value {
        json!({
            "ExtrapolatedClock": {"Utc": "2026-08-23T13:30:00.500Z", "Remaining": "01:58:00", "Extrapolating": extrapolating},
            "liveTimingClock": {"paused": paused, "systemTime": "1796301945615", "trackTime": "1787492230696"}
        })
    }

    #[test]
    fn session_time_while_paused_does_not_move() {
        let state = clock_state(true, true);
        assert_eq!(session_remaining(&state, 1_796_301_945_615), Some(6650)); // 1:50:50
        assert_eq!(session_remaining(&state, 1_796_309_999_999), Some(6650));
    }

    #[test]
    fn session_time_counts_down_while_playing() {
        let state = clock_state(true, false);
        assert_eq!(session_remaining(&state, 1_796_301_945_615), Some(6650));
        assert_eq!(session_remaining(&state, 1_796_301_955_615), Some(6640));
        // Never below zero.
        assert_eq!(session_remaining(&state, 1_796_401_955_615), Some(0));
    }

    #[test]
    fn a_stopped_session_clock_is_shown_as_it_is() {
        assert_eq!(session_remaining(&clock_state(false, false), 1_796_309_999_999), Some(7080));
    }

    #[test]
    fn unusable_clock_data_shows_nothing() {
        let mut no_player = clock_state(true, false);
        no_player["liveTimingClock"] = Value::Null;
        let mut bad = clock_state(false, false);
        bad["ExtrapolatedClock"]["Remaining"] = json!("soon");
        for state in [json!({}), json!({"ExtrapolatedClock": null}), no_player, bad] {
            assert_eq!(session_remaining(&state, 0), None, "{state}");
        }
    }
}
