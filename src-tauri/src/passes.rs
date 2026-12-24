//! Overtakes on track, for "what did I miss". F1 does not send overtakes: we see them
//! from the order of the field. A change of places only counts if it happened on
//! track: not through a pit stop, a retired car or under Safety Car, VSC or red
//! flag, and not before the start (grid and formation lap). Without Tauri and network, so
//! it can be checked with `cargo test`.

use crate::model::DriverTag;
use crate::timing::{Car, Field, Moment, MomentTag};
use std::collections::{BTreeMap, HashMap};

/// How many times in a row a new order must have been seen before it counts: that way a
/// single faltering measurement gives no fake overtakes.
const CONFIRM: u8 = 2;
/// If more cars change places at the same time, there was a jump in the footage
/// (rewinding, dragging forward) or the measurement is wrong: then no overtakes.
const MAX_CHANGED: usize = 6;
/// If the track time goes back further than this (ms), we have rewound: the order of
/// that time is not a series of overtakes. Some leeway, because the clock can falter a little.
const REWIND_MS: i64 = 3_000;

#[derive(Debug, Clone, PartialEq)]
struct Order {
    lap: Option<u32>,
    /// Car number → place, only cars that are still running.
    places: BTreeMap<String, u32>,
}

impl Order {
    fn of(field: &Field) -> Order {
        Order {
            lap: field.lap,
            places: field.cars.iter().filter(|c| !c.out).map(|c| (c.number.clone(), c.position)).collect(),
        }
    }
}

/// Keeps track of the order and reports each overtake once.
#[derive(Default)]
pub struct PassTracker {
    stable: Option<Order>,
    pending: Option<(Order, u8)>,
    /// For each car the lap (`NumberOfLaps`) in which it was last in the pits.
    pit_lap: HashMap<String, u32>,
    last_track: Option<i64>,
}

impl PassTracker {
    pub fn reset(&mut self) {
        *self = PassTracker::default();
    }

    /// `underway`: the race has started. On the grid and in the formation lap nobody can
    /// overtake, but the order shown can still change then; it only counts as the initial state.
    /// `neutralised`: Safety Car, VSC or red flag. `track`: track time shown (ms since
    /// 1970); without a clock no overtakes, because then you cannot jump to them.
    pub fn update(&mut self, field: &Field, underway: bool, neutralised: bool, track: Option<i64>) -> Vec<Moment> {
        if !field.race || field.cars.is_empty() {
            self.reset();
            return Vec::new();
        }
        for car in field.cars.iter().filter(|c| c.in_pit) {
            self.pit_lap.insert(car.number.clone(), car.laps);
        }
        let order = Order::of(field);
        let rewound = matches!((self.last_track, track), (Some(was), Some(now)) if now + REWIND_MS < was);
        self.last_track = track.or(self.last_track);
        if !underway || rewound {
            self.stable = Some(order);
            self.pending = None;
            return Vec::new();
        }
        let Some(stable) = &self.stable else {
            self.stable = Some(order);
            return Vec::new();
        };
        if *stable == order || stable.places == order.places {
            self.stable = Some(order);
            self.pending = None;
            return Vec::new();
        }
        let seen = match &mut self.pending {
            Some((o, n)) if o.places == order.places => {
                *n = n.saturating_add(1);
                *n
            }
            _ => {
                self.pending = Some((order.clone(), 1));
                1
            }
        };
        if seen < CONFIRM {
            return Vec::new();
        }
        let before = self.stable.replace(order.clone()).unwrap_or_else(|| order.clone());
        self.pending = None;

        let changed = order.places.iter().filter(|(n, p)| before.places.get(*n) != Some(p)).count();
        let jumped = match (before.lap, order.lap) {
            (Some(a), Some(b)) => b < a || b > a + 1,
            _ => false,
        };
        let Some(at) = track else { return Vec::new() };
        // At the start the whole field shifts at once; that is real, not a jump.
        let start = before.lap.unwrap_or(0) <= 1 && order.lap.unwrap_or(0) <= 1;
        if neutralised || jumped || (changed > MAX_CHANGED && !start) {
            return Vec::new();
        }
        let cars: HashMap<&str, &Car> = field.cars.iter().map(|c| (c.number.as_str(), c)).collect();
        let pitting = |c: &Car| c.in_pit || self.pit_lap.get(&c.number).is_some_and(|l| l + 1 >= c.laps);
        let mut passes = Vec::new();
        for (a, &now_a) in &order.places {
            let Some(&was_a) = before.places.get(a) else { continue };
            let Some(car_a) = cars.get(a.as_str()) else { continue };
            for (b, &now_b) in &order.places {
                let Some(&was_b) = before.places.get(b) else { continue };
                // A was behind B and is now ahead.
                if !(was_b < was_a && now_b > now_a) {
                    continue;
                }
                let Some(car_b) = cars.get(b.as_str()) else { continue };
                if pitting(car_a) || pitting(car_b) {
                    continue;
                }
                passes.push(pass(car_a, car_b, now_a, field.lap, at));
            }
        }
        passes.sort_by_key(|m| m.position);
        passes
    }
}

fn tag(car: &Car) -> DriverTag {
    DriverTag { number: car.number.clone(), tla: car.tla.clone(), colour: car.colour.clone() }
}

fn pass(a: &Car, b: &Car, position: u32, lap: Option<u32>, at: i64) -> Moment {
    let lap_id = lap.map_or_else(String::new, |l| l.to_string());
    Moment {
        // After rewinding, the same overtake in the same lap: then it is the same one.
        id: format!("pass|{lap_id}|{}|{}", a.number, b.number),
        at,
        lap,
        tag: MomentTag::Overtake,
        text: format!("{} passes {} for P{position}", a.tla, b.tla),
        detected: true,
        drivers: vec![tag(a), tag(b)],
        position: Some(position),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(number: &str, position: u32, laps: u32) -> Car {
        Car {
            number: number.into(),
            tla: format!("T{number}"),
            name: String::new(),
            team: String::new(),
            colour: "#ffffff".into(),
            position,
            gap: None,
            laps,
            in_pit: false,
            out: false,
            stopped: false,
            compound: String::new(),
            tyre_age: None,
            last_lap: None,
            sectors: Vec::new(),
            sector_raw: Default::default(),
            gap_to_leader: None,
            history: Vec::new(),
        }
    }

    fn field(lap: u32, cars: Vec<Car>) -> Field {
        Field { race: true, lap: Some(lap), total_laps: Some(50), cars }
    }

    /// The same measurement a few times, as every 250 ms.
    fn feed(t: &mut PassTracker, f: &Field, neutralised: bool) -> Vec<Moment> {
        (0..3).flat_map(|_| t.update(f, true, neutralised, Some(1_000))).collect()
    }

    fn start() -> Vec<Car> {
        vec![car("1", 1, 10), car("4", 2, 10), car("16", 3, 10), car("44", 4, 10)]
    }

    #[test]
    fn a_swap_on_track_is_one_overtake() {
        let mut t = PassTracker::default();
        feed(&mut t, &field(10, start()), false);
        let mut cars = start();
        cars[2].position = 4;
        cars[3].position = 3;
        let passes = feed(&mut t, &field(10, cars), false);
        assert_eq!(passes.len(), 1);
        let p = &passes[0];
        assert_eq!(p.tag, MomentTag::Overtake);
        assert_eq!(p.drivers.iter().map(|d| d.number.as_str()).collect::<Vec<_>>(), ["44", "16"]);
        assert_eq!(p.position, Some(3));
        assert_eq!(p.lap, Some(10));
        assert_eq!(p.text, "T44 passes T16 for P3");
    }

    #[test]
    fn a_single_odd_reading_is_ignored() {
        let mut t = PassTracker::default();
        feed(&mut t, &field(10, start()), false);
        let mut cars = start();
        cars[0].position = 2;
        cars[1].position = 1;
        assert!(t.update(&field(10, cars), true, false, Some(1_000)).is_empty());
        assert!(feed(&mut t, &field(10, start()), false).is_empty());
    }

    #[test]
    fn losing_places_by_pitting_is_no_overtake() {
        let mut t = PassTracker::default();
        let mut cars = start();
        cars[0].in_pit = true;
        feed(&mut t, &field(10, cars), false);
        // Out of the pits, a lap later: 1 has dropped two places.
        let mut cars = start();
        cars[0].laps = 11;
        cars[0].position = 3;
        cars[1].position = 1;
        cars[2].position = 2;
        assert!(feed(&mut t, &field(11, cars.clone()), false).is_empty());
        // Two laps later 1 passes it again on track: that does count.
        let mut later: Vec<Car> = cars
            .iter()
            .cloned()
            .map(|mut c| {
                c.laps = 13;
                c
            })
            .collect();
        feed(&mut t, &field(13, later.clone()), false);
        later[0].position = 2;
        later[2].position = 3;
        let passes = feed(&mut t, &field(13, later), false);
        assert_eq!(passes.len(), 1);
        assert_eq!(passes[0].drivers[0].number, "1");
    }

    #[test]
    fn no_overtakes_under_safety_car_or_after_a_jump() {
        let mut t = PassTracker::default();
        feed(&mut t, &field(10, start()), false);
        let mut cars = start();
        cars[2].position = 4;
        cars[3].position = 3;
        assert!(feed(&mut t, &field(10, cars.clone()), true).is_empty());
        // Rewound to lap 5, with a different order.
        let mut back = start();
        back[0].position = 4;
        back[3].position = 1;
        assert!(feed(&mut t, &field(5, back), false).is_empty());
    }

    #[test]
    fn a_retirement_moves_cars_up_without_overtakes() {
        let mut t = PassTracker::default();
        feed(&mut t, &field(10, start()), false);
        let mut cars = start();
        cars[0].out = true;
        cars[0].position = 4;
        cars[1].position = 1;
        cars[2].position = 2;
        cars[3].position = 3;
        assert!(feed(&mut t, &field(10, cars), false).is_empty());
    }

    #[test]
    fn passing_two_cars_at_once_gives_two_overtakes() {
        let mut t = PassTracker::default();
        feed(&mut t, &field(10, start()), false);
        let mut cars = start();
        cars[3].position = 2;
        cars[1].position = 3;
        cars[2].position = 4;
        let passes = feed(&mut t, &field(10, cars), false);
        let pairs: Vec<(String, String)> =
            passes.iter().map(|p| (p.drivers[0].number.clone(), p.drivers[1].number.clone())).collect();
        assert_eq!(pairs.len(), 2);
        assert!(pairs.contains(&("44".into(), "4".into())));
        assert!(pairs.contains(&("44".into(), "16".into())));
    }

    #[test]
    fn the_whole_field_reshuffling_at_the_start_counts() {
        let grid: Vec<Car> = (1..=8).map(|i| car(&i.to_string(), i, 0)).collect();
        let mut t = PassTracker::default();
        feed(&mut t, &field(1, grid.clone()), false);
        // After the first corner: the order completely reversed.
        let turned: Vec<Car> = grid
            .iter()
            .cloned()
            .map(|mut c| {
                c.position = 9 - c.position;
                c
            })
            .collect();
        assert_eq!(feed(&mut t, &field(1, turned.clone()), false).len(), 28);
        // Later in the race such an upheaval is a jump in the footage.
        let mut t = PassTracker::default();
        let mid: Vec<Car> = grid
            .iter()
            .cloned()
            .map(|mut c| {
                c.laps = 20;
                c
            })
            .collect();
        feed(&mut t, &field(21, mid.clone()), false);
        let flipped: Vec<Car> = mid
            .into_iter()
            .map(|mut c| {
                c.position = 9 - c.position;
                c
            })
            .collect();
        assert!(feed(&mut t, &field(21, flipped), false).is_empty());
    }

    #[test]
    fn no_overtakes_on_the_grid_or_in_the_formation_lap() {
        // Japan 2026: in the formation lap (lap 1, session still "Inactive") the order
        // shown still changed. That became "BOR passes VER for P9".
        let mut t = PassTracker::default();
        let mut wrong = start();
        for c in &mut wrong {
            c.laps = 0;
        }
        let mut grid = wrong.clone();
        grid[2].position = 4;
        grid[3].position = 3;
        for f in [&wrong, &grid] {
            for _ in 0..3 {
                assert!(t.update(&field(1, f.clone()), false, false, Some(1_000)).is_empty());
            }
        }
        // Lights out: the corrected grid is the initial state, so still nothing.
        assert!(feed(&mut t, &field(1, grid.clone()), false).is_empty());
        // The first real overtake does count.
        grid[0].position = 2;
        grid[1].position = 1;
        let passes = feed(&mut t, &field(1, grid), false);
        assert_eq!(passes.len(), 1);
        assert_eq!(passes[0].text, "T4 passes T1 for P1");
    }

    #[test]
    fn a_grid_corrected_just_before_the_start_is_no_overtake() {
        let mut t = PassTracker::default();
        t.update(&field(1, start()), false, false, Some(1_000));
        let mut grid = start();
        grid[0].position = 2;
        grid[1].position = 1;
        // One measurement seen before the start, confirmed after it.
        t.update(&field(1, grid.clone()), false, false, Some(1_250));
        assert!(t.update(&field(1, grid.clone()), true, false, Some(1_500)).is_empty());
        assert!(t.update(&field(1, grid), true, false, Some(1_750)).is_empty());
    }

    #[test]
    fn rewinding_within_a_lap_does_not_reverse_an_overtake() {
        let mut t = PassTracker::default();
        let mut passed = start();
        passed[2].position = 4;
        passed[3].position = 3;
        for at in [60_000, 60_250] {
            t.update(&field(10, passed.clone()), true, false, Some(at));
        }
        // 20 seconds back, same lap: 16 is ahead of 44 again.
        for at in [40_000, 40_250, 40_500] {
            assert!(t.update(&field(10, start()), true, false, Some(at)).is_empty());
        }
        // Watching on: the real overtake is seen as normal.
        t.update(&field(10, passed.clone()), true, false, Some(50_000));
        assert_eq!(t.update(&field(10, passed), true, false, Some(50_250)).len(), 1);
    }

    #[test]
    fn not_in_qualifying() {
        let mut t = PassTracker::default();
        let mut f = field(10, start());
        f.race = false;
        feed(&mut t, &f, false);
        f.cars[2].position = 4;
        f.cars[3].position = 3;
        assert!(feed(&mut t, &f, false).is_empty());
    }
}
