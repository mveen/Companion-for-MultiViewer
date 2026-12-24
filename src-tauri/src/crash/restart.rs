//! The restart guard: after a red flag, or a message about a formation lap or standing start, cars
//! that stand still are on the grid and have not crashed.

use super::CrashDetector;
use crate::common::utc_seconds;
use crate::model::{RaceControlMessage, messages};
use serde_json::Value;

/// The restart guard stays on this long without a new sign from the grid, a message
/// or a red flag. A formation lap including taking the grid is shorter than that.
/// While the red flag is out, or the grid is filling up, it keeps being renewed.
pub const GUARD_MS: u64 = 4 * 60 * 1_000;
/// After a jump in time (rewinding) and when starting up in the middle of a
/// restart: how long the guard applies without us having seen a grid.
pub const HISTORY_GUARD_MS: u64 = 150_000;
/// A message about a restart counts if it is at most this old.
pub const HISTORY_WINDOW_SECS: f64 = 15.0 * 60.0;

impl CrashDetector {
    pub(super) fn guard_active(&self, now_ms: u64) -> bool {
        now_ms < self.guard_until_ms
    }

    pub(super) fn arm_guard(&mut self, now_ms: u64, duration_ms: u64) {
        self.guard_until_ms = self.guard_until_ms.max(now_ms.saturating_add(duration_ms));
    }

    /// Looks at the race control messages: a new message about a formation lap or
    /// standing start switches the guard on (again). The first time we look (or
    /// after rewinding) we judge the history: if there is a recent restart
    /// message, the grid may still have to fill up.
    pub(super) fn scan_messages(&mut self, state: &Value, now_ms: u64, is_race: bool, now_secs: Option<f64>) {
        let all = messages(state);
        let keys: Vec<String> = all.iter().map(|m| format!("{}|{}", m.utc, m.message)).collect();
        if !self.messages_baselined {
            self.messages_baselined = true;
            self.seen_messages = keys.iter().cloned().collect();
            if is_race {
                // Only a restart message that has not yet been followed by a start counts.
                let recent = all.iter().rev().take_while(|m| !is_race_start_message(m)).find(|m| is_restart_message(m));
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
}

/// A message that announces a restart with one or more formation laps.
fn is_restart_message(message: &RaceControlMessage) -> bool {
    let text = message.message.to_uppercase();
    ["FORMATION LAP", "STANDING START", "RACE WILL RESUME", "RESTART"].iter().any(|marker| text.contains(marker))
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

#[cfg(test)]
mod tests {
    use super::super::CrashAlert;
    use super::super::testing::*;
    use super::*;
    use serde_json::json;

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

    fn nums() -> Vec<&'static str> {
        vec![
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19",
            "20",
        ]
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
    fn restart_messages_are_recognised() {
        let m = |t: &str| RaceControlMessage {
            utc: String::new(),
            lap: None,
            category: String::new(),
            sub_category: None,
            message: t.to_string(),
            flag: None,
            scope: None,
            sector: None,
        };
        for text in ["STANDING START", "EXTRA FORMATION LAP", "RACE WILL RESUME AT 15:33", "standing start", "RESTART"]
        {
            assert!(is_restart_message(&m(text)), "{text}");
        }
        for text in ["YELLOW IN TRACK SECTOR 13", "SAFETY CAR LIGHTS ON", "TRACK CLEAR", ""] {
            assert!(!is_restart_message(&m(text)), "{text}");
        }
    }
}
