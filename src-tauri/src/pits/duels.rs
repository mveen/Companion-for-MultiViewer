//! Undercut duels: who stopped first with another car just ahead, and whether that worked.

use super::{PitLog, PitStop, Stage};
use serde::Serialize;

/// Undercut: the attacker was at most this many seconds behind the defender.
pub const DUEL_MAX_GAP: f64 = 5.0;
/// Undercut: the defender must also stop within this many laps, otherwise they stayed out.
pub const DUEL_RESPONSE_LAPS: u32 = 8;
/// Remember this many duels.
const MAX_DUELS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum DuelStatus {
    /// The defender has not stopped yet, or their out lap is still in progress.
    Waiting,
    Worked,
    Failed,
    /// The defender stayed out too long: not a real undercut.
    StayedOut,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DuelDriver {
    pub number: String,
    pub tla: String,
    pub name: String,
    pub colour: String,
    pub lap: Option<u32>,
    pub compound: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DuelLap {
    pub lap: u32,
    /// Seconds; positive = the attacker is ahead.
    pub gap: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Duel {
    pub id: String,
    /// Stopped first.
    pub attacker: DuelDriver,
    /// Was driving directly ahead.
    pub defender: DuelDriver,
    /// On the lap before the first stop, like `DuelLap::gap`.
    pub gap_before: f64,
    pub laps: Vec<DuelLap>,
    pub status: DuelStatus,
    /// Time gained by the attacker (positive = gained).
    pub gain: Option<f64>,
}

impl PitLog {
    fn duel_driver(&self, stop: Option<&PitStop>, number: &str) -> DuelDriver {
        let car = self.cars.get(number);
        DuelDriver {
            number: number.to_string(),
            tla: car.map(|c| c.tla.clone()).unwrap_or_default(),
            name: car.map(|c| c.name.clone()).unwrap_or_default(),
            colour: car.map(|c| c.colour.clone()).unwrap_or_default(),
            lap: stop.map(|s| s.lap),
            compound: stop.map(|s| s.compound_after.clone()).unwrap_or_default(),
        }
    }

    pub(super) fn update_duels(&mut self) {
        // New duels: a clean stop by a car with another car just ahead of it.
        for i in 0..self.stops.len() {
            let s = &self.stops[i];
            if s.neutralised || s.pit_lane_start || s.lap <= 1 {
                continue;
            }
            let id = s.id.clone();
            if self.duels.iter().any(|d| d.id == id) {
                continue;
            }
            // An answer to an undercut is not itself a new undercut.
            let (number, lap) = (s.number.clone(), s.lap);
            let answers = self.duels.iter().any(|d| {
                d.defender.number == number && d.attacker.lap.is_some_and(|a| a < lap && a + DUEL_RESPONSE_LAPS >= lap)
            });
            if answers {
                continue;
            }
            if !s.position_before.is_some_and(|p| p > 1) {
                continue;
            }
            let before = s.lap - 1;
            let Some(attacker_gap) = self.cars.get(&s.number).and_then(|c| c.gaps.get(&before)).copied() else {
                continue;
            };
            // Who was directly ahead of them at that finish line?
            let defender = self
                .cars
                .iter()
                .filter(|(n, _)| **n != s.number)
                .filter_map(|(n, c)| c.gaps.get(&before).map(|g| (n.clone(), *g)))
                .filter(|(_, g)| *g < attacker_gap)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            let Some((def, def_gap)) = defender else { continue };
            let gap_before = def_gap - attacker_gap;
            if -gap_before > DUEL_MAX_GAP {
                continue;
            }
            // If they stopped on the same lap, it is not an undercut.
            if self.stops.iter().any(|o| o.number == def && o.lap == s.lap) {
                continue;
            }
            let attacker = self.duel_driver(Some(&self.stops[i]), &self.stops[i].number.clone());
            let defender = self.duel_driver(None, &def);
            self.duels.push(Duel {
                id,
                attacker,
                defender,
                gap_before: (gap_before * 10.0).round() / 10.0,
                laps: Vec::new(),
                status: DuelStatus::Waiting,
                gain: None,
            });
        }
        if self.duels.len() > MAX_DUELS {
            let excess = self.duels.len() - MAX_DUELS;
            self.duels.drain(..excess);
        }

        // Update existing duels; after scrubbing back the attacker's stop may be gone.
        let stops = self.stops.clone();
        self.duels.retain(|d| stops.iter().any(|s| s.id == d.id));
        for d in self.duels.iter_mut() {
            let Some(a_lap) = d.attacker.lap else { continue };
            if let Some(a) = stops.iter().find(|s| s.number == d.attacker.number && s.lap == a_lap) {
                d.attacker.compound = a.compound_after.clone();
                d.attacker.tla = a.tla.clone();
            }
            let response = stops
                .iter()
                .find(|s| s.number == d.defender.number && s.lap > a_lap && s.lap <= a_lap + DUEL_RESPONSE_LAPS);
            if let Some(r) = response {
                d.defender.lap = Some(r.lap);
                d.defender.compound = r.compound_after.clone();
            } else {
                d.defender.lap = None;
            }
            let (Some(ac), Some(dc)) = (self.cars.get(&d.attacker.number), self.cars.get(&d.defender.number)) else {
                continue;
            };
            let last = match response {
                Some(r) => r.lap + 1,
                None => a_lap + DUEL_RESPONSE_LAPS,
            };
            d.laps = (a_lap.saturating_sub(1)..=last)
                .filter_map(|lap| {
                    let (ga, gd) = (ac.gaps.get(&lap)?, dc.gaps.get(&lap)?);
                    Some(DuelLap { lap, gap: ((gd - ga) * 10.0).round() / 10.0 })
                })
                .collect();
            let current = ac.laps.min(dc.laps);
            d.status = DuelStatus::Waiting;
            d.gain = None;
            match response {
                Some(r) if r.stage == Stage::Done => {
                    let end = d.laps.iter().find(|l| l.lap == r.lap + 1);
                    if let Some(end) = end {
                        d.status = if end.gap > 0.0 { DuelStatus::Worked } else { DuelStatus::Failed };
                        d.gain = Some(((end.gap - d.gap_before) * 10.0).round() / 10.0);
                    }
                }
                None if current > a_lap + DUEL_RESPONSE_LAPS => d.status = DuelStatus::StayedOut,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::PitBoard;
    use super::super::testing::*;
    use super::*;

    #[test]
    fn the_window_uses_the_same_undercut_gap() {
        let page = include_str!("../../../src/lib/pits.ts");
        assert!(page.contains(&format!("export const DUEL_MAX_GAP = {DUEL_MAX_GAP:.1};")));
    }

    /// Car 44 (P3) stops on lap 29, 1.6 s behind 16 (P2); 16 stops on lap 31.
    fn undercut(after: [&str; 2]) -> PitBoard {
        let mut log = PitLog::default();
        let mut now = 0;
        fn field<'a>(l: u32, g16: &'a str, g44: &'a str, p16: u32, p44: u32) -> Vec<Car<'a>> {
            vec![car("1", 1, l, ""), car("16", p16, l, g16), car("44", p44, l, g44)]
        }
        tick(&mut log, &field(28, "+5.0", "+6.6", 2, 3), &mut now);
        let mut f = field(28, "+5.0", "+6.6", 2, 3);
        f[2].in_pit = true;
        tick(&mut log, &f, &mut now);
        tick(&mut log, &field(29, "+5.0", "+27.0", 2, 3), &mut now);
        tick(&mut log, &field(30, "+5.0", "+25.5", 2, 3), &mut now);
        let mut f = field(30, "+5.0", "+25.5", 2, 3);
        f[1].in_pit = true;
        let board = tick(&mut log, &f, &mut now);
        assert_eq!(board.duels.len(), 1);
        assert_eq!(board.duels[0].status, DuelStatus::Waiting);
        assert_eq!(board.duels[0].defender.tla, "T16", "name known before they stop");
        tick(&mut log, &field(31, after[0], "+24.5", 3, 2), &mut now);
        tick(&mut log, &field(32, after[1], "+24.0", 3, 2), &mut now)
    }

    #[test]
    fn an_undercut_that_worked() {
        let board = undercut(["+26.0", "+25.1"]);
        let d = &board.duels[0];
        assert_eq!((d.attacker.number.as_str(), d.defender.number.as_str()), ("44", "16"));
        assert_eq!((d.defender.tla.as_str(), d.defender.name.as_str()), ("T16", "DRIVER16"));
        assert_eq!(d.attacker.lap, Some(29));
        assert_eq!(d.defender.lap, Some(31));
        assert_eq!(d.gap_before, -1.6);
        assert_eq!(d.status, DuelStatus::Worked);
        assert_eq!(d.gain, Some(2.7));
        assert_eq!(d.laps.first().map(|l| (l.lap, l.gap)), Some((28, -1.6)));
        assert_eq!(d.laps.last().map(|l| (l.lap, l.gap)), Some((32, 1.1)));
    }

    #[test]
    fn an_undercut_that_failed() {
        let board = undercut(["+23.0", "+22.8"]);
        let d = &board.duels[0];
        assert_eq!(d.status, DuelStatus::Failed);
        assert_eq!(d.gain, Some(0.4));
    }
}
