//! How long an alert stays: until its time is over, the car drives off or it is in the pit lane.

use super::motion::Motion;
use super::reading::{SPEED_LIMIT_RACE, channel, flag};
use super::{CrashAlert, CrashDetector, utc_millis};
use serde_json::{Map, Value};
use std::collections::HashSet;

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

impl CrashDetector {
    /// The duration of a new alert: the user's setting, otherwise the default.
    pub(super) fn display_ms(&self) -> u64 {
        match DISPLAY_MS_SETTING.load(std::sync::atomic::Ordering::Relaxed) {
            0 => self.config.display_ms,
            ms => ms,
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
    pub(super) fn release_moved(&mut self, state: &Value, cars: &Map<String, Value>, utc: Option<&str>) {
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
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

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
            let s = state_with_messages(rig.status, rig.kind, rig.track, &iso(rig.n), &stopped_one(), &rig.messages);
            alerts = rig.det.update(&s, rig.now);
            if alerts.is_empty() {
                break;
            }
        }
        assert!(alerts.is_empty());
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
}
