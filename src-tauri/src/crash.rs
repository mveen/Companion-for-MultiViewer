//! Crash detection: works out from the MultiViewer data which cars seem to have
//! crashed. Pure logic without Tauri or network, so it can be checked completely
//! with `cargo test`.
//!
//! How it works in short:
//! - For each measurement (new `CarData` entry) we look at the revs and speed of
//!   each car. "Abnormal" means: 0 revs, or a speed below the threshold.
//! - Only after `samples_to_confirm` abnormal measurements in a row (3 by
//!   default, about 2 seconds) does it become an alert.
//! - We only look while the session is running (`Started`), the track is not red
//!   and the start grace period is over. That keeps the formation lap and lining
//!   up on the grid out of the detection.
//! - After a red flag (standing start with one or more formation laps) the cars
//!   drive round and take their places on the grid one by one. Those are not
//!   crashes. That is why, in a race, a "restart guard" is on from the red flag
//!   or from a message about a formation lap or standing start. It only goes off
//!   once the grid has first filled up and then empties again (lights out).
//!   An extra formation lap switches it on again.
//! - If the messages already have "RACE START" after the last restart message,
//!   the start has been and the guard does not go on (or goes off again at once).
//! - An alert stays up for `display_ms` (30 seconds by default) as long as the car
//!   does not drive off. If it drives again, or is in the pit lane, the alert goes.
//!   It does not come back while the car stands still.
//! - After a hard impact the telemetry can freeze: in Japan 2026 Bearman was already
//!   standing still while `CarData` kept giving 93 km/h for another 35 seconds. So we also
//!   look at the GPS position (`note_positions`). If a car does not move for `STILL_MS` and
//!   its telemetry has been frozen for that long too, that is an alert. If a yellow flag has
//!   just come out, `STILL_CAUTION_MS` is already enough. The position alone is not enough:
//!   it can stall by itself while the car is driving.

use serde::Serialize;
use crate::model::{messages, RaceControlMessage};
use crate::positions::CarPositions;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// Number of abnormal measurements in a row before it becomes an alert.
pub const SAMPLES_TO_CONFIRM: u32 = 3;
/// Number of normal measurements in a row before a car can be reported again.
pub const SAMPLES_TO_RECOVER: u32 = 4;
/// How long an alert stays visible (default).
pub const DISPLAY_MS: u64 = 30_000;
/// Limits for the setting in the settings window, in seconds.
pub const DISPLAY_SECONDS_MIN: u64 = 5;
pub const DISPLAY_SECONDS_MAX: u64 = 120;

/// Duration set by the user in milliseconds; 0 = not set (then `CrashConfig::display_ms`
/// applies). Applies to alerts that appear after that.
static DISPLAY_MS_SETTING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Sets how long a new alert stays up. Values outside the limits are adjusted.
pub fn set_display_seconds(seconds: u64) {
    let seconds = seconds.clamp(DISPLAY_SECONDS_MIN, DISPLAY_SECONDS_MAX);
    DISPLAY_MS_SETTING.store(seconds * 1000, std::sync::atomic::Ordering::Relaxed);
}
/// Waiting time after a session (re)starts, so that the start gives no alerts.
pub const START_GRACE_MS: u64 = 10_000;
/// Speed threshold (km/h) in a race under green.
pub const SPEED_LIMIT_RACE: f64 = 30.0;
/// Speed threshold (km/h) in practice, qualifying and under (V)SC.
pub const SPEED_LIMIT_SLOW: f64 = 10.0;

/// The restart guard stays on this long without a new sign from the grid, a message
/// or a red flag. A formation lap including taking the grid is shorter than that.
/// While the red flag is out, or the grid is filling up, it keeps being renewed.
pub const GUARD_MS: u64 = 4 * 60 * 1_000;
/// After a jump in time (rewinding) and when starting up in the middle of a
/// restart: how long the guard applies without us having seen a grid.
pub const HISTORY_GUARD_MS: u64 = 150_000;
/// A message about a restart counts if it is at most this old.
pub const HISTORY_WINDOW_SECS: f64 = 15.0 * 60.0;
/// A jump in measurement time larger than this (seconds) is rewinding or fast-forwarding.
pub const SEEK_JUMP_SECS: f64 = 10.0;
/// Position and telemetry must both stand still this long for an alert. If the signal of a
/// moving car drops out for a moment, both freeze as well: in eight races of 2026 for up to 4.2
/// seconds on track (OpenF1). With a real impact it lasted at least 10 seconds.
pub const STILL_MS: i64 = 6_000;
/// The same if a yellow flag (or Safety Car) has just come out too: that confirms the impact, so
/// we do not have to wait until signal loss is ruled out.
pub const STILL_CAUTION_MS: i64 = 2_000;
/// That flag may have come this long before the car came to a halt. The sector of the flag does
/// not count: race control's numbers do not match MultiViewer's at every circuit
/// (Suzuka 2026: flag in sector 21, car in sector 14).
const CAUTION_BEFORE_MS: i64 = 5_000;
/// If more cars freeze at the same time, only `STILL_MS` applies.
const MAX_CONFIRMED: usize = 2;
/// This long in the same place: the car no longer counts as driving.
const PARKED_MS: i64 = 1_000;
/// Slower than this according to the positions (the unit is 10 cm, so 18 km/h) counts as
/// standing still. Not zero: after an impact the measured position can keep drifting (Sainz in
/// Austria 2026: 8 km/h, for a whole minute).
const STILL_SPEED: f64 = 50.0;
/// We measure that speed over at least this time.
const PLACE_STEP_MS: i64 = 400;
/// If the positions are further behind the telemetry than this, we do not use them.
const POSITION_LAG_MS: i64 = 5_000;
/// Speed (km/h) above which a car is "driving" when recognising lights out.
const MOVING_SPEED: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrashConfig {
    pub samples_to_confirm: u32,
    pub samples_to_recover: u32,
    pub display_ms: u64,
    pub start_grace_ms: u64,
}

impl Default for CrashConfig {
    fn default() -> Self {
        Self {
            samples_to_confirm: SAMPLES_TO_CONFIRM,
            samples_to_recover: SAMPLES_TO_RECOVER,
            display_ms: DISPLAY_MS,
            start_grace_ms: START_GRACE_MS,
        }
    }
}

/// One alert as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashAlert {
    /// Increasing number; the window recognises a new alert by it.
    pub id: u64,
    pub number: String,
    pub name: String,
    pub tla: String,
    /// Team colour as `#RRGGBB`.
    pub color: String,
}

#[derive(Debug, Clone)]
struct Shown {
    alert: CrashAlert,
    until_ms: u64,
    /// End in measurement time (seconds), so that during fast playback too the alert goes
    /// after the set duration of session time, not only after that duration in real time.
    until_secs: Option<f64>,
    /// Measurements in a row in which the car is driving again.
    moving: u32,
}

#[derive(Debug, Default, Clone)]
struct DriverTrack {
    /// Abnormal measurements in a row.
    weird: u32,
    /// Normal measurements in a row.
    ok: u32,
    /// Already reported and not yet driving normally again.
    latched: bool,
    /// At the start of the current run the car had already retired or stopped
    /// (official flag), so it is not news.
    excused: bool,
    /// After a jump in time: the car has been seen driving since. A car that was already
    /// standing still when we started looking again is not news: without this the alert
    /// came back after every jump for a car that has been standing still for minutes.
    seen_moving: bool,
}

/// Where a car is and since when it has been (almost) standing still there (track time in ms).
#[derive(Debug, Clone, Copy)]
struct Place {
    x: i32,
    y: i32,
    /// When `x` and `y` were measured.
    measured: i64,
    since: i64,
    at: i64,
    /// The car has driven since we started looking.
    moved: bool,
}

/// The latest speed and revs, and since when they have been exactly that (track time in ms).
#[derive(Debug, Clone, Copy)]
struct Telemetry {
    speed: f64,
    rpm: Option<f64>,
    since: i64,
}

/// What position and telemetry together say about a car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Motion {
    /// No usable position: only the telemetry counts.
    Unknown,
    Driving,
    /// Is standing still or the telemetry is frozen, but not yet certain enough for an alert.
    Doubtful,
    /// Has been standing still briefly with frozen telemetry, and a yellow flag has just come out.
    Confirmed,
    /// Is standing still while the telemetry has been frozen for a long time too.
    Stuck,
}

#[derive(Debug, Clone)]
pub struct CrashDetector {
    config: CrashConfig,
    tracks: HashMap<String, DriverTrack>,
    shown: Vec<Shown>,
    /// Cars now standing still on track, with the number of measurements in a row in which they
    /// are driving again. Unlike an alert this stays until the car drives off or is in the
    /// pit lane, even if it was already standing still when we started looking.
    standing: HashMap<String, u32>,
    next_id: u64,
    last_utc: Option<String>,
    /// Last measurement in which we checked whether a reported car is driving again.
    release_utc: Option<String>,
    last_secs: Option<f64>,
    was_started: bool,
    grace_until_ms: u64,
    /// Restart guard: no alerts are given until this time.
    guard_until_ms: u64,
    /// The grid has filled up (most cars stood still) since the guard went on.
    grid_seen: bool,
    /// Race control messages we have already seen.
    seen_messages: HashSet<String>,
    messages_baselined: bool,
    /// Announced extra formation laps that still have to be driven. Driving off
    /// for those looks like "lights out" but is not.
    extra_laps: u32,
    /// We have just rewound or the app has just started: the next start grace period
    /// is then not needed if the field is already driving (see `field_is_moving`).
    resumed: bool,
    /// Cars count as "already seen driving" (normal). Not after a jump in time:
    /// then a car first has to drive before it can be reported.
    assume_moving: bool,
    places: HashMap<String, Place>,
    telemetry: HashMap<String, Telemetry>,
    /// Latest track status, and when danger on track was last reported
    /// (track time in ms).
    track_code: Option<String>,
    caution_at: Option<i64>,
}

impl Default for CrashDetector {
    fn default() -> Self {
        Self::new(CrashConfig::default())
    }
}

// ---------- reading data ----------

fn code_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn flag(timing: Option<&Value>, key: &str) -> bool {
    timing
        .and_then(|t| t.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Team colour as `#RRGGBB`; a neutral grey for rubbish input.
fn color_of(raw: &str) -> String {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_uppercase())
    } else {
        "#808080".to_string()
    }
}

struct Driver {
    number: String,
    name: String,
    tla: String,
    color: String,
}

/// All drivers from `DriverList`, sorted by number (for a fixed order).
fn drivers(state: &Value) -> Vec<Driver> {
    let Some(Value::Object(list)) = state.get("DriverList") else {
        return Vec::new();
    };
    let mut result: Vec<Driver> = list
        .iter()
        .filter(|(key, _)| !key.starts_with('_'))
        .filter_map(|(key, value)| {
            let info = value.as_object()?;
            let number = match info.get("RacingNumber") {
                Some(v) => code_of(Some(v)),
                None => key.clone(),
            };
            let number = if number.is_empty() { key.clone() } else { number };
            let tla = text(info.get("Tla"));
            let first = text(info.get("FirstName"));
            let last = text(info.get("LastName"));
            let name = if !first.is_empty() && !last.is_empty() {
                format!("{first} {}", last.to_uppercase())
            } else if !tla.is_empty() {
                tla.clone()
            } else {
                number.clone()
            };
            Some(Driver {
                number,
                name,
                tla,
                color: color_of(&text(info.get("TeamColour"))),
            })
        })
        .collect();
    result.sort_by(|a, b| match (a.number.parse::<u32>(), b.number.parse::<u32>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.number.cmp(&b.number),
    });
    result
}

/// The newest entry from `CarData.Entries` (highest `Utc`; without a time: the last one).
fn latest_cars(state: &Value) -> Option<(&Map<String, Value>, Option<String>)> {
    let entries = state.get("CarData")?.get("Entries")?.as_array()?;
    let best = entries
        .iter()
        .filter(|e| e.get("Cars").map(Value::is_object).unwrap_or(false))
        .max_by(|a, b| {
            let ua = a.get("Utc").and_then(Value::as_str).unwrap_or("");
            let ub = b.get("Utc").and_then(Value::as_str).unwrap_or("");
            ua.cmp(ub)
        })?;
    let cars = best.get("Cars")?.as_object()?;
    let utc = best.get("Utc").and_then(Value::as_str).map(str::to_string);
    Some((cars, utc))
}

/// Channel 0 = revs, 2 = speed (km/h). Can be an object with digits as
/// keys or a list.
fn channel(cars: &Map<String, Value>, number: &str, index: usize) -> Option<f64> {
    let channels = cars.get(number)?.get("Channels")?;
    let value = match channels {
        Value::Object(map) => map.get(&index.to_string()),
        Value::Array(items) => items.get(index),
        _ => None,
    }?;
    value.as_f64().filter(|v| v.is_finite())
}

/// Speed threshold for this session and track status.
pub fn speed_limit(session_type: &str, track_code: &str) -> f64 {
    let kind = session_type.trim().to_lowercase();
    // Unknown session type: be careful (low threshold, fewer alerts).
    if kind != "race" || matches!(track_code, "4" | "6" | "7") {
        SPEED_LIMIT_SLOW
    } else {
        SPEED_LIMIT_RACE
    }
}

/// Is the field driving round (at least 6 cars outside the pit lane, half of them above
/// `MOVING_SPEED` and hardly any standing still)? Then it is not a start or grid.
fn field_is_moving(state: &Value, cars: &Map<String, Value>) -> bool {
    let lines = state.get("TimingData").and_then(|t| t.get("Lines"));
    let (mut total, mut stopped, mut moving) = (0usize, 0usize, 0usize);
    for driver in drivers(state) {
        if flag(lines.and_then(|l| l.get(&driver.number)), "InPit") {
            continue;
        }
        let Some(speed) = channel(cars, &driver.number, 2) else { continue };
        total += 1;
        if speed <= SPEED_LIMIT_SLOW {
            stopped += 1;
        }
        if speed > MOVING_SPEED {
            moving += 1;
        }
    }
    let share = |count: usize| count as f64 / total.max(1) as f64;
    total >= 6 && share(moving) >= 0.5 && share(stopped) <= 0.15
}

impl CrashDetector {
    /// The duration of a new alert: the user's setting, otherwise the default.
    fn display_ms(&self) -> u64 {
        match DISPLAY_MS_SETTING.load(std::sync::atomic::Ordering::Relaxed) {
            0 => self.config.display_ms,
            ms => ms,
        }
    }

    pub fn new(config: CrashConfig) -> Self {
        Self {
            config,
            tracks: HashMap::new(),
            shown: Vec::new(),
            standing: HashMap::new(),
            next_id: 1,
            last_utc: None,
            release_utc: None,
            last_secs: None,
            was_started: false,
            grace_until_ms: 0,
            guard_until_ms: 0,
            grid_seen: false,
            seen_messages: HashSet::new(),
            messages_baselined: false,
            extra_laps: 0,
            resumed: true,
            assume_moving: true,
            places: HashMap::new(),
            telemetry: HashMap::new(),
            track_code: None,
            caution_at: None,
        }
    }

    /// Forgets everything (for example if MultiViewer can no longer be reached, no
    /// session is running or we have rewound).
    pub fn reset(&mut self) {
        self.tracks.clear();
        self.shown.clear();
        self.standing.clear();
        self.last_utc = None;
        self.release_utc = None;
        self.last_secs = None;
        self.was_started = false;
        self.grace_until_ms = 0;
        self.guard_until_ms = 0;
        self.grid_seen = false;
        self.seen_messages.clear();
        self.messages_baselined = false;
        self.extra_laps = 0;
        self.resumed = true;
        self.assume_moving = true;
        self.places.clear();
        self.telemetry.clear();
        self.track_code = None;
        self.caution_at = None;
    }

    /// Remembers where the cars are. May come less often than `update`.
    pub fn note_positions(&mut self, positions: &CarPositions) {
        let at = positions.at;
        for car in &positions.cars {
            let fresh = Place { x: car.x, y: car.y, measured: at, since: at, at, moved: false };
            let place = self.places.entry(car.number.clone()).or_insert(fresh);
            if at < place.at || (at - place.at) as f64 > SEEK_JUMP_SECS * 1000.0 {
                *place = fresh;
                continue;
            }
            place.at = at;
            let elapsed = at - place.measured;
            if elapsed >= PLACE_STEP_MS {
                let distance = f64::from(car.x - place.x).hypot(f64::from(car.y - place.y));
                let slow = distance * 1000.0 / elapsed as f64 <= STILL_SPEED;
                let (since, moved) = if slow { (place.since, place.moved) } else { (at, true) };
                *place = Place { since, moved, ..fresh };
            }
        }
    }

    /// Remembers since when speed and revs have been exactly the same.
    fn note_telemetry(&mut self, cars: &Map<String, Value>, now: i64) {
        for number in cars.keys() {
            let Some(speed) = channel(cars, number, 2) else {
                self.telemetry.remove(number);
                continue;
            };
            let rpm = channel(cars, number, 0);
            let known = self.telemetry.entry(number.clone()).or_insert(Telemetry { speed, rpm, since: now });
            if known.speed != speed || known.rpm != rpm {
                *known = Telemetry { speed, rpm, since: now };
            }
        }
    }

    /// Remembers when a yellow flag or Safety Car last came out.
    fn note_caution(&mut self, state: &Value, track_code: &str, now: i64) {
        let flagged = messages(state)
            .iter()
            .rev()
            .filter(|m| is_yellow_message(m))
            .find_map(|m| utc_millis(&m.utc).filter(|at| *at <= now));
        // Only a change counts: we do not know how long the first status has applied.
        let changed = self.track_code.as_deref().is_some_and(|code| code != track_code)
            && matches!(track_code, "2" | "4" | "6");
        self.track_code = Some(track_code.to_string());
        self.caution_at = self.caution_at.max(flagged).max(changed.then_some(now));
    }

    fn motion(&self, number: &str, now: Option<i64>) -> Motion {
        let (Some(place), Some(telemetry), Some(now)) = (self.places.get(number), self.telemetry.get(number), now)
        else {
            return Motion::Unknown;
        };
        if (now - place.at).abs() > POSITION_LAG_MS {
            return Motion::Unknown;
        }
        let still = place.at - place.since;
        let hangs = now - telemetry.since >= STILL_MS;
        if hangs && still >= STILL_MS {
            Motion::Stuck
        } else if still >= STILL_CAUTION_MS
            && now - telemetry.since >= STILL_CAUTION_MS
            && self.caution_at.is_some_and(|at| at >= place.since - CAUTION_BEFORE_MS)
        {
            Motion::Confirmed
        } else if hangs || still >= PARKED_MS || !place.moved {
            Motion::Doubtful
        } else {
            Motion::Driving
        }
    }

    /// The alerts now visible, oldest first.
    pub fn alerts(&self) -> Vec<CrashAlert> {
        self.shown.iter().map(|s| s.alert.clone()).collect()
    }

    /// Is this car standing still on track now?
    pub fn is_standing(&self, number: &str) -> bool {
        self.standing.contains_key(number)
    }

    /// Removes alerts of cars that are driving again or are in the pit lane. This
    /// always happens, also under red or during a restart.
    fn release_moved(&mut self, state: &Value, cars: &Map<String, Value>, utc: Option<&str>) {
        if utc.is_some() && self.release_utc.as_deref() == utc {
            return;
        }
        self.release_utc = utc.map(str::to_string);
        let lines = state.get("TimingData").and_then(|t| t.get("Lines"));
        let needed = self.config.samples_to_recover;
        let now = utc.and_then(utc_millis);
        // A frozen speed is not driving off.
        let doubtful: HashSet<String> = self
            .shown
            .iter()
            .map(|s| s.alert.number.clone())
            .chain(self.standing.keys().cloned())
            .filter(|n| !matches!(self.motion(n, now), Motion::Unknown | Motion::Driving))
            .collect();
        // Counts the measurements in which the car is driving; `false` once it no longer stands still.
        let still_there = |number: &str, moving: &mut u32| {
            if flag(lines.and_then(|l| l.get(number)), "InPit") {
                return false;
            }
            let driving = matches!(channel(cars, number, 2), Some(v) if v > SPEED_LIMIT_RACE)
                && channel(cars, number, 0) != Some(0.0)
                && !doubtful.contains(number);
            *moving = if driving { *moving + 1 } else { 0 };
            *moving < needed
        };
        self.shown.retain_mut(|shown| still_there(&shown.alert.number, &mut shown.moving));
        self.standing.retain(|number, moving| still_there(number, moving));
    }

    fn reset_streaks(&mut self) {
        for track in self.tracks.values_mut() {
            track.weird = 0;
            track.ok = 0;
        }
    }

    fn guard_active(&self, now_ms: u64) -> bool {
        now_ms < self.guard_until_ms
    }

    fn arm_guard(&mut self, now_ms: u64, duration_ms: u64) {
        self.guard_until_ms = self.guard_until_ms.max(now_ms.saturating_add(duration_ms));
    }

    /// Looks at the race control messages: a new message about a formation lap or
    /// standing start switches the guard on (again). The first time we look (or
    /// after rewinding) we judge the history: if there is a recent restart
    /// message, the grid may still have to fill up.
    fn scan_messages(&mut self, state: &Value, now_ms: u64, is_race: bool, now_secs: Option<f64>) {
        let all = messages(state);
        let keys: Vec<String> = all
            .iter()
            .map(|m| format!("{}|{}", m.utc, m.message))
            .collect();
        if !self.messages_baselined {
            self.messages_baselined = true;
            self.seen_messages = keys.iter().cloned().collect();
            if is_race {
                // Only a restart message that has not yet been followed by a start counts.
                let recent = all
                    .iter()
                    .rev()
                    .take_while(|m| !is_race_start_message(m))
                    .find(|m| is_restart_message(m));
                if let (Some(message), Some(now)) = (recent, now_secs) {
                    let age = utc_seconds(&message.utc).map(|t| now - t);
                    if matches!(age, Some(a) if a <= HISTORY_WINDOW_SECS) {
                        self.arm_guard(now_ms, HISTORY_GUARD_MS);
                    }
                }
            }
            return;
        }
        for (message, key) in all.iter().zip(keys) {
            if !self.seen_messages.insert(key) || !is_race {
                continue;
            }
            if is_race_start_message(message) {
                if self.guard_active(now_ms) {
                    self.guard_until_ms = 0;
                    self.grid_seen = false;
                    self.extra_laps = 0;
                    self.grace_until_ms = now_ms.saturating_add(self.config.start_grace_ms);
                }
            } else if is_restart_message(message) {
                // A new (extra) formation lap: the grid still has to fill up again.
                self.arm_guard(now_ms, GUARD_MS);
                self.grid_seen = false;
                if is_extra_lap_message(message) {
                    self.extra_laps += 1;
                }
            }
        }
    }

    /// Processes the state of MultiViewer (`f1LiveTimingState`) at time
    /// `now_ms` (milliseconds, increasing) and returns the visible alerts.
    pub fn update(&mut self, state: &Value, now_ms: u64) -> Vec<CrashAlert> {
        let status = text(state.get("SessionStatus").and_then(|s| s.get("Status")));
        let session_type = text(state.get("SessionInfo").and_then(|s| s.get("Type")));
        let track_code = code_of(state.get("TrackStatus").and_then(|s| s.get("Status")));
        let is_race = session_type.eq_ignore_ascii_case("race");

        let latest = latest_cars(state);
        let utc = latest.as_ref().and_then(|(_, utc)| utc.clone());
        let now_secs = utc.as_deref().and_then(utc_seconds);

        self.shown.retain(|s| {
            s.until_ms > now_ms && !matches!((s.until_secs, now_secs), (Some(end), Some(now)) if now >= end)
        });

        // Rewinding or fast-forwarding: start everything again.
        if let (Some(previous), Some(now)) = (self.last_secs, now_secs)
            && (now - previous).abs() > SEEK_JUMP_SECS {
                self.reset();
                self.assume_moving = false;
            }
        if now_secs.is_some() {
            self.last_secs = now_secs;
        }

        let started = status == "Started";
        if started && !self.was_started {
            // The grace period is for the race start, when the cars are still standing or
            // accelerating. After rewinding (or starting up) in the middle of a moving field it
            // is not needed and only costs time: a crash is then reported too late.
            let field_running = self.resumed
                && latest.as_ref().is_some_and(|(cars, _)| field_is_moving(state, cars));
            if !field_running {
                self.grace_until_ms = now_ms.saturating_add(self.config.start_grace_ms);
            }
        }
        if started && latest.is_some() {
            self.resumed = false;
        }
        self.was_started = started;

        // Red flag: the restart comes with one or more formation laps; the guard stays
        // on while the flag is out and after that until the grid has been seen.
        let red = track_code == "5" || status == "Aborted";
        if is_race && red {
            self.guard_until_ms = now_ms.saturating_add(GUARD_MS);
            self.grid_seen = false;
        }
        self.scan_messages(state, now_ms, is_race, now_secs);
        let now_track = utc.as_deref().and_then(utc_millis);
        if let Some((cars, _)) = latest {
            if let Some(now) = now_track {
                self.note_telemetry(cars, now);
                self.note_caution(state, &track_code, now);
            }
            self.release_moved(state, cars, utc.as_deref());
        }

        let evaluating = started && track_code != "5" && now_ms >= self.grace_until_ms;
        if !evaluating {
            self.reset_streaks();
            return self.alerts();
        }

        let Some((cars, _)) = latest else {
            self.reset_streaks();
            return self.alerts();
        };
        // Getting the same measurement twice does not count (paused replay,
        // or polling faster than MultiViewer refreshes).
        if let Some(u) = &utc {
            if self.last_utc.as_deref() == Some(u.as_str()) {
                return self.alerts();
            }
            self.last_utc = Some(u.clone());
        }

        let limit = speed_limit(&session_type, &track_code);
        let lines = state.get("TimingData").and_then(|t| t.get("Lines"));
        let field = drivers(state);

        // How many cars are standing still and how many are driving? (Cars in the pit lane
        // do not count.)
        let (mut total, mut stopped, mut moving) = (0usize, 0usize, 0usize);
        for driver in &field {
            let timing = lines.and_then(|l| l.get(&driver.number));
            if flag(timing, "InPit") || (!is_race && flag(timing, "PitOut")) {
                continue;
            }
            let Some(speed) = channel(cars, &driver.number, 2) else { continue };
            total += 1;
            if speed <= SPEED_LIMIT_SLOW {
                stopped += 1;
            }
            if speed > MOVING_SPEED {
                moving += 1;
            }
        }
        let share = |count: usize| count as f64 / total.max(1) as f64;

        // Safety net: if half the field stands still at the same time, that is the grid or a
        // red flag and not a crash, even without a message from race control.
        let mass_stop = stopped >= 6 && share(stopped) >= 0.6;
        if mass_stop {
            self.arm_guard(now_ms, GUARD_MS);
            self.grid_seen = true;
        } else if self.guard_active(now_ms) && stopped >= 5 && share(stopped) >= 0.5 {
            // The grid is filling up.
            self.arm_guard(now_ms, GUARD_MS);
            self.grid_seen = true;
        }
        // Lights out: the grid was full and now empties as the field drives off.
        if self.guard_active(now_ms)
            && self.grid_seen
            && total >= 6
            && share(stopped) <= 0.15
            && share(moving) >= 0.5
        {
            self.grid_seen = false;
            if self.extra_laps > 0 {
                // This is driving off for an extra formation lap, not the start.
                self.extra_laps -= 1;
                self.arm_guard(now_ms, GUARD_MS);
            } else {
                self.guard_until_ms = 0;
                self.grace_until_ms = now_ms.saturating_add(self.config.start_grace_ms);
            }
        }
        if self.guard_active(now_ms) || now_ms < self.grace_until_ms {
            self.reset_streaks();
            return self.alerts();
        }

        // If many cars freeze at the same time, the connection is faltering and it is not a crash.
        let motions: HashMap<String, Motion> = field
            .iter()
            .filter(|d| !flag(lines.and_then(|l| l.get(&d.number)), "InPit"))
            .map(|d| (d.number.clone(), self.motion(&d.number, now_track)))
            .collect();
        let count = |wanted: Motion| motions.values().filter(|m| **m == wanted).count();
        let (stuck, confirmed) = (count(Motion::Stuck), count(Motion::Confirmed));
        let feed_hangs = stuck >= 5 || (stuck >= 2 && stuck * 2 >= motions.len());

        let is_race_session = is_race;
        let assume_moving = self.assume_moving;
        for driver in field {
            let timing = lines.and_then(|l| l.get(&driver.number));
            let in_pit = flag(timing, "InPit");
            let pit_out = flag(timing, "PitOut");
            let track = self.tracks.entry(driver.number.clone()).or_insert_with(|| DriverTrack {
                seen_moving: assume_moving,
                ..DriverTrack::default()
            });

            let Some(speed) = channel(cars, &driver.number, 2) else {
                track.weird = 0;
                track.ok = 0;
                continue;
            };
            let rpm = channel(cars, &driver.number, 0);

            // In the pit lane a car may stand still; in practice/qualifying that
            // also goes for waiting at the pit exit light.
            if in_pit || (!is_race_session && pit_out) {
                track.weird = 0;
                track.ok = 0;
                track.latched = false;
                continue;
            }

            let motion = motions.get(&driver.number).copied().unwrap_or(Motion::Unknown);
            let stuck = !feed_hangs
                && (motion == Motion::Stuck || (motion == Motion::Confirmed && confirmed <= MAX_CONFIRMED));
            let weird = stuck || rpm == Some(0.0) || speed <= limit;
            if weird {
                track.ok = 0;
                if track.weird == 0 {
                    track.excused = flag(timing, "Retired") || flag(timing, "Stopped");
                }
                track.weird = track.weird.saturating_add(1);
                if stuck {
                    // The long standstill is already the confirmation.
                    track.weird = track.weird.max(self.config.samples_to_confirm);
                }
                if track.weird >= self.config.samples_to_confirm {
                    self.standing.entry(driver.number.clone()).or_insert(0);
                }
                if track.weird >= self.config.samples_to_confirm
                    && !track.latched
                    && !track.excused
                    && track.seen_moving
                {
                    track.latched = true;
                    let alert = CrashAlert {
                        id: self.next_id,
                        number: driver.number.clone(),
                        name: driver.name.clone(),
                        tla: driver.tla.clone(),
                        color: driver.color.clone(),
                    };
                    self.next_id += 1;
                    // Never two lines for the same car.
                    self.shown.retain(|s| s.alert.number != alert.number);
                    self.shown.push(Shown {
                        alert,
                        until_ms: now_ms.saturating_add(self.display_ms()),
                        until_secs: now_secs.map(|n| n + self.display_ms() as f64 / 1000.0),
                        moving: 0,
                    });
                }
            } else {
                track.weird = 0;
                if !matches!(motion, Motion::Unknown | Motion::Driving) {
                    // The speed says "driving", but the position or a frozen value says otherwise.
                    track.ok = 0;
                    continue;
                }
                track.ok = track.ok.saturating_add(1);
                if track.ok >= self.config.samples_to_recover {
                    track.latched = false;
                    track.seen_moving = true;
                }
            }
        }

        self.alerts()
    }
}

/// Time in ms since 1970, like `CarPositions::at`.
fn utc_millis(text: &str) -> Option<i64> {
    utc_seconds(text).map(|t| (t * 1000.0).round() as i64)
}

/// A message that announces a restart with one or more formation laps.
fn is_restart_message(message: &RaceControlMessage) -> bool {
    let text = message.message.to_uppercase();
    ["FORMATION LAP", "STANDING START", "RACE WILL RESUME", "RESTART"]
        .iter()
        .any(|marker| text.contains(marker))
}

/// A yellow flag in a sector ("YELLOW IN TRACK SECTOR 21", "DOUBLE YELLOW ...").
fn is_yellow_message(message: &RaceControlMessage) -> bool {
    message.message.to_uppercase().contains("YELLOW IN TRACK SECTOR")
}

/// The message that the race has started.
fn is_race_start_message(message: &RaceControlMessage) -> bool {
    message.message.trim().eq_ignore_ascii_case("RACE START")
}

/// A message that announces an extra formation lap.
fn is_extra_lap_message(message: &RaceControlMessage) -> bool {
    let text = message.message.to_uppercase();
    text.contains("EXTRA FORMATION LAP") || text.contains("ADDITIONAL FORMATION LAP")
}

/// Time as seconds since 1970, from `2026-08-23T15:33:47(.123)(Z)`.
/// Only for measuring differences; the time zone does not matter.
pub fn utc_seconds(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches('Z');
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: i64 = d.next()?.parse().ok()?;
    let day: i64 = d.next()?.parse().ok()?;
    if d.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut t = time.split(':');
    let hours: f64 = t.next()?.parse().ok()?;
    let minutes: f64 = t.next()?.parse().ok()?;
    let seconds: f64 = t.next()?.parse().ok()?;
    if t.next().is_some() {
        return None;
    }
    // Days since 1970 (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as f64 * 86_400.0 + hours * 3_600.0 + minutes * 60.0 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::positions::CarPosition;
    use serde_json::json;

    const STEP_MS: u64 = 250;

    #[derive(Clone)]
    struct Car {
        num: &'static str,
        rpm: f64,
        speed: f64,
        in_pit: bool,
        pit_out: bool,
        retired: bool,
        stopped: bool,
    }

    fn car(num: &'static str, speed: f64) -> Car {
        Car {
            num,
            rpm: 10_500.0,
            speed,
            in_pit: false,
            pit_out: false,
            retired: false,
            stopped: false,
        }
    }

    fn driver_list(cars: &[Car]) -> Value {
        let mut list = serde_json::Map::new();
        for c in cars {
            let entry = match c.num {
                "1" => json!({ "RacingNumber": "1", "Tla": "VER", "FirstName": "Max",
                               "LastName": "Verstappen", "TeamColour": "3671C6" }),
                "44" => json!({ "RacingNumber": "44", "Tla": "HAM", "FirstName": "Lewis",
                                "LastName": "Hamilton", "TeamColour": "27F4D2" }),
                "63" => json!({ "RacingNumber": "63", "Tla": "RUS", "FirstName": "",
                                "LastName": "", "TeamColour": "kapot" }),
                n => json!({ "RacingNumber": n, "Tla": format!("D{n}"), "FirstName": "Driver",
                             "LastName": format!("number {n}"), "TeamColour": "808080" }),
            };
            list.insert(c.num.to_string(), entry);
        }
        Value::Object(list)
    }

    fn state(status: &str, kind: &str, track: &str, utc: &str, cars: &[Car]) -> Value {
        state_with_messages(status, kind, track, utc, cars, &[])
    }

    fn state_with_messages(
        status: &str,
        kind: &str,
        track: &str,
        utc: &str,
        cars: &[Car],
        messages: &[Value],
    ) -> Value {
        let mut channels = serde_json::Map::new();
        let mut lines = serde_json::Map::new();
        for c in cars {
            channels.insert(
                c.num.to_string(),
                json!({ "Channels": { "0": c.rpm, "2": c.speed, "3": 5 } }),
            );
            lines.insert(
                c.num.to_string(),
                json!({ "InPit": c.in_pit, "PitOut": c.pit_out,
                        "Retired": c.retired, "Stopped": c.stopped }),
            );
        }
        json!({
            "DriverList": driver_list(cars),
            "CarData": { "Entries": [ { "Utc": utc, "Cars": channels } ] },
            "TimingData": { "Lines": lines },
            "RaceControlMessages": { "Messages": messages },
            "SessionStatus": { "Status": status },
            "SessionInfo": { "Type": kind },
            "TrackStatus": { "Status": track, "Message": "x" }
        })
    }

    /// Plays measurements, 250 ms apart, with unique timestamps.
    struct Rig {
        det: CrashDetector,
        now: u64,
        n: u32,
        status: &'static str,
        kind: &'static str,
        track: &'static str,
        messages: Vec<Value>,
    }

    /// Timestamp of measurement `n` (250 ms per measurement, from 15:00:00).
    fn iso(n: u32) -> String {
        let total_ms = u64::from(n) * 250;
        let (s, ms) = (total_ms / 1000, total_ms % 1000);
        format!("2026-08-23T{:02}:{:02}:{:02}.{:03}Z", 15 + s / 3600, (s / 60) % 60, s % 60, ms)
    }

    impl Rig {
        fn new(status: &'static str, kind: &'static str, track: &'static str) -> Self {
            Rig {
                det: CrashDetector::default(),
                now: 0,
                n: 0,
                status,
                kind,
                track,
                messages: Vec::new(),
            }
        }
        /// A running race whose start grace period is already over.
        fn race() -> Self {
            let mut rig = Rig::new("Started", "Race", "1");
            for _ in 0..45 {
                rig.tick(&[car("1", 250.0), car("44", 250.0), car("63", 250.0)]);
            }
            rig
        }
        fn tick(&mut self, cars: &[Car]) -> Vec<CrashAlert> {
            self.now += STEP_MS;
            self.n += 1;
            let s = state_with_messages(
                self.status,
                self.kind,
                self.track,
                &iso(self.n),
                cars,
                &self.messages,
            );
            self.det.update(&s, self.now)
        }
        fn ticks(&mut self, count: u32, cars: &[Car]) -> Vec<CrashAlert> {
            let mut last = Vec::new();
            for _ in 0..count {
                last = self.tick(cars);
            }
            last
        }
    }

    fn stopped_one() -> Vec<Car> {
        vec![car("1", 0.0), car("44", 250.0)]
    }

    fn field_with_stopped(stopped: &[&'static str]) -> Vec<Car> {
        ["1", "2", "3", "4", "5", "6", "7", "8"]
            .iter()
            .map(|n| car(n, if stopped.contains(n) { 0.0 } else { 250.0 }))
            .collect()
    }

    #[test]
    fn joining_a_running_field_has_no_start_grace() {
        // Rewinding or starting up in the middle of the race: no 10 s wait.
        let mut rig = Rig::new("Started", "Race", "1");
        let cars = field_with_stopped(&["1"]);
        assert!(rig.ticks(2, &cars).is_empty());
        let alerts = rig.tick(&cars);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].number, "1");
    }

    #[test]
    fn a_standing_grid_at_the_start_still_gets_the_grace() {
        let mut rig = Rig::new("Started", "Race", "1");
        let grid = field_with_stopped(&["1", "2", "3", "4", "5", "6", "7", "8"]);
        assert!(rig.ticks(20, &grid).is_empty());
    }

    #[test]
    fn a_stopped_car_right_after_a_seek_into_the_start_is_not_reported_early() {
        // Only after driving off from the grid (field is moving) does detection start without a wait.
        let mut rig = Rig::new("Started", "Race", "1");
        let grid = field_with_stopped(&["1", "2", "3", "4", "5", "6", "7", "8"]);
        rig.ticks(8, &grid);
        let racing = field_with_stopped(&["1"]);
        assert!(rig.ticks(2, &racing).is_empty());
    }

    /// A measurement that is `secs` seconds further on in measurement time (jump when seeking).
    fn jump_forward(rig: &mut Rig, secs: u32) {
        rig.n += secs * 4;
    }

    #[test]
    fn a_car_that_already_stands_still_is_not_reported_again_after_a_seek() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // Fast-forwarding: the car is still standing still, for minutes already.
        jump_forward(&mut rig, 120);
        assert!(rig.ticks(80, &stopped_one()).is_empty());
        jump_forward(&mut rig, 120);
        assert!(rig.ticks(80, &stopped_one()).is_empty());
    }

    #[test]
    fn a_car_counts_as_standing_until_it_drives_off_also_after_the_alert() {
        let mut rig = Rig::race();
        rig.ticks(2, &stopped_one());
        assert!(!rig.det.is_standing("1"));
        // A minute later: the alert is gone, the car is still there.
        assert!(rig.ticks(240, &stopped_one()).is_empty());
        assert!(rig.det.is_standing("1"));
        assert!(!rig.det.is_standing("44"));
        // Driving off also counts under red, when we are not watching for crashes.
        rig.track = "5";
        rig.ticks(3, &[car("1", 120.0), car("44", 120.0)]);
        assert!(rig.det.is_standing("1"));
        rig.tick(&[car("1", 120.0), car("44", 120.0)]);
        assert!(!rig.det.is_standing("1"));
    }

    #[test]
    fn a_car_in_the_pit_lane_is_not_standing_on_track() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        assert!(rig.det.is_standing("1"));
        rig.tick(&[Car { in_pit: true, ..car("1", 0.0) }, car("44", 250.0)]);
        assert!(!rig.det.is_standing("1"));
    }

    #[test]
    fn a_car_that_already_stood_still_is_standing_after_a_seek_without_an_alert() {
        let mut rig = Rig::race();
        jump_forward(&mut rig, 120);
        let cars = field_with_stopped(&["1"]);
        assert!(rig.ticks(20, &cars).is_empty());
        assert!(rig.det.is_standing("1"));
    }

    #[test]
    fn after_a_seek_a_car_that_drives_and_then_stops_is_reported() {
        let mut rig = Rig::race();
        jump_forward(&mut rig, 120);
        rig.ticks(8, &field_with_stopped(&[]));
        let stopped = field_with_stopped(&["1"]);
        assert!(rig.ticks(2, &stopped).is_empty());
        assert_eq!(rig.tick(&stopped).len(), 1);
    }

    #[test]
    fn an_alert_goes_away_after_the_set_time_in_session_time_even_when_played_fast() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // An hour of fast playback: in real time only a few seconds further on, in
        // measurement time well past the 30 seconds (but without a jump larger than 10 s).
        let mut alerts = rig.det.alerts();
        for _ in 0..30 {
            rig.n += 4 * 8;
            rig.now += STEP_MS;
            let s = state_with_messages(rig.status, rig.kind, rig.track, &iso(rig.n),
                                        &stopped_one(), &rig.messages);
            alerts = rig.det.update(&s, rig.now);
            if alerts.is_empty() {
                break;
            }
        }
        assert!(alerts.is_empty());
    }

    #[test]
    fn needs_three_measurements_not_two() {
        let mut rig = Rig::race();
        assert!(rig.ticks(2, &stopped_one()).is_empty());
        let alerts = rig.tick(&stopped_one());
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].number, "1");
        assert_eq!(alerts[0].name, "Max VERSTAPPEN");
        assert_eq!(alerts[0].tla, "VER");
        assert_eq!(alerts[0].color, "#3671C6");
    }

    #[test]
    fn an_interrupted_streak_starts_over() {
        let mut rig = Rig::race();
        rig.ticks(2, &stopped_one());
        rig.tick(&[car("1", 120.0), car("44", 250.0)]);
        assert!(rig.ticks(2, &stopped_one()).is_empty());
        assert_eq!(rig.tick(&stopped_one()).len(), 1);
    }

    #[test]
    fn zero_rpm_counts_even_at_high_speed() {
        let mut rig = Rig::race();
        let mut dead = car("1", 180.0);
        dead.rpm = 0.0;
        assert_eq!(rig.ticks(4, &[dead]).len(), 1);
    }

    #[test]
    fn no_detection_during_formation_lap_or_on_the_grid() {
        // Before the start the session is Inactive; the cars stand still on the grid.
        let mut rig = Rig::new("Inactive", "Race", "1");
        let grid = [car("1", 0.0), car("44", 0.0), car("63", 0.0)];
        assert!(rig.ticks(200, &grid).is_empty());
    }

    #[test]
    fn grid_start_is_ignored_for_the_grace_period_then_checked() {
        let mut rig = Rig::new("Inactive", "Race", "1");
        let grid = [car("1", 0.0), car("44", 0.0)];
        rig.ticks(20, &grid);
        rig.status = "Started";
        // Lights out: another 10 seconds of grace, even if a car stays put.
        assert!(rig.ticks(39, &grid).is_empty());
        // After that it does count: cars that stay put are reported.
        let alerts = rig.ticks(6, &grid);
        assert_eq!(alerts.len(), 2);
    }

    #[test]
    fn grace_starts_again_after_a_restart() {
        // A session that starts again without a red flag (for example an interrupted
        // practice): 10 seconds of grace, after that it counts again.
        let mut rig = Rig::race();
        rig.status = "Inactive";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
        rig.status = "Started";
        assert!(rig.ticks(39, &stopped_one()).is_empty());
        assert_eq!(rig.ticks(5, &stopped_one()).len(), 1);
    }

    #[test]
    fn nothing_under_red_flag_or_after_the_finish() {
        let mut rig = Rig::race();
        rig.track = "5";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
        rig.track = "1";
        rig.status = "Finished";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
        rig.status = "Finalised";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
    }

    #[test]
    fn cars_in_the_pit_lane_are_excused_and_can_be_reported_later() {
        let mut rig = Rig::race();
        let mut pit = car("1", 0.0);
        pit.in_pit = true;
        assert!(rig.ticks(40, &[pit]).is_empty());
        // Back on track and coming to a halt there: now it does count.
        assert_eq!(rig.ticks(4, &[car("1", 0.0)]).len(), 1);
    }

    #[test]
    fn pit_exit_wait_is_excused_in_practice_but_not_in_a_race() {
        let mut practice = Rig::new("Started", "Practice", "1");
        practice.ticks(45, &[car("1", 200.0)]);
        let mut waiting = car("1", 0.0);
        waiting.pit_out = true;
        assert!(practice.ticks(40, &[waiting.clone()]).is_empty());

        let mut race = Rig::race();
        assert_eq!(race.ticks(4, &[waiting]).len(), 1);
    }

    #[test]
    fn already_retired_cars_are_not_news() {
        let mut rig = Rig::race();
        let mut old = car("1", 0.0);
        old.retired = true;
        assert!(rig.ticks(40, &[old]).is_empty());
        let mut old = car("1", 0.0);
        old.stopped = true;
        let mut rig = Rig::race();
        assert!(rig.ticks(40, &[old]).is_empty());
    }

    #[test]
    fn a_retired_flag_that_appears_during_the_stop_does_not_hide_the_crash() {
        let mut rig = Rig::race();
        rig.ticks(2, &stopped_one());
        let mut late = car("1", 0.0);
        late.retired = true;
        rig.tick(&[late.clone()]);
        assert_eq!(rig.tick(&[late]).len(), 1);
    }

    #[test]
    fn an_alert_is_not_repeated_while_the_car_stays_put() {
        let mut rig = Rig::race();
        assert_eq!(rig.ticks(4, &stopped_one()).len(), 1);
        // After the display time it goes and does not come back.
        assert!(rig.ticks(130, &stopped_one()).is_empty());
        assert_eq!(rig.det.next_id, 2);
    }

    #[test]
    fn a_car_that_drives_off_can_be_reported_again() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        rig.ticks(4, &[car("1", 150.0), car("44", 250.0)]);
        rig.ticks(4, &stopped_one());
        assert!(rig.det.alerts().iter().any(|a| a.id == 2));
    }

    #[test]
    fn an_alert_stays_for_exactly_thirty_seconds_while_the_car_stands_still() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        let shown_at = rig.now;
        // Just before the 30 seconds: still visible.
        let mut alerts = Vec::new();
        while rig.now + STEP_MS < shown_at + DISPLAY_MS {
            alerts = rig.tick(&stopped_one());
        }
        assert_eq!(rig.now, shown_at + DISPLAY_MS - STEP_MS);
        assert_eq!(alerts.len(), 1);
        // At 30 seconds it is gone.
        let alerts = rig.tick(&stopped_one());
        assert_eq!(rig.now, shown_at + DISPLAY_MS);
        assert!(alerts.is_empty());
    }

    #[test]
    fn an_alert_goes_away_when_the_car_drives_off() {
        let mut rig = Rig::race();
        assert_eq!(rig.ticks(4, &stopped_one()).len(), 1);
        let driving = [car("1", 120.0), car("44", 250.0)];
        assert_eq!(rig.ticks(3, &driving).len(), 1);
        assert!(rig.tick(&driving).is_empty());
    }

    #[test]
    fn crawling_or_a_single_speed_spike_keeps_the_alert() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.ticks(20, &[car("1", 27.0), car("44", 250.0)]).len(), 1);
        rig.ticks(3, &[car("1", 90.0), car("44", 250.0)]);
        assert_eq!(rig.ticks(3, &stopped_one()).len(), 1);
        rig.ticks(3, &[car("1", 90.0), car("44", 250.0)]);
        assert_eq!(rig.tick(&stopped_one()).len(), 1);
    }

    #[test]
    fn an_alert_goes_away_under_red_when_the_car_drives_off_or_is_in_the_pits() {
        for in_pit in [false, true] {
            let mut rig = Rig::race();
            rig.ticks(4, &stopped_one());
            rig.status = "Aborted";
            rig.track = "5";
            assert_eq!(rig.ticks(8, &stopped_one()).len(), 1);
            let mut gone = car("1", if in_pit { 0.0 } else { 80.0 });
            gone.in_pit = in_pit;
            assert!(rig.ticks(4, &[gone, car("44", 80.0)]).is_empty());
        }
    }

    #[test]
    fn stopping_again_under_the_safety_car_gives_one_line_only() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        rig.track = "4";
        rig.ticks(8, &[car("1", 20.0), car("44", 90.0)]);
        assert_eq!(rig.ticks(6, &[car("1", 0.0), car("44", 90.0)]).len(), 1);
    }

    fn rc(second: u32, text: &str) -> Value {
        json!({ "Utc": format!("2026-08-23T15:00:{second:02}"), "Category": "Other", "Message": text })
    }

    #[test]
    fn after_race_start_a_seek_needs_only_the_short_grace_period() {
        let mut rig = Rig::new("Started", "Race", "1");
        rig.messages = vec![rc(0, "STANDING START"), rc(1, "RACE START")];
        rig.ticks(41, &[car("1", 200.0), car("44", 250.0)]);
        assert_eq!(rig.ticks(4, &stopped_one()).len(), 1);
    }

    #[test]
    fn a_restart_message_after_race_start_still_guards() {
        let mut rig = Rig::new("Started", "Race", "1");
        rig.messages = vec![rc(0, "RACE START"), rc(1, "STANDING START")];
        rig.ticks(41, &[car("1", 200.0), car("44", 250.0)]);
        assert!(rig.ticks(40, &stopped_one()).is_empty());
    }

    #[test]
    fn a_race_start_message_that_arrives_lifts_the_guard() {
        let mut rig = Rig::new("Started", "Race", "1");
        rig.messages = vec![rc(0, "STANDING START")];
        let driving = [car("1", 200.0), car("44", 250.0)];
        rig.ticks(41, &driving);
        rig.messages.push(rc(11, "RACE START"));
        // Another 10 seconds of grace after the start.
        assert!(rig.ticks(30, &stopped_one()).is_empty());
        assert_eq!(rig.ticks(16, &stopped_one()).len(), 1);
    }

    #[test]
    fn several_crashes_are_listed_one_below_the_other_in_order() {
        let mut rig = Rig::race();
        rig.ticks(4, &[car("1", 0.0), car("44", 250.0), car("63", 250.0)]);
        rig.ticks(2, &[car("1", 0.0), car("44", 250.0), car("63", 250.0)]);
        let alerts = rig.ticks(
            4,
            &[car("1", 0.0), car("44", 0.0), car("63", 250.0)],
        );
        let numbers: Vec<&str> = alerts.iter().map(|a| a.number.as_str()).collect();
        assert_eq!(numbers, vec!["1", "44"]);
        assert_eq!(alerts[0].id, 1);
        assert_eq!(alerts[1].id, 2);
    }

    #[test]
    fn two_cars_in_the_same_measurement_come_out_in_number_order() {
        let mut rig = Rig::race();
        let alerts = rig.ticks(4, &[car("63", 0.0), car("44", 0.0), car("1", 0.0)]);
        let numbers: Vec<&str> = alerts.iter().map(|a| a.number.as_str()).collect();
        assert_eq!(numbers, vec!["1", "44", "63"]);
    }

    #[test]
    fn thresholds_depend_on_session_and_track() {
        assert_eq!(speed_limit("Race", "1"), 30.0);
        assert_eq!(speed_limit("Race", "2"), 30.0);
        assert_eq!(speed_limit("Race", "4"), 10.0);
        assert_eq!(speed_limit("Race", "6"), 10.0);
        assert_eq!(speed_limit("Race", "7"), 10.0);
        assert_eq!(speed_limit("Qualifying", "1"), 10.0);
        assert_eq!(speed_limit("Practice", "1"), 10.0);
        assert_eq!(speed_limit("", "1"), 10.0);
        assert_eq!(speed_limit(" race ", "1"), 30.0);

        // 20 km/h: too slow in a race under green, but not under the safety car.
        let mut green = Rig::race();
        assert_eq!(green.ticks(4, &[car("1", 20.0)]).len(), 1);
        let mut sc = Rig::race();
        sc.track = "4";
        assert!(sc.ticks(20, &[car("1", 20.0)]).is_empty());
        let mut quali = Rig::new("Started", "Qualifying", "1");
        quali.ticks(45, &[car("1", 200.0)]);
        assert!(quali.ticks(20, &[car("1", 20.0)]).is_empty());
        assert_eq!(quali.ticks(4, &[car("1", 5.0)]).len(), 1);
    }

    #[test]
    fn the_same_measurement_twice_counts_once() {
        let mut rig = Rig::race();
        let s = state("Started", "Race", "1", "same", &stopped_one());
        for i in 0..20 {
            rig.det.update(&s, rig.now + i * STEP_MS);
        }
        assert!(rig.det.alerts().is_empty());
    }

    #[test]
    fn uses_the_newest_entry_by_time() {
        let mut rig = Rig::race();
        for i in 0..4 {
            let utc_old = format!("a{i}");
            let utc_new = format!("b{i}");
            let mut s = state("Started", "Race", "1", &utc_new, &stopped_one());
            let old = state("Started", "Race", "1", &utc_old, &[car("1", 250.0), car("44", 250.0)]);
            // New entry comes first, old one after it: the newest (highest Utc) counts.
            let mut entries = s["CarData"]["Entries"].as_array().unwrap().clone();
            entries.push(old["CarData"]["Entries"][0].clone());
            s["CarData"]["Entries"] = Value::Array(entries);
            rig.now += STEP_MS;
            rig.det.update(&s, rig.now);
        }
        // In each measurement the old entry (a) came after the new one (b): b is the newest.
        assert_eq!(rig.det.alerts().len(), 1);
    }

    #[test]
    fn channels_can_also_be_a_list() {
        let mut rig = Rig::race();
        for i in 0..4 {
            let s = json!({
                "DriverList": driver_list(&[car("1", 0.0)]),
                "CarData": { "Entries": [ { "Utc": format!("z{i}"),
                    "Cars": { "1": { "Channels": [10500, 0, 0, 5] } } } ] },
                "SessionStatus": { "Status": "Started" },
                "SessionInfo": { "Type": "Race" },
                "TrackStatus": { "Status": "1" }
            });
            rig.now += STEP_MS;
            rig.det.update(&s, rig.now);
        }
        assert_eq!(rig.det.alerts().len(), 1);
    }

    #[test]
    fn missing_data_gives_no_alert_and_no_panic() {
        let mut det = CrashDetector::default();
        for value in [
            Value::Null,
            json!({}),
            json!({ "SessionStatus": { "Status": "Started" } }),
            json!({ "SessionStatus": 5, "CarData": "kapot", "DriverList": [] }),
            json!({ "SessionStatus": { "Status": "Started" }, "CarData": { "Entries": 3 },
                    "DriverList": { "1": "x" } }),
            json!({ "SessionStatus": { "Status": "Started" },
                    "CarData": { "Entries": [ { "Cars": { "1": { "Channels": "x" } } } ] },
                    "DriverList": { "1": { "Tla": "VER" } } }),
        ] {
            for i in 0..60 {
                assert!(det.update(&value, 1_000 + i * STEP_MS).is_empty());
            }
        }
    }

    #[test]
    fn a_car_without_data_is_not_reported() {
        let mut rig = Rig::race();
        // Car 1 is missing from the car data.
        assert!(rig.ticks(20, &[car("44", 250.0)]).is_empty());
    }

    #[test]
    fn names_fall_back_to_tla_and_number_and_colors_are_checked() {
        let mut rig = Rig::race();
        let alerts = rig.ticks(4, &[car("63", 0.0)]);
        assert_eq!(alerts[0].name, "RUS");
        assert_eq!(alerts[0].color, "#808080");

        assert_eq!(color_of("#abcdef"), "#ABCDEF");
        assert_eq!(color_of(" 3671c6 "), "#3671C6");
        assert_eq!(color_of("12345"), "#808080");
        assert_eq!(color_of("zzzzzz"), "#808080");
        assert_eq!(color_of(""), "#808080");
    }

    #[test]
    fn reset_forgets_everything() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        rig.det.reset();
        assert!(rig.det.alerts().is_empty());
        // After a reset the start grace period applies again.
        assert!(rig.ticks(30, &stopped_one()).is_empty());
    }

    // ---------- restart after a red flag ----------

    fn nums() -> Vec<&'static str> {
        vec!["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20"]
    }

    /// A field of 20 cars; `speeds` determines the speed for each number.
    fn field(speed_of: impl Fn(usize) -> f64) -> Vec<Car> {
        nums().into_iter().enumerate().map(|(i, n)| car(n, speed_of(i))).collect()
    }

    fn red_flag_and_restart(rig: &mut Rig) {
        rig.status = "Aborted";
        rig.track = "5";
        rig.ticks(40, &field(|_| 0.0));
        rig.status = "Started";
        rig.track = "1";
    }

    /// Cars taking their places on the grid one by one: every second one comes to a standstill.
    fn take_grid_places(rig: &mut Rig, alerts: &mut Vec<CrashAlert>) {
        for stopped in 0..=20usize {
            for _ in 0..4 {
                let cars = field(|i| if i < stopped { 0.0 } else { 140.0 });
                alerts.extend(rig.tick(&cars));
            }
        }
    }

    #[test]
    fn standing_restart_after_a_red_flag_gives_no_alerts_on_the_grid() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        let mut alerts = Vec::new();
        // Formation lap: everyone drives round.
        for _ in 0..200 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        // Standing still on the grid for a while, then lights out.
        for _ in 0..80 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        for _ in 0..12 {
            alerts.extend(rig.tick(&field(|_| 90.0)));
        }
        assert!(alerts.is_empty(), "unjustified alerts: {alerts:?}");
    }

    #[test]
    fn a_crash_after_the_standing_restart_is_reported_again() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        let mut alerts = Vec::new();
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        // Lights out, the field drives off.
        for _ in 0..60 {
            alerts.extend(rig.tick(&field(|_| 150.0)));
        }
        assert!(alerts.is_empty());
        // A car comes to a halt: now there is an alert.
        let alerts = rig.ticks(4, &field(|i| if i == 3 { 0.0 } else { 150.0 }));
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].number, "4");
    }

    #[test]
    fn an_extra_formation_lap_arms_the_guard_again() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        let mut alerts = Vec::new();
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        // Race control announces an extra formation lap: the cars drive off again
        // (which looks like lights out) and then take their places again.
        rig.messages.push(json!({ "Utc": iso(rig.n), "Lap": 4, "Category": "Other",
                                  "Message": "EXTRA FORMATION LAP" }));
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        for _ in 0..80 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        for _ in 0..12 {
            alerts.extend(rig.tick(&field(|_| 90.0)));
        }
        assert!(alerts.is_empty(), "unjustified alerts: {alerts:?}");
    }

    #[test]
    fn a_restart_message_alone_also_guards_the_grid() {
        // No red flag seen (for example the app has only just started), but
        // race control reports a standing start.
        let mut rig = Rig::race();
        rig.messages.push(json!({ "Utc": iso(rig.n), "Lap": 3, "Category": "Other",
                                  "Message": "STANDING START" }));
        let mut alerts = Vec::new();
        for _ in 0..20 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        assert!(alerts.is_empty(), "{alerts:?}");
    }

    #[test]
    fn messages_that_were_already_there_do_not_arm_the_guard() {
        let mut rig = Rig::race();
        // An old message (hours ago) at start-up.
        rig.det.reset();
        rig.messages.push(json!({ "Utc": "2026-08-23T11:00:00", "Lap": 3,
                                  "Message": "STANDING START" }));
        rig.ticks(45, &field(|_| 140.0));
        assert_eq!(rig.ticks(4, &field(|i| if i == 0 { 0.0 } else { 140.0 })).len(), 1);
    }

    #[test]
    fn a_recent_restart_message_at_startup_guards_for_a_while_only() {
        let mut rig = Rig::race();
        rig.det.reset();
        rig.messages.push(json!({ "Utc": iso(rig.n), "Lap": 3,
                                  "Message": "STANDING START" }));
        // First 2.5 minutes (HISTORY_GUARD_MS): no alerts, not even for a car standing still.
        rig.ticks(45, &field(|_| 140.0));
        assert!(rig.ticks(20, &field(|i| if i == 0 { 0.0 } else { 140.0 })).is_empty());
        rig.ticks(600, &field(|_| 140.0));
        assert_eq!(rig.ticks(4, &field(|i| if i == 0 { 0.0 } else { 140.0 })).len(), 1);
    }

    #[test]
    fn mass_stop_is_a_safety_net_without_any_message() {
        // Half the field stands still at once (grid or red flag) without us knowing anything.
        let mut rig = Rig::race();
        let alerts = rig.ticks(40, &field(|_| 0.0));
        assert!(alerts.is_empty());
        rig.ticks(12, &field(|_| 100.0));
        assert!(rig.ticks(40, &field(|_| 100.0)).is_empty());
        assert_eq!(rig.ticks(4, &field(|i| if i == 5 { 0.0 } else { 100.0 })).len(), 1);
    }

    #[test]
    fn a_real_multi_car_crash_below_the_mass_stop_limit_is_still_reported() {
        let mut rig = Rig::race();
        let alerts = rig.ticks(4, &field(|i| if i < 4 { 0.0 } else { 200.0 }));
        assert_eq!(alerts.len(), 4);
    }

    #[test]
    fn without_a_grid_the_guard_expires_after_a_few_minutes() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        // A restart without the grid filling up (for example rewinding in the middle of the race).
        assert!(rig.ticks(40, &field(|i| if i == 0 { 0.0 } else { 140.0 })).is_empty());
        rig.ticks(1000, &field(|_| 140.0));
        assert_eq!(rig.ticks(4, &field(|i| if i == 0 { 0.0 } else { 140.0 })).len(), 1);
    }

    #[test]
    fn rewinding_the_replay_starts_over() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // Rewinding: the measurement time jumps back half an hour.
        rig.now += STEP_MS;
        let s = state("Started", "Race", "1", "2026-08-23T14:30:00.000Z", &stopped_one());
        assert!(rig.det.update(&s, rig.now).is_empty());
    }

    #[test]
    fn small_steps_in_time_are_not_a_seek() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // 8 seconds further on (for example fast playback): no reset, the alert stays.
        let start = rig.n;
        rig.now += STEP_MS;
        let s = state("Started", "Race", "1", &iso(start + 32), &stopped_one());
        assert_eq!(rig.det.update(&s, rig.now).len(), 1);
    }

    #[test]
    fn restart_messages_are_recognised() {
        let m = |t: &str| RaceControlMessage {
            utc: String::new(), lap: None, category: String::new(), sub_category: None, message: t.to_string(),
            flag: None, scope: None, sector: None,
        };
        for text in ["STANDING START", "EXTRA FORMATION LAP", "RACE WILL RESUME AT 15:33",
                     "standing start", "RESTART"] {
            assert!(is_restart_message(&m(text)), "{text}");
        }
        for text in ["YELLOW IN TRACK SECTOR 13", "SAFETY CAR LIGHTS ON", "TRACK CLEAR", ""] {
            assert!(!is_restart_message(&m(text)), "{text}");
        }
    }

    #[test]
    fn times_are_parsed_to_seconds() {
        assert_eq!(utc_seconds("1970-01-01T00:00:00"), Some(0.0));
        assert_eq!(utc_seconds("1970-01-02T00:00:01Z"), Some(86_401.0));
        assert_eq!(utc_seconds("2026-08-23T15:33:47"), Some(1_787_499_227.0));
        assert_eq!(utc_seconds("2026-08-23T15:33:47.250Z"), Some(1_787_499_227.25));
        // Difference across midnight and the end of a month.
        let a = utc_seconds("2026-02-28T23:59:59").unwrap();
        let b = utc_seconds("2026-03-01T00:00:01").unwrap();
        assert_eq!(b - a, 2.0);
        let c = utc_seconds("2028-02-28T23:59:59").unwrap();
        let d = utc_seconds("2028-03-01T00:00:01").unwrap();
        assert_eq!(d - c, 2.0 + 86_400.0); // 2028 is a leap year
        for bad in ["", "kapot", "2026-08-23", "2026-13-01T00:00:00", "2026-08-23T15:33", "x-y-zT1:2:3"] {
            assert_eq!(utc_seconds(bad), None, "{bad}");
        }
    }

    fn at_positions(utc: &str, cars: &[(&str, i32, i32)]) -> CarPositions {
        CarPositions {
            at: utc_millis(utc).unwrap(),
            cars: cars.iter().map(|&(n, x, y)| CarPosition { number: n.into(), x, y }).collect(),
        }
    }

    /// One second: four measurements and the positions once.
    fn second(rig: &mut Rig, cars: &[Car], places: &[(&str, i32, i32)]) -> Vec<CrashAlert> {
        rig.det.note_positions(&at_positions(&iso(rig.n + 1), places));
        rig.ticks(4, cars)
    }

    /// A car with a speed and revs that differ in each measurement, as when driving.
    fn driving(num: &'static str, n: u32) -> Car {
        Car { rpm: 9_000.0 + f64::from(n % 7) * 100.0, ..car(num, 200.0 + f64::from(n % 5)) }
    }

    /// Bearman, Japan 2026 (OpenF1): from 05:47:50 the car stands still, but until 05:48:25
    /// the telemetry stays frozen at 93 km/h and 9843 rpm.
    fn hanging_crash() -> (Rig, Vec<u32>) {
        hanging_crash_with(|_, _| {})
    }

    /// The same, with something that can happen every second (a flag).
    fn hanging_crash_with(event: impl Fn(&mut Rig, u32)) -> (Rig, Vec<u32>) {
        let mut rig = Rig::race();
        let mut reported = Vec::new();
        for (x, y) in [(-10856, 657), (-11446, 1369), (-11778, 2125), (-11919, 2436)] {
            let cars = [driving("1", rig.n), driving("44", rig.n)];
            assert!(second(&mut rig, &cars, &[("1", x, y), ("44", x + 900, y)]).is_empty());
        }
        for s in 1..=20 {
            event(&mut rig, s);
            let cars = [Car { rpm: 9_843.0, ..car("1", 93.0) }, driving("44", s)];
            let alerts = second(&mut rig, &cars, &[("1", -11936 - (s as i32 % 2), 2475), ("44", s as i32 * 600, 0)]);
            assert!(alerts.iter().all(|a| a.number == "1"));
            if !alerts.is_empty() {
                reported.push(s);
            }
        }
        (rig, reported)
    }

    #[test]
    fn a_crash_with_hanging_telemetry_is_reported_from_the_position() {
        let (mut rig, reported) = hanging_crash();
        assert!((6..=9).contains(&reported[0]), "{reported:?}");
        // The alert stays: 93 km/h is not driving off.
        assert_eq!(reported.len() as u32, 21 - reported[0]);
        // If the telemetry jumps to 0 after all, there is no second alert.
        for s in 0..40 {
            let cars = [Car { rpm: 0.0, ..car("1", 0.0) }, driving("44", s)];
            second(&mut rig, &cars, &[("1", -11936, 2475), ("44", s as i32 * 600, 0)]);
        }
        assert_eq!(rig.det.next_id, 2);
    }

    fn yellow(rig: &Rig) -> Value {
        json!({ "Utc": iso(rig.n), "Category": "Flag", "Flag": "YELLOW", "Scope": "Sector", "Sector": 21,
                "Message": "YELLOW IN TRACK SECTOR 21" })
    }

    #[test]
    fn a_yellow_flag_confirms_a_hanging_crash_at_once() {
        // As with Bearman: the flag comes four seconds after the impact.
        let (_, reported) = hanging_crash_with(|rig, s| {
            if s == 5 {
                let message = yellow(rig);
                rig.messages.push(message);
            }
        });
        assert_eq!(reported[0], 5);
        // Also if only the track status changes.
        let (_, reported) = hanging_crash_with(|rig, s| if s == 4 { rig.track = "2" });
        assert_eq!(reported[0], 4);
        // If the flag came earlier, a short standstill is enough.
        let (_, reported) = hanging_crash_with(|rig, s| {
            if s == 1 {
                let message = yellow(rig);
                rig.messages.push(message);
            }
        });
        assert!((3..=4).contains(&reported[0]), "{reported:?}");
    }

    #[test]
    fn a_position_that_drifts_after_a_crash_still_counts_as_standing_still() {
        // Sainz, Austria 2026: 188 km/h stayed put and the position drifted away at 2.3 m/s.
        let mut rig = Rig::race();
        for s in 0..4u32 {
            let cars = [driving("1", s), driving("44", s)];
            second(&mut rig, &cars, &[("1", s as i32 * 500, 0), ("44", s as i32 * 600, 0)]);
        }
        let mut first = None;
        for s in 0..12u32 {
            let cars = [Car { rpm: 11_574.0, ..car("1", 188.0) }, driving("44", s)];
            let places = [("1", 1_600 + s as i32 * 23, 0), ("44", 2_400 + s as i32 * 600, 0)];
            if !second(&mut rig, &cars, &places).is_empty() {
                first.get_or_insert(s);
            }
        }
        assert!(matches!(first, Some(5..=8)), "{first:?}");
    }

    #[test]
    fn an_old_yellow_flag_confirms_nothing() {
        let (_, reported) = hanging_crash_with(|rig, s| {
            if s == 1 {
                let mut message = yellow(rig);
                message["Utc"] = json!(iso(rig.n - 60));
                rig.messages.push(message);
            }
        });
        assert!(reported[0] >= 6, "{reported:?}");
    }

    #[test]
    fn three_cars_that_drop_out_together_under_yellow_are_no_crash() {
        // Great Britain 2026: three cars dropped out at once for three seconds, close to a yellow
        // flag.
        let mut rig = Rig::race();
        for s in 0..16u32 {
            if s == 9 {
                let message = yellow(&rig);
                rig.messages.push(message);
            }
            let lost = (8..12).contains(&s);
            let x = s.min(8) as i32 * 600 + (s.max(12) - 12) as i32 * 600;
            let cars: Vec<Car> = ["1", "2", "3", "4", "5", "6", "7", "8"]
                .iter()
                .enumerate()
                .map(|(i, n)| if lost && i < 3 { Car { rpm: 11_000.0, ..car(n, 310.0) } } else { driving(n, s + i as u32) })
                .collect();
            let places: Vec<_> = cars.iter().enumerate()
                .map(|(i, c)| (c.num, if i < 3 { x } else { s as i32 * 600 }, 0)).collect();
            assert!(second(&mut rig, &cars, &places).is_empty(), "{s}");
        }
    }

    #[test]
    fn a_hanging_position_or_hanging_telemetry_alone_is_no_crash() {
        let mut rig = Rig::race();
        for s in 0..30 {
            // 1: the position is frozen but the telemetry is live. 44: the other way round.
            let cars = [driving("1", s), car("44", 250.0)];
            let places = [("1", 100, 100), ("44", s as i32 * 600, 0)];
            assert!(second(&mut rig, &cars, &places).is_empty());
        }
    }

    /// Gasly, Australia 2026: every few laps the whole signal dropped out for a few seconds.
    #[test]
    fn a_signal_that_drops_out_for_a_few_seconds_is_no_crash() {
        let mut rig = Rig::race();
        let mut x = 0;
        for s in 0..60 {
            let lost = s % 10 >= 6;
            if !lost {
                x += 600;
            }
            let gas = if lost { Car { rpm: 11_420.0, ..car("1", 330.0) } } else { driving("1", s) };
            let places = [("1", x, 0), ("44", s as i32 * 600, 0)];
            assert!(second(&mut rig, &[gas, driving("44", s)], &places).is_empty());
        }
    }

    #[test]
    fn a_feed_that_hangs_for_everyone_is_no_crash() {
        let mut rig = Rig::race();
        let cars = field_with_stopped(&[]);
        for s in 0..30 {
            let x = s.min(5) * 600;
            let places: Vec<_> = cars.iter().map(|c| (c.num, x, 0)).collect();
            assert!(second(&mut rig, &cars, &places).is_empty());
        }
    }

    #[test]
    fn a_parked_car_with_hanging_telemetry_is_not_news_after_a_seek() {
        let (mut rig, _) = hanging_crash();
        jump_forward(&mut rig, 120);
        for s in 0..20 {
            let cars = [Car { rpm: 9_843.0, ..car("1", 93.0) }, driving("44", s)];
            // The first positions after the jump only come after the first measurements.
            assert!(second(&mut rig, &cars, &[("1", -11936, 2475), ("44", s as i32 * 600, 0)]).is_empty());
        }
    }

    #[test]
    fn serializes_for_the_frontend() {
        let alert = CrashAlert {
            id: 3,
            number: "1".into(),
            name: "Max VERSTAPPEN".into(),
            tla: "VER".into(),
            color: "#3671C6".into(),
        };
        assert_eq!(
            serde_json::to_value(&alert).unwrap(),
            json!({ "id": 3, "number": "1", "name": "Max VERSTAPPEN",
                    "tla": "VER", "color": "#3671C6" })
        );
    }
}
