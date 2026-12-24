//! Jumping to a moment, stepping, and going back to where you were.

use super::Syncer;
use super::log::{chrono_like_now, opt, utc_clock, video_clock};
use super::players::{Player, QUERY, parse_players};
use serde_json::{Value, json};
use std::time::Instant;

/// The picture has "arrived" within this many seconds of the target.
const ARRIVED_S: f64 = 3.0;

/// What belongs to a jump, for the log.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JumpLabel {
    pub text: String,
    pub lap: Option<u32>,
    pub tag: Option<String>,
}

/// Where a jump goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Target {
    /// To this track time (ms).
    At(i64),
    /// Back to where you were before the first jump.
    Return,
    /// This many seconds further on (negative: back). Does not change the return point.
    By(f64),
}

impl Syncer {
    /// Waits until the leader is at `expected` (s) after a jump and is running again.
    pub(super) async fn wait_for_video(&self, lead_id: &str, expected: Option<f64>) {
        let Some(expected) = expected else {
            tokio::time::sleep(self.timing.after_seek).await;
            return;
        };
        let deadline = Instant::now() + self.timing.video_max;
        let mut last: Option<f64> = None;
        tokio::time::sleep(self.timing.after_seek).await;
        while Instant::now() < deadline {
            if let Ok(body) = self.ask(QUERY).await
                && let Some(p) = parse_players(&body).into_iter().find(|p| p.id == lead_id)
                && let Some(t) = p.time
            {
                // There, and running again (or paused): the picture has loaded.
                let arrived = (t - expected).abs() <= ARRIVED_S;
                let running = p.paused || last.is_some_and(|l| t > l);
                if arrived && running {
                    self.note(format!(
                        "  video loaded after {:.1} s at {} (expected {})",
                        (Instant::now() + self.timing.video_max - deadline).as_secs_f64(),
                        video_clock(t),
                        video_clock(expected)
                    ));
                    return;
                }
                last = Some(t);
            }
            tokio::time::sleep(self.timing.poll).await;
        }
        self.note(format!(
            "  video NOT loaded after {:.0} s (last seen {}, expected {}); syncing anyway",
            self.timing.video_max.as_secs_f64(),
            opt(last, video_clock),
            video_clock(expected)
        ));
    }

    async fn seek(&self, target: Target, label: Option<JumpLabel>) -> Result<(), String> {
        let _busy = self.command_turn().await;
        self.seek_logged(target, label).await
    }

    /// A jump with a log; the caller already has `busy`.
    async fn seek_logged(&self, target: Target, label: Option<JumpLabel>) -> Result<(), String> {
        let started = Instant::now();
        self.trace.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let result = self.seek_inner(target, label).await;
        if let Err(e) = &result {
            self.note(format!("  ERROR: {e}"));
        }
        self.note(format!("  done in {:.1} s", started.elapsed().as_secs_f64()));
        self.flush_trace();
        result
    }

    pub(super) async fn seek_inner(&self, target: Target, label: Option<JumpLabel>) -> Result<(), String> {
        let stamp = chrono_like_now();
        match (&label, target) {
            (Some(l), Target::At(t)) => self.note(format!(
                "=== {stamp} jump to \"{}\" (lap {}, {}) target {}",
                l.text,
                opt(l.lap, |v| v.to_string()),
                l.tag.clone().unwrap_or_default(),
                utc_clock(t)
            )),
            (None, Target::At(t)) => self.note(format!("=== {stamp} jump, target {}", utc_clock(t))),
            (_, Target::By(s)) => self.note(format!("=== {stamp} step {s:+.0} s")),
            (_, Target::Return) => self.note(format!("=== {stamp} back to where I was")),
        }
        let (players, clock) = self.look().await?;
        let lead = self.seek_lead(&players).ok_or("noPlayers")?.clone();
        self.note(format!(
            "  screens: {}; leader \"{}\" at {}",
            players.iter().map(|p| format!("\"{}\"", p.title)).collect::<Vec<_>>().join(", "),
            lead.title,
            opt(lead.time, video_clock)
        ));
        if lead.live {
            return Err("live".to_string());
        }
        let seconds = match target {
            Target::At(target) => {
                let now = self.where_now(&lead, &clock).await?;
                (target - now) as f64 / 1000.0
            }
            Target::By(seconds) => seconds,
            Target::Return => {
                let (player, time) = self.inner().return_to.clone().ok_or("noReturn")?;
                let now = lead.time.ok_or("noClock")?;
                if player != lead.id {
                    return Err("noReturn".to_string());
                }
                time - now
            }
        };
        let query = "mutation Seek($id: ID!, $relative: Float) { playerSeekTo(id: $id, relative: $relative) }";
        let answer = self.post(json!({ "query": query, "variables": { "id": lead.id, "relative": seconds } })).await?;
        let seek_at = Instant::now();
        self.note(format!(
            "  seek {:+.1} s -> expected video {}; MultiViewer answered {}",
            seconds,
            opt(lead.time.map(|t| (t + seconds).max(0.0)), video_clock),
            opt(answer.pointer("/data/playerSeekTo").and_then(Value::as_f64), video_clock)
        ));
        {
            let mut inner = self.inner();
            inner.last_seek = Some(Instant::now());
            *self.hint.lock().unwrap_or_else(|e| e.into_inner()) = None;
            match target {
                Target::Return => inner.return_to = None,
                Target::At(_) if inner.return_to.is_none() => {
                    inner.return_to = lead.time.map(|t| (lead.id.clone(), t));
                }
                _ => {}
            }
            inner.status.can_return = inner.return_to.is_some();
        }
        // Also with one player: the live timing has to come along to the new moment.
        self.wait_for_video(&lead.id, lead.time.map(|t| (t + seconds).max(0.0))).await;
        self.sync_after_seek(&lead).await?;
        // The Companion windows start again from the new moment.
        self.jumps.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let target_ms = match target {
            Target::At(t) => Some(t),
            _ => None,
        };
        self.report_landing(&lead, target_ms, seek_at).await;
        Ok(())
    }

    /// Where did the jump end up, and what does the data show now?
    async fn report_landing(&self, lead: &Player, target_ms: Option<i64>, seek_at: Instant) {
        let Ok((players, _)) = self.look().await else { return };
        let Some(now) = players.iter().find(|p| p.id == lead.id) else { return };
        let mapped = self.mapped(now).and_then(|m| Some((m.offset + now.time? * 1000.0) as i64));
        let data = self.post(json!({ "query": "{ f1LiveTimingState { LapCount } }" })).await.ok();
        let lap = data
            .as_ref()
            .and_then(|d| d.pointer("/data/f1LiveTimingState/LapCount/CurrentLap"))
            .and_then(Value::as_u64);
        // Since the jump the picture has kept playing (except while loading).
        let played = if now.paused { 0.0 } else { seek_at.elapsed().as_secs_f64() };
        let off = match (mapped, target_ms) {
            (Some(m), Some(t)) => {
                format!(" = {:+.1} s from target, {played:.1} s after the jump", (m - t) as f64 / 1000.0)
            }
            _ => String::new(),
        };
        self.note(format!(
            "  result: video {} = {}{off}; live timing data lap {}",
            opt(now.time, video_clock),
            opt(mapped, utc_clock),
            opt(lap, |l| l.to_string())
        ));
    }

    /// Jumps all screens to `at_ms` (track time), `before` seconds earlier.
    pub async fn jump(&self, at_ms: i64, before: u32) -> Result<(), String> {
        self.jump_with(at_ms, before, None).await
    }

    /// Like `jump`, with the message that goes with it, for the log.
    pub async fn jump_with(&self, at_ms: i64, before: u32, label: Option<JumpLabel>) -> Result<(), String> {
        self.seek(Target::At(at_ms - i64::from(before.min(600)) * 1000), label).await
    }

    /// Back to where you were before the first jump.
    pub async fn back(&self) -> Result<(), String> {
        self.seek(Target::Return, None).await
    }

    /// All screens `seconds` further on (negative: back). Pressing in quick succession adds
    /// up to one jump, so that pressing three times does not cost loading three times.
    pub async fn step(&self, seconds: f64) -> Result<(), String> {
        use std::sync::atomic::Ordering::SeqCst;
        self.pending_step.fetch_add((seconds * 1000.0).round() as i64, SeqCst);
        let _busy = self.command_turn().await;
        let ms = self.pending_step.swap(0, SeqCst);
        if ms == 0 {
            // Already included by an earlier press that was still waiting for its turn.
            return Ok(());
        }
        self.seek_logged(Target::By(ms as f64 / 1000.0), None).await
    }
}
