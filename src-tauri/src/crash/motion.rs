//! Whether a car really stands still, from its position and frozen telemetry together. After a hard
//! impact the telemetry can keep giving the old speed.

use super::reading::{SPEED_LIMIT_RACE, channel};
use super::{CrashDetector, SEEK_JUMP_SECS, utc_millis};
use crate::model::{RaceControlMessage, messages};
use crate::positions::CarPositions;
use serde_json::{Map, Value};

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

/// Throttle and brake go from 0 to 100; both on this value means that the car no longer sends anything.
/// Its position is then made up: Räikkönen (Abu Dhabi 2018) kept driving round for 20 seconds
/// after he had stopped.
const NO_SIGNAL: f64 = 104.0;
/// Without a signal a car is reported once this has lasted this long and a yellow flag has come out.
/// The three below keep signal loss of moving cars out: no false alert in 120 races and sprints of
/// 2023 to 2026 (OpenF1).
pub(super) const LOST_MS: i64 = 10_000;
/// That flag must come within this time of losing the signal: Russell (Bahrain 2025) drove on for
/// half an hour without one.
const LOST_CAUTION_MS: i64 = 60_000;
/// A moving car that was without a signal for `DROPOUT_MS` and came back: for `DROPOUT_MEMORY_MS` a
/// lost signal then says nothing (China 2026: the whole field, all race long).
const DROPOUT_MS: i64 = 5_000;
const DROPOUT_MEMORY_MS: i64 = 600_000;

/// Where a car is and since when it has been (almost) standing still there (track time in ms).
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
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
pub(super) struct Telemetry {
    speed: f64,
    rpm: Option<f64>,
    /// The car sends nothing any more (`NO_SIGNAL`).
    lost: bool,
    since: i64,
}

/// What position and telemetry together say about a car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    /// No usable position: only the telemetry counts.
    Unknown,
    Driving,
    /// Is standing still or the telemetry is frozen, but not yet certain enough for an alert.
    Doubtful,
    /// Has been standing still briefly with frozen telemetry, and a yellow flag has just come out.
    Confirmed,
    /// Is standing still while the telemetry has been frozen for a long time too.
    Stuck,
    /// The signal is gone and a yellow flag has come out: the position says nothing.
    Lost,
}

impl CrashDetector {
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
    pub(super) fn note_telemetry(&mut self, cars: &Map<String, Value>, now: i64) {
        for number in cars.keys() {
            let Some(speed) = channel(cars, number, 2) else {
                self.telemetry.remove(number);
                continue;
            };
            let rpm = channel(cars, number, 0);
            let lost = [4, 5].iter().all(|&pedal| channel(cars, number, pedal) == Some(NO_SIGNAL));
            let fresh = Telemetry { speed, rpm, lost, since: now };
            let known = self.telemetry.entry(number.clone()).or_insert(fresh);
            if known.speed != speed || known.rpm != rpm || known.lost != lost {
                if known.lost && known.speed > SPEED_LIMIT_RACE && now - known.since >= DROPOUT_MS {
                    self.dropout_at = Some(now);
                }
                *known = fresh;
            }
        }
    }

    /// Remembers when a yellow flag or Safety Car last came out.
    pub(super) fn note_caution(&mut self, state: &Value, track_code: &str, now: i64) {
        let flagged = messages(state)
            .iter()
            .rev()
            .filter(|m| is_yellow_message(m))
            .find_map(|m| utc_millis(&m.utc).filter(|at| *at <= now));
        // Only a change counts: we do not know how long the first status has applied.
        let changed =
            self.track_code.as_deref().is_some_and(|code| code != track_code) && matches!(track_code, "2" | "4" | "6");
        self.track_code = Some(track_code.to_string());
        self.caution_at = self.caution_at.max(flagged).max(changed.then_some(now));
    }

    /// The number of cars that lost their signal just now, while driving.
    pub(super) fn recently_lost(&self, now: Option<i64>) -> usize {
        let Some(now) = now else { return 0 };
        let recent = STILL_CAUTION_MS..=LOST_CAUTION_MS;
        self.telemetry
            .values()
            .filter(|t| t.lost && t.speed > SPEED_LIMIT_RACE && recent.contains(&(now - t.since)))
            .count()
    }

    /// The signal has been gone for a while, and a yellow flag came out around that time.
    fn lost_under_yellow(&self, telemetry: &Telemetry, now: i64) -> bool {
        let around = telemetry.since - CAUTION_BEFORE_MS..=telemetry.since + LOST_CAUTION_MS;
        telemetry.lost
            && now - telemetry.since >= LOST_MS
            && self.caution_at.is_some_and(|at| around.contains(&at))
            && self.dropout_at.is_none_or(|at| now - at > DROPOUT_MEMORY_MS)
    }

    pub(super) fn motion(&self, number: &str, now: Option<i64>) -> Motion {
        if let (Some(telemetry), Some(now)) = (self.telemetry.get(number), now)
            && self.lost_under_yellow(telemetry, now)
        {
            return Motion::Lost;
        }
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
}

/// A yellow flag in a sector ("YELLOW IN TRACK SECTOR 21", "DOUBLE YELLOW ...").
fn is_yellow_message(message: &RaceControlMessage) -> bool {
    message.message.to_uppercase().contains("YELLOW IN TRACK SECTOR")
}

#[cfg(test)]
mod tests {
    use super::super::CrashAlert;
    use super::super::testing::*;
    use super::*;
    use crate::positions::CarPosition;
    use serde_json::json;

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
        let (_, reported) = hanging_crash_with(|rig, s| {
            if s == 4 {
                rig.track = "2"
            }
        });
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
                .map(
                    |(i, n)| {
                        if lost && i < 3 { Car { rpm: 11_000.0, ..car(n, 310.0) } } else { driving(n, s + i as u32) }
                    },
                )
                .collect();
            let places: Vec<_> =
                cars.iter().enumerate().map(|(i, c)| (c.num, if i < 3 { x } else { s as i32 * 600 }, 0)).collect();
            assert!(second(&mut rig, &cars, &places).is_empty(), "{s}");
        }
    }

    /// Räikkönen, Abu Dhabi 2018: without a signal his position keeps driving round. `lost` cars lose
    /// their signal at second 0, the yellow flag comes at `flag`. Gives the seconds with an alert.
    fn lost_signal(rig: &mut Rig, lost: &[&'static str], flag: u32, seconds: u32) -> Vec<u32> {
        let mut reported = Vec::new();
        for s in 0..seconds {
            if s == flag {
                let message = yellow(rig);
                rig.messages.push(message);
            }
            let cars: Vec<Car> =
                ["1", "7", "8", "9", "44"]
                    .iter()
                    .map(|n| {
                        if lost.contains(n) { Car { rpm: 8_717.0, lost: true, ..car(n, 120.0) } } else { driving(n, s) }
                    })
                    .collect();
            let places: Vec<_> = cars.iter().map(|c| (c.num, s as i32 * 600, 0)).collect();
            if !second(rig, &cars, &places).is_empty() {
                reported.push(s);
            }
        }
        reported
    }

    #[test]
    fn a_lost_signal_under_yellow_is_reported_while_the_position_keeps_moving() {
        let mut rig = Rig::race();
        lost_signal(&mut rig, &[], 99, 5);
        // The flag came 21 seconds after the signal was lost.
        let reported = lost_signal(&mut rig, &["7"], 21, 45);
        assert_eq!(reported, (21..45).collect::<Vec<_>>());
        assert_eq!(rig.det.alerts()[0].number, "7");
        assert!(rig.det.is_standing("7"));
        // With the flag at once, we wait until signal loss is less likely.
        let mut rig = Rig::race();
        lost_signal(&mut rig, &[], 99, 5);
        assert!(matches!(lost_signal(&mut rig, &["7"], 1, 20)[0], 9..=11));
    }

    #[test]
    fn a_lost_signal_alone_is_no_crash() {
        // Russell, Bahrain 2025: half an hour without a signal, but no flag. Nor does a much later one count.
        for flag in [999, 70] {
            let mut rig = Rig::race();
            assert!(lost_signal(&mut rig, &["7"], flag, 90).is_empty(), "{flag}");
        }
        // More cars at once: the connection falters.
        let mut rig = Rig::race();
        assert!(lost_signal(&mut rig, &["7", "8", "9"], 3, 30).is_empty());
        // Only races have been checked.
        let mut rig = Rig::new("Started", "Qualifying", "1");
        lost_signal(&mut rig, &[], 999, 15);
        assert!(lost_signal(&mut rig, &["7"], 3, 30).is_empty());
    }

    #[test]
    fn a_lost_signal_says_nothing_if_moving_cars_lose_it_too() {
        // China 2026: cars came back after 5 to 20 seconds, all race long.
        let mut rig = Rig::race();
        lost_signal(&mut rig, &["8"], 999, 8);
        lost_signal(&mut rig, &[], 999, 5);
        assert!(lost_signal(&mut rig, &["7"], 3, 30).is_empty());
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
}
