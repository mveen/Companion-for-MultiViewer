//! The pit stop board: every stop of this race, and undercut duels. Without Tauri and the
//! network, so it can be checked with `cargo test`.
//!
//! What we measure ourselves: the time in the pit lane (from `InPit` on until `InPit` off),
//! the tyres before and after, and the position before the stop and after the out lap. If
//! MultiViewer passes on official times (`PitLaneTimeCollection` or `PitStopSeries`), those
//! take precedence.
//!
//! This file follows the stops themselves (`PitLog::update`). Around it:
//! - `reading`: gets gaps, tyres and official times from the MultiViewer data.
//! - `loss`: how much time a stop costs.
//! - `duels`: undercuts, and whether they worked.
//! - `penalties`: time penalties, served in a stop or still open.

mod duels;
mod loss;
mod penalties;
mod reading;
#[cfg(test)]
mod testing;

pub use duels::{DUEL_MAX_GAP, DUEL_RESPONSE_LAPS, Duel, DuelDriver, DuelLap, DuelStatus};
pub use loss::PitLoss;
pub use penalties::OpenPenalty;
pub use reading::leader_gap;

use crate::reading::{flag, items, number, text};
use crate::sync::is_red;
use reading::{official_times, session_key};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// We record the gap to the leader this many measurements after the finish line (about 1
/// second).
const SAMPLE_DELAY: u8 = 4;
/// A jump of the clock larger than this (ms) is scrubbing, not normal progress.
const JUMP_MS: i64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    /// In the pit lane.
    InLane,
    /// Out of the pits, the out lap is still in progress.
    OutLap,
    /// Out lap completed (or the car retired).
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PitStop {
    pub id: String,
    pub number: String,
    pub tla: String,
    pub name: String,
    pub colour: String,
    /// The lap on which the car entered the pits.
    pub lap: u32,
    /// Track time (ms since 1970) on entering, if the player clock was known.
    pub at: Option<i64>,
    /// Seconds from pit entry to pit exit.
    pub pit_lane: Option<f64>,
    /// `pit_lane` comes from F1 itself, not from our own measurement.
    pub official: bool,
    /// Stationary time, only if F1 passes it on.
    pub stationary: Option<f64>,
    pub compound_before: String,
    pub age_before: Option<u32>,
    pub compound_after: String,
    pub new_after: Option<bool>,
    pub position_before: Option<u32>,
    pub position_after: Option<u32>,
    /// Gap to the leader just before entering, for "comes back around Pn".
    pub gap_before: Option<f64>,
    /// Safety Car, VSC or red flag during the stop: cheaper than normal.
    pub neutralised: bool,
    pub stage: Stage,
    /// Time lost relative to the leader, from the lap before the stop until after the out
    /// lap. Only for a clean stop.
    pub loss: Option<f64>,
    /// Start from the pit lane: the car left the pits before anyone had completed lap 1. Not
    /// a real stop; does not count for times, loss or undercut.
    pub pit_lane_start: bool,
    /// Seconds of time penalty served in this stop, on top of a normal one.
    pub penalty: Option<u32>,
    /// Came in while the red flag was out.
    #[serde(skip)]
    pub red: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LeaderGap {
    pub number: String,
    /// Seconds behind the leader; `None` if they are a lap down or unknown.
    pub gap: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PitBoard {
    /// Oldest first.
    pub stops: Vec<PitStop>,
    /// Oldest first.
    pub duels: Vec<Duel>,
    pub loss: PitLoss,
    /// Current gap to the leader for each car, for "if they stop now".
    pub leader_gaps: Vec<LeaderGap>,
    /// Time penalties still to be served, one row per car.
    pub penalties: Vec<OpenPenalty>,
    /// Track time (ms, player clock) of this measurement, only as long as someone is in the
    /// pit lane: for the running stopwatch. Otherwise empty, so that the board is not sent
    /// again with every measurement.
    pub now: Option<i64>,
}

#[derive(Default)]
struct CarPit {
    seen: bool,
    tla: String,
    name: String,
    colour: String,
    in_pit: bool,
    laps: u32,
    /// Last position, gap to the leader and tyres outside the pits.
    position: Option<u32>,
    gap: Option<f64>,
    compound: String,
    age: Option<u32>,
    /// Id of the stop in progress. Not an index: that shifts when a stop of another car
    /// disappears (scrubbing back), and then it pointed outside the list.
    open: Option<String>,
    entered: Option<i64>,
    /// Gap to the leader on passing the finish line, per completed lap.
    gaps: BTreeMap<u32, f64>,
    pending: Option<(u32, u8)>,
}

/// Keeps track of all stops and duels of one session.
#[derive(Default)]
pub struct PitLog {
    session: String,
    cars: BTreeMap<String, CarPit>,
    stops: Vec<PitStop>,
    duels: Vec<Duel>,
    last_now: Option<i64>,
}

impl PitLog {
    pub fn reset(&mut self) {
        *self = PitLog::default();
    }

    /// Processes one answer from MultiViewer.
    /// `now`: track time in ms (player clock), or `None` if it is unknown.
    /// `neutralised`: Safety Car, VSC or red flag is in force now.
    pub fn update(&mut self, state: &Value, now: Option<i64>, neutralised: bool) -> PitBoard {
        let session = session_key(state);
        if session != self.session {
            self.reset();
            self.session = session;
        }
        let race = text(state.pointer("/SessionInfo/Type")).eq_ignore_ascii_case("race");

        // Scrubbed back or forward: measurements in progress are no longer right.
        let jumped = match (self.last_now, now) {
            (Some(before), Some(now)) => (now - before).abs() > JUMP_MS,
            _ => false,
        };
        if let (Some(before), Some(now)) = (self.last_now, now)
            && now < before - JUMP_MS
        {
            self.rewind_to_time(now);
        }
        self.last_now = now.or(self.last_now);

        let lines = state.pointer("/TimingData/Lines").and_then(Value::as_object);
        let drivers = state.get("DriverList");
        let apps = state.pointer("/TimingAppData/Lines");
        let official = official_times(state);
        let mut leader_gaps = Vec::new();
        // Has anyone completed a lap yet? During lap 1 `NumberOfLaps` is missing for
        // everyone.
        let field_laps =
            lines.into_iter().flatten().filter_map(|(_, l)| number(l.get("NumberOfLaps"))).max().unwrap_or(0);

        for (num, line) in lines.into_iter().flatten() {
            let Some(position) = number(line.get("Position")) else { continue };
            let laps = number(line.get("NumberOfLaps")).unwrap_or(0);
            let in_pit = flag(line.get("InPit"));
            let out = flag(line.get("Retired")) || flag(line.get("Stopped"));
            let gap = leader_gap(text(line.get("GapToLeader")), position);
            leader_gaps.push(LeaderGap { number: num.clone(), gap });
            let car_stints = items(apps.and_then(|a| a.get(num)).and_then(|a| a.get("Stints")));
            let last = car_stints.last();
            let compound = last.map(|s| text(s.get("Compound")).to_uppercase()).unwrap_or_default();
            let age = last.and_then(|s| number(s.get("TotalLaps")));
            let fresh = last.and_then(|s| match s.get("New") {
                Some(Value::Bool(b)) => Some(*b),
                Some(Value::String(s)) => Some(s == "true"),
                _ => None,
            });

            let d = drivers.and_then(|l| l.get(num));
            let get = |key: &str| text(d.and_then(|d| d.get(key))).to_string();
            let tla = get("Tla");
            let last_name = get("LastName").to_uppercase();
            let colour = get("TeamColour");
            let colour = if colour.len() == 6 && colour.chars().all(|ch| ch.is_ascii_hexdigit()) {
                format!("#{colour}")
            } else {
                String::new()
            };

            let c = self.cars.entry(num.clone()).or_default();
            c.name = if last_name.is_empty() { tla.clone() } else { last_name };
            c.tla = tla;
            c.colour = colour;
            if !c.seen {
                c.seen = true;
                c.in_pit = in_pit;
                c.laps = laps;
                // The lap in progress: the current gap is the best estimate.
                c.pending = Some((laps, SAMPLE_DELAY));
            }
            // Fewer laps: scrubbed back (even without a player clock).
            if laps < c.laps {
                c.gaps.retain(|l, _| *l <= laps);
                c.pending = None;
                c.open = None;
                c.entered = None;
                let n = num.clone();
                self.stops.retain(|s| s.number != n || s.lap <= laps);
                c.laps = laps;
                c.in_pit = in_pit;
            }
            // Gap to the leader after every completed lap, shortly after the finish line.
            if laps > c.laps {
                c.pending = Some((laps, SAMPLE_DELAY));
            }
            if let Some((lap, left)) = c.pending {
                if left == 0 {
                    match gap {
                        Some(g) => {
                            c.gaps.insert(lap, g);
                        }
                        None => {
                            c.gaps.remove(&lap);
                        }
                    }
                    c.pending = None;
                } else {
                    c.pending = Some((lap, left - 1));
                }
            }

            // If the stop in progress no longer exists (removed on scrubbing back), none is
            // in progress.
            if c.open.as_ref().is_some_and(|id| !self.stops.iter().any(|s| s.id == *id)) {
                c.open = None;
            }

            // A stop begins.
            if in_pit && !c.in_pit && c.open.is_none() && !out {
                let lap = laps + 1;
                self.stops.retain(|s| !(s.number == *num && s.lap == lap));
                self.stops.push(PitStop {
                    id: format!("{num}|{lap}"),
                    number: num.clone(),
                    tla: c.tla.clone(),
                    name: c.name.clone(),
                    colour: c.colour.clone(),
                    lap,
                    at: now,
                    pit_lane: None,
                    official: false,
                    stationary: None,
                    compound_before: c.compound.clone(),
                    age_before: c.age,
                    compound_after: String::new(),
                    new_after: None,
                    position_before: c.position,
                    position_after: None,
                    gap_before: c.gap,
                    neutralised,
                    stage: Stage::InLane,
                    loss: None,
                    pit_lane_start: false,
                    penalty: None,
                    red: is_red(state),
                });
                c.open = Some(format!("{num}|{lap}"));
                c.entered = if jumped { None } else { now };
            }

            let open = c.open.as_ref().and_then(|id| self.stops.iter().position(|s| s.id == *id));
            if let Some(i) = open {
                let s = &mut self.stops[i];
                s.neutralised |= neutralised;
                if jumped {
                    c.entered = None;
                }
                match s.stage {
                    Stage::InLane if !in_pit => {
                        s.stage = Stage::OutLap;
                        // Out of the pits on lap 1 while nobody has passed the finish line
                        // yet: a start from the pit lane. A real stop on lap 1 only leaves
                        // the pits after the end of that lap.
                        if race && s.lap == 1 && field_laps == 0 {
                            s.pit_lane_start = true;
                        }
                        if !s.pit_lane_start
                            && let (Some(start), Some(end)) = (c.entered, now)
                        {
                            let t = (end - start) as f64 / 1000.0;
                            // Shorter than 5 s or longer than 10 minutes is not a normal
                            // stop.
                            if (5.0..600.0).contains(&t) {
                                s.pit_lane = Some((t * 10.0).round() / 10.0);
                            }
                        }
                        c.entered = None;
                    }
                    // After a start from the pit lane, lap 1 itself is the out lap.
                    Stage::OutLap if laps > s.lap || (s.pit_lane_start && laps >= s.lap) => {
                        s.stage = Stage::Done;
                        s.position_after = Some(position);
                    }
                    _ => {}
                }
                if s.stage != Stage::InLane && !compound.is_empty() {
                    s.compound_after = compound.clone();
                    s.new_after = fresh;
                }
                if out {
                    s.stage = Stage::Done;
                }
                if s.stage == Stage::Done {
                    c.open = None;
                }
            }

            c.in_pit = in_pit;
            c.laps = laps;
            if !in_pit && c.open.is_none() && !out {
                c.position = Some(position);
                c.gap = gap;
                c.compound = compound;
                c.age = age;
            }
        }

        // Official times take precedence over our own measurement.
        for s in self.stops.iter_mut().filter(|s| !s.pit_lane_start) {
            let best = [s.lap, s.lap.saturating_sub(1), s.lap + 1]
                .into_iter()
                .find_map(|lap| official.get(&(s.number.clone(), lap)));
            if let Some((lane, still)) = best {
                if let Some(lane) = lane {
                    s.pit_lane = Some((lane * 10.0).round() / 10.0);
                    s.official = true;
                }
                if still.is_some() {
                    s.stationary = *still;
                }
            }
        }

        let penalties = self.assign_penalties(state, now);
        self.measure_losses();
        if race {
            self.update_duels();
        }
        leader_gaps.sort_by(|a, b| a.number.cmp(&b.number));
        let lane = self.stops.iter().any(|s| s.stage == Stage::InLane && s.at.is_some());
        PitBoard {
            stops: self.stops.clone(),
            duels: self.duels.clone(),
            loss: self.loss(),
            leader_gaps,
            penalties: if race { penalties } else { Vec::new() },
            now: if lane { now } else { None },
        }
    }

    fn rewind_to_time(&mut self, now: i64) {
        let removed: Vec<(String, u32)> =
            self.stops.iter().filter(|s| s.at.is_some_and(|at| at > now)).map(|s| (s.number.clone(), s.lap)).collect();
        if removed.is_empty() {
            return;
        }
        self.stops.retain(|s| !s.at.is_some_and(|at| at > now));
        for c in self.cars.values_mut() {
            c.open = None;
            c.entered = None;
        }
        // Link stops in progress again.
        for s in &self.stops {
            if s.stage != Stage::Done
                && let Some(c) = self.cars.get_mut(&s.number)
            {
                c.open = Some(s.id.clone());
            }
        }
        self.duels.retain(|d| !removed.iter().any(|(n, l)| *n == d.attacker.number && d.attacker.lap == Some(*l)));
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use serde_json::json;

    /// Lets `ms` elapse in steps of 250 ms, like the real connection.
    fn wait(log: &mut PitLog, cars: &[Car], now: &mut i64, ms: i64) -> PitBoard {
        let mut board = PitBoard::default();
        for _ in 0..(ms / 250) {
            *now += 250;
            board = log.update(&state(cars), Some(*now), false);
        }
        board
    }

    fn hard(laps: u32) -> Value {
        json!([{ "Compound": "MEDIUM", "TotalLaps": 20 }, { "Compound": "HARD", "New": "true", "TotalLaps": laps }])
    }

    #[test]
    fn a_stop_is_measured_from_pit_entry_to_pit_exit() {
        let mut log = PitLog::default();
        let mut now = 1_000_000;
        tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")], &mut now);
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        let start = now + 250;
        wait(&mut log, &[car("1", 1, 10, ""), c4], &mut now, 21_500);
        assert_eq!(now - start, 21_250, "the stop began at the first measurement");
        let mut c4 = car("4", 5, 11, "+23.0");
        c4.stints = hard(0);
        let board = tick(&mut log, &[car("1", 1, 11, ""), c4], &mut now);
        let s = &board.stops[0];
        assert_eq!((s.number.as_str(), s.lap, s.stage), ("4", 11, Stage::OutLap));
        assert_eq!(s.pit_lane, Some(21.5));
        assert!(!s.official);
        assert_eq!((s.compound_before.as_str(), s.compound_after.as_str()), ("MEDIUM", "HARD"));
        assert_eq!(s.new_after, Some(true));
        assert_eq!((s.position_before, s.position_after), (Some(2), None));
        assert_eq!(s.name, "DRIVER4");
        assert_eq!(s.colour, "#FF8000");
        let mut c4 = car("4", 4, 12, "+22.0");
        c4.stints = hard(1);
        let board = tick(&mut log, &[car("1", 1, 12, ""), c4], &mut now);
        assert_eq!(board.stops[0].stage, Stage::Done);
        assert_eq!(board.stops[0].position_after, Some(4));
        assert_eq!(board.stops[0].loss, Some(20.0));
    }

    #[test]
    fn official_times_win_and_stationary_time_is_shown() {
        let mut log = PitLog::default();
        let mut now = 0;
        tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")], &mut now);
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        tick(&mut log, &[car("1", 1, 10, ""), c4], &mut now);
        let mut s = state(&[car("1", 1, 11, ""), car("4", 5, 11, "+23.0")]);
        s["PitLaneTimeCollection"] =
            json!({ "PitTimes": { "4": { "RacingNumber": "4", "Duration": "22.432", "Lap": "11" } } });
        s["PitStopSeries"] = json!({ "PitTimes": { "4": [ { "Timestamp": "x", "PitStop": { "RacingNumber": "4", "PitStopTime": "2.41", "PitLaneTime": "22.43", "Lap": "11" } } ] } });
        let board = log.update(&s, Some(now + 22_000), false);
        assert_eq!(board.stops[0].pit_lane, Some(22.4));
        assert!(board.stops[0].official);
        assert_eq!(board.stops[0].stationary, Some(2.41));
    }

    #[test]
    fn rewinding_removes_later_stops_and_a_jump_spoils_the_measurement() {
        let mut log = PitLog::default();
        let mut now = 1_000_000;
        tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")], &mut now);
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        tick(&mut log, &[car("1", 1, 10, ""), c4], &mut now);
        // Scrubbed forward while the car was in the pits: no time of our own.
        now += 60_000;
        let board = tick(&mut log, &[car("1", 1, 11, ""), car("4", 5, 11, "+23.0")], &mut now);
        assert_eq!(board.stops.len(), 1);
        assert_eq!(board.stops[0].pit_lane, None);
        // Back to before the stop: gone.
        now -= 120_000;
        let board = tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")], &mut now);
        assert!(board.stops.is_empty());
    }

    #[test]
    fn fewer_laps_without_a_clock_also_rewinds() {
        let mut log = PitLog::default();
        let run = |log: &mut PitLog, cars: &[Car]| {
            for _ in 0..=SAMPLE_DELAY {
                log.update(&state(cars), None, false);
            }
            log.update(&state(cars), None, false)
        };
        run(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")]);
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        let board = run(&mut log, &[car("1", 1, 10, ""), c4]);
        assert_eq!(board.stops.len(), 1);
        assert_eq!(board.stops[0].at, None);
        let board = run(&mut log, &[car("1", 1, 11, ""), car("4", 5, 11, "+23.0")]);
        assert_eq!(board.stops[0].pit_lane, None, "without a clock no measurement of our own");
        let board = run(&mut log, &[car("1", 1, 8, ""), car("4", 2, 8, "+2.0")]);
        assert!(board.stops.is_empty());
    }

    /// As F1 sends it during lap 1: without `NumberOfLaps`.
    fn lap_one(cars: &[Car]) -> Value {
        let mut s = state(cars);
        for line in s["TimingData"]["Lines"].as_object_mut().unwrap().values_mut() {
            if line["NumberOfLaps"] == json!(0) {
                line.as_object_mut().unwrap().remove("NumberOfLaps");
            }
        }
        s
    }

    #[test]
    fn a_pit_lane_start_is_not_a_stop_and_does_not_count() {
        let mut log = PitLog::default();
        let mut now = 0;
        let run = |log: &mut PitLog, cars: &[Car], now: &mut i64, ms: i64| {
            let mut board = PitBoard::default();
            for _ in 0..(ms / 250) {
                *now += 250;
                board = log.update(&lap_one(cars), Some(*now), false);
            }
            board
        };
        run(&mut log, &[car("1", 1, 0, "LAP 1"), car("14", 21, 0, "+9.0")], &mut now, 2_000);
        let mut c14 = car("14", 21, 0, "+9.0");
        c14.in_pit = true;
        let board = run(&mut log, &[car("1", 1, 0, "LAP 1"), c14], &mut now, 41_250);
        assert_eq!(board.stops[0].stage, Stage::InLane);
        let board = run(&mut log, &[car("1", 1, 0, "LAP 1"), car("14", 21, 0, "+12.0")], &mut now, 1_000);
        let s = &board.stops[0];
        assert!(s.pit_lane_start);
        assert_eq!((s.lap, s.pit_lane), (1, None));
        // An official time does not turn it into a stop either.
        let mut st = lap_one(&[car("1", 1, 0, "LAP 1"), car("14", 21, 0, "+12.0")]);
        st["PitLaneTimeCollection"] =
            json!({ "PitTimes": { "14": { "RacingNumber": "14", "Duration": "41.3", "Lap": "1" } } });
        let board = log.update(&st, Some(now + 250), false);
        assert_eq!(board.stops[0].pit_lane, None);
        assert!(!board.stops[0].official);
        // After the out lap: no loss, does not count.
        now += 250;
        let board = tick(&mut log, &[car("1", 1, 1, "LAP 2"), car("14", 21, 1, "+40.0")], &mut now);
        assert_eq!(board.stops[0].stage, Stage::Done);
        assert_eq!(board.stops[0].loss, None);
        assert_eq!(board.loss.stops, 0);
        assert!(board.duels.is_empty());
    }

    #[test]
    fn a_stop_on_lap_1_after_the_leader_crossed_the_line_is_a_real_stop() {
        let mut log = PitLog::default();
        let mut now = 0;
        tick(&mut log, &[car("1", 1, 0, ""), car("4", 20, 0, "+30.0")], &mut now);
        let mut c4 = car("4", 20, 0, "+30.0");
        c4.in_pit = true;
        wait(&mut log, &[car("1", 1, 1, ""), c4], &mut now, 22_000);
        let board = tick(&mut log, &[car("1", 1, 1, ""), car("4", 20, 1, "+55.0")], &mut now);
        let s = &board.stops[0];
        assert_eq!(s.lap, 1);
        assert!(!s.pit_lane_start);
        assert!(s.pit_lane.is_some());
    }

    #[test]
    fn a_car_already_in_the_pits_when_we_start_is_not_a_stop() {
        let mut log = PitLog::default();
        let mut now = 0;
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        let board = tick(&mut log, &[car("1", 1, 10, ""), c4], &mut now);
        assert!(board.stops.is_empty());
    }

    #[test]
    fn a_stop_under_safety_car_is_marked_and_not_counted_as_loss() {
        let mut log = PitLog::default();
        let mut now = 0;
        tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")], &mut now);
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        now += 250;
        log.update(&state(&[car("1", 1, 10, ""), c4]), Some(now), true);
        tick(&mut log, &[car("1", 1, 11, ""), car("4", 3, 11, "+9.0")], &mut now);
        let board = tick(&mut log, &[car("1", 1, 12, ""), car("4", 3, 12, "+9.0")], &mut now);
        assert!(board.stops[0].neutralised);
        assert_eq!(board.stops[0].loss, None);
        assert!(board.duels.is_empty(), "no undercut under the Safety Car");
    }

    #[test]
    fn a_stop_keeps_the_gap_before_entry_and_the_clock_runs_while_in_the_lane() {
        let mut log = PitLog::default();
        let mut now = 1_000_000;
        let board = tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")], &mut now);
        assert_eq!(board.now, None, "nobody in the pit lane: no clock, so the board stays the same");
        // In the pit lane the gap grows, but the stop keeps the gap from before.
        let mut c4 = car("4", 6, 10, "+9.5");
        c4.in_pit = true;
        let board = wait(&mut log, &[car("1", 1, 10, ""), c4], &mut now, 5_000);
        let s = &board.stops[0];
        assert_eq!((s.stage, s.gap_before, s.position_before), (Stage::InLane, Some(2.0), Some(2)));
        assert_eq!(board.now, Some(now));
        assert_eq!(now - s.at.unwrap(), 4_750);
        // Out of the pits: the clock stops again.
        let board = tick(&mut log, &[car("1", 1, 11, ""), car("4", 5, 11, "+23.0")], &mut now);
        assert_eq!(board.stops[0].stage, Stage::OutLap);
        assert_eq!(board.now, None);
    }

    /// Crash of 10 Dec 2026: after scrubbing back, the stop of one car disappeared while
    /// another car still pointed to its stop with an old place in the list.
    #[test]
    fn rewinding_one_car_keeps_the_open_stop_of_another() {
        let mut log = PitLog::default();
        let mut now = 1_000_000;
        tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0"), car("16", 3, 10, "+4.0")], &mut now);
        // Car 4 enters the pits, then car 16: two stops in progress.
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        tick(&mut log, &[car("1", 1, 10, ""), c4, car("16", 3, 10, "+4.0")], &mut now);
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        let mut c16 = car("16", 3, 10, "+4.0");
        c16.in_pit = true;
        let board = tick(&mut log, &[car("1", 1, 10, ""), c4, c16], &mut now);
        assert_eq!(board.stops.len(), 2);
        // Scrubbing back without a player clock: car 4 has one lap fewer, its stop is
        // removed. Car 16 is still in the pits; this must not crash.
        let mut c16 = car("16", 3, 10, "+4.0");
        c16.in_pit = true;
        let board = log.update(&state(&[car("1", 1, 9, ""), car("4", 2, 9, "+2.0"), c16]), None, false);
        assert_eq!(board.stops.len(), 1);
        assert_eq!(board.stops[0].number, "16");
        // Car 16 leaves the pits: its own stop is updated.
        let mut c16 = car("16", 8, 10, "+24.0");
        c16.stints = hard(0);
        let board = log.update(&state(&[car("1", 1, 9, ""), car("4", 2, 9, "+2.0"), c16]), None, false);
        assert_eq!(board.stops[0].stage, Stage::OutLap);
        assert_eq!(board.stops[0].compound_after, "HARD");
    }

    #[test]
    fn a_new_session_starts_empty() {
        let mut log = PitLog::default();
        let mut now = 0;
        tick(&mut log, &[car("1", 1, 10, ""), car("4", 2, 10, "+2.0")], &mut now);
        let mut c4 = car("4", 2, 10, "+2.0");
        c4.in_pit = true;
        let board = tick(&mut log, &[car("1", 1, 10, ""), c4], &mut now);
        assert_eq!(board.stops.len(), 1);
        let mut s = state(&[car("1", 1, 0, ""), car("4", 2, 0, "")]);
        s["SessionInfo"]["Name"] = json!("Sprint");
        assert!(log.update(&s, Some(now), false).stops.is_empty());
    }
}
