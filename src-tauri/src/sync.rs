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

use crate::common::{epoch_ms, http_client};
use crate::graphql::{self, CLOCK, OLD_CLOCK};
use crate::model::as_millis;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const DEFAULT_LEAD: &str = "F1 LIVE";
const QUERY: &str = "{ players { id state { paused live currentTime interpolatedCurrentTime } streamData { title } } \
     liveTimingClock: f1LiveTimingClock { paused systemTime trackTime } }";
/// Two measurements of the offset are "equal" within this many ms.
const STABLE_MS: f64 = 500.0;
/// Seeked by the user: the picture jumped more than this many seconds.
const MANUAL_JUMP_S: f64 = 5.0;
/// The picture has "arrived" within this many seconds of the target.
const ARRIVED_S: f64 = 3.0;
/// The live timing is keeping up if the clock is this close (ms) to the video time.
const FOLLOW_MS: i64 = 5_000;
/// How often we try to sync after a jump.
const SYNC_TRIES: u32 = 3;
/// For this long after a jump by Companion we do not check whether you seeked yourself.
const QUIET_AFTER_SEEK: Duration = Duration::from_secs(10);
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

#[derive(Debug, Clone)]
struct Player {
    id: String,
    title: String,
    paused: bool,
    live: bool,
    /// Video time in seconds.
    time: Option<f64>,
}

/// Offset between video time and track time for one player.
#[derive(Debug, Clone, PartialEq)]
struct Mapping {
    player: String,
    title: String,
    /// track time (ms) = offset + video time (s) * 1000
    offset: f64,
}

#[derive(Debug, Clone, Copy)]
struct Hint {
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

/// What belongs to a jump, for the log.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JumpLabel {
    pub text: String,
    pub lap: Option<u32>,
    pub tag: Option<String>,
}

/// Track time (ms since 1970) as `HH:MM:SS UTC`.
pub(crate) fn utc_clock(ms: i64) -> String {
    let s = ms.div_euclid(1000);
    format!(
        "{:02}:{:02}:{:02} UTC",
        s.div_euclid(3600).rem_euclid(24),
        s.div_euclid(60).rem_euclid(60),
        s.rem_euclid(60)
    )
}

/// Video time (s) as `H:MM:SS.s`.
fn video_clock(s: f64) -> String {
    let tenths = (s.max(0.0) * 10.0).round() as i64;
    format!("{}:{:02}:{:04.1}", tenths / 36_000, (tenths / 600) % 60, (tenths % 600) as f64 / 10.0)
}

fn opt<T>(v: Option<T>, f: impl Fn(T) -> String) -> String {
    v.map_or_else(|| "?".to_string(), f)
}

/// Where a jump goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    /// To this track time (ms).
    At(i64),
    /// Back to where you were before the first jump.
    Return,
    /// This many seconds further on (negative: back). Does not change the return point.
    By(f64),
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
    /// Address of OpenF1 (timeline.rs); in tests a simulated server.
    archive_url: Arc<Mutex<String>>,
    /// The timeline of a finished session: jumping once more does not ask for anything again.
    archive: Arc<Mutex<Option<(crate::openf1::SessionRef, crate::timeline::Archive)>>>,
}

fn normalise(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

fn parse_players(body: &Value) -> Vec<Player> {
    body.pointer("/data/players")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(Player {
                id: match p.get("id")? {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => return None,
                },
                title: p.pointer("/streamData/title").and_then(Value::as_str).unwrap_or("").to_string(),
                paused: p.pointer("/state/paused").and_then(Value::as_bool).unwrap_or(false),
                live: p.pointer("/state/live").and_then(Value::as_bool).unwrap_or(false),
                time: p
                    .pointer("/state/interpolatedCurrentTime")
                    .and_then(Value::as_f64)
                    .or_else(|| p.pointer("/state/currentTime").and_then(Value::as_f64)),
            })
        })
        .collect()
}

/// The track time MultiViewer is showing now (ms since 1970).
pub fn track_now(clock: &Value, now_ms: u64) -> Option<i64> {
    let track = as_millis(clock.get("trackTime"))?;
    let paused = clock.get("paused").and_then(Value::as_bool)?;
    let extra = if paused { 0.0 } else { (now_ms as f64 - as_millis(clock.get("systemTime"))?).max(0.0) };
    Some((track + extra) as i64)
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
            archive_url: Arc::new(Mutex::new(
                std::env::var("COMPANION_OPENF1_URL").unwrap_or_else(|_| crate::openf1::DEFAULT_URL.to_string()),
            )),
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

    /// Get the timeline from this OpenF1 (tests).
    pub fn set_archive_url(&self, url: &str) {
        *self.archive_url.lock().unwrap_or_else(|e| e.into_inner()) = url.to_string();
    }

    /// Write the jump log to this file.
    pub fn set_log_path(&self, path: std::path::PathBuf) {
        *self.log_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
    }

    fn note(&self, line: impl Into<String>) {
        self.trace.lock().unwrap_or_else(|e| e.into_inner()).push(line.into());
    }

    /// Writes out the lines of this jump (and to the console).
    fn flush_trace(&self) {
        let lines = std::mem::take(&mut *self.trace.lock().unwrap_or_else(|e| e.into_inner()));
        if lines.is_empty() {
            return;
        }
        let text = lines.join("\n") + "\n\n";
        eprint!("{text}");
        let Some(path) = self.log_path.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
        // Do not grow endlessly: above 1 MB it starts again.
        let too_big = std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = std::fs::OpenOptions::new().create(true).append(!too_big).write(true).truncate(too_big).open(&path);
        if let Ok(mut f) = file {
            use std::io::Write;
            let _ = f.write_all(text.as_bytes());
        }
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

    async fn post(&self, body: Value) -> Result<Value, String> {
        let response = self.http.post(&self.url).json(&body).send().await.map_err(|e| e.to_string())?;
        let body = graphql::read(response).await?;
        match body.pointer("/errors/0/message").and_then(Value::as_str) {
            Some(message) => Err(message.to_string()),
            None => Ok(body),
        }
    }

    /// A query with the clock in it. If MultiViewer does not know the name of the clock, we try
    /// the other one and remember it.
    async fn ask(&self, query: &str) -> Result<Value, String> {
        let with = |old: bool| if old { query.replace(CLOCK, OLD_CLOCK) } else { query.to_string() };
        let old = self.old_clock.load(Ordering::Relaxed);
        match self.post(json!({ "query": with(old) })).await {
            Err(e) if e.contains("iveTimingClock") => {
                let body = self.post(json!({ "query": with(!old) })).await?;
                self.old_clock.store(!old, Ordering::Relaxed);
                Ok(body)
            }
            answer => answer,
        }
    }

    /// Players and clock; updates the status.
    async fn look(&self) -> Result<(Vec<Player>, Value), String> {
        let body = match self.ask(QUERY).await {
            Ok(body) => body,
            Err(e) => {
                let mut inner = self.inner();
                inner.status.state = SyncState::Offline;
                inner.status.titles.clear();
                inner.status.followers = 0;
                inner.status.live = false;
                return Err(e);
            }
        };
        let players = parse_players(&body);
        let clock = body.pointer("/data/liveTimingClock").cloned().unwrap_or(Value::Null);
        let lead = self.seek_lead(&players);
        let mut inner = self.inner();
        let titles: BTreeSet<String> = players.iter().map(|p| p.title.clone()).filter(|t| !t.is_empty()).collect();
        inner.status.titles = titles.into_iter().collect();
        inner.status.followers = players.len().saturating_sub(usize::from(lead.is_some()));
        inner.status.live = lead.or(players.first()).is_some_and(|p| p.live);
        inner.status.following = lead.map(|p| p.title.clone());
        inner.status.state = match lead {
            None => SyncState::NoPlayers,
            Some(p) if p.paused => SyncState::Paused,
            Some(_) if inner.status.state == SyncState::Failed => SyncState::Failed,
            Some(_) => SyncState::Ready,
        };
        if players.is_empty() {
            inner.return_to = None;
            inner.status.can_return = false;
        }
        drop(inner);
        self.update_hint(&players);
        Ok((players, clock))
    }

    /// Updates the track time that the other parts (moments, crashes) use.
    fn update_hint(&self, players: &[Player]) {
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

    fn lead_of<'a>(&self, players: &'a [Player]) -> Option<&'a Player> {
        let wanted = normalise(&self.inner().status.lead);
        players.iter().find(|p| normalise(&p.title) == wanted)
    }

    /// The player that jumps: the chosen leader, else the international feed or the first screen.
    fn seek_lead<'a>(&self, players: &'a [Player]) -> Option<&'a Player> {
        self.lead_of(players)
            .or_else(|| players.iter().find(|p| normalise(&p.title) == "INTERNATIONAL"))
            .or_else(|| players.first())
    }

    /// Is the offset for this player already known?
    fn mapped(&self, lead: &Player) -> Option<Mapping> {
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
    async fn timing_start(&self) -> Option<i64> {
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
    async fn learn_after_sync(&self, lead: &Player) -> Option<bool> {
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
    async fn where_now(&self, lead: &Player, clock: &Value) -> Result<i64, String> {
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

    /// Waits until the leader is at `expected` (s) after a jump and is running again.
    async fn wait_for_video(&self, lead_id: &str, expected: Option<f64>) {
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

    async fn seek_inner(&self, target: Target, label: Option<JumpLabel>) -> Result<(), String> {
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

    /// Pauses or resumes all screens in one request, so that they react almost at the same
    /// time. If something goes wrong there (for example a screen that has just closed), then once
    /// more per screen: one broken screen does not hold up the others.
    async fn set_paused(&self, players: &[Player], paused: bool) -> Result<(), String> {
        let ids: String = (0..players.len()).map(|i| format!(", $id{i}: ID!")).collect();
        let fields: String =
            (0..players.len()).map(|i| format!(" p{i}: playerSetPaused(id: $id{i}, paused: $paused)")).collect();
        let mut variables = json!({ "paused": paused });
        for (i, p) in players.iter().enumerate() {
            variables[format!("id{i}")] = json!(p.id);
        }
        let query = format!("mutation Pause($paused: Boolean{ids}) {{{fields} }}");
        let Err(together) = self.post(json!({ "query": query, "variables": variables })).await else {
            return Ok(());
        };
        self.note(format!("  pause in one request failed ({together}); one by one"));
        let query = "mutation Pause($id: ID!, $paused: Boolean) { playerSetPaused(id: $id, paused: $paused) }";
        let mut first_error = None;
        for p in players {
            if let Err(e) = self.post(json!({ "query": query, "variables": { "id": p.id, "paused": paused } })).await {
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Pauses all screens, or lets them all run again: whatever the leading player is
    /// not doing now. Then syncs, so that everything is on the same picture (like
    /// Shift+Space in MultiViewer). Returns whether everything is now paused.
    pub async fn pause_all(&self) -> Result<bool, String> {
        let _busy = self.command_turn().await;
        let (players, _) = self.look().await?;
        let lead = self.seek_lead(&players).ok_or("noPlayers")?.clone();
        let pause = !lead.paused;
        let first_error = self.set_paused(&players, pause).await.err();
        self.note(format!(
            "--- {} {} {} screens{}",
            chrono_like_now(),
            if pause { "paused" } else { "resumed" },
            players.len(),
            first_error.as_ref().map_or(String::new(), |e| format!("; ERROR: {e}"))
        ));
        if let Some(e) = first_error {
            self.flush_trace();
            return Err(e);
        }
        let synced = self.sync_to(&lead.id).await;
        self.flush_trace();
        // Update the status (Paused/Ready) for the windows straight away.
        let _ = self.look().await;
        synced.map(|()| pause)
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
        let base = self.archive_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let archive = timeline::fetch(&http_client(timeline::TIMEOUT), &base, wanted).await?;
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

/// The time in UTC for the log, without an extra package.
pub(crate) fn chrono_like_now() -> String {
    let ms = epoch_ms() as i64;
    let days = ms.div_euclid(86_400_000);
    // Civil date from days since 1970 (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {}", utc_clock(ms).replace(" UTC", " UTC (computer)"))
}

#[cfg(test)]
mod log_tests {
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

    #[test]
    fn times_are_readable() {
        assert_eq!(utc_clock(1_783_263_600_000 + 3_723_000), "16:02:03 UTC");
        assert_eq!(video_clock(3723.45), "1:02:03.5");
        assert_eq!(video_clock(59.96), "0:01:00.0");
    }
}
