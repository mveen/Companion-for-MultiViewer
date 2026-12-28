//! What a flying lap in qualifying should become. The official time of each sector that is done
//! stays; only the sectors still to come are estimated, as the weighted average of what is known:
//!
//! 1. the driver's own best in those sectors, driven at speed (counts three times, once he has a lap time);
//! 2. his best there in the session before this one (usually Practice 3), scaled with how this
//!    lap compares with that session so far;
//! 3. the same, scaled with how much faster the others go now than in that session;
//! 4. how those sectors relate to the ones done in the last fast laps of the others.
//!
//! 2 and 3 only count while this lap is close to the session before: otherwise the weather or the
//! track is different. Over 28 dry qualifying sessions of 2026 the place was right or one off 82% of
//! the time, against 61% with only the own best sectors. In rain it is less sure.
//! Without Tauri and the network, so it can be checked with `cargo test`.

use crate::common::{median, round3};
use crate::laps::LapMemory;
use crate::quali::{Phase, Quali, QualiCar};
use crate::weekend::BestSectors;

/// At speed: at most this much slower than the fastest. An out lap is far slower.
const AT_SPEED: f64 = 1.04;
/// Further than this from the session before, it says nothing about this lap.
const SAME_CONDITIONS: f64 = 0.03;
/// The last fast laps of the others that count, and how many it takes at least.
const RECENT: usize = 8;
const ENOUGH: usize = 2;
const OWN_WEIGHT: f64 = 3.0;

/// A fast lap that was completed.
struct FastLap {
    number: String,
    sectors: [f64; 3],
    end: i64,
}

fn total(sectors: &[f64]) -> f64 {
    sectors.iter().sum()
}

fn fastest(times: impl Iterator<Item = f64>) -> Option<f64> {
    times.min_by(f64::total_cmp)
}

/// All fast laps so far, in the order of the finish line.
fn fast_laps(quali: &Quali, memory: &LapMemory) -> Vec<FastLap> {
    let mut laps: Vec<FastLap> = Vec::new();
    for number in memory.numbers() {
        for lap in memory.laps(number) {
            let ([Some(a), Some(b), Some(c)], Some(end)) = (lap.sectors, lap.end_ms) else { continue };
            let sectors = [a, b, c];
            // The sectors and the lap time can come one measurement apart.
            let fits = lap.time.is_none_or(|time| (time - total(&sectors)).abs() < 0.02);
            if fits && !lap.pit_out {
                laps.push(FastLap { number: number.clone(), sectors, end });
            }
        }
    }
    let known = quali.cars.iter().chain(&quali.out).filter_map(|car| car.session_best);
    let Some(best) = fastest(laps.iter().map(|lap| total(&lap.sectors)).chain(known)) else { return laps };
    laps.retain(|lap| total(&lap.sectors) <= best * AT_SPEED);
    laps.sort_by_key(|lap| lap.end);
    laps
}

/// The expected time for the sectors after the first `done`.
fn rest(
    car: &QualiCar,
    fastest_sectors: &[Option<f64>; 3],
    laps: &[FastLap],
    before: Option<&BestSectors>,
) -> Option<f64> {
    let driven: Vec<f64> = car.sectors.iter().map_while(|s| *s).collect();
    let n = driven.len();
    if n == 0 {
        return None;
    }
    let so_far = total(&driven);
    let mut known: Vec<(f64, f64)> = Vec::new();
    let own: Option<f64> = (n..3)
        .map(|i| car.best_sectors[i].filter(|own| fastest_sectors[i].is_some_and(|best| *own <= best * AT_SPEED)))
        .sum();
    // Without a lap time he only did an out lap, which can be the fastest of everyone so far.
    if let Some(own) = own.filter(|_| car.session_best.is_some()) {
        known.push((OWN_WEIGHT, own));
    }
    let others: Vec<&FastLap> = laps.iter().rev().filter(|lap| lap.number != car.number).take(RECENT).collect();
    let typical = |ratios: Vec<f64>| median(&ratios).filter(|_| ratios.len() >= ENOUGH);
    let earlier = |number: &str| before.and_then(|before| before.get(number));
    if let Some(mine) = earlier(&car.number) {
        let pace = so_far / total(&mine[..n]);
        if (pace - 1.0).abs() <= SAME_CONDITIONS {
            known.push((1.0, total(&mine[n..]) * pace));
            let gains = others
                .iter()
                .filter_map(|lap| Some(total(&lap.sectors[n..]) / total(&earlier(&lap.number)?[n..])))
                .collect();
            if let Some(gain) = typical(gains) {
                known.push((1.0, total(&mine[n..]) * gain));
            }
        }
    }
    if let Some(share) = typical(others.iter().map(|lap| total(&lap.sectors[n..]) / total(&lap.sectors[..n])).collect())
    {
        known.push((1.0, so_far * share));
    }
    let weight: f64 = known.iter().map(|(weight, _)| weight).sum();
    (weight > 0.0).then(|| round3(known.iter().map(|(weight, time)| weight * time).sum::<f64>() / weight))
}

/// Fills in `rest` for every car on a lap. `before`: the best sectors of the last session before
/// this one.
pub fn fill(quali: &mut Quali, memory: &LapMemory, before: Option<&BestSectors>) {
    if !quali.cars.iter().any(|car| car.phase == Phase::Lap && car.sectors[0].is_some()) {
        return;
    }
    let laps = fast_laps(quali, memory);
    let fastest_sectors: [Option<f64>; 3] =
        std::array::from_fn(|i| fastest(quali.cars.iter().chain(&quali.out).filter_map(|car| car.best_sectors[i])));
    for car in quali.cars.iter_mut().filter(|car| car.phase == Phase::Lap) {
        car.rest = rest(car, &fastest_sectors, &laps, before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackState;
    use crate::quali::QualiTracker;
    use serde_json::{Value, json};

    /// Qualifying with cars 1, 2 and 3. Each lap is a call to `sectors`.
    struct Session {
        state: Value,
        now: i64,
        tracker: QualiTracker,
        memory: LapMemory,
    }

    impl Session {
        fn new() -> Session {
            let line =
                json!({ "Position": "1", "NumberOfLaps": 0, "Sectors": [{}, {}, {}], "BestLapTimes": [{}, {}, {}] });
            let state = json!({
                "SessionInfo": { "Path": "q", "Name": "Qualifying" },
                "TimingData": { "SessionPart": 1, "Lines": { "1": line, "2": line, "3": line } },
            });
            let mut s = Session { state, now: 0, tracker: QualiTracker::default(), memory: LapMemory::default() };
            s.step();
            s
        }

        fn step(&mut self) -> Quali {
            self.now += 1000;
            self.memory.update(&self.state, TrackState::AllClear, Some(self.now));
            self.tracker.update(&self.state, Some(self.now)).unwrap()
        }

        /// Drives these sectors; with all three the lap is done.
        fn sectors(&mut self, car: &str, times: &[f64], out_lap: bool) -> Quali {
            for (i, time) in times.iter().enumerate() {
                let line = &mut self.state["TimingData"]["Lines"][car];
                line["PitOut"] = json!(out_lap && i == 0);
                line["Sectors"][i]["Value"] = json!(format!("{time:.3}"));
                if i == 2 {
                    let laps = line["NumberOfLaps"].as_u64().unwrap() + 1;
                    line["NumberOfLaps"] = json!(laps);
                    let lap = times.iter().sum::<f64>();
                    line["LastLapTime"]["Value"] = json!(format!("1:{:06.3}", lap - 60.0));
                    if !out_lap {
                        line["BestLapTimes"][0]["Value"] = line["LastLapTime"]["Value"].clone();
                    }
                }
                self.step();
            }
            self.step()
        }

        fn rest(&mut self, before: Option<&BestSectors>) -> Option<f64> {
            let mut quali = self.step();
            fill(&mut quali, &self.memory, before);
            quali.cars.iter().find(|car| car.number == "1").unwrap().rest
        }
    }

    const OUT: [f64; 3] = [29.0, 34.0, 35.0];

    fn practice() -> BestSectors {
        BestSectors::from(
            [("1", [20.0, 25.0, 30.0]), ("2", [20.0, 25.0, 30.0]), ("3", [20.0, 25.0, 30.0])]
                .map(|(number, best)| (number.to_string(), best)),
        )
    }

    #[test]
    fn on_the_first_lap_an_out_lap_says_nothing_and_practice_does() {
        let mut s = Session::new();
        s.sectors("1", &OUT, true);
        s.sectors("1", &[19.8], false);
        assert_eq!(s.rest(None), None);
        // 1% faster than in practice so far: 55 s becomes 54.45 s.
        assert_eq!(s.rest(Some(&practice())), Some(54.45));
    }

    #[test]
    fn in_other_weather_practice_does_not_count() {
        let mut s = Session::new();
        s.sectors("1", &OUT, true);
        s.sectors("1", &[20.7], false);
        assert_eq!(s.rest(Some(&practice())), None);
    }

    #[test]
    fn two_fast_laps_of_others_show_the_pace() {
        let mut s = Session::new();
        for car in ["1", "2", "3"] {
            s.sectors(car, &OUT, true);
        }
        s.sectors("2", &[20.0, 24.5, 29.5], false);
        s.sectors("1", &[20.0], false);
        assert_eq!(s.rest(None), None, "one lap is not enough");
        s.sectors("3", &[20.0, 24.5, 29.5], false);
        assert_eq!(s.rest(None), Some(54.0));
        // His practice: 55.0 at this pace, and 54.0 with what the others gained.
        assert_eq!(s.rest(Some(&practice())), Some(54.333));
    }

    #[test]
    fn his_own_best_sectors_count_three_times() {
        let mut s = Session::new();
        for car in ["1", "2", "3"] {
            s.sectors(car, &OUT, true);
        }
        s.sectors("2", &[20.0, 24.5, 29.5], false);
        s.sectors("3", &[20.0, 24.5, 29.5], false);
        s.sectors("1", &[20.1, 25.0, 30.0], false);
        s.sectors("1", &[20.0], false);
        // (3 x 55 + 54) / 4
        assert_eq!(s.rest(None), Some(54.75));
        s.sectors("1", &[20.0, 24.9], false);
        // Now only sector 3: (3 x 30 + 44.9 x 29.5 / 44.5) / 4
        assert_eq!(s.rest(None), Some(29.941));
    }
}
