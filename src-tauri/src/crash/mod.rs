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
//! - If the car sends nothing any more, its position is made up and may keep moving (Räikkönen,
//!   Abu Dhabi 2018). Then a yellow flag is enough, after `LOST_MS` (`Motion::Lost`, races only).
//!
//! This file makes the decision (`CrashDetector::update`). Around it:
//! - `reading`: gets cars, speeds and drivers from the MultiViewer data.
//! - `restart`: the restart guard.
//! - `motion`: whether a car really stands still, from its position and frozen telemetry.
//! - `alerts`: how long an alert stays, and when a car has driven off.

mod alerts;
mod motion;
mod reading;
mod restart;
#[cfg(test)]
mod testing;

pub use alerts::{DISPLAY_MS, DISPLAY_SECONDS_MAX, DISPLAY_SECONDS_MIN, set_display_seconds};
pub use motion::{STILL_CAUTION_MS, STILL_MS};
pub use reading::{SPEED_LIMIT_RACE, SPEED_LIMIT_SLOW, speed_limit};
pub use restart::{GUARD_MS, HISTORY_GUARD_MS, HISTORY_WINDOW_SECS};

use crate::common::utc_seconds;
use motion::{Motion, Place, Telemetry};
use reading::{MOVING_SPEED, channel, code_of, drivers, field_is_moving, flag, latest_cars, text};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Number of abnormal measurements in a row before it becomes an alert.
pub const SAMPLES_TO_CONFIRM: u32 = 3;
/// Number of normal measurements in a row before a car can be reported again.
pub const SAMPLES_TO_RECOVER: u32 = 4;
/// Waiting time after a session (re)starts, so that the start gives no alerts.
pub const START_GRACE_MS: u64 = 10_000;
/// A jump in measurement time larger than this (seconds) is rewinding or fast-forwarding.
pub const SEEK_JUMP_SECS: f64 = 10.0;
/// If more cars freeze or lose their signal at the same time, only `STILL_MS` applies.
const MAX_CONFIRMED: usize = 2;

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
#[cfg_attr(test, derive(ts_rs::TS))]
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
    /// When a moving car last came back after a while without a signal (track time in ms).
    dropout_at: Option<i64>,
}

impl Default for CrashDetector {
    fn default() -> Self {
        Self::new(CrashConfig::default())
    }
}

impl CrashDetector {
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
            dropout_at: None,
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
        self.dropout_at = None;
    }

    /// The same, after a time we did not see: a car first has to drive before it can be reported.
    pub fn reset_unseen(&mut self) {
        self.reset();
        self.assume_moving = false;
    }

    fn reset_streaks(&mut self) {
        for track in self.tracks.values_mut() {
            track.weird = 0;
            track.ok = 0;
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
            && (now - previous).abs() > SEEK_JUMP_SECS
        {
            self.reset_unseen();
        }
        if now_secs.is_some() {
            self.last_secs = now_secs;
        }

        let started = status == "Started";
        if started && !self.was_started {
            // The grace period is for the race start, when the cars are still standing or
            // accelerating. After rewinding (or starting up) in the middle of a moving field it
            // is not needed and only costs time: a crash is then reported too late.
            let field_running = self.resumed && latest.as_ref().is_some_and(|(cars, _)| field_is_moving(state, cars));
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
        if self.guard_active(now_ms) && self.grid_seen && total >= 6 && share(stopped) <= 0.15 && share(moving) >= 0.5 {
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
        let few_lost = is_race && self.recently_lost(now_track) <= MAX_CONFIRMED;
        let feed_hangs = stuck >= 5 || (stuck >= 2 && stuck * 2 >= motions.len());

        let is_race_session = is_race;
        let assume_moving = self.assume_moving;
        for driver in field {
            let timing = lines.and_then(|l| l.get(&driver.number));
            let in_pit = flag(timing, "InPit");
            let pit_out = flag(timing, "PitOut");
            let track = self
                .tracks
                .entry(driver.number.clone())
                .or_insert_with(|| DriverTrack { seen_moving: assume_moving, ..DriverTrack::default() });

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
                && (motion == Motion::Stuck || (motion == Motion::Confirmed && confirmed <= MAX_CONFIRMED))
                || motion == Motion::Lost && few_lost;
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

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use serde_json::json;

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
    fn several_crashes_are_listed_one_below_the_other_in_order() {
        let mut rig = Rig::race();
        rig.ticks(4, &[car("1", 0.0), car("44", 250.0), car("63", 250.0)]);
        rig.ticks(2, &[car("1", 0.0), car("44", 250.0), car("63", 250.0)]);
        let alerts = rig.ticks(4, &[car("1", 0.0), car("44", 0.0), car("63", 250.0)]);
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
    fn the_same_measurement_twice_counts_once() {
        let mut rig = Rig::race();
        let s = state("Started", "Race", "1", "same", &stopped_one());
        for i in 0..20 {
            rig.det.update(&s, rig.now + i * STEP_MS);
        }
        assert!(rig.det.alerts().is_empty());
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
    fn reset_forgets_everything() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        rig.det.reset();
        assert!(rig.det.alerts().is_empty());
        // After a reset the start grace period applies again.
        assert!(rig.ticks(30, &stopped_one()).is_empty());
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

    #[test]
    fn a_car_that_stood_still_before_we_looked_is_no_new_crash() {
        let mut rig = Rig::race();
        rig.det.reset_unseen();
        assert!(rig.ticks(60, &field_with_stopped(&["1"])).is_empty());
        // Another car that stops after that is.
        assert_eq!(rig.ticks(10, &field_with_stopped(&["1", "2"])).len(), 1);
    }
}
