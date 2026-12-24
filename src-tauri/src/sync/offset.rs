//! The offset between the picture and the track time: measured right after a sync, and then used to
//! know where you are in the race.

use super::Syncer;
use super::log::{opt, utc_clock, video_clock};
use super::players::Player;
use crate::common::epoch_ms;
use crate::model::as_millis;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Two measurements of the offset are "equal" within this many ms.
const STABLE_MS: f64 = 500.0;
/// The live timing is keeping up if the clock is this close (ms) to the video time.
const FOLLOW_MS: i64 = 5_000;

/// Offset between video time and track time for one player.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Mapping {
    pub(super) player: String,
    pub(super) title: String,
    /// track time (ms) = offset + video time (s) * 1000
    pub(super) offset: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Hint {
    track: f64,
    at: Instant,
    paused: bool,
}

/// The track time of the leading player, read from its video time. More reliable than
/// `liveTimingClock`, which can stay stuck on the old time after a jump.
#[derive(Clone, Default)]
pub struct TrackHint(Arc<Mutex<Option<Hint>>>, Arc<std::sync::atomic::AtomicU64>);

impl TrackHint {
    /// Counts the jumps by Companion. If it changes, the windows have to start again.
    pub fn jumps(&self) -> u64 {
        self.1.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Track time now (ms since 1970), or `None` if it is not (recently) known.
    pub fn now(&self) -> Option<i64> {
        let hint = (*self.0.lock().unwrap_or_else(|e| e.into_inner()))?;
        let elapsed = hint.at.elapsed();
        if elapsed > Duration::from_secs(10) {
            return None;
        }
        let extra = if hint.paused { 0.0 } else { elapsed.as_secs_f64() * 1000.0 };
        Some((hint.track + extra) as i64)
    }
}

/// The track time MultiViewer is showing now (ms since 1970).
pub fn track_now(clock: &Value, now_ms: u64) -> Option<i64> {
    let track = as_millis(clock.get("trackTime"))?;
    let paused = clock.get("paused").and_then(Value::as_bool)?;
    let extra = if paused { 0.0 } else { (now_ms as f64 - as_millis(clock.get("systemTime"))?).max(0.0) };
    Some((track + extra) as i64)
}

impl Syncer {
    /// Updates the track time that the other parts (moments, crashes) use.
    pub(super) fn update_hint(&self, players: &[Player]) {
        let mapping = self.inner().mapping.clone();
        let hint = self.seek_lead(players).and_then(|lead| {
            let m = mapping.filter(|m| m.player == lead.id && m.title == lead.title)?;
            Some(Hint { track: m.offset + lead.time? * 1000.0, at: Instant::now(), paused: lead.paused })
        });
        *self.hint.lock().unwrap_or_else(|e| e.into_inner()) = hint;
    }

    /// Track time according to the leading player, for the rest of the app.
    pub fn track_hint(&self) -> TrackHint {
        TrackHint(self.hint.clone(), self.jumps.clone())
    }

    /// Is the offset for this player already known?
    pub(super) fn mapped(&self, lead: &Player) -> Option<Mapping> {
        self.inner().mapping.clone().filter(|m| m.player == lead.id && m.title == lead.title)
    }

    /// Measures `live timing - picture` (ms) twice. Only if both measurements are equal.
    async fn measure_offset(&self, lead_id: &str) -> Option<(f64, f64, i64)> {
        let mut samples: Vec<(f64, f64, i64)> = Vec::new();
        for i in 0..2 {
            if i > 0 {
                tokio::time::sleep(self.timing.sample_gap).await;
            }
            let (players, clock) = self.look().await.ok()?;
            let p = players.iter().find(|p| p.id == lead_id)?;
            let (Some(t), Some(c)) = (p.time, track_now(&clock, epoch_ms())) else { return None };
            samples.push((c as f64 - t * 1000.0, t, c));
        }
        let stable = (samples[0].0 - samples[1].0).abs() <= STABLE_MS;
        if !stable {
            self.note(format!(
                "    offset not stable: {:+.1} s then {:+.1} s",
                samples[0].0 / 1000.0,
                samples[1].0 / 1000.0
            ));
        }
        stable.then_some(samples[1])
    }

    fn set_mapping(&self, lead: &Player, offset: f64) {
        {
            let mut inner = self.inner();
            inner.mapping = Some(Mapping { player: lead.id.clone(), title: lead.title.clone(), offset });
        }
        self.update_hint(std::slice::from_ref(lead));
    }

    /// First event in the live timing (ms), if MultiViewer gives it.
    pub(super) async fn timing_start(&self) -> Option<i64> {
        let body = self.ask("{ liveTimingClock: f1LiveTimingClock { liveTimingStartTime } }").await.ok()?;
        crate::model::as_millis(body.pointer("/data/liveTimingClock/liveTimingStartTime")).map(|v| v as i64)
    }

    /// Waits after a sync until the live timing comes along, at most `after_sync`. If the offset
    /// is already known, two measurements in a row that match it exactly are enough; that
    /// saves seconds with every jump. Otherwise (`false`) the full measurement follows.
    async fn follows_already(&self, lead: &Player) -> bool {
        let deadline = Instant::now() + self.timing.after_sync;
        let Some(known) = self.mapped(lead) else {
            tokio::time::sleep(self.timing.after_sync).await;
            return false;
        };
        let mut right = 0;
        while Instant::now() < deadline {
            tokio::time::sleep(self.timing.poll.min(self.timing.after_sync)).await;
            let Ok((players, clock)) = self.look().await else { continue };
            let time = players.iter().find(|p| p.id == lead.id).and_then(|p| p.time);
            let (Some(t), Some(c)) = (time, track_now(&clock, epoch_ms())) else { continue };
            if (c as f64 - t * 1000.0 - known.offset).abs() > STABLE_MS {
                right = 0;
                continue;
            }
            right += 1;
            if right == 2 {
                self.note(format!("    video {} = live timing {}: timing follows", video_clock(t), utc_clock(c)));
                return true;
            }
        }
        false
    }

    /// Right after a sync the live timing follows the leader: measure the offset then.
    ///
    /// Once per player: for a recording the offset is fixed. We do not take over a later
    /// measurement that differs: in MultiViewer the clock jumps to a completely different time
    /// after the end of the live timing data (seen: 28 h 42 earlier).
    /// That is also why we do not learn if the clock is before the start of the data.
    /// Returns whether the live timing follows the offset (`None`: cannot be measured).
    pub(super) async fn learn_after_sync(&self, lead: &Player) -> Option<bool> {
        if self.follows_already(lead).await {
            return Some(true);
        }
        let (offset, t, c) = self.measure_offset(&lead.id).await?;
        let outside = self.timing_start().await.is_some_and(|start| c < start);
        let Some(old) = self.mapped(lead) else {
            if outside {
                self.note(format!(
                    "    video {} = live timing {}: outside the live timing data, not learned",
                    video_clock(t),
                    utc_clock(c)
                ));
                return None;
            }
            self.set_mapping(lead, offset);
            self.note(format!("    video {} = live timing {}: offset learned", video_clock(t), utc_clock(c)));
            return Some(true);
        };
        let diff = offset - old.offset;
        let follows = diff.abs() <= FOLLOW_MS as f64;
        self.note(format!(
            "    video {} = {}, live timing {} -> {} ({:+.1} s){}",
            video_clock(t),
            utc_clock((old.offset + t * 1000.0) as i64),
            utc_clock(c),
            if follows { "timing follows" } else { "timing does NOT follow" },
            diff / 1000.0,
            if outside { "; live timing has no data here" } else { "" }
        ));
        if follows {
            // Do take over small corrections (rounding).
            self.set_mapping(lead, offset);
        }
        Some(follows)
    }

    /// Where the leader is now in track time (ms).
    pub(super) async fn where_now(&self, lead: &Player, clock: &Value) -> Result<i64, String> {
        let clock_now = track_now(clock, epoch_ms());
        self.note(format!("  live timing clock {}", opt(clock_now, utc_clock)));
        if self.mapped(lead).is_none() && lead.time.is_some() {
            // Nothing learned yet: sync first, then measure.
            self.note("  no offset yet: syncing first to learn it");
            if self.sync_to(&lead.id).await.is_ok() {
                self.learn_after_sync(lead).await;
            }
        }
        if let (Some(m), Some(time)) = (self.mapped(lead), lead.time) {
            // The picture kept running while learning: read the video time again.
            let time = match self.look().await {
                Ok((players, _)) => players.iter().find(|p| p.id == lead.id).and_then(|p| p.time).unwrap_or(time),
                Err(_) => time,
            };
            let t = (m.offset + time * 1000.0) as i64;
            self.note(format!("  now: video {} = {} (learned offset)", video_clock(time), utc_clock(t)));
            return Ok(t);
        }
        self.note("  now: live timing clock, unchecked (offset could not be learned)");
        clock_now.ok_or_else(|| "noClock".to_string())
    }
}
