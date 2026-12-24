//! The pit stop board: every stop of this race, and undercut duels. Without Tauri and the
//! network, so it can be checked with `cargo test`.
//!
//! What we measure ourselves: the time in the pit lane (from `InPit` on until `InPit` off),
//! the tyres before and after, and the position before the stop and after the out lap. If
//! MultiViewer passes on official times (`PitLaneTimeCollection` or `PitStopSeries`), those
//! take precedence.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// We record the gap to the leader this many measurements after the finish line (about 1
/// second).
const SAMPLE_DELAY: u8 = 4;
/// A jump of the clock larger than this (ms) is scrubbing, not normal progress.
const JUMP_MS: i64 = 3_000;
/// Undercut: the attacker was at most this many seconds behind the defender.
pub const DUEL_MAX_GAP: f64 = 5.0;
/// Undercut: the defender must also stop within this many laps, otherwise they stayed out.
pub const DUEL_RESPONSE_LAPS: u32 = 8;
/// Remember this many duels.
const MAX_DUELS: usize = 12;
/// Time lost by a stop: only measured once there are at least this many clean stops.
const LOSS_MIN_STOPS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
#[serde(rename_all = "camelCase")]
pub struct DuelLap {
    pub lap: u32,
    /// Seconds; positive = the attacker is ahead.
    pub gap: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Duel {
    pub id: String,
    /// Stopped first.
    pub attacker: DuelDriver,
    /// Was driving directly ahead.
    pub defender: DuelDriver,
    pub gap_before: f64,
    pub laps: Vec<DuelLap>,
    pub status: DuelStatus,
    /// Time gained by the attacker (positive = gained).
    pub gain: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PitLoss {
    /// Median of the clean stops; `None` as long as there are too few.
    pub seconds: Option<f64>,
    pub stops: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderGap {
    pub number: String,
    /// Seconds behind the leader; `None` if they are a lap down or unknown.
    pub gap: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PitBoard {
    /// Oldest first.
    pub stops: Vec<PitStop>,
    /// Oldest first.
    pub duels: Vec<Duel>,
    pub loss: PitLoss,
    /// Current gap to the leader for each car, for "if they stop now".
    pub leader_gaps: Vec<LeaderGap>,
    /// Track time (ms, player clock) of this measurement, only as long as someone is in the
    /// pit lane: for the running stopwatch. Otherwise empty, so that the board is not sent
    /// again with every measurement.
    pub now: Option<i64>,
}

fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or("")
}

fn number(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn seconds(value: Option<&Value>) -> Option<f64> {
    let v = match value? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().trim_start_matches('+').parse().ok()?,
        _ => return None,
    };
    (v.is_finite() && v > 0.0).then_some(v)
}

fn flag(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    }
}

/// "+12.345" → 12.345; the leader ("LAP 57", empty) → 0; a lap down ("1L") → `None`.
pub fn leader_gap(raw: &str, position: u32) -> Option<f64> {
    if position == 1 {
        return Some(0.0);
    }
    let v: f64 = raw.trim().strip_prefix('+')?.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// All stints, a list or an object with digits, in order.
fn stints(line: Option<&Value>) -> Vec<&Value> {
    match line.and_then(|l| l.get("Stints")) {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(map)) => {
            let mut items: Vec<(u32, &Value)> =
                map.iter().filter_map(|(k, v)| k.parse::<u32>().ok().map(|i| (i, v))).collect();
            items.sort_by_key(|(i, _)| *i);
            items.into_iter().map(|(_, v)| v).collect()
        }
        _ => Vec::new(),
    }
}

/// Official times, per (racing number, lap): (pit lane, stationary).
type Official = BTreeMap<(String, u32), (Option<f64>, Option<f64>)>;

fn official_times(state: &Value) -> Official {
    let mut out = Official::new();
    fn walk(v: &Value, out: &mut Official, depth: u8) {
        if depth > 6 {
            return;
        }
        match v {
            Value::Object(map) => {
                let racing = text(map.get("RacingNumber"));
                if let (false, Some(lap)) = (racing.is_empty(), number(map.get("Lap"))) {
                    let lane = seconds(map.get("PitLaneTime")).or_else(|| seconds(map.get("Duration")));
                    let still = seconds(map.get("PitStopTime"));
                    if lane.is_some() || still.is_some() {
                        let e = out.entry((racing.to_string(), lap)).or_default();
                        e.0 = lane.or(e.0);
                        e.1 = still.or(e.1);
                    }
                    return;
                }
                for child in map.values() {
                    walk(child, out, depth + 1);
                }
            }
            Value::Array(items) => items.iter().for_each(|c| walk(c, out, depth + 1)),
            _ => {}
        }
    }
    for key in ["PitLaneTimeCollection", "PitStopSeries"] {
        if let Some(v) = state.get(key) {
            walk(v, &mut out, 0);
        }
    }
    out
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

fn session_key(state: &Value) -> String {
    let info = state.get("SessionInfo");
    format!(
        "{}|{}|{}",
        number(info.and_then(|i| i.pointer("/Meeting/Circuit/Key"))).unwrap_or(0),
        text(info.and_then(|i| i.get("StartDate"))),
        text(info.and_then(|i| i.get("Name"))),
    )
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let n = values.len();
    Some(if n % 2 == 1 { values[n / 2] } else { (values[n / 2 - 1] + values[n / 2]) / 2.0 })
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
            let car_stints = stints(apps.and_then(|a| a.get(num)));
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

    /// Time lost per clean stop: gap to the leader after the out lap minus the gap before it.
    fn measure_losses(&mut self) {
        let leader_stops: Vec<(String, u32)> = self.stops.iter().map(|s| (s.number.clone(), s.lap)).collect();
        for s in self.stops.iter_mut() {
            s.loss = None;
            if s.stage != Stage::Done || s.neutralised || s.pit_lane_start {
                continue;
            }
            let Some(c) = self.cars.get(&s.number) else { continue };
            let (before, after) = (s.lap.saturating_sub(1), s.lap + 1);
            let (Some(g0), Some(g1)) = (c.gaps.get(&before), c.gaps.get(&after)) else { continue };
            // If another car stopped on those laps while it was in the lead, it is not right:
            // we see that from a gap of 0 at either moment.
            if *g0 == 0.0 || *g1 == 0.0 {
                continue;
            }
            let leader_pitted = leader_stops
                .iter()
                .any(|(n, l)| *n != s.number && (before..=after).contains(l) && self_gap_zero(&self.cars, n, *l));
            if leader_pitted {
                continue;
            }
            let loss = g1 - g0;
            if (5.0..60.0).contains(&loss) {
                s.loss = Some((loss * 10.0).round() / 10.0);
            }
        }
    }

    fn loss(&self) -> PitLoss {
        let values: Vec<f64> = self.stops.iter().filter_map(|s| s.loss).collect();
        let stops = values.len();
        PitLoss {
            seconds: if stops >= LOSS_MIN_STOPS { median(values).map(|m| (m * 10.0).round() / 10.0) } else { None },
            stops,
        }
    }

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

    fn update_duels(&mut self) {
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

/// Was this car in the lead (gap 0) around that lap?
fn self_gap_zero(cars: &BTreeMap<String, CarPit>, number: &str, lap: u32) -> bool {
    cars.get(number)
        .is_some_and(|c| [lap.saturating_sub(1), lap].iter().any(|l| c.gaps.get(l).is_some_and(|g| *g == 0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// One car in a race: (number, position, laps, gap to leader, in pit, stints).
    struct Car<'a> {
        num: &'a str,
        pos: u32,
        laps: u32,
        gap: &'a str,
        in_pit: bool,
        stints: Value,
    }

    fn car<'a>(num: &'a str, pos: u32, laps: u32, gap: &'a str) -> Car<'a> {
        Car {
            num,
            pos,
            laps,
            gap,
            in_pit: false,
            stints: json!([{ "Compound": "MEDIUM", "New": "true", "TotalLaps": laps }]),
        }
    }

    fn state(cars: &[Car]) -> Value {
        let mut lines = serde_json::Map::new();
        let mut apps = serde_json::Map::new();
        let mut list = serde_json::Map::new();
        for c in cars {
            lines.insert(
                c.num.into(),
                json!({ "Position": c.pos.to_string(), "NumberOfLaps": c.laps, "GapToLeader": c.gap, "InPit": c.in_pit }),
            );
            apps.insert(c.num.into(), json!({ "Stints": c.stints }));
            list.insert(
                c.num.into(),
                json!({ "Tla": format!("T{}", c.num), "LastName": format!("Driver{}", c.num), "TeamColour": "FF8000" }),
            );
        }
        json!({
            "SessionInfo": { "Type": "Race", "Name": "Race", "StartDate": "2026-03-08T04:00:00" },
            "DriverList": list,
            "TimingData": { "Lines": lines },
            "TimingAppData": { "Lines": apps },
        })
    }

    /// Runs a few measurements, so that the gap after the finish line is recorded.
    fn tick(log: &mut PitLog, cars: &[Car], now: &mut i64) -> PitBoard {
        let mut board = PitBoard::default();
        for _ in 0..=SAMPLE_DELAY {
            *now += 250;
            board = log.update(&state(cars), Some(*now), false);
        }
        board
    }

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
    fn the_window_uses_the_same_undercut_gap() {
        let page = include_str!("../../src/lib/pits.ts");
        assert!(page.contains(&format!("export const DUEL_MAX_GAP = {DUEL_MAX_GAP:.1};")));
    }

    #[test]
    fn gaps_to_the_leader_are_read() {
        assert_eq!(leader_gap("+12.345", 3), Some(12.345));
        assert_eq!(leader_gap("LAP 57", 1), Some(0.0));
        assert_eq!(leader_gap("", 1), Some(0.0));
        assert_eq!(leader_gap("1L", 12), None);
        assert_eq!(leader_gap("", 12), None);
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

    #[test]
    fn the_pit_loss_is_the_median_of_clean_stops() {
        let mut log = PitLog { stops: Vec::new(), ..PitLog::default() };
        log.stops = [20.0, 22.0, 30.0]
            .iter()
            .map(|l| PitStop {
                id: String::new(),
                number: String::new(),
                tla: String::new(),
                name: String::new(),
                colour: String::new(),
                lap: 1,
                at: None,
                pit_lane: None,
                official: false,
                stationary: None,
                compound_before: String::new(),
                age_before: None,
                compound_after: String::new(),
                new_after: None,
                position_before: None,
                position_after: None,
                gap_before: None,
                neutralised: false,
                stage: Stage::Done,
                loss: Some(*l),
                pit_lane_start: false,
            })
            .collect();
        assert_eq!(log.loss(), PitLoss { seconds: Some(22.0), stops: 3 });
        log.stops.truncate(1);
        assert_eq!(log.loss(), PitLoss { seconds: None, stops: 1 });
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
