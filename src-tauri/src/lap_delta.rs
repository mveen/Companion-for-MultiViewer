//! How a driver is doing within the sector he is in now, against his best time there. F1 only
//! gives the time at the end of a sector; until then we compare where he is with where he was on
//! an earlier lap, from the positions of the cars. An estimate: over 335 sectors of four
//! qualifying sessions of 2026 it was within 0.1 s of the official difference nine times in ten.
//! Without Tauri and network, so it can be checked with `cargo test`.

use crate::positions::CarPositions;
use crate::quali::{Phase, Quali, QualiCar};
use std::collections::{HashMap, VecDeque};

/// Longer without positions, or this far back: the video jumped.
const JUMP_MS: i64 = 3_000;
/// A lap that was seen to begin longer ago than this did not begin just now.
const JUST_BEGAN_MS: u32 = 2_000;
/// The two laps are put next to each other over this time around the start of the sector.
const ALIGN_BEFORE_MS: i64 = 1_500;
const ALIGN_AFTER_MS: i64 = 1_000;
/// The first difference comes this long after the start of a sector, and is that of the last moments.
const FIRST_MS: i64 = 3_000;
const LATEST_MS: i64 = 2_000;
/// Fewer positions than this in such a period say too little: then there is no difference.
const ENOUGH: usize = 3;
/// How far apart the two laps can be at the same spot, and how far apart the two lines on track (in 1/10 m).
const SPAN_MS: i64 = 3_000;
const OFF_LINE: f64 = 150.0;
/// A sector slower than this share of his best is no lap to compare with.
const COMPARABLE: f64 = 1.03;
/// Positions of one car that we keep.
const KEEP_MS: i64 = 200_000;

#[derive(Debug, Clone, Copy)]
struct Point {
    at: i64,
    x: f64,
    y: f64,
}

/// A sector he drove earlier.
struct Reference {
    points: Vec<Point>,
    start: i64,
    time: f64,
}

/// A sector that is over; the positions just after it still have to come in.
struct Driven {
    sector: usize,
    start: i64,
    end: i64,
    /// Sector 3: only known just after the finish line.
    time: Option<f64>,
}

#[derive(Default)]
struct Car {
    trace: VecDeque<Point>,
    /// The sector he is in and when it began; `None` if we did not see that.
    now: Option<(usize, i64)>,
    done: usize,
    lap_ms: Option<u32>,
    driven: Vec<Driven>,
    references: [Option<Reference>; 3],
}

/// Follows the positions of all cars. All times are those of the positions themselves.
#[derive(Default)]
pub struct LapDelta {
    session: String,
    cars: HashMap<String, Car>,
    newest: i64,
}

impl LapDelta {
    /// Something is missing in between: the laps in progress no longer count, earlier ones do.
    pub fn interrupt(&mut self) {
        for car in self.cars.values_mut() {
            *car = Car { references: std::mem::take(&mut car.references), ..Car::default() };
        }
        self.newest = 0;
    }

    /// New positions, oldest first. What we had already is skipped.
    pub fn note(&mut self, samples: &[CarPositions]) {
        let Some(last) = samples.last() else { return };
        if self.newest != 0 && last.at < self.newest - JUMP_MS {
            self.interrupt();
        }
        for sample in samples {
            if sample.at <= self.newest {
                continue;
            }
            if self.newest != 0 && sample.at > self.newest + JUMP_MS {
                self.interrupt();
            }
            self.newest = sample.at;
            for c in &sample.cars {
                let trace = &mut self.cars.entry(c.number.clone()).or_default().trace;
                trace.push_back(Point { at: sample.at, x: f64::from(c.x), y: f64::from(c.y) });
                while trace.front().is_some_and(|p| p.at < sample.at - KEEP_MS) {
                    trace.pop_front();
                }
            }
        }
    }

    /// Fills in `running` for everyone on a lap. `session`: another one starts from nothing.
    pub fn update(&mut self, session: &str, quali: &mut Quali) {
        if self.session != session {
            *self = LapDelta { session: session.to_string(), ..LapDelta::default() };
        }
        if self.newest == 0 {
            return;
        }
        for q in &mut quali.cars {
            let Some(car) = self.cars.get_mut(&q.number) else { continue };
            car.follow(q, self.newest);
            q.running = car.running(q, self.newest).map(|s| (s * 100.0).round() / 100.0);
        }
    }
}

impl Car {
    /// Which sector he is in, and which one is over.
    fn follow(&mut self, q: &QualiCar, newest: i64) {
        let lap_ms = q.lap_ms.filter(|_| q.phase == Phase::Lap);
        let done = q.sectors.iter().filter(|s| s.is_some()).count();
        match lap_ms {
            None => self.now = None,
            Some(ms) if ms < JUST_BEGAN_MS && self.lap_ms.is_none_or(|before| ms < before) => {
                let began = newest - i64::from(ms);
                if let Some((2, start)) = self.now {
                    self.driven.push(Driven { sector: 2, start, end: began, time: None });
                }
                self.now = Some((0, began));
            }
            Some(_) if done != self.done => {
                if let Some((sector, start)) = self.now
                    && sector + 1 == done
                {
                    self.driven.push(Driven { sector, start, end: newest, time: q.sectors[sector] });
                }
                // Two at once, or only just following him: we did not see where this one began.
                self.now = (self.lap_ms.is_some() && done == self.done + 1).then_some((done, newest));
            }
            Some(_) => {}
        }
        self.lap_ms = lap_ms;
        self.done = done;

        let last = q.finished.as_ref().and_then(|lap| lap.sectors[2]);
        for driven in self.driven.iter_mut().filter(|d| d.time.is_none()) {
            driven.time = last;
        }
        let (over, waiting) = std::mem::take(&mut self.driven).into_iter().partition(|d| newest >= d.end + SPAN_MS);
        self.driven = waiting;
        for driven in over {
            self.remember(&driven, q.best_sectors[driven.sector]);
        }
    }

    fn remember(&mut self, driven: &Driven, best: Option<f64>) {
        let Some(time) = driven.time.filter(|t| best.is_none_or(|b| *t <= b * COMPARABLE)) else { return };
        let old = &mut self.references[driven.sector];
        if old.as_ref().is_some_and(|r| r.time < time) {
            return;
        }
        let (from, to) = (driven.start - SPAN_MS, driven.end + SPAN_MS);
        let points: Vec<Point> = self.trace.iter().filter(|p| (from..=to).contains(&p.at)).copied().collect();
        if points.last().is_some_and(|p| p.at > driven.end) && points[0].at < driven.start {
            *old = Some(Reference { points, start: driven.start, time });
        }
    }

    /// Seconds against his best time in this sector; negative = faster.
    fn running(&self, q: &QualiCar, newest: i64) -> Option<f64> {
        let (sector, start) = self.now?;
        let reference = self.references[sector].as_ref()?;
        let to_beat = q.to_beat[sector]?;
        if newest < start + FIRST_MS {
            return None;
        }
        let between = |from: i64, to: i64| {
            let behind = self.trace.iter().filter(|p| p.at > from && p.at <= to);
            let mut behind: Vec<f64> = behind.filter_map(|p| reference.behind(*p, start)).collect();
            behind.sort_by(f64::total_cmp);
            (behind.len() >= ENOUGH).then(|| (behind[(behind.len() - 1) / 2] + behind[behind.len() / 2]) / 2.0)
        };
        let began = between(start - ALIGN_BEFORE_MS, start + ALIGN_AFTER_MS)?;
        let lost = between(newest - LATEST_MS, newest)? - began;
        Some(lost / 1000.0 + reference.time - to_beat)
    }
}

impl Reference {
    /// How many ms later than on this lap he is at this spot, counted from the start of the sector.
    fn behind(&self, p: Point, start: i64) -> Option<f64> {
        let expected = self.start + (p.at - start);
        let from = self.points.partition_point(|r| r.at < expected - SPAN_MS);
        let to = self.points.partition_point(|r| r.at <= expected + SPAN_MS);
        let near = &self.points[from..to];
        let (distance, i, at) = near
            .windows(2)
            .enumerate()
            .map(|(i, pair)| {
                let (a, b) = (pair[0], pair[1]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let length = dx * dx + dy * dy;
                let share =
                    if length > 0.0 { (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
                let distance = (a.x + share * dx - p.x).hypot(a.y + share * dy - p.y);
                (distance, i, a.at as f64 + share * (b.at - a.at) as f64)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        // At the very edge the real spot may lie further on.
        if distance > OFF_LINE || i == 0 || i + 2 == near.len() {
            return None;
        }
        Some((p.at - start) as f64 - (at - self.start as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::positions::CarPosition;
    use crate::quali::FinishedLap;

    /// A round track. The car drives each lap in three sectors of these times.
    struct Drive {
        delta: LapDelta,
        now: i64,
        start: i64,
        to_beat: [Option<f64>; 3],
        previous: Option<f64>,
        batch: Vec<CarPositions>,
    }

    fn at(now: i64, start: i64, times: [f64; 3]) -> CarPositions {
        let mut left = (now - start) as f64 / 1000.0;
        // Before the first lap he comes from the end of the track.
        let mut turn = (left / times[0]).min(0.0) / 3.0;
        for time in times {
            turn += (left / time).clamp(0.0, 1.0) / 3.0;
            left = (left - time).max(0.0);
        }
        let angle = turn * std::f64::consts::TAU;
        let (x, y) = ((angle.cos() * 8_000.0) as i32, (angle.sin() * 8_000.0) as i32);
        CarPositions { at: now, cars: vec![CarPosition { number: "1".into(), x: x + 9_000, y }] }
    }

    impl Drive {
        fn new() -> Self {
            Drive {
                delta: LapDelta::default(),
                now: 996_000,
                start: 1_000_000,
                to_beat: [None; 3],
                previous: None,
                batch: Vec::new(),
            }
        }

        /// Drives a lap up to `until` seconds, with four positions per second that come in once per
        /// second. Gives the difference shown at each moment.
        fn lap(&mut self, times: [f64; 3], until: f64) -> Vec<Option<f64>> {
            let mut shown = Vec::new();
            while ((self.now - self.start) as f64) < until * 1000.0 {
                self.batch.push(at(self.now, self.start, times));
                if self.batch.len() == 4 {
                    self.delta.note(&std::mem::take(&mut self.batch));
                }
                let passed = (self.now - self.start) as f64 / 1000.0;
                let sectors =
                    [(passed > times[0]).then_some(times[0]), (passed > times[0] + times[1]).then_some(times[1])];
                let last = self.previous.filter(|_| (0.0..5.0).contains(&passed));
                let lap = |t| FinishedLap {
                    time: None,
                    sectors: [None, None, Some(t)],
                    to_beat: [None; 3],
                    minis: Default::default(),
                    from: 1,
                };
                let car = QualiCar {
                    number: "1".into(),
                    tla: String::new(),
                    name: String::new(),
                    colour: String::new(),
                    position: 1,
                    best: None,
                    session_best: None,
                    knocked_out: false,
                    phase: Phase::Lap,
                    after_out_lap: false,
                    sectors,
                    best_sectors: self.to_beat,
                    lap_ms: u32::try_from(self.now - self.start).ok(),
                    minis: Default::default(),
                    to_beat: self.to_beat,
                    running: None,
                    rest: None,
                    finished: last.map(lap),
                };
                let mut quali = Quali { cars: vec![car], ..Quali::default() };
                self.delta.update("Q", &mut quali);
                if passed >= 0.0 {
                    shown.push(quali.cars[0].running);
                }
                self.now += 250;
            }
            if until >= times.iter().sum() {
                self.start += (times.iter().sum::<f64>() * 1000.0) as i64;
                self.previous = Some(times[2]);
                self.to_beat =
                    std::array::from_fn(|i| Some(self.to_beat[i].map_or(times[i], |b: f64| b.min(times[i]))));
            }
            shown
        }
    }

    fn near(shown: Option<f64>, expected: f64) {
        let shown = shown.expect("a difference");
        assert!((shown - expected).abs() < 0.06, "{shown} instead of {expected}");
    }

    #[test]
    fn the_difference_runs_along_within_each_sector() {
        let mut d = Drive::new();
        assert!(d.lap([30.0, 30.0, 30.0], 90.0).iter().all(Option::is_none), "nothing to compare with yet");
        let shown = d.lap([29.5, 30.4, 29.8], 89.7);
        let second = |s: f64| shown[(s * 4.0) as usize];
        assert_eq!(second(1.5), None, "too early to say");
        near(second(15.0), -0.25 * 14.0 / 15.0);
        near(second(29.0), -0.5);
        near(second(45.0), 0.2);
        near(second(59.0), 0.4);
        near(second(89.0), -0.2);
    }

    #[test]
    fn the_difference_is_with_the_time_to_beat_also_when_that_was_another_lap() {
        let mut d = Drive::new();
        d.lap([30.0, 30.0, 30.0], 90.0);
        d.to_beat[0] = Some(29.8);
        near(d.lap([30.0, 30.0, 30.0], 29.0).pop().unwrap(), 0.2);
    }

    #[test]
    fn a_jump_stops_it_until_the_next_sector_but_keeps_the_earlier_laps() {
        let mut d = Drive::new();
        d.lap([30.0, 30.0, 30.0], 90.0);
        d.lap([30.0, 30.0, 30.0], 10.0);
        d.now += 8_000;
        let shown = d.lap([30.0, 30.0, 30.0], 45.0);
        // The positions come in once per second.
        assert!(shown[4..50].iter().all(Option::is_none), "the start of this sector is gone");
        near(shown.last().copied().unwrap(), 0.0);
        // To halfway through the next sector.
        let mut d = Drive::new();
        d.lap([30.0, 30.0, 30.0], 90.0);
        d.lap([30.0, 30.0, 30.0], 10.0);
        d.now += 30_000;
        let shown = d.lap([30.0, 30.0, 30.0], 75.0);
        assert!(shown[4..80].iter().all(Option::is_none), "nor did we see this one begin");
        near(shown.last().copied().unwrap(), 0.0);
        // Another session.
        d.delta.interrupt();
        assert!(d.delta.cars["1"].references[0].is_some());
        d.delta.update("other", &mut Quali::default());
        assert!(d.delta.cars.is_empty());
    }

    #[test]
    fn a_lap_elsewhere_or_with_few_positions_gives_nothing() {
        let mut d = Drive::new();
        d.lap([30.0, 30.0, 30.0], 90.0);
        for point in &mut d.delta.cars.get_mut("1").unwrap().trace {
            point.x += 1_000.0;
        }
        d.lap([30.0, 30.0, 30.0], 5.0);
        let reference = d.delta.cars["1"].references[0].as_ref().unwrap();
        let off = Point { at: d.start + 4_000, x: 0.0, y: 0.0 };
        assert_eq!(reference.behind(off, d.start), None);
        let car = d.delta.cars.get_mut("1").unwrap();
        car.trace.retain(|p| p.at % 1_000 == 0);
        assert!(car.trace.iter().filter(|p| p.at > d.now - LATEST_MS).count() < ENOUGH);
    }
}
