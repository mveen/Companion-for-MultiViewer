//! Het kwalificatie-afvalbord: wie zit in dit deel (Q1, Q2, Q3), hun beste tijd,
//! en per auto wat hij nu doet (pits, opwarmronde, ronde onderweg) met de
//! sectortijden van de lopende ronde. De regels (afvalstreep, marges, schatting)
//! staan in `src/lib/quali.ts`; hier alleen de gegevens.
//! Ook in de vrije training, voor het venster Potential (ideale ronde): daar
//! zonder deel en zonder afvalstreep (`practice`).
//! Zonder Tauri en netwerk, dus met `cargo test` te controleren.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Wat een auto nu doet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// In de pitstraat of de garage.
    Pit,
    /// Net de pits uit, op weg naar de start van een ronde.
    OutLap,
    /// Een ronde die we vanaf de finishlijn hebben zien beginnen.
    Lap,
    /// Stilgevallen of uitgevallen.
    Stopped,
    /// Nog niet te zeggen (net verbonden of gespoeld): wordt duidelijk bij de finishlijn.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualiCar {
    pub number: String,
    pub tla: String,
    /// Achternaam in hoofdletters, of de afkorting.
    pub name: String,
    pub colour: String,
    pub position: u32,
    /// Beste rondetijd in dit deel, in seconden.
    pub best: Option<f64>,
    /// Beste rondetijd in de hele sessie (alle delen), in seconden.
    pub session_best: Option<f64>,
    pub knocked_out: bool,
    pub phase: Phase,
    /// Deze ronde volgt direct op een opwarmronde.
    pub after_out_lap: bool,
    /// Sector 1 en 2 van de lopende ronde, zodra die klaar zijn.
    pub sectors: [Option<f64>; 2],
    /// Beste tijd per sector in deze sessie.
    pub best_sectors: [Option<f64>; 3],
    /// Zoveel milliseconden loopt de lopende ronde al, gerekend vanaf het moment
    /// dat we de auto over de finish zagen komen (een benadering).
    pub lap_ms: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quali {
    /// 1, 2 of 3.
    pub part: Option<u32>,
    /// Zoveel auto's gaan door naar het volgende deel; `None` in Q3.
    pub through: Option<u32>,
    /// Op positie gesorteerd, zonder de auto's die eerder al afvielen.
    pub cars: Vec<QualiCar>,
    /// De auto's die in een eerder deel afvielen, op positie (Potential toont ze gedimd).
    pub out: Vec<QualiCar>,
    /// De speler staat stil: de rondetijden lopen dan niet door.
    pub paused: bool,
    /// Vrije training: geen delen en geen afvalbord, alleen voor Potential.
    pub practice: bool,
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

fn flag(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    }
}

/// Element `i` van een lijst, of van een object met cijfers als sleutels
/// (zo komen deelupdates van de F1-feed soms door).
fn item(value: Option<&Value>, i: usize) -> Option<&Value> {
    match value? {
        Value::Array(items) => items.get(i),
        Value::Object(map) => map.get(&i.to_string()),
        _ => None,
    }
}

/// "1:27.702" of "27.702" → seconden. Leeg of onzin → `None`.
pub fn lap_seconds(raw: &str) -> Option<f64> {
    let raw = raw.trim();
    let (minutes, seconds) = match raw.split_once(':') {
        Some((m, s)) => (m.parse::<u32>().ok()?, s),
        None => (0, raw),
    };
    let seconds: f64 = seconds.parse().ok()?;
    let total = f64::from(minutes) * 60.0 + seconds;
    (seconds.is_finite() && (0.0..60.0).contains(&seconds) && total > 0.0 && total < 600.0).then_some(total)
}

/// Kwalificatie of sprintkwalificatie (ook de oude naam "Sprint Shootout").
pub fn is_qualifying(state: &Value) -> bool {
    let info = state.get("SessionInfo");
    let kind = text(info.and_then(|i| i.get("Type"))).to_lowercase();
    let name = text(info.and_then(|i| i.get("Name"))).to_lowercase();
    kind.contains("qualifying") || name.contains("qualifying") || name.contains("shootout")
}

/// Een vrije training ("Practice 1" enz.).
pub fn is_practice(state: &Value) -> bool {
    let info = state.get("SessionInfo");
    let kind = text(info.and_then(|i| i.get("Type"))).to_lowercase();
    let name = text(info.and_then(|i| i.get("Name"))).to_lowercase();
    kind.contains("practice") || name.contains("practice")
}

/// Zoveel auto's gaan door na dit deel. Uit `NoEntries` (bv. [22, 16, 10]);
/// ontbreekt dat, dan volgens het huidige reglement.
fn through(timing: Option<&Value>, part: u32, cars: usize) -> Option<u32> {
    if part >= 3 {
        return None;
    }
    if let Some(n) = number(item(timing.and_then(|t| t.get("NoEntries")), part as usize)) {
        return (n > 0).then_some(n);
    }
    let cars = cars as u32;
    match part {
        1 if cars > 16 => Some(if cars >= 22 { 16 } else { 15 }),
        2 if cars > 10 => Some(10),
        _ => None,
    }
}

#[derive(Default)]
struct Progress {
    laps: u32,
    raw: [String; 3],
    /// De lopende ronde is vanaf de finishlijn gezien.
    seen_start: bool,
    out_lap: bool,
    after_out_lap: bool,
    sectors: [Option<f64>; 2],
    best: [Option<f64>; 3],
    /// Baantijd (ms sinds 1970) waarop de lopende ronde begon.
    lap_start: Option<i64>,
    /// Laatst geziene `LastLapTime`, om een nieuwe officiële rondetijd te herkennen.
    last_lap_raw: String,
    /// Net afgeronde ronde (nummer, lopende klok in ms, baantijd) die wacht op de officiële tijd.
    lap_timer: Option<(u32, i64, i64)>,
}

fn min(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Volgt per auto de lopende ronde. Bij terugspoelen of een andere sessie begint
/// een auto opnieuw als "nog niet te zeggen".
#[derive(Default)]
pub struct QualiTracker {
    session: String,
    cars: BTreeMap<String, Progress>,
    /// Meetregels voor `laptimer.log`: lopende klok tegenover de officiële tijd.
    log: Vec<String>,
}

/// Eén meetregel: wat de lopende klok aangaf toen de officiële tijd binnenkwam.
/// `who`: deel, nummer en afkorting, zoals "Q2 #23 ALB".
fn measurement(who: &str, lap: u32, what: &str, official: f64, timer_ms: i64, track: i64) -> String {
    let official_ms = (official * 1000.0).round() as i64;
    format!(
        "{} {who} lap {lap} {what}: official {:.3} timer {:.3} diff {:+.3}",
        crate::sync::utc_clock(track),
        official,
        timer_ms as f64 / 1000.0,
        (timer_ms - official_ms) as f64 / 1000.0
    )
}

impl QualiTracker {
    #[cfg(test)]
    fn update_at(&mut self, track: Option<i64>, state: &Value) -> Option<Quali> {
        self.update(state, track)
    }

    pub fn reset(&mut self) {
        self.cars.clear();
        self.session.clear();
    }

    /// De meetregels sinds de vorige keer.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// `None` buiten de kwalificatie en de vrije training. `track`: de baantijd nu (ms sinds 1970), als bekend.
    pub fn update(&mut self, state: &Value, track: Option<i64>) -> Option<Quali> {
        let practice = !is_qualifying(state) && is_practice(state);
        if !practice && !is_qualifying(state) {
            self.reset();
            return None;
        }
        let info = state.get("SessionInfo");
        let session = format!("{}|{}", text(info.and_then(|i| i.get("StartDate"))), text(info.and_then(|i| i.get("Name"))));
        if session != self.session {
            self.log.push(format!("--- {} {}", crate::sync::chrono_like_now(), text(info.and_then(|i| i.get("Name")))));
            self.cars.clear();
            self.session = session;
        }
        let timing = state.get("TimingData");
        let lines = timing.and_then(|t| t.get("Lines")).and_then(Value::as_object);
        let drivers = state.get("DriverList");
        let stats = state.pointer("/TimingStats/Lines");
        let part = number(timing.and_then(|t| t.get("SessionPart"))).filter(|p| !practice && (1..=3).contains(p));
        let mut cars = Vec::new();
        for (num, line) in lines.into_iter().flatten() {
            let Some(position) = number(line.get("Position")) else { continue };
            let d = drivers.and_then(|l| l.get(num));
            let get = |key: &str| text(d.and_then(|d| d.get(key))).trim().to_string();
            let tla = get("Tla");
            let last = get("LastName").to_uppercase();
            let colour = get("TeamColour");
            let laps = number(line.get("NumberOfLaps")).unwrap_or(0);
            let in_pit = flag(line.get("InPit"));
            let pit_out = flag(line.get("PitOut"));
            let stopped = flag(line.get("Retired")) || flag(line.get("Stopped"));
            let raw: [String; 3] =
                std::array::from_fn(|i| text(item(line.get("Sectors"), i).and_then(|s| s.get("Value"))).trim().to_string());
            let last_lap_raw = text(line.pointer("/LastLapTime/Value")).trim().to_string();
            let tla_now = text(d.and_then(|d| d.get("Tla"))).trim().to_string();
            let log = &mut self.log;
            let who = || format!("{} #{num} {tla_now}", part.map_or(String::from("Q?"), |p| format!("Q{p}")));

            let first = !self.cars.contains_key(num);
            let p = self.cars.entry(num.clone()).or_default();
            if first || laps < p.laps {
                // Net verbonden of teruggespoeld: wat er nu staat, hoort mogelijk bij een oude ronde.
                let best = if first { [None; 3] } else { p.best };
                *p = Progress { laps, raw: raw.clone(), best, last_lap_raw: last_lap_raw.clone(), ..Progress::default() };
            }
            if laps > p.laps {
                let jumped = laps > p.laps + 1;
                // Meting: de lopende klok op het moment dat de ronde erop zat.
                p.lap_timer = match (jumped, p.seen_start, p.lap_start, track) {
                    (false, true, Some(start), Some(now)) => Some((p.laps + 1, now - start, now)),
                    _ => None,
                };

                p.after_out_lap = p.out_lap && !jumped;
                p.seen_start = !jumped;
                p.out_lap = false;
                p.sectors = [None; 2];
                p.laps = laps;
                p.lap_start = if jumped { None } else { track };
            }
            if in_pit || pit_out {
                p.out_lap = true;
                p.seen_start = false;
                p.after_out_lap = false;
                p.sectors = [None; 2];
                p.lap_start = None;
                p.lap_timer = None;
            }
            if last_lap_raw != p.last_lap_raw {
                // In de F1-feed komen rondenummer en rondetijd samen; een rondetijd zonder net
                // afgeronde snelle ronde (outlap, terugspoelen) telt niet mee.
                if let (Some(official), Some((lap, timer, at))) = (lap_seconds(&last_lap_raw), p.lap_timer.take()) {
                    log.push(measurement(&who(), lap, "lap", official, timer, at));
                }
                p.last_lap_raw = last_lap_raw;
            }
            for (i, value) in raw.iter().enumerate() {
                if *value == p.raw[i] {
                    continue;
                }
                if let Some(t) = lap_seconds(value) {
                    p.best[i] = min(p.best[i], Some(t));
                    // Sector 3 hoort bij de ronde die net af is, niet bij de lopende.
                    if i < 2 && p.seen_start {
                        p.sectors[i] = Some(t);
                        // Meting: de lopende klok op het moment dat de sectortijd binnenkwam.
                        let official = if i == 0 { Some(t) } else { p.sectors[0].map(|s1| s1 + t) };
                        if let (Some(official), Some(start), Some(now)) = (official, p.lap_start, track) {
                            let what = if i == 0 { "S1" } else { "S1+S2" };
                            log.push(measurement(&who(), p.laps + 1, what, official, now - start, now));
                        }
                    }
                }
            }
            p.raw = raw;

            let phase = if stopped {
                Phase::Stopped
            } else if in_pit {
                Phase::Pit
            } else if p.out_lap {
                Phase::OutLap
            } else if p.seen_start {
                Phase::Lap
            } else {
                Phase::Unknown
            };
            let stat = stats.and_then(|s| s.get(num)).and_then(|s| s.get("BestSectors"));
            let best_sectors: [Option<f64>; 3] = std::array::from_fn(|i| {
                min(p.best[i], item(stat, i).and_then(|s| lap_seconds(text(s.get("Value")))))
            });
            let best = match part {
                Some(part) => item(line.get("BestLapTimes"), part as usize - 1)
                    .and_then(|b| lap_seconds(text(b.get("Value"))))
                    .or_else(|| {
                        // Oudere opnames zonder tijden per deel: alleen in Q1 is de beste tijd die van dit deel.
                        (part == 1 && line.get("BestLapTimes").is_none())
                            .then(|| lap_seconds(text(line.pointer("/BestLapTime/Value"))))
                            .flatten()
                    }),
                None => lap_seconds(text(line.pointer("/BestLapTime/Value"))),
            };
            // Over alle delen: de algemene beste tijd en die per deel.
            let session_best = (0..3)
                .filter_map(|i| item(line.get("BestLapTimes"), i).and_then(|b| lap_seconds(text(b.get("Value")))))
                .fold(lap_seconds(text(line.pointer("/BestLapTime/Value"))), |a, b| min(a, Some(b)));
            cars.push(QualiCar {
                number: num.clone(),
                name: if last.is_empty() { tla.clone() } else { last },
                tla,
                colour: if colour.len() == 6 && colour.chars().all(|c| c.is_ascii_hexdigit()) {
                    format!("#{colour}")
                } else {
                    String::new()
                },
                position,
                best,
                session_best,
                knocked_out: flag(line.get("KnockedOut")),
                phase,
                after_out_lap: p.after_out_lap && phase == Phase::Lap,
                sectors: if phase == Phase::Lap { p.sectors } else { [None; 2] },
                best_sectors,
                lap_ms: match (phase, p.lap_start, track) {
                    (Phase::Lap, Some(start), Some(now)) => u32::try_from(now - start).ok().filter(|ms| *ms < 600_000),
                    _ => None,
                },
            });
        }
        let all = cars.len();
        cars.sort_by(|a, b| a.position.cmp(&b.position).then_with(|| a.number.cmp(&b.number)));
        let (out, cars): (Vec<_>, Vec<_>) = cars.into_iter().partition(|c| c.knocked_out);
        let paused = state.pointer("/liveTimingClock/paused").and_then(Value::as_bool).unwrap_or(false);
        if practice {
            // Het rondetijdenlogboek is voor het afvalbord.
            self.log.clear();
        }
        Some(Quali { part, through: part.and_then(|p| through(timing, p, all)), cars, out, paused, practice })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lap_times_are_read() {
        assert_eq!(lap_seconds("1:27.702"), Some(87.702));
        assert_eq!(lap_seconds("27.5"), Some(27.5));
        for raw in ["", " ", "abc", "1:75.0", "-3", "0", "12:00.000"] {
            assert_eq!(lap_seconds(raw), None, "{raw}");
        }
    }

    fn line(position: u32, laps: u32, best: [&str; 3], sectors: [&str; 3]) -> Value {
        json!({
            "Position": position.to_string(),
            "NumberOfLaps": laps,
            "BestLapTimes": best.iter().map(|v| json!({ "Value": v })).collect::<Vec<_>>(),
            "Sectors": sectors.iter().map(|v| json!({ "Value": v })).collect::<Vec<_>>(),
        })
    }

    fn state(part: u32, lines: Value) -> Value {
        json!({
            "SessionInfo": { "Type": "Qualifying", "Name": "Qualifying", "StartDate": "2026-03-07T05:00:00" },
            "DriverList": {
                "44": { "Tla": "HAM", "LastName": "Hamilton", "TeamColour": "E8002D" },
                "23": { "Tla": "ALB", "LastName": "Albon", "TeamColour": "1868DB" },
                "10": { "Tla": "GAS" }
            },
            "TimingData": { "SessionPart": part, "NoEntries": [22, 16, 10], "Lines": lines },
            "TimingStats": { "Lines": { "23": { "BestSectors": [ { "Value": "28.100" }, { "Value": "30.000" }, { "Value": "29.500" } ] } } }
        })
    }

    #[test]
    fn outside_qualifying_there_is_nothing() {
        let mut t = QualiTracker::default();
        let mut s = state(1, json!({}));
        s["SessionInfo"]["Type"] = json!("Race");
        s["SessionInfo"]["Name"] = json!("Race");
        assert_eq!(t.update_at(None, &s), None);
        s["SessionInfo"]["Type"] = json!("Qualifying");
        s["SessionInfo"]["Name"] = json!("Sprint Qualifying");
        assert!(t.update_at(None, &s).is_some());
    }

    #[test]
    fn practice_gives_cars_without_a_part_and_without_a_laptimer_log() {
        let mut t = QualiTracker::default();
        let mut l = line(1, 6, ["", "", ""], ["", "", ""]);
        l["BestLapTime"] = json!({ "Value": "1:29.100" });
        let mut s = state(2, json!({ "23": l }));
        s["SessionInfo"] = json!({ "Type": "Practice", "Name": "Practice 2", "StartDate": "2026-03-06T04:00:00" });
        let q = t.update_at(None, &s).unwrap();
        assert!(q.practice);
        assert_eq!((q.part, q.through), (None, None));
        assert_eq!(q.cars[0].best, Some(89.1));
        assert_eq!(q.cars[0].session_best, Some(89.1));
        assert!(t.take_log().is_empty());
        let mut s = state(1, json!({}));
        assert!(!t.update_at(None, &s).unwrap().practice);
        s["SessionInfo"]["Type"] = json!("Race");
        s["SessionInfo"]["Name"] = json!("Sprint");
        assert_eq!(t.update_at(None, &s), None);
    }

    #[test]
    fn the_session_best_counts_every_part() {
        let mut t = QualiTracker::default();
        let mut l = line(1, 8, ["1:28.500", "1:27.702", ""], ["", "", ""]);
        l["BestLapTime"] = json!({ "Value": "1:28.500" });
        let q = t.update_at(None, &state(2, json!({ "44": l }))).unwrap();
        assert_eq!(q.cars[0].best, Some(87.702));
        assert_eq!(q.cars[0].session_best, Some(87.702));
        let q = t.update_at(None, &state(2, json!({ "44": line(1, 8, ["", "", ""], ["", "", ""]) }))).unwrap();
        assert_eq!(q.cars[0].session_best, None);
    }

    #[test]
    fn the_part_decides_best_time_cut_and_who_is_still_in() {
        let mut t = QualiTracker::default();
        let mut out = line(17, 9, ["1:29.000", "", ""], ["", "", ""]);
        out["KnockedOut"] = json!(true);
        let q = t
            .update_at(None, &state(2, json!({
                "44": line(2, 8, ["1:28.500", "1:27.702", ""], ["", "", ""]),
                "23": line(1, 8, ["1:28.400", "", ""], ["", "", ""]),
                "10": out,
            })))
            .unwrap();
        assert_eq!((q.part, q.through), (Some(2), Some(10)));
        assert_eq!(q.cars.iter().map(|c| c.number.as_str()).collect::<Vec<_>>(), ["23", "44"]);
        assert_eq!(q.out.iter().map(|c| c.number.as_str()).collect::<Vec<_>>(), ["10"]);
        assert_eq!(q.cars[0].best, None, "Q1-tijd telt niet in Q2");
        assert_eq!(q.cars[1].best, Some(87.702));
        assert_eq!(q.cars[1].name, "HAMILTON");
        assert_eq!(q.cars[1].colour, "#E8002D");
        assert_eq!(q.cars[0].best_sectors, [Some(28.1), Some(30.0), Some(29.5)]);
        let q3 = t.update_at(None, &state(3, json!({ "44": line(1, 8, ["", "", "1:26.9"], ["", "", ""]) }))).unwrap();
        assert_eq!(q3.through, None);
        assert_eq!(q3.cars[0].best, Some(86.9));
    }

    #[test]
    fn without_no_entries_the_regulations_decide() {
        let mut s = state(1, json!({ "44": line(1, 3, ["", "", ""], ["", "", ""]) }));
        s["TimingData"].as_object_mut().unwrap().remove("NoEntries");
        let lines: serde_json::Map<String, Value> =
            (1..=22).map(|i| (i.to_string(), line(i, 2, ["", "", ""], ["", "", ""]))).collect();
        s["TimingData"]["Lines"] = Value::Object(lines);
        assert_eq!(QualiTracker::default().update_at(None, &s).unwrap().through, Some(16));
    }

    fn step(t: &mut QualiTracker, laps: u32, sectors: [&str; 3], pit: (bool, bool)) -> QualiCar {
        let mut l = line(1, laps, ["", "", ""], sectors);
        l["InPit"] = json!(pit.0);
        l["PitOut"] = json!(pit.1);
        t.update_at(None, &state(1, json!({ "23": l }))).unwrap().cars.remove(0)
    }

    #[test]
    fn a_run_goes_from_pit_to_out_lap_to_a_timed_lap() {
        let mut t = QualiTracker::default();
        // Bij het verbinden staan er nog oude sectortijden: die tellen niet.
        let c = step(&mut t, 4, ["28.9", "30.5", "29.9"], (true, false));
        assert_eq!(c.phase, Phase::Pit);
        assert_eq!(c.phase, step(&mut t, 4, ["28.9", "30.5", "29.9"], (true, false)).phase);
        assert_eq!(step(&mut t, 4, ["28.9", "30.5", "29.9"], (false, true)).phase, Phase::OutLap);
        assert_eq!(step(&mut t, 4, ["35.0", "30.5", "29.9"], (false, false)).phase, Phase::OutLap);
        // Over de finishlijn: de snelle ronde begint.
        let c = step(&mut t, 5, ["", "", "40.1"], (false, false));
        assert_eq!(c.phase, Phase::Lap);
        assert!(c.after_out_lap);
        assert_eq!(c.sectors, [None, None]);
        let c = step(&mut t, 5, ["28.05", "", "40.1"], (false, false));
        assert_eq!(c.sectors, [Some(28.05), None]);
        // Beste sector: wat we zagen, en de statistiek van F1.
        assert_eq!(c.best_sectors[0], Some(28.05));
        let c = step(&mut t, 5, ["28.05", "29.9", "40.1"], (false, false));
        assert_eq!(c.sectors, [Some(28.05), Some(29.9)]);
        assert_eq!(c.best_sectors[1], Some(29.9));
        // Volgende ronde: geen opwarmronde meer ervoor, sectoren leeg.
        let c = step(&mut t, 6, ["28.05", "29.9", "29.4"], (false, false));
        assert!(!c.after_out_lap);
        assert_eq!(c.sectors, [None, None]);
        assert_eq!(c.best_sectors[2], Some(29.4));
    }

    #[test]
    fn joining_mid_lap_or_rewinding_waits_for_the_finish_line() {
        let mut t = QualiTracker::default();
        let c = step(&mut t, 5, ["28.0", "", ""], (false, false));
        assert_eq!(c.phase, Phase::Unknown);
        let c = step(&mut t, 5, ["28.0", "30.0", ""], (false, false));
        assert_eq!((c.phase, c.sectors), (Phase::Unknown, [None, None]));
        assert_eq!(step(&mut t, 6, ["28.0", "30.0", "29.0"], (false, false)).phase, Phase::Lap);
        assert_eq!(step(&mut t, 3, ["", "", ""], (false, false)).phase, Phase::Unknown);
        // Meerdere ronden vooruit gespoeld: ook niet te zeggen.
        assert_eq!(step(&mut t, 9, ["", "", ""], (false, false)).phase, Phase::Unknown);
    }

    #[test]
    fn a_stopped_car_says_so() {
        let mut t = QualiTracker::default();
        let mut l = line(1, 3, ["", "", ""], ["", "", ""]);
        l["Stopped"] = json!(true);
        assert_eq!(t.update_at(None, &state(1, json!({ "23": l }))).unwrap().cars[0].phase, Phase::Stopped);
    }

    #[test]
    fn partial_updates_as_numbered_objects_are_read() {
        let mut t = QualiTracker::default();
        let mut l = line(1, 3, ["", "", ""], ["", "", ""]);
        l["BestLapTimes"] = json!({ "0": { "Value": "1:30.000" } });
        assert_eq!(t.update_at(None, &state(1, json!({ "23": l }))).unwrap().cars[0].best, Some(90.0));
    }

    #[test]
    fn serializes_for_the_frontend() {
        let mut t = QualiTracker::default();
        let q = t.update_at(None, &state(1, json!({ "23": line(1, 3, ["1:30.000", "", ""], ["", "", ""]) }))).unwrap();
        let v = serde_json::to_value(&q).unwrap();
        assert_eq!(v["through"], json!(16));
        assert_eq!(v["cars"][0]["phase"], json!("unknown"));
        assert_eq!(v["cars"][0]["afterOutLap"], json!(false));
        assert_eq!(v["cars"][0]["bestSectors"][0], json!(28.1));
    }
}

#[cfg(test)]
mod lap_time_tests {
    use super::*;
    use serde_json::json;

    fn state(laps: u32, pit: bool) -> Value {
        json!({
            "SessionInfo": { "Type": "Qualifying", "Name": "Qualifying" },
            "TimingData": { "SessionPart": 1, "Lines": {
                "23": { "Position": "1", "NumberOfLaps": laps, "InPit": pit }
            } },
            "liveTimingClock": { "paused": true }
        })
    }

    #[test]
    fn the_lap_time_runs_from_the_finish_line() {
        let mut t = QualiTracker::default();
        let lap = |t: &mut QualiTracker, track, laps, pit| t.update(&state(laps, pit), track).unwrap();
        assert_eq!(lap(&mut t, Some(1_000), 3, true).cars[0].lap_ms, None);
        assert_eq!(lap(&mut t, Some(5_000), 3, false).cars[0].lap_ms, None, "opwarmronde");
        let q = lap(&mut t, Some(90_000), 4, false);
        assert!(q.paused);
        assert_eq!(q.cars[0].lap_ms, Some(0));
        assert_eq!(lap(&mut t, Some(139_200), 4, false).cars[0].lap_ms, Some(49_200));
        // Zonder baantijd geen rondetijd; vooruit gespoeld ook niet.
        assert_eq!(lap(&mut t, None, 4, false).cars[0].lap_ms, None);
        assert_eq!(lap(&mut t, Some(400_000), 7, false).cars[0].lap_ms, None);
    }

    fn timed(laps: u32, s1: &str, s2: &str, last: &str) -> Value {
        json!({
            "SessionInfo": { "Type": "Qualifying", "Name": "Qualifying" },
            "DriverList": { "23": { "Tla": "ALB" } },
            "TimingData": { "SessionPart": 2, "Lines": {
                "23": { "Position": "1", "NumberOfLaps": laps, "LastLapTime": { "Value": last },
                        "Sectors": [{ "Value": s1 }, { "Value": s2 }, { "Value": "" }] }
            } }
        })
    }

    #[test]
    fn the_timer_is_measured_against_official_times() {
        let mut t = QualiTracker::default();
        t.update(&timed(3, "", "", "1:40.000"), Some(0));
        t.take_log();
        t.update(&timed(4, "", "", "1:40.000"), Some(10_000));
        assert!(t.take_log().is_empty(), "the finish line of an unseen lap says nothing");
        t.update(&timed(4, "28.500", "", "1:40.000"), Some(38_800));
        t.update(&timed(4, "28.500", "30.000", "1:40.000"), Some(68_300));
        t.update(&timed(5, "28.500", "30.000", "1:28.000"), Some(98_100));
        let log = t.take_log();
        assert_eq!(log.len(), 3, "{log:?}");
        assert!(log[0].ends_with("Q2 #23 ALB lap 5 S1: official 28.500 timer 28.800 diff +0.300"), "{}", log[0]);
        assert!(log[1].ends_with("lap 5 S1+S2: official 58.500 timer 58.300 diff -0.200"), "{}", log[1]);
        assert!(log[2].ends_with("lap 5 lap: official 88.000 timer 88.100 diff +0.100"), "{}", log[2]);
        assert!(log[2].starts_with("00:01:38 UTC"), "{}", log[2]);
    }
}
