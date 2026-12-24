//! Skipping a red flag and going to the start of the session: looks for that moment, first in OpenF1
//! and otherwise step by step.

use super::jump::{JumpLabel, Target};
use super::log::{chrono_like_now, utc_clock};
use super::offset::track_now;
use super::{SYNC_TRIES, Syncer};
use crate::common::epoch_ms;
use crate::openf1::OpenF1;
use serde_json::{Value, json};
use std::time::Instant;

/// Searching (skipping a red flag, to the start): first step, largest step, how far
/// at most, and how precisely the moment is found.
const SEARCH_FIRST_STEP_MS: i64 = 2 * 60_000;
const SEARCH_MAX_STEP_MS: i64 = 16 * 60_000;
const SEARCH_MAX_MS: i64 = 4 * 3_600_000;
const SEARCH_PRECISION_MS: i64 = 4_000;
/// A search step has "arrived" if the live timing clock is this close to the target.
const PROBE_FOLLOW_MS: i64 = 8_000;
const INFO_QUERY: &str = "{ f1LiveTimingState { SessionInfo RaceControlMessages } }";
const STATE_QUERY: &str = "{ f1LiveTimingState { TrackStatus SessionStatus } liveTimingClock: f1LiveTimingClock { paused systemTime trackTime } }";

/// What `Syncer::skip` searches for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Skip {
    /// The end of the red flag.
    RedFlag,
    /// The start of the session.
    SessionStart,
}

impl Skip {
    fn describe(self) -> &'static str {
        match self {
            Skip::RedFlag => "skip red flag",
            Skip::SessionStart => "jump to session start",
        }
    }

    /// Has the wanted moment already passed in this state?
    pub fn reached(self, state: &Value) -> bool {
        match self {
            Skip::RedFlag => !is_red(state),
            Skip::SessionStart => matches!(
                status_text(state, "/SessionStatus/Status").as_deref(),
                Some("Started" | "Aborted" | "Finished" | "Finalised" | "Ends")
            ),
        }
    }
}

/// A status as text; MultiViewer sometimes gives a number.
fn status_text(state: &Value, pointer: &str) -> Option<String> {
    match state.pointer(pointer)? {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Red flag: track status 5, or the session has been suspended.
pub fn is_red(state: &Value) -> bool {
    status_text(state, "/TrackStatus/Status").as_deref() == Some("5")
        || status_text(state, "/SessionStatus/Status").as_deref() == Some("Aborted")
}

impl Syncer {
    /// Get the timeline from this OpenF1 (tests).
    pub fn set_archive_url(&self, url: &str) {
        *self.openf1.lock().unwrap_or_else(|e| e.into_inner()) = OpenF1::new(url);
    }

    /// Is a search running? Then it stops at the next step.
    pub fn cancel_search(&self) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        let running = self.searching.load(SeqCst);
        if running {
            self.cancel.store(true, SeqCst);
        }
        running
    }

    /// Skip a red flag or go to the start of the session: searches for the moment when the
    /// red flag ends (or the session begins) and then jumps to `lead_in` seconds before it.
    ///
    /// Companion only sees the data up to the current moment, not the future. That is why
    /// it looks ahead (or back) in ever larger steps and then searches for the precise
    /// moment by halving. Every step moves the picture and the live timing.
    pub async fn skip(&self, kind: Skip, lead_in: u32) -> Result<(), String> {
        use std::sync::atomic::Ordering::SeqCst;
        if self.searching.swap(true, SeqCst) {
            return Err("busy".to_string());
        }
        self.cancel.store(false, SeqCst);
        let result = {
            let _busy = self.command_turn().await;
            let started = Instant::now();
            self.trace.lock().unwrap_or_else(|e| e.into_inner()).clear();
            let result = self.skip_inner(kind, lead_in).await;
            if let Err(e) = &result {
                self.note(format!("  ERROR: {e}"));
            }
            self.note(format!("  done in {:.1} s", started.elapsed().as_secs_f64()));
            self.flush_trace();
            result
        };
        self.searching.store(false, SeqCst);
        self.cancel.store(false, SeqCst);
        result
    }

    async fn skip_inner(&self, kind: Skip, lead_in: u32) -> Result<(), String> {
        self.note(format!("=== {} {}", chrono_like_now(), kind.describe()));
        let (players, clock) = self.look().await?;
        let lead = self.seek_lead(&players).ok_or("noPlayers")?.clone();
        if lead.live {
            return Err("live".to_string());
        }
        // First know where we are (learns the offset if needed).
        let start = self.where_now(&lead, &clock).await?;
        let state = self.timing_state().await?;
        let past = kind.reached(&state);
        if kind == Skip::RedFlag && !is_red(&state) {
            return Err("noRedFlag".to_string());
        }
        // The return point is where you were, not one of the search steps.
        {
            let mut inner = self.inner();
            if inner.return_to.is_none() {
                inner.return_to = lead.time.map(|t| (lead.id.clone(), t));
            }
            inner.status.can_return = inner.return_to.is_some();
        }
        let found = self.find_target(kind, start, past).await;
        let target = match found {
            Ok(t) => t,
            Err(e) => {
                // Failed or stopped: back to where you were.
                self.note(format!("  search stopped ({e}): back to {}", utc_clock(start)));
                let _ = self.seek_inner(Target::At(start), None).await;
                return Err(e);
            }
        };
        let label = JumpLabel { text: kind.describe().to_string(), lap: None, tag: None };
        let land = target - i64::from(lead_in.min(600)) * 1000;
        self.note(format!("  found {}: landing {} s before it", utc_clock(target), lead_in.min(600)));
        self.seek_inner(Target::At(land), Some(label)).await
    }

    /// Where it has to go. First from OpenF1: that knows the whole session, so there is no
    /// need to look ahead (no spoilers). Without the archive: to the start using the messages
    /// so far or the scheduled start time, and only searching back (the past gives nothing
    /// away); for a red flag it does still search ahead.
    async fn find_target(&self, kind: Skip, start: i64, past: bool) -> Result<i64, String> {
        use crate::timeline;
        let info = self.post(json!({ "query": INFO_QUERY })).await?;
        let state = info.pointer("/data/f1LiveTimingState").cloned().unwrap_or(Value::Null);
        let session = state.get("SessionInfo");
        let scheduled = session.and_then(|i| {
            let local = i.get("StartDate")?.as_str()?;
            let offset = i.get("GmtOffset").and_then(Value::as_str).unwrap_or("00:00:00");
            crate::openf1::local_to_utc_ms(local, offset)
        });
        let archive = match crate::openf1::session_ref(&state) {
            Some(wanted) => self.archive_of(&wanted).await,
            None => Err("noSession".to_string()),
        };
        match &archive {
            Ok(a) => {
                self.note(format!("  OpenF1: {} messages, {} session status lines", a.messages.len(), a.status.len()))
            }
            Err(e) => self.note(format!("  OpenF1 not available ({e})")),
        }
        match kind {
            Skip::SessionStart => {
                if let Ok(a) = &archive
                    && let Some(t) =
                        timeline::session_start(&a.messages, timeline::first_started(&a.status, scheduled), scheduled)
                {
                    self.note(format!("  start from OpenF1: {}", utc_clock(t)));
                    return Ok(t);
                }
                if past {
                    let history = timeline::parse_messages(state.get("RaceControlMessages").unwrap_or(&Value::Null));
                    if let Some(t) = timeline::session_start(&history, None, scheduled) {
                        self.note(format!("  start from the messages so far: {}", utc_clock(t)));
                        return Ok(t);
                    }
                    // Searching back only looks at the past: gives nothing away.
                    let data_start = self.timing_start().await;
                    return self.search(kind, start, true, data_start).await;
                }
                // Still before the start, no archive: to the scheduled start, look no further.
                match scheduled {
                    Some(t) if t > start => {
                        self.note(format!("  planned start {}", utc_clock(t)));
                        Ok(t)
                    }
                    _ => Err("notStartedYet".to_string()),
                }
            }
            Skip::RedFlag => {
                if let Ok(a) = &archive
                    && let Some(t) = timeline::red_flag_end(&a.status, start)
                {
                    self.note(format!("  red flag ends (OpenF1): {}", utc_clock(t)));
                    return Ok(t);
                }
                let data_start = self.timing_start().await;
                self.search(kind, start, past, data_start).await
            }
        }
    }

    /// The timeline of this session from OpenF1. That of a finished session no longer changes:
    /// then fetching it once is enough.
    async fn archive_of(&self, wanted: &crate::openf1::SessionRef) -> Result<crate::timeline::Archive, String> {
        use crate::timeline;
        if let Some((session, archive)) = &*self.archive.lock().unwrap_or_else(|e| e.into_inner())
            && session == wanted
        {
            return Ok(archive.clone());
        }
        let openf1 = self.openf1.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let archive = timeline::fetch(&openf1.with_timeout(timeline::TIMEOUT), wanted).await?;
        if archive.status.iter().any(|s| s.session.as_deref() == Some("Finished")) {
            *self.archive.lock().unwrap_or_else(|e| e.into_inner()) = Some((wanted.clone(), archive.clone()));
        }
        Ok(archive)
    }

    /// Searches for the moment when `kind` is reached. `past`: it already is now (then search back).
    async fn search(&self, kind: Skip, start: i64, past: bool, data_start: Option<i64>) -> Result<i64, String> {
        // (before, after): not yet reached at `before`, reached at `after`.
        let (mut before, mut after) = if past {
            let mut after = start;
            let mut step = SEARCH_FIRST_STEP_MS;
            loop {
                let mut probe = after - step;
                if let Some(first) = data_start {
                    if after <= first {
                        // Already under way from the start of the data: begin there.
                        return Ok(first);
                    }
                    probe = probe.max(first);
                }
                if start - probe > SEARCH_MAX_MS {
                    return Err("notFound".to_string());
                }
                let state = self.probe(probe).await?;
                if !kind.reached(&state) {
                    break (probe, after);
                }
                after = probe;
                step = (step * 2).min(SEARCH_MAX_STEP_MS);
            }
        } else {
            let mut before = start;
            let mut step = SEARCH_FIRST_STEP_MS;
            loop {
                let probe = before + step;
                if probe - start > SEARCH_MAX_MS {
                    return Err("notFound".to_string());
                }
                let state = self.probe(probe).await?;
                if kind.reached(&state) {
                    break (before, probe);
                }
                before = probe;
                step = (step * 2).min(SEARCH_MAX_STEP_MS);
            }
        };
        while after - before > SEARCH_PRECISION_MS {
            let mid = before + (after - before) / 2;
            if kind.reached(&self.probe(mid).await?) {
                after = mid;
            } else {
                before = mid;
            }
        }
        Ok(after)
    }

    /// One search step: the picture to track time `at`, the live timing after it, and then read
    /// the state there. Lighter than a normal jump: no new measurement, only waiting
    /// until the live timing clock is there.
    async fn probe(&self, at: i64) -> Result<Value, String> {
        use std::sync::atomic::Ordering::SeqCst;
        if self.cancel.load(SeqCst) {
            return Err("cancelled".to_string());
        }
        let (players, _) = self.look().await?;
        let lead = self.seek_lead(&players).ok_or("noPlayers")?.clone();
        let m = self.mapped(&lead).ok_or("noClock")?;
        let time = lead.time.ok_or("noClock")?;
        let seconds = (at as f64 - (m.offset + time * 1000.0)) / 1000.0;
        let query = "mutation Seek($id: ID!, $relative: Float) { playerSeekTo(id: $id, relative: $relative) }";
        self.post(json!({ "query": query, "variables": { "id": lead.id, "relative": seconds } })).await?;
        {
            let mut inner = self.inner();
            inner.last_seek = Some(Instant::now());
            *self.hint.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        self.wait_for_video(&lead.id, Some((time + seconds).max(0.0))).await;
        for attempt in 1..=SYNC_TRIES {
            self.sync_to(&lead.id).await?;
            let deadline = Instant::now() + self.timing.video_max;
            while Instant::now() < deadline {
                tokio::time::sleep(self.timing.poll).await;
                let body = self.ask(STATE_QUERY).await?;
                let clock = body.pointer("/data/liveTimingClock").cloned().unwrap_or(Value::Null);
                let Some(now) = track_now(&clock, epoch_ms()) else { continue };
                // The picture keeps running while loading: a few seconds of difference is fine.
                if (now - at).abs() <= PROBE_FOLLOW_MS {
                    let state = body.pointer("/data/f1LiveTimingState").cloned().unwrap_or(Value::Null);
                    self.note(format!(
                        "  probe {}: track {}, session {}",
                        utc_clock(at),
                        status_text(&state, "/TrackStatus/Status").unwrap_or_else(|| "?".into()),
                        status_text(&state, "/SessionStatus/Status").unwrap_or_else(|| "?".into())
                    ));
                    return Ok(state);
                }
            }
            self.note(format!("  probe {}: live timing did not follow (try {attempt})", utc_clock(at)));
        }
        Err("timingDidNotFollow".to_string())
    }

    /// The state of the live timing now.
    async fn timing_state(&self) -> Result<Value, String> {
        let body = self.ask(STATE_QUERY).await?;
        Ok(body.pointer("/data/f1LiveTimingState").cloned().unwrap_or(Value::Null))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn red_flag_and_session_start_are_read_from_the_status() {
        let state = |track: Value, session: &str| json!({ "TrackStatus": { "Status": track }, "SessionStatus": { "Status": session } });
        assert!(is_red(&state(json!("5"), "Started")));
        assert!(is_red(&state(json!(5), "Started")));
        assert!(is_red(&state(json!("1"), "Aborted")));
        assert!(!is_red(&state(json!("4"), "Started")));
        assert!(!is_red(&Value::Null));
        assert!(Skip::RedFlag.reached(&state(json!("4"), "Started")));
        assert!(!Skip::RedFlag.reached(&state(json!("5"), "Aborted")));
        assert!(!Skip::SessionStart.reached(&state(json!("1"), "Inactive")));
        assert!(Skip::SessionStart.reached(&state(json!("1"), "Started")));
        assert!(Skip::SessionStart.reached(&state(json!("5"), "Aborted")));
        assert!(!Skip::SessionStart.reached(&Value::Null));
    }
}
