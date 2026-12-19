//! Rondegeheugen: per coureur elke ronde van deze sessie, met rondetijd, sectoren,
//! band, positie en wat er tijdens de ronde gebeurde (pits, Safety Car, geel).
//! Gedeeld door het bandenslijtagevenster en het weekendgeheugen. Zonder Tauri en
//! netwerk, dus met `cargo test` te controleren.
//!
//! MultiViewer geeft alleen de stand van nu (de laatste rondetijd), dus het geheugen
//! bouwt zich op terwijl je kijkt. Gemeten op de Mac (18 dec 2026): na elke sprong in
//! de tijd geeft MultiViewer precies de stand van dat moment, en terug naar hetzelfde
//! punt geeft dezelfde stand. Daarom gooien we bij terugspoelen niets weg: `laps`
//! geeft alleen de ronden die op het getoonde moment al gereden waren, en "terug naar
//! waar je was" heeft meteen alles weer. Na een sprong vooruit ontbreken de ronden
//! ertussen; die kunnen uit het archief komen (`merge_archive`, OpenF1).

use crate::model::TrackState;
use crate::quali::lap_seconds;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Zoveel metingen na de finishlijn nemen we rondetijd en sectoren nog over (ongeveer
/// 2 s): ze kunnen een meting later binnenkomen dan het rondenaantal.
const REFRESH: u8 = 8;

/// Waar een ronde vandaan komt. Hoe hoger, hoe betrouwbaarder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Alleen het einde gezien (begin van het kijken of na een sprong): we weten niet
    /// wat er tijdens de ronde gebeurde.
    Partial,
    /// Uit het archief (OpenF1): tijd, pits en Safety Car bekend, positie en gat niet.
    Archive,
    /// De hele ronde gezien.
    Seen,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LapRecord {
    pub lap: u32,
    /// Rondetijd in seconden.
    pub time: Option<f64>,
    pub sectors: [Option<f64>; 3],
    /// SOFT, MEDIUM, HARD, INTERMEDIATE, WET (zoals F1 het schrijft).
    pub compound: String,
    /// Nieuwe set aan het begin van de stint.
    pub new: Option<bool>,
    /// Plek van de stint in `TimingAppData.Stints` (0 = startbanden).
    pub stint: Option<usize>,
    /// Leeftijd van de banden aan het eind van de ronde, ook ronden uit eerdere sessies.
    pub tyre_age: Option<u32>,
    pub position: Option<u32>,
    /// Seconden tot de auto ervoor aan het eind van de ronde.
    pub interval: Option<f64>,
    /// De ronde eindigde in de pitstraat.
    pub pit_in: bool,
    /// De ronde begon in de pitstraat.
    pub pit_out: bool,
    /// Safety Car, VSC of rode vlag tijdens de ronde.
    pub neutralised: bool,
    /// Gele vlag ergens op de baan tijdens de ronde.
    pub yellow: bool,
    pub source: Source,
}

impl LapRecord {
    /// Bruikbaar om tempo te vergelijken: tijd bekend, geen pits, geen Safety Car,
    /// niet de eerste ronde en de hele ronde gezien (of uit het archief).
    pub fn clean(&self) -> bool {
        self.time.is_some()
            && self.lap > 1
            && !self.pit_in
            && !self.pit_out
            && !self.neutralised
            && self.source != Source::Partial
    }
}

#[derive(Default, Clone, Copy)]
struct Flags {
    pit_in: bool,
    pit_out: bool,
    neutralised: bool,
    yellow: bool,
}

#[derive(Default)]
struct CarMemory {
    laps: BTreeMap<u32, LapRecord>,
    /// Rondenaantal bij de vorige meting.
    last: Option<u32>,
    /// De lopende ronde is vanaf de finishlijn gevolgd.
    watched: bool,
    flags: Flags,
    /// Metingen waarin de laatste ronde nog wordt bijgewerkt.
    refresh: u8,
}

/// Een stint zoals in `TimingAppData`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stint {
    pub compound: String,
    pub new: Option<bool>,
    /// Leeftijd bij het begin van de stint.
    pub start_laps: Option<u32>,
    /// Leeftijd nu.
    pub total_laps: Option<u32>,
}

/// Alle stints van een coureur, op volgorde. Lijst of object met cijfers als sleutel.
pub fn stints(state: &Value, car: &str) -> Vec<Stint> {
    let raw = state.pointer(&format!("/TimingAppData/Lines/{car}/Stints"));
    let items: Vec<&Value> = match raw {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(map)) => {
            let mut v: Vec<(u32, &Value)> =
                map.iter().filter_map(|(k, v)| k.parse::<u32>().ok().map(|i| (i, v))).collect();
            v.sort_by_key(|(i, _)| *i);
            v.into_iter().map(|(_, v)| v).collect()
        }
        _ => Vec::new(),
    };
    items
        .into_iter()
        .map(|s| Stint {
            compound: text(s.get("Compound")).trim().to_uppercase(),
            new: match s.get("New") {
                Some(Value::Bool(b)) => Some(*b),
                Some(Value::String(t)) if t == "true" => Some(true),
                Some(Value::String(t)) if t == "false" => Some(false),
                _ => None,
            },
            start_laps: number(s.get("StartLaps")),
            total_laps: number(s.get("TotalLaps")),
        })
        .collect()
}

/// Het rondegeheugen van één sessie.
#[derive(Default)]
pub struct LapMemory {
    session: Option<String>,
    cars: BTreeMap<String, CarMemory>,
}

impl LapMemory {
    /// De sessie waar het geheugen bij hoort (`SessionInfo.Path`, anders de sleutel).
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// Verwerkt één meting. `track`: de baanstatus van nu.
    pub fn update(&mut self, state: &Value, track: TrackState) {
        let Some(session) = session_id(state) else { return };
        if self.session.as_deref() != Some(session.as_str()) {
            self.cars.clear();
            self.session = Some(session);
        }
        let Some(lines) = state.pointer("/TimingData/Lines").and_then(Value::as_object) else { return };
        let neutral = matches!(
            track,
            TrackState::SafetyCar | TrackState::Red | TrackState::VirtualSafetyCar | TrackState::VirtualSafetyCarEnding
        );
        let yellow = track == TrackState::Yellow;
        for (num, line) in lines {
            let laps = number(line.get("NumberOfLaps")).unwrap_or(0);
            let in_pit = flag(line.get("InPit"));
            let pit_out = flag(line.get("PitOut"));
            let now = Flags { pit_in: in_pit, pit_out, neutralised: neutral, yellow };
            let car = self.cars.entry(num.clone()).or_default();
            match car.last {
                None => {
                    car.watched = false;
                    car.flags = now;
                }
                Some(prev) if laps == prev => {
                    // Nog in de pits van de stop bij het begin van de ronde: dat hoort bij
                    // de uitronde. Pas later de pits in: dit is een inronde (of doorrijstraf).
                    if !car.flags.pit_out {
                        car.flags.pit_in |= in_pit;
                    }
                    car.flags.pit_out |= pit_out;
                    car.flags.neutralised |= neutral;
                    car.flags.yellow |= yellow;
                    if car.refresh > 0 {
                        car.refresh -= 1;
                        refresh(car, laps, line);
                    }
                }
                Some(prev) if laps == prev + 1 => {
                    let mut f = car.flags;
                    f.pit_in |= in_pit;
                    f.neutralised |= neutral;
                    f.yellow |= yellow;
                    let source = if car.watched { Source::Seen } else { Source::Partial };
                    let record = record(state, num, line, laps, f, source);
                    store(car, record);
                    // In de pitstraat over de lijn: de volgende ronde begint in de pits.
                    car.flags = Flags { pit_in: false, pit_out: in_pit || pit_out, neutralised: neutral, yellow };
                    car.watched = true;
                    car.refresh = REFRESH;
                }
                Some(prev) => {
                    // Gesprongen. Vooruit: de laatste ronde staat in de stand, maar wat er
                    // tijdens die ronde gebeurde weten we niet. Terug: niets weggooien.
                    if laps > prev && laps > 0 {
                        let record = record(state, num, line, laps, now, Source::Partial);
                        store(car, record);
                        car.refresh = REFRESH;
                    } else {
                        car.refresh = 0;
                    }
                    car.watched = false;
                    car.flags = now;
                }
            }
            car.last = Some(laps);
        }
    }

    /// De ronden van een coureur die op het getoonde moment al gereden waren.
    pub fn laps(&self, number: &str) -> Vec<&LapRecord> {
        let Some(car) = self.cars.get(number) else { return Vec::new() };
        let upto = car.last.unwrap_or(0);
        car.laps.range(..=upto).map(|(_, r)| r).collect()
    }

    /// Startnummers met ronden.
    pub fn numbers(&self) -> impl Iterator<Item = &String> {
        self.cars.keys()
    }

    /// Ronden uit het archief van dezelfde sessie. Vult alleen aan wat we niet (of
    /// maar half) zelf zagen.
    pub fn merge_archive(&mut self, session: &str, records: Vec<(String, LapRecord)>) {
        if self.session.as_deref() != Some(session) {
            return;
        }
        for (number, mut r) in records {
            r.source = Source::Archive;
            let car = self.cars.entry(number).or_default();
            match car.laps.get_mut(&r.lap) {
                Some(old) if old.source == Source::Seen => {}
                Some(old) => {
                    // Positie en gat kent het archief niet; die van MultiViewer houden.
                    r.position = r.position.or(old.position);
                    r.interval = r.interval.or(old.interval);
                    *old = r;
                }
                None => {
                    car.laps.insert(r.lap, r);
                }
            }
        }
    }

    /// Ronden zonder tijd: hier kan het archief helpen.
    pub fn has_gaps(&self) -> bool {
        self.cars.values().any(|car| {
            let upto = car.last.unwrap_or(0);
            (2..=upto).any(|lap| car.laps.get(&lap).is_none_or(|r| r.time.is_none() || r.source == Source::Partial))
        })
    }
}

fn store(car: &mut CarMemory, record: LapRecord) {
    match car.laps.get(&record.lap) {
        // Al beter bekend (bijvoorbeeld eerder helemaal gezien): houden, alleen de tijd aanvullen.
        Some(old) if old.source > record.source => {
            if old.time.is_none() && record.time.is_some() {
                let mut kept = old.clone();
                kept.time = record.time;
                kept.sectors = record.sectors;
                car.laps.insert(record.lap, kept);
            }
        }
        _ => {
            car.laps.insert(record.lap, record);
        }
    }
}

/// Neemt een rondetijd of sector over die een meting later binnenkwam.
fn refresh(car: &mut CarMemory, lap: u32, line: &Value) {
    let Some(r) = car.laps.get_mut(&lap) else { return };
    if let Some(t) = lap_seconds(text(line.pointer("/LastLapTime/Value"))) {
        r.time = Some(t);
    }
    let sectors = sectors(line);
    // Alleen zolang de nieuwe ronde nog geen eigen sector heeft.
    if sectors.iter().all(Option::is_some) {
        r.sectors = sectors;
    }
}

fn record(state: &Value, num: &str, line: &Value, lap: u32, f: Flags, source: Source) -> LapRecord {
    let all = stints(state, num);
    let last = all.last();
    LapRecord {
        lap,
        time: lap_seconds(text(line.pointer("/LastLapTime/Value"))),
        sectors: sectors(line),
        compound: last.map(|s| s.compound.clone()).unwrap_or_default(),
        new: last.and_then(|s| s.new),
        stint: all.len().checked_sub(1),
        tyre_age: last.and_then(|s| s.total_laps),
        position: number(line.get("Position")),
        interval: interval(line),
        pit_in: f.pit_in,
        pit_out: f.pit_out,
        neutralised: f.neutralised,
        yellow: f.yellow,
        source,
    }
}

fn sectors(line: &Value) -> [Option<f64>; 3] {
    let get = |i: usize| {
        let s = match line.get("Sectors") {
            Some(Value::Array(a)) => a.get(i),
            Some(Value::Object(m)) => m.get(&i.to_string()),
            _ => None,
        };
        text(s.and_then(|s| s.get("Value"))).trim().parse::<f64>().ok().filter(|v| *v > 0.0 && *v < 300.0)
    };
    [get(0), get(1), get(2)]
}

fn interval(line: &Value) -> Option<f64> {
    let raw = text(line.pointer("/IntervalToPositionAhead/Value"));
    let v: f64 = raw.trim().strip_prefix('+')?.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// Kenmerk van de sessie, om ronden van een andere sessie niet te mengen.
pub fn session_id(state: &Value) -> Option<String> {
    let info = state.get("SessionInfo")?;
    let path = text(info.get("Path"));
    if !path.is_empty() {
        return Some(path.to_string());
    }
    match info.get("Key") {
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Eén auto (nummer 16) met `laps` ronden, laatste rondetijd `last`.
    fn state(laps: u32, last: &str, in_pit: bool, stints: Value) -> Value {
        json!({
            "SessionInfo": { "Path": "2026/x/Race/", "Type": "Race" },
            "TimingData": { "Lines": { "16": {
                "Position": "2", "NumberOfLaps": laps, "InPit": in_pit, "PitOut": false,
                "LastLapTime": { "Value": last },
                "IntervalToPositionAhead": { "Value": "+1.234" },
                "Sectors": [ { "Value": "30.1" }, { "Value": "31.2" }, { "Value": "29.9" } ]
            } } },
            "TimingAppData": { "Lines": { "16": { "Stints": stints } } }
        })
    }

    fn medium(total: u32) -> Value {
        json!([{ "Compound": "MEDIUM", "New": "true", "StartLaps": 0, "TotalLaps": total }])
    }

    /// Rijdt ronde `from+1` t/m `to`, elke ronde 4 metingen.
    fn drive(m: &mut LapMemory, from: u32, to: u32) {
        for lap in from..=to {
            for _ in 0..4 {
                m.update(&state(lap, &format!("1:3{}.000", lap % 10), false, medium(lap)), TrackState::AllClear);
            }
        }
    }

    #[test]
    fn whole_laps_are_seen_and_the_first_is_partial() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 9);
        let laps = m.laps("16");
        assert_eq!(laps.iter().map(|r| r.lap).collect::<Vec<_>>(), vec![6, 7, 8, 9]);
        // Ronde 6: alleen het eind gezien (we begonnen tijdens ronde 6).
        assert_eq!(laps[0].source, Source::Partial);
        assert!(!laps[0].clean());
        assert_eq!(laps[1].source, Source::Seen);
        assert!(laps[1].clean());
        assert_eq!(laps[1].time, Some(97.0));
        assert_eq!(laps[1].compound, "MEDIUM");
        assert_eq!(laps[1].stint, Some(0));
        assert_eq!(laps[1].interval, Some(1.234));
        assert_eq!(laps[1].sectors, [Some(30.1), Some(31.2), Some(29.9)]);
    }

    #[test]
    fn rewinding_keeps_the_laps_and_going_back_restores_them() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 20);
        assert_eq!(m.laps("16").len(), 15);
        // Tien ronden terug: alleen wat toen al gereden was.
        drive(&mut m, 10, 10);
        assert_eq!(m.laps("16").last().unwrap().lap, 10);
        // Terug naar waar je was: alles weer, nog steeds helemaal gezien.
        drive(&mut m, 20, 20);
        let laps = m.laps("16");
        assert_eq!(laps.len(), 15);
        assert!(laps.iter().filter(|r| r.lap > 6).all(|r| r.source == Source::Seen));
    }

    #[test]
    fn a_jump_forward_leaves_a_gap_that_the_archive_fills() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 8);
        drive(&mut m, 30, 32);
        let laps: Vec<u32> = m.laps("16").iter().map(|r| r.lap).collect();
        assert_eq!(laps, vec![6, 7, 8, 30, 31, 32]);
        assert_eq!(m.laps("16")[3].source, Source::Partial);
        assert!(m.has_gaps());
        let archive: Vec<(String, LapRecord)> = (2..=40)
            .map(|lap| {
                let mut r = m.laps("16")[1].clone();
                r.lap = lap;
                r.time = Some(90.0);
                r.position = None;
                ("16".to_string(), r)
            })
            .collect();
        m.merge_archive("2026/x/Race/", archive);
        let laps = m.laps("16");
        assert_eq!(laps.len(), 31, "ronde 2 t/m 32");
        // Zelf gezien blijft, de sprong is aangevuld, de toekomst blijft verborgen.
        assert_eq!(laps.iter().find(|r| r.lap == 7).unwrap().source, Source::Seen);
        let thirty = laps.iter().find(|r| r.lap == 30).unwrap();
        assert_eq!(thirty.source, Source::Archive);
        assert_eq!(thirty.position, Some(2), "positie van MultiViewer blijft");
        let mut other = (*thirty).clone();
        other.time = Some(1.0);
        assert!(!m.has_gaps());
        // Een ander archief (andere sessie) wordt genegeerd.
        m.merge_archive("2025/y/Race/", vec![("16".into(), other)]);
        assert_eq!(m.laps("16").iter().find(|r| r.lap == 30).unwrap().time, Some(90.0));
    }

    #[test]
    fn pit_laps_and_safety_car_are_marked() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 7);
        // Ronde 8 eindigt in de pitstraat.
        m.update(&state(7, "1:37.000", true, medium(7)), TrackState::AllClear);
        m.update(&state(8, "1:58.000", true, medium(8)), TrackState::AllClear);
        let two = json!([{ "Compound": "MEDIUM", "New": "true", "StartLaps": 0, "TotalLaps": 8 },
                         { "Compound": "HARD", "New": "true", "StartLaps": 0, "TotalLaps": 0 }]);
        m.update(&state(8, "1:58.000", true, two.clone()), TrackState::AllClear);
        m.update(&state(8, "1:58.000", false, two.clone()), TrackState::AllClear);
        m.update(&state(9, "1:59.000", false, two.clone()), TrackState::SafetyCar);
        m.update(&state(10, "1:50.000", false, two.clone()), TrackState::AllClear);
        m.update(&state(11, "1:30.000", false, two), TrackState::AllClear);
        let laps = m.laps("16");
        let get = |lap: u32| laps.iter().find(|r| r.lap == lap).unwrap();
        assert!(get(8).pit_in && !get(8).pit_out);
        assert_eq!(get(8).compound, "MEDIUM");
        assert!(get(9).pit_out && !get(9).pit_in);
        assert_eq!(get(9).stint, Some(1));
        assert_eq!(get(9).compound, "HARD");
        assert!(get(10).neutralised, "Safety Car bij het begin van ronde 10");
        assert!(get(11).clean());
    }

    #[test]
    fn a_new_session_starts_empty() {
        let mut m = LapMemory::default();
        drive(&mut m, 5, 9);
        let mut other = state(3, "1:40.000", false, medium(3));
        other["SessionInfo"]["Path"] = json!("2026/y/Race/");
        m.update(&other, TrackState::AllClear);
        assert!(m.laps("16").is_empty());
        assert_eq!(m.session(), Some("2026/y/Race/"));
    }

    #[test]
    fn stints_are_read_as_list_or_numbered_object() {
        let s = json!({ "TimingAppData": { "Lines": { "1": { "Stints": {
            "1": { "Compound": "HARD", "New": "false", "StartLaps": 3, "TotalLaps": "9" },
            "0": { "Compound": "soft", "New": true, "TotalLaps": 12 } } } } } });
        let list = stints(&s, "1");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].compound, "SOFT");
        assert_eq!(list[0].new, Some(true));
        assert_eq!(list[1].new, Some(false));
        assert_eq!(list[1].start_laps, Some(3));
        assert_eq!(list[1].total_laps, Some(9));
        assert!(stints(&s, "2").is_empty());
    }
}
