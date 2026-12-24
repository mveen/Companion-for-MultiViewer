//! Time penalties of 5 or 10 seconds: which stop served them, and which are still open. By the
//! rules (FIA 2026, B1.9.6) a driver serves one at his next stop, also under a Safety Car or VSC;
//! without another stop it is added after the race. Drive-throughs and stop-and-gos are not here:
//! those have to be served within two laps and never come on top of a stop.

use super::{PitLog, PitStop};
use crate::common::utc_seconds;
use crate::model::messages;
use serde::Serialize;
use serde_json::Value;

/// Seconds of penalty that a car still has to serve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OpenPenalty {
    pub number: String,
    pub seconds: u32,
}

#[derive(Debug, PartialEq)]
struct TimePenalty {
    number: String,
    seconds: u32,
    /// Track time (ms since 1970) and lap of the message.
    at: i64,
    lap: Option<u32>,
    /// When race control said that it was served; often laps after the stop.
    served: Option<i64>,
}

/// The number right before `word`: "5 SECOND TIME PENALTY" → 5.
fn number_before(text: &str, word: &str) -> Option<u32> {
    text[..text.find(word)?].split_whitespace().last()?.parse().ok()
}

/// All time penalties until `now`, oldest first.
fn time_penalties(state: &Value, now: Option<i64>) -> Vec<TimePenalty> {
    let mut all: Vec<TimePenalty> = Vec::new();
    for m in messages(state) {
        let text = m.message.to_uppercase();
        let Some(seconds) = number_before(&text, "SECOND TIME PENALTY") else { continue };
        let Some((_, after)) = text.split_once("PENALTY FOR CAR ") else { continue };
        let number: String = after.chars().take_while(char::is_ascii_digit).collect();
        let Some(at) = utc_seconds(&m.utc).map(|s| (s * 1000.0) as i64) else { continue };
        if number.is_empty() || now.is_some_and(|now| at > now) {
            continue;
        }
        if text.contains("PENALTY SERVED") {
            let open = all.iter_mut().find(|p| p.served.is_none() && p.number == number && p.seconds == seconds);
            if let Some(p) = open {
                p.served = Some(at);
            }
        } else {
            all.push(TimePenalty { number, seconds, at, lap: m.lap, served: None });
        }
    }
    all
}

/// Is this the stop in which he had to serve it? Driving into the pits for a red flag is not a
/// stop. Without a player clock we only know the lap.
fn could_serve(stop: &PitStop, p: &TimePenalty) -> bool {
    let after = match (stop.at, p.lap) {
        (Some(at), _) => at > p.at && p.served.is_none_or(|served| at <= served),
        (None, Some(lap)) => stop.lap > lap,
        (None, None) => false,
    };
    after && stop.number == p.number && !stop.pit_lane_start && !stop.red
}

impl PitLog {
    /// Notes with each stop how many seconds of penalty it includes, and returns what is still
    /// open.
    pub(super) fn assign_penalties(&mut self, state: &Value, now: Option<i64>) -> Vec<OpenPenalty> {
        for s in &mut self.stops {
            s.penalty = None;
        }
        let mut open: Vec<OpenPenalty> = Vec::new();
        for p in time_penalties(state, now) {
            if let Some(s) = self.stops.iter_mut().find(|s| could_serve(s, &p)) {
                s.penalty = Some(s.penalty.unwrap_or(0) + p.seconds);
            } else if p.served.is_none() {
                match open.iter_mut().find(|o| o.number == p.number) {
                    Some(o) => o.seconds += p.seconds,
                    None => open.push(OpenPenalty { number: p.number, seconds: p.seconds }),
                }
            }
        }
        open
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::super::{PitBoard, Stage};
    use super::*;
    use serde_json::json;

    /// 8 March 2026, 05:00:00 UTC.
    const START: i64 = 1_772_946_000_000;

    fn given(seconds: u32, car: &str, at: &str, lap: u32) -> Value {
        json!({ "Utc": format!("2026-03-08T{at}"), "Lap": lap, "Category": "Other", "SubCategory": "TimePenalty",
            "Message": format!("FIA STEWARDS: {seconds} SECOND TIME PENALTY FOR CAR {car} (T{car}) - CAUSING A COLLISION (05:00:00)") })
    }

    fn served(seconds: u32, car: &str, at: &str) -> Value {
        json!({ "Utc": format!("2026-03-08T{at}"), "Lap": 14, "Category": "Other",
            "Message": format!("FIA STEWARDS: PENALTY SERVED - {seconds} SECOND TIME PENALTY FOR CAR {car} (T{car}) (05:00:00)") })
    }

    fn step(log: &mut PitLog, cars: &[Car], messages: &[Value], now: Option<i64>) -> PitBoard {
        let mut s = state(cars);
        s["RaceControlMessages"] = json!({ "Messages": messages });
        log.update(&s, now, false)
    }

    fn field(laps: u32, gap: &str, in_pit: bool) -> [Car<'_>; 2] {
        [car("1", 1, laps, ""), Car { in_pit, ..car("4", 2, laps, gap) }]
    }

    fn open(number: &str, seconds: u32) -> OpenPenalty {
        OpenPenalty { number: number.into(), seconds }
    }

    #[test]
    fn a_penalty_is_open_until_the_next_stop_which_then_includes_it() {
        let mut log = PitLog::default();
        let list = [given(5, "4", "05:01:00", 10), given(10, "4", "05:01:30", 10)];
        let board = step(&mut log, &field(10, "+2.0", false), &list, Some(START + 30_000));
        assert!(board.penalties.is_empty(), "not given yet at this moment of the replay");
        let board = step(&mut log, &field(10, "+2.0", false), &list, Some(START + 32_000 + 60_000));
        assert_eq!(board.penalties, [open("4", 15)], "they add up");
        let board = step(&mut log, &field(11, "+2.0", true), &list, Some(START + 120_000));
        assert!(board.penalties.is_empty());
        assert_eq!(board.stops[0].penalty, Some(15));
        // The message that it was served comes laps later and changes nothing.
        let list = [list[0].clone(), list[1].clone(), served(5, "4", "05:05:00"), served(10, "4", "05:05:00")];
        let board = step(&mut log, &field(14, "+30.0", false), &list, Some(START + 301_000));
        assert_eq!((board.stops[0].penalty, board.penalties.len()), (Some(15), 0));
    }

    #[test]
    fn a_penalty_given_after_the_stop_stays_open() {
        let mut log = PitLog::default();
        step(&mut log, &field(10, "+2.0", false), &[], Some(START));
        step(&mut log, &field(10, "+2.0", true), &[], Some(START + 250));
        let board = step(&mut log, &field(11, "+24.0", false), &[given(5, "4", "05:01:00", 11)], Some(START + 61_000));
        assert_eq!((board.stops[0].penalty, board.penalties), (None, vec![open("4", 5)]));
    }

    #[test]
    fn served_before_companion_was_watching_is_not_open() {
        let mut log = PitLog::default();
        let list = [given(5, "4", "05:01:00", 10), served(5, "4", "05:05:00")];
        step(&mut log, &field(20, "+2.0", false), &list, Some(START + 600_000));
        // Nor does it belong to a later stop.
        let board = step(&mut log, &field(20, "+2.0", true), &list, Some(START + 600_250));
        assert_eq!((board.stops[0].penalty, board.penalties.len()), (None, 0));
    }

    #[test]
    fn driving_into_the_pits_for_a_red_flag_serves_nothing() {
        let mut log = PitLog::default();
        let list = [given(5, "4", "05:01:00", 10)];
        step(&mut log, &field(10, "+2.0", false), &list, Some(START + 90_000));
        let mut s = state(&field(10, "+2.0", true));
        s["RaceControlMessages"] = json!({ "Messages": list });
        s["TrackStatus"] = json!({ "Status": "5" });
        let board = log.update(&s, Some(START + 90_250), true);
        assert_eq!((board.stops[0].penalty, board.penalties), (None, vec![open("4", 5)]));
    }

    #[test]
    fn without_a_clock_the_lap_decides() {
        let mut log = PitLog::default();
        let list = [given(5, "4", "05:01:00", 10)];
        assert_eq!(step(&mut log, &field(10, "+2.0", false), &list, None).penalties, [open("4", 5)]);
        let board = step(&mut log, &field(12, "+2.0", true), &list, None);
        assert_eq!((board.stops[0].penalty, board.penalties.len()), (Some(5), 0));
    }

    #[test]
    fn a_stop_with_a_penalty_does_not_count_for_the_pit_loss() {
        let mut log = PitLog::default();
        let list = [given(5, "4", "05:00:10", 10)];
        let mut now = START + 20_000;
        let mut run = |cars: &[Car], times: usize| {
            let mut board = PitBoard::default();
            for _ in 0..times {
                now += 250;
                board = step(&mut log, cars, &list, Some(now));
            }
            board
        };
        run(&field(10, "+2.0", false), 6);
        run(&field(10, "+2.0", true), 90);
        run(&field(11, "+27.0", false), 6);
        let board = run(&field(12, "+27.0", false), 6);
        assert_eq!((board.stops[0].stage, board.stops[0].penalty), (Stage::Done, Some(5)));
        assert_eq!((board.stops[0].loss, board.loss.stops), (None, 0));
    }

    #[test]
    fn other_messages_are_not_time_penalties() {
        let texts = [
            "FIA STEWARDS: DRIVE THROUGH PENALTY FOR CAR 43 (COL) - YELLOW FLAG INFRINGEMENT",
            "FIA STEWARDS: 10 SECOND STOP/GO PENALTY FOR CAR 43 (COL)",
            "SECOND TIME PENALTY FOR CAR 43 (COL)",
            "5 SECOND TIME PENALTY FOR CAR ",
        ];
        let list: Vec<Value> = texts.iter().map(|t| json!({ "Utc": "2026-03-08T05:01:00", "Message": t })).collect();
        assert_eq!(time_penalties(&json!({ "RaceControlMessages": { "Messages": list } }), None), []);
    }
}
