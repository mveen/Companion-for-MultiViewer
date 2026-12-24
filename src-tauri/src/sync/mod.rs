//! Keeping MultiViewer's players in sync, and rewinding. Without Tauri.
//!
//! - Every minute (and shortly after screens are added or closed, or after you seek
//!   yourself) everything is synced to the leading player, normally "F1 LIVE": the other
//!   players and MultiViewer's live timing. Also with only one player, because then the
//!   live timing (and so everything Companion shows) still has to follow the picture.
//!   If the chosen leader is not open, everything follows the international feed or the
//!   first screen.
//! - Rewinding: the leading player jumps, then the rest follows.
//!
//! Where you are in the race we derive from the video time of the leading player plus
//! a fixed offset between picture and track time. We measure that offset right after
//! a sync: then MultiViewer's live timing follows the leader. Outside that the live
//! timing can lag behind (for example if you seek in the picture yourself). We do not use
//! the `Heartbeat` from the data: in MultiViewer it is hours off the clock.
//!
//! This file does the syncing itself, also in the background (`Syncer::run`). Around it:
//! - `players`: asks MultiViewer about its players, chooses the leader and pauses them.
//! - `offset`: the offset between picture and track time.
//! - `jump`: jumping, stepping and going back.
//! - `search`: skipping a red flag and going to the start of the session.
//! - `log`: the log of the jumps.

mod jump;
mod log;
mod offset;
mod players;
mod search;

pub use jump::JumpLabel;
pub(crate) use log::{chrono_like_now, utc_clock};
pub use offset::{TrackHint, track_now};
pub use search::{Skip, is_red};

use crate::common::{epoch_ms, http_client};
use crate::openf1::OpenF1;
use log::{opt, video_clock};
use offset::{Hint, Mapping};
use players::Player;
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const DEFAULT_LEAD: &str = "F1 LIVE";
/// Seeked by the user: the picture jumped more than this many seconds.
const MANUAL_JUMP_S: f64 = 5.0;
/// How often we try to sync after a jump.
const SYNC_TRIES: u32 = 3;
/// For this long after a jump by Companion we do not check whether you seeked yourself.
const QUIET_AFTER_SEEK: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// How often the list of players is checked.
    pub check: Duration,
    /// How often we sync.
    pub every: Duration,
    /// Waiting time after screens were added, so that the new player has loaded.
    pub settle: Duration,
    /// Minimum wait between jumping and syncing.
    pub after_seek: Duration,
    /// How long we wait at most until the picture has loaded after a jump.
    pub video_max: Duration,
    /// How often we check whether the picture is there yet.
    pub poll: Duration,
    /// Waiting time after syncing before we check whether the live timing came along.
    pub after_sync: Duration,
    /// Time between the two measurements of the offset.
    pub sample_gap: Duration,
    /// After the user seeks, wait this long (picture loading) and then sync.
    pub after_manual: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            check: Duration::from_secs(1),
            every: Duration::from_secs(60),
            settle: Duration::from_secs(8),
            after_seek: Duration::from_millis(500),
            video_max: Duration::from_secs(10),
            poll: Duration::from_millis(150),
            after_sync: Duration::from_millis(2000),
            sample_gap: Duration::from_millis(1000),
            after_manual: Duration::from_secs(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SyncState {
    /// MultiViewer cannot be reached.
    #[default]
    Offline,
    /// No player open at all.
    NoPlayers,
    /// The leading player is paused.
    Paused,
    Ready,
    /// Syncing gave an error.
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub enabled: bool,
    pub lead: String,
    /// The screen now being followed: the chosen leader, or a substitute if it is not open.
    pub following: Option<String>,
    pub state: SyncState,
    /// Titles of the open screens (for choosing another leader).
    pub titles: Vec<String>,
    /// Number of other screens following the leader.
    pub followers: usize,
    /// Moment (ms since 1970) of the last successful sync.
    pub last_sync: Option<u64>,
    /// The leading player is showing live pictures: rewinding is not possible.
    pub live: bool,
    /// There is a point to return to.
    pub can_return: bool,
}

struct Inner {
    status: SyncStatus,
    /// Video time (s) of the leading player before the first jump.
    return_to: Option<(String, f64)>,
    mapping: Option<Mapping>,
    /// Last jump by Companion.
    last_seek: Option<Instant>,
}

/// Shared between the background task and the commands from the windows.
#[derive(Clone)]
pub struct Syncer {
    url: String,
    http: reqwest::Client,
    /// This MultiViewer only knows the old name of the clock (see `graphql`).
    old_clock: Arc<AtomicBool>,
    timing: Timing,
    inner: Arc<Mutex<Inner>>,
    hint: Arc<Mutex<Option<Hint>>>,
    jumps: Arc<std::sync::atomic::AtomicU64>,
    /// Log of the jumps (lines of the current jump, and the file).
    trace: Arc<Mutex<Vec<String>>>,
    log_path: Arc<Mutex<Option<std::path::PathBuf>>>,
    /// Only one action on the players runs at a time.
    busy: Arc<tokio::sync::Mutex<()>>,
    /// A command from the user wants its turn: syncing in the background then stops.
    command: Arc<tokio::sync::Notify>,
    /// Until this moment players are added or closed without syncing everything
    /// again: the Director is switching an onboard and syncs it itself.
    quiet_until: Arc<Mutex<Option<Instant>>>,
    /// Seek steps (ms) that still have to happen: pressing in quick succession adds up.
    pending_step: Arc<std::sync::atomic::AtomicI64>,
    /// A search is running (skipping a red flag, to the start).
    searching: Arc<std::sync::atomic::AtomicBool>,
    /// Request to stop that search.
    cancel: Arc<std::sync::atomic::AtomicBool>,
    /// The way to OpenF1 (timeline.rs); in tests a simulated server.
    openf1: Arc<Mutex<OpenF1>>,
    /// The timeline of a finished session: jumping once more does not ask for anything again.
    archive: Arc<Mutex<Option<(crate::openf1::SessionRef, crate::timeline::Archive)>>>,
}

impl Syncer {
    pub fn new(url: String, timing: Timing) -> Self {
        Syncer {
            url,
            http: http_client(Duration::from_secs(5)),
            old_clock: Arc::default(),
            timing,
            inner: Arc::new(Mutex::new(Inner {
                status: SyncStatus { enabled: true, lead: DEFAULT_LEAD.to_string(), ..SyncStatus::default() },
                return_to: None,
                mapping: None,
                last_seek: None,
            })),
            hint: Arc::default(),
            jumps: Arc::default(),
            trace: Arc::default(),
            log_path: Arc::default(),
            busy: Arc::default(),
            command: Arc::default(),
            quiet_until: Arc::default(),
            pending_step: Arc::default(),
            searching: Arc::default(),
            cancel: Arc::default(),
            openf1: Arc::new(Mutex::new(OpenF1::shared())),
            archive: Arc::default(),
        }
    }

    /// For the coming `period` no new sync because players were added or closed.
    pub fn quiet_for(&self, period: Duration) {
        *self.quiet_until.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + period);
    }

    fn quiet(&self) -> bool {
        self.quiet_until.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|until| Instant::now() < until)
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> SyncStatus {
        self.inner().status.clone()
    }

    pub fn configure(&self, enabled: bool, lead: &str) {
        let lead = lead.trim();
        let mut inner = self.inner();
        inner.status.enabled = enabled;
        inner.status.lead = if lead.is_empty() { DEFAULT_LEAD.to_string() } else { lead.to_string() };
    }

    /// Syncs the other screens after a jump, and repeats that until the live
    /// timing keeps up (after a large jump the first time sometimes misses).
    async fn sync_after_seek(&self, lead: &Player) -> Result<(), String> {
        let mut result = Ok(());
        for attempt in 1..=SYNC_TRIES {
            result = self.sync_to(&lead.id).await;
            self.note(format!("  sync {attempt}: {}", if result.is_ok() { "sent" } else { "FAILED" }));
            match self.learn_after_sync(lead).await {
                Some(false) if attempt < SYNC_TRIES => {}
                _ => break,
            }
        }
        result
    }

    async fn sync_to(&self, id: &str) -> Result<(), String> {
        let query = "mutation Sync($id: ID!) { playerSync(id: $id) }";
        let result = self.post(json!({ "query": query, "variables": { "id": id } })).await;
        let mut inner = self.inner();
        match result {
            Ok(_) => {
                inner.status.last_sync = Some(epoch_ms());
                inner.status.state = SyncState::Ready;
                Ok(())
            }
            Err(e) => {
                inner.status.state = SyncState::Failed;
                Err(e)
            }
        }
    }

    /// The turn for a command from the user. It does not have to wait until syncing
    /// in the background is done (that takes seconds); only for another command.
    async fn command_turn(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.command.notify_waiters();
        self.busy.lock().await
    }

    /// Syncs all screens with the leader now.
    pub async fn sync_now(&self) -> Result<(), String> {
        let _busy = self.command_turn().await;
        self.sync_inner(false).await
    }

    /// Syncing in the background. `None`: aborted, because the user asked for something.
    async fn sync_in_background(&self, after_scrub: bool) -> Option<Result<(), String>> {
        let command = self.command.notified();
        tokio::pin!(command);
        command.as_mut().enable();
        let sync = async {
            let _busy = self.busy.lock().await;
            self.sync_inner(after_scrub).await
        };
        tokio::select! {
            result = sync => Some(result),
            () = command => {
                self.note("  stopped: you asked for something else");
                None
            }
        }
    }

    /// `after_scrub`: the user seeked. Then first wait until the picture has loaded, and sync
    /// again as long as the live timing does not come along (otherwise it lagged until the next
    /// minute). The caller already has `busy`.
    async fn sync_inner(&self, after_scrub: bool) -> Result<(), String> {
        let (players, clock) = self.look().await?;
        // Also with one player: then only the live timing comes along.
        let lead = self.seek_lead(&players).ok_or("noPlayers")?;
        // One line in the log: how far out of step was the live timing?
        let mapped = self.mapped(lead).and_then(|m| Some((m.offset + lead.time? * 1000.0) as i64));
        let drift = match (mapped, track_now(&clock, epoch_ms())) {
            (Some(m), Some(c)) => format!("live timing was {:+.1} s from the video", (c - m) as f64 / 1000.0),
            _ => "offset not learned yet".to_string(),
        };
        let lead = lead.clone();
        if after_scrub && !lead.live {
            self.note(format!(
                "--- {} sync of {} screens to \"{}\" after scrubbing to {}: {drift}",
                chrono_like_now(),
                players.len(),
                lead.title,
                opt(lead.time, video_clock)
            ));
            self.wait_for_video(&lead.id, lead.time).await;
            let result = self.sync_after_seek(&lead).await;
            self.flush_trace();
            return result;
        }
        let result = self.sync_to(&lead.id).await;
        self.note(format!(
            "--- {} sync of {} screens to \"{}\" at {}: {drift}; {}",
            chrono_like_now(),
            players.len(),
            lead.title,
            opt(lead.time, video_clock),
            if result.is_ok() { "sent" } else { "FAILED" }
        ));
        if result.is_ok() && !lead.live {
            self.learn_after_sync(&lead).await;
        }
        self.flush_trace();
        result
    }

    /// The background task. `changed` gets every new status.
    pub async fn run(&self, changed: impl Fn(SyncStatus) + Send) {
        let mut sent: Option<SyncStatus> = None;
        let mut known: BTreeSet<String> = BTreeSet::new();
        let mut due = Instant::now() + self.timing.settle;
        let mut last_seen: Option<(String, f64, Instant)> = None;
        let mut manual = false;
        loop {
            let enabled = self.status().enabled;
            let looked = {
                let _busy = self.busy.lock().await;
                self.look().await
            };
            // Seeked in MultiViewer by the user? Then sync everything as soon as possible.
            if let Ok((players, _)) = &looked
                && let Some(lead) = self.seek_lead(players)
                && let (Some(t), false) = (lead.time, lead.live)
            {
                if let Some((id, before, at)) = &last_seen
                    && *id == lead.id
                {
                    let expected = if lead.paused { *before } else { before + at.elapsed().as_secs_f64() };
                    let quiet = self.inner().last_seek.is_none_or(|s| s.elapsed() >= QUIET_AFTER_SEEK);
                    if quiet && (t - expected).abs() > MANUAL_JUMP_S {
                        self.note(format!(
                            "--- {} video moved by hand from {} to {}: syncing in {:.0} s",
                            chrono_like_now(),
                            video_clock(expected),
                            video_clock(t),
                            self.timing.after_manual.as_secs_f64()
                        ));
                        self.flush_trace();
                        due = Instant::now() + self.timing.after_manual;
                        manual = true;
                    }
                }
                last_seen = Some((lead.id.clone(), t, Instant::now()));
            }
            if let Ok((players, _)) = looked {
                let ids: BTreeSet<String> = players.iter().map(|p| p.id.clone()).collect();
                if ids != known {
                    known = ids;
                    if !self.quiet() {
                        due = Instant::now() + self.timing.settle;
                    }
                }
                let state = self.status().state;
                if enabled && matches!(state, SyncState::Ready | SyncState::Failed) && Instant::now() >= due {
                    let result = self.sync_in_background(manual).await;
                    last_seen = None;
                    if let Some(result) = result {
                        match result {
                            Ok(()) if manual => {
                                // The Companion windows start again too.
                                self.jumps.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            }
                            Ok(()) => {}
                            Err(e) => eprintln!("[companion] could not sync the players: {e}"),
                        }
                        manual = false;
                        due = Instant::now() + self.timing.every;
                    } else {
                        // After the command it still has to happen, because it was not finished.
                        due = Instant::now() + if manual { self.timing.after_manual } else { self.timing.settle };
                    }
                }
            } else {
                known.clear();
            }
            let status = self.status();
            if sent.as_ref() != Some(&status) {
                changed(status.clone());
                sent = Some(status);
            }
            tokio::time::sleep(self.timing.check).await;
        }
    }
}
