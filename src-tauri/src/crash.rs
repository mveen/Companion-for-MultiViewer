//! Crashdetectie: bepaalt uit de MultiViewer-gegevens welke auto's lijken te
//! zijn gecrasht. Pure logica zonder Tauri of netwerk, dus volledig met
//! `cargo test` te controleren.
//!
//! Werking in het kort:
//! - Per meting (nieuwe `CarData`-regel) kijken we per auto naar toerental en
//!   snelheid. "Afwijkend" is: toerental 0, of snelheid onder de drempel.
//! - Pas na `samples_to_confirm` afwijkende metingen achter elkaar (standaard
//!   3, ongeveer 2 seconden) is het een melding.
//! - Er wordt alleen gekeken als de sessie loopt (`Started`), de baan niet rood
//!   is en de start-respijttijd voorbij is. De formatieronde en het opstellen op
//!   de grid vallen daardoor buiten de detectie.
//! - Na een rode vlag (standing start met een of meer formatieronden) rijden de
//!   auto's rond en nemen ze een voor een hun plek op de grid in. Dat zijn geen
//!   crashes. Daarom staat er in een race een "herstartbewaker" aan vanaf de rode
//!   vlag of een bericht over formatieronde of standing start. Die gaat pas uit
//!   als de grid zich eerst heeft gevuld en daarna weer leegloopt (lichten uit).
//!   Een extra formatieronde zet hem opnieuw aan.
//! - Staat na het laatste herstartbericht al "RACE START" in de berichten, dan is
//!   de start geweest en gaat de bewaker niet aan (of meteen weer uit).
//! - Een melding blijft `display_ms` staan (standaard 30 seconden) zolang de auto
//!   niet wegrijdt. Rijdt hij weer, of is hij in de pitstraat, dan verdwijnt ze.
//!   Ze komt niet opnieuw zolang de auto stilstaat.
//! - Bij een harde klap kan de telemetrie blijven hangen: Bearman stond in Japan 2026 al
//!   stil terwijl `CarData` nog 35 seconden 93 km/u gaf. Daarom kijken we ook naar de
//!   GPS-positie (`note_positions`). Beweegt een auto `STILL_MS` niet en staat ook zijn
//!   telemetrie zo lang stil, dan is dat een melding. Kwam er net een gele vlag, dan is
//!   `STILL_CAUTION_MS` al genoeg. Alleen de positie is niet genoeg:
//!   die kan zelf haperen terwijl de auto rijdt.

use serde::Serialize;
use crate::model::{messages, RaceControlMessage};
use crate::positions::CarPositions;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// Aantal afwijkende metingen achter elkaar voordat het een melding wordt.
pub const SAMPLES_TO_CONFIRM: u32 = 3;
/// Aantal normale metingen achter elkaar voordat een auto opnieuw kan worden gemeld.
pub const SAMPLES_TO_RECOVER: u32 = 4;
/// Hoe lang een melding zichtbaar blijft (standaard).
pub const DISPLAY_MS: u64 = 30_000;
/// Grenzen voor de instelling in het configuratievenster, in seconden.
pub const DISPLAY_SECONDS_MIN: u64 = 5;
pub const DISPLAY_SECONDS_MAX: u64 = 120;

/// Door de gebruiker ingestelde duur in milliseconden; 0 = niet ingesteld (dan geldt
/// `CrashConfig::display_ms`). Geldt voor meldingen die daarna ontstaan.
static DISPLAY_MS_SETTING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Stelt in hoe lang een nieuwe melding blijft staan. Waarden buiten de grenzen worden bijgesteld.
pub fn set_display_seconds(seconds: u64) {
    let seconds = seconds.clamp(DISPLAY_SECONDS_MIN, DISPLAY_SECONDS_MAX);
    DISPLAY_MS_SETTING.store(seconds * 1000, std::sync::atomic::Ordering::Relaxed);
}
/// Wachttijd na het (her)starten van een sessie, zodat de start geen meldingen geeft.
pub const START_GRACE_MS: u64 = 10_000;
/// Snelheidsdrempel (km/u) in een race onder groene vlag.
pub const SPEED_LIMIT_RACE: f64 = 30.0;
/// Snelheidsdrempel (km/u) in training, kwalificatie en onder (V)SC.
pub const SPEED_LIMIT_SLOW: f64 = 10.0;

/// Zo lang blijft de herstartbewaker aan zonder nieuw teken van de grid, een bericht
/// of een rode vlag. Een formatieronde met het innemen van de grid duurt korter.
/// Zolang de rode vlag wappert, of de grid zich vult, wordt hij steeds vernieuwd.
pub const GUARD_MS: u64 = 4 * 60 * 1_000;
/// Na een sprong in de tijd (terugspoelen) en bij het opstarten midden in een
/// herstart: zo lang geldt de bewaker zonder dat we een grid hebben gezien.
pub const HISTORY_GUARD_MS: u64 = 150_000;
/// Een bericht over een herstart telt mee als het hooguit zo lang geleden is.
pub const HISTORY_WINDOW_SECS: f64 = 15.0 * 60.0;
/// Een sprong in de meettijd groter dan dit (seconden) is terugspoelen of vooruitspoelen.
pub const SEEK_JUMP_SECS: f64 = 10.0;
/// Zo lang moeten positie en telemetrie allebei stilstaan voor een melding. Valt het signaal
/// van een rijdende auto even weg, dan hangen ze ook allebei: in acht races van 2026 tot 4,2
/// seconden op de baan (OpenF1). Bij een echte klap duurde het minstens 10 seconden.
pub const STILL_MS: i64 = 6_000;
/// Hetzelfde als er ook net een gele vlag (of Safety Car) kwam: dat bevestigt de klap, dus
/// hoeven we niet te wachten tot signaaluitval is uitgesloten.
pub const STILL_CAUTION_MS: i64 = 2_000;
/// Zo lang vóór het stilvallen mag die vlag al gekomen zijn. De sector van de vlag telt niet:
/// de nummers van de wedstrijdleiding kloppen niet op elke baan met die van MultiViewer
/// (Suzuka 2026: vlag in sector 21, auto in sector 14).
const CAUTION_BEFORE_MS: i64 = 5_000;
/// Hangen er meer auto's tegelijk, dan geldt alleen `STILL_MS`.
const MAX_CONFIRMED: usize = 2;
/// Zo lang op dezelfde plek: de auto telt niet meer als rijdend.
const PARKED_MS: i64 = 1_000;
/// Langzamer dan dit volgens de posities (de eenheid is 10 cm, dus 18 km/u) geldt als
/// stilstaan. Niet nul: na een klap kan de gemeten positie blijven wegdrijven (Sainz in
/// Oostenrijk 2026: 8 km/u, een minuut lang).
const STILL_SPEED: f64 = 50.0;
/// Over minstens deze tijd meten we die snelheid.
const PLACE_STEP_MS: i64 = 400;
/// Lopen de posities verder dan dit achter op de telemetrie, dan gebruiken we ze niet.
const POSITION_LAG_MS: i64 = 5_000;
/// Snelheid (km/u) waarboven een auto "rijdt" bij het herkennen van lichten uit.
const MOVING_SPEED: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrashConfig {
    pub samples_to_confirm: u32,
    pub samples_to_recover: u32,
    pub display_ms: u64,
    pub start_grace_ms: u64,
}

impl Default for CrashConfig {
    fn default() -> Self {
        Self {
            samples_to_confirm: SAMPLES_TO_CONFIRM,
            samples_to_recover: SAMPLES_TO_RECOVER,
            display_ms: DISPLAY_MS,
            start_grace_ms: START_GRACE_MS,
        }
    }
}

/// Eén melding zoals het venster die toont.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashAlert {
    /// Oplopend nummer; het venster herkent hieraan een nieuwe melding.
    pub id: u64,
    pub number: String,
    pub name: String,
    pub tla: String,
    /// Teamkleur als `#RRGGBB`.
    pub color: String,
}

#[derive(Debug, Clone)]
struct Shown {
    alert: CrashAlert,
    until_ms: u64,
    /// Einde in meettijd (seconden), zodat de melding ook bij snel afspelen na de
    /// ingestelde duur van de sessie verdwijnt, niet pas na die duur in echte tijd.
    until_secs: Option<f64>,
    /// Metingen achter elkaar waarin de auto weer rijdt.
    moving: u32,
}

#[derive(Debug, Default, Clone)]
struct DriverTrack {
    /// Afwijkende metingen achter elkaar.
    weird: u32,
    /// Normale metingen achter elkaar.
    ok: u32,
    /// Al gemeld en nog niet weer normaal gaan rijden.
    latched: bool,
    /// Bij het begin van de huidige reeks was de auto al uitgevallen of gestopt
    /// (officiële vlag), dus geen nieuws.
    excused: bool,
    /// Na een sprong in de tijd: de auto is sindsdien rijdend gezien. Een auto die al
    /// stilstond toen we weer begonnen te kijken is geen nieuws: zonder dit kwam de
    /// melding na elke sprong terug voor een auto die al minuten stilstaat.
    seen_moving: bool,
}

/// Waar een auto is en sinds wanneer hij daar (bijna) stilstaat (baantijd in ms).
#[derive(Debug, Clone, Copy)]
struct Place {
    x: i32,
    y: i32,
    /// Wanneer `x` en `y` gemeten zijn.
    measured: i64,
    since: i64,
    at: i64,
    /// De auto heeft gereden sinds we kijken.
    moved: bool,
}

/// De laatste snelheid en het toerental, en sinds wanneer die precies zo zijn (baantijd in ms).
#[derive(Debug, Clone, Copy)]
struct Telemetry {
    speed: f64,
    rpm: Option<f64>,
    since: i64,
}

/// Wat positie en telemetrie samen zeggen over een auto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Motion {
    /// Geen bruikbare positie: alleen de telemetrie telt.
    Unknown,
    Driving,
    /// Staat stil of de telemetrie hangt, maar nog niet zeker genoeg voor een melding.
    Doubtful,
    /// Staat kort stil met hangende telemetrie, en er kwam net een gele vlag.
    Confirmed,
    /// Staat stil terwijl ook de telemetrie lang hangt.
    Stuck,
}

#[derive(Debug, Clone)]
pub struct CrashDetector {
    config: CrashConfig,
    tracks: HashMap<String, DriverTrack>,
    shown: Vec<Shown>,
    /// Auto's die nu stilstaan op de baan, met het aantal metingen achter elkaar waarin ze
    /// weer rijden. Anders dan een melding blijft dit staan tot de auto wegrijdt of in de
    /// pitstraat is, ook als hij al stilstond toen we begonnen te kijken.
    standing: HashMap<String, u32>,
    next_id: u64,
    last_utc: Option<String>,
    /// Laatste meting waarin gekeken is of een gemelde auto weer rijdt.
    release_utc: Option<String>,
    last_secs: Option<f64>,
    was_started: bool,
    grace_until_ms: u64,
    /// Herstartbewaker: tot dit tijdstip worden geen meldingen gedaan.
    guard_until_ms: u64,
    /// De grid heeft zich gevuld (de meeste auto's stonden stil) sinds de bewaker aanging.
    grid_seen: bool,
    /// Berichten van de wedstrijdleiding die we al gezien hebben.
    seen_messages: HashSet<String>,
    messages_baselined: bool,
    /// Aangekondigde extra formatieronden die nog gereden moeten worden. Het wegrijden
    /// daarvoor lijkt op "lichten uit" maar is dat niet.
    extra_laps: u32,
    /// Er is net teruggespoeld of de app is net begonnen: de eerstvolgende start-respijttijd
    /// is dan niet nodig als het veld al rijdt (zie `field_is_moving`).
    resumed: bool,
    /// Auto's gelden als "al rijdend gezien" (normaal). Na een sprong in de tijd niet:
    /// dan moet een auto eerst rijden voordat hij gemeld kan worden.
    assume_moving: bool,
    places: HashMap<String, Place>,
    telemetry: HashMap<String, Telemetry>,
    /// Laatste baanstatus, en wanneer er voor het laatst gevaar op de baan gemeld werd
    /// (baantijd in ms).
    track_code: Option<String>,
    caution_at: Option<i64>,
}

impl Default for CrashDetector {
    fn default() -> Self {
        Self::new(CrashConfig::default())
    }
}

// ---------- gegevens lezen ----------

fn code_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn flag(timing: Option<&Value>, key: &str) -> bool {
    timing
        .and_then(|t| t.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Teamkleur als `#RRGGBB`; bij rommel een neutrale grijstint.
fn color_of(raw: &str) -> String {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_uppercase())
    } else {
        "#808080".to_string()
    }
}

struct Driver {
    number: String,
    name: String,
    tla: String,
    color: String,
}

/// Alle coureurs uit `DriverList`, op nummer gesorteerd (voor een vaste volgorde).
fn drivers(state: &Value) -> Vec<Driver> {
    let Some(Value::Object(list)) = state.get("DriverList") else {
        return Vec::new();
    };
    let mut result: Vec<Driver> = list
        .iter()
        .filter(|(key, _)| !key.starts_with('_'))
        .filter_map(|(key, value)| {
            let info = value.as_object()?;
            let number = match info.get("RacingNumber") {
                Some(v) => code_of(Some(v)),
                None => key.clone(),
            };
            let number = if number.is_empty() { key.clone() } else { number };
            let tla = text(info.get("Tla"));
            let first = text(info.get("FirstName"));
            let last = text(info.get("LastName"));
            let name = if !first.is_empty() && !last.is_empty() {
                format!("{first} {}", last.to_uppercase())
            } else if !tla.is_empty() {
                tla.clone()
            } else {
                number.clone()
            };
            Some(Driver {
                number,
                name,
                tla,
                color: color_of(&text(info.get("TeamColour"))),
            })
        })
        .collect();
    result.sort_by(|a, b| match (a.number.parse::<u32>(), b.number.parse::<u32>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.number.cmp(&b.number),
    });
    result
}

/// De nieuwste regel uit `CarData.Entries` (hoogste `Utc`; zonder tijd: de laatste).
fn latest_cars(state: &Value) -> Option<(&Map<String, Value>, Option<String>)> {
    let entries = state.get("CarData")?.get("Entries")?.as_array()?;
    let best = entries
        .iter()
        .filter(|e| e.get("Cars").map(Value::is_object).unwrap_or(false))
        .max_by(|a, b| {
            let ua = a.get("Utc").and_then(Value::as_str).unwrap_or("");
            let ub = b.get("Utc").and_then(Value::as_str).unwrap_or("");
            ua.cmp(ub)
        })?;
    let cars = best.get("Cars")?.as_object()?;
    let utc = best.get("Utc").and_then(Value::as_str).map(str::to_string);
    Some((cars, utc))
}

/// Kanaal 0 = toerental, 2 = snelheid (km/u). Kan een object met cijfers als
/// sleutels zijn of een lijst.
fn channel(cars: &Map<String, Value>, number: &str, index: usize) -> Option<f64> {
    let channels = cars.get(number)?.get("Channels")?;
    let value = match channels {
        Value::Object(map) => map.get(&index.to_string()),
        Value::Array(items) => items.get(index),
        _ => None,
    }?;
    value.as_f64().filter(|v| v.is_finite())
}

/// Snelheidsdrempel voor deze sessie en baanstatus.
pub fn speed_limit(session_type: &str, track_code: &str) -> f64 {
    let kind = session_type.trim().to_lowercase();
    // Onbekend sessietype: voorzichtig zijn (lage drempel, minder meldingen).
    if kind != "race" || matches!(track_code, "4" | "6" | "7") {
        SPEED_LIMIT_SLOW
    } else {
        SPEED_LIMIT_RACE
    }
}

/// Rijdt het veld rond (minstens 6 auto's buiten de pitstraat, de helft boven
/// `MOVING_SPEED` en bijna niemand stil)? Dan is het geen start of grid.
fn field_is_moving(state: &Value, cars: &Map<String, Value>) -> bool {
    let lines = state.get("TimingData").and_then(|t| t.get("Lines"));
    let (mut total, mut stopped, mut moving) = (0usize, 0usize, 0usize);
    for driver in drivers(state) {
        if flag(lines.and_then(|l| l.get(&driver.number)), "InPit") {
            continue;
        }
        let Some(speed) = channel(cars, &driver.number, 2) else { continue };
        total += 1;
        if speed <= SPEED_LIMIT_SLOW {
            stopped += 1;
        }
        if speed > MOVING_SPEED {
            moving += 1;
        }
    }
    let share = |count: usize| count as f64 / total.max(1) as f64;
    total >= 6 && share(moving) >= 0.5 && share(stopped) <= 0.15
}

impl CrashDetector {
    /// De duur van een nieuwe melding: de instelling van de gebruiker, anders de standaardwaarde.
    fn display_ms(&self) -> u64 {
        match DISPLAY_MS_SETTING.load(std::sync::atomic::Ordering::Relaxed) {
            0 => self.config.display_ms,
            ms => ms,
        }
    }

    pub fn new(config: CrashConfig) -> Self {
        Self {
            config,
            tracks: HashMap::new(),
            shown: Vec::new(),
            standing: HashMap::new(),
            next_id: 1,
            last_utc: None,
            release_utc: None,
            last_secs: None,
            was_started: false,
            grace_until_ms: 0,
            guard_until_ms: 0,
            grid_seen: false,
            seen_messages: HashSet::new(),
            messages_baselined: false,
            extra_laps: 0,
            resumed: true,
            assume_moving: true,
            places: HashMap::new(),
            telemetry: HashMap::new(),
            track_code: None,
            caution_at: None,
        }
    }

    /// Vergeet alles (bijvoorbeeld als MultiViewer niet meer bereikbaar is, er
    /// geen sessie loopt of er is teruggespoeld).
    pub fn reset(&mut self) {
        self.tracks.clear();
        self.shown.clear();
        self.standing.clear();
        self.last_utc = None;
        self.release_utc = None;
        self.last_secs = None;
        self.was_started = false;
        self.grace_until_ms = 0;
        self.guard_until_ms = 0;
        self.grid_seen = false;
        self.seen_messages.clear();
        self.messages_baselined = false;
        self.extra_laps = 0;
        self.resumed = true;
        self.assume_moving = true;
        self.places.clear();
        self.telemetry.clear();
        self.track_code = None;
        self.caution_at = None;
    }

    /// Onthoudt waar de auto's zijn. Mag minder vaak komen dan `update`.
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

    /// Onthoudt sinds wanneer snelheid en toerental precies gelijk zijn.
    fn note_telemetry(&mut self, cars: &Map<String, Value>, now: i64) {
        for number in cars.keys() {
            let Some(speed) = channel(cars, number, 2) else {
                self.telemetry.remove(number);
                continue;
            };
            let rpm = channel(cars, number, 0);
            let known = self.telemetry.entry(number.clone()).or_insert(Telemetry { speed, rpm, since: now });
            if known.speed != speed || known.rpm != rpm {
                *known = Telemetry { speed, rpm, since: now };
            }
        }
    }

    /// Onthoudt wanneer er voor het laatst een gele vlag of Safety Car kwam.
    fn note_caution(&mut self, state: &Value, track_code: &str, now: i64) {
        let flagged = messages(state)
            .iter()
            .rev()
            .filter(|m| is_yellow_message(m))
            .find_map(|m| utc_millis(&m.utc).filter(|at| *at <= now));
        // Alleen een verandering telt: hoe lang de eerste status al geldt weten we niet.
        let changed = self.track_code.as_deref().is_some_and(|code| code != track_code)
            && matches!(track_code, "2" | "4" | "6");
        self.track_code = Some(track_code.to_string());
        self.caution_at = self.caution_at.max(flagged).max(changed.then_some(now));
    }

    fn motion(&self, number: &str, now: Option<i64>) -> Motion {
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

    /// De meldingen die nu zichtbaar zijn, oudste eerst.
    pub fn alerts(&self) -> Vec<CrashAlert> {
        self.shown.iter().map(|s| s.alert.clone()).collect()
    }

    /// Staat deze auto nu stil op de baan?
    pub fn is_standing(&self, number: &str) -> bool {
        self.standing.contains_key(number)
    }

    /// Haalt meldingen weg van auto's die weer rijden of in de pitstraat zijn. Dit
    /// gebeurt altijd, ook onder rood of tijdens een herstart.
    fn release_moved(&mut self, state: &Value, cars: &Map<String, Value>, utc: Option<&str>) {
        if utc.is_some() && self.release_utc.as_deref() == utc {
            return;
        }
        self.release_utc = utc.map(str::to_string);
        let lines = state.get("TimingData").and_then(|t| t.get("Lines"));
        let needed = self.config.samples_to_recover;
        let now = utc.and_then(utc_millis);
        // Een hangende snelheid is geen wegrijden.
        let doubtful: HashSet<String> = self
            .shown
            .iter()
            .map(|s| s.alert.number.clone())
            .chain(self.standing.keys().cloned())
            .filter(|n| !matches!(self.motion(n, now), Motion::Unknown | Motion::Driving))
            .collect();
        // Telt de metingen waarin de auto rijdt; `false` als hij niet meer stilstaat.
        let still_there = |number: &str, moving: &mut u32| {
            if flag(lines.and_then(|l| l.get(number)), "InPit") {
                return false;
            }
            let driving = matches!(channel(cars, number, 2), Some(v) if v > SPEED_LIMIT_RACE)
                && channel(cars, number, 0) != Some(0.0)
                && !doubtful.contains(number);
            *moving = if driving { *moving + 1 } else { 0 };
            *moving < needed
        };
        self.shown.retain_mut(|shown| still_there(&shown.alert.number, &mut shown.moving));
        self.standing.retain(|number, moving| still_there(number, moving));
    }

    fn reset_streaks(&mut self) {
        for track in self.tracks.values_mut() {
            track.weird = 0;
            track.ok = 0;
        }
    }

    fn guard_active(&self, now_ms: u64) -> bool {
        now_ms < self.guard_until_ms
    }

    fn arm_guard(&mut self, now_ms: u64, duration_ms: u64) {
        self.guard_until_ms = self.guard_until_ms.max(now_ms.saturating_add(duration_ms));
    }

    /// Kijkt naar de berichten van de wedstrijdleiding: een nieuw bericht over een
    /// formatieronde of standing start zet de bewaker (opnieuw) aan. Bij de eerste
    /// keer kijken (of na terugspoelen) beoordelen we de geschiedenis: ligt er een
    /// recent herstartbericht, dan kan de grid nog gevuld worden.
    fn scan_messages(&mut self, state: &Value, now_ms: u64, is_race: bool, now_secs: Option<f64>) {
        let all = messages(state);
        let keys: Vec<String> = all
            .iter()
            .map(|m| format!("{}|{}", m.utc, m.message))
            .collect();
        if !self.messages_baselined {
            self.messages_baselined = true;
            self.seen_messages = keys.iter().cloned().collect();
            if is_race {
                // Alleen een herstartbericht waarna nog niet gestart is telt.
                let recent = all
                    .iter()
                    .rev()
                    .take_while(|m| !is_race_start_message(m))
                    .find(|m| is_restart_message(m));
                if let (Some(message), Some(now)) = (recent, now_secs) {
                    let age = utc_seconds(&message.utc).map(|t| now - t);
                    if matches!(age, Some(a) if a <= HISTORY_WINDOW_SECS) {
                        self.arm_guard(now_ms, HISTORY_GUARD_MS);
                    }
                }
            }
            return;
        }
        for (message, key) in all.iter().zip(keys) {
            if !self.seen_messages.insert(key) || !is_race {
                continue;
            }
            if is_race_start_message(message) {
                if self.guard_active(now_ms) {
                    self.guard_until_ms = 0;
                    self.grid_seen = false;
                    self.extra_laps = 0;
                    self.grace_until_ms = now_ms.saturating_add(self.config.start_grace_ms);
                }
            } else if is_restart_message(message) {
                // Een nieuwe (extra) formatieronde: de grid moet nog opnieuw volraken.
                self.arm_guard(now_ms, GUARD_MS);
                self.grid_seen = false;
                if is_extra_lap_message(message) {
                    self.extra_laps += 1;
                }
            }
        }
    }

    /// Verwerkt de toestand van MultiViewer (`f1LiveTimingState`) op tijdstip
    /// `now_ms` (milliseconden, oplopend) en geeft de zichtbare meldingen terug.
    pub fn update(&mut self, state: &Value, now_ms: u64) -> Vec<CrashAlert> {
        let status = text(state.get("SessionStatus").and_then(|s| s.get("Status")));
        let session_type = text(state.get("SessionInfo").and_then(|s| s.get("Type")));
        let track_code = code_of(state.get("TrackStatus").and_then(|s| s.get("Status")));
        let is_race = session_type.eq_ignore_ascii_case("race");

        let latest = latest_cars(state);
        let utc = latest.as_ref().and_then(|(_, utc)| utc.clone());
        let now_secs = utc.as_deref().and_then(utc_seconds);

        self.shown.retain(|s| {
            s.until_ms > now_ms && !matches!((s.until_secs, now_secs), (Some(end), Some(now)) if now >= end)
        });

        // Terugspoelen of vooruitspoelen: alles opnieuw beginnen.
        if let (Some(previous), Some(now)) = (self.last_secs, now_secs)
            && (now - previous).abs() > SEEK_JUMP_SECS {
                self.reset();
                self.assume_moving = false;
            }
        if now_secs.is_some() {
            self.last_secs = now_secs;
        }

        let started = status == "Started";
        if started && !self.was_started {
            // De respijttijd is voor de race-start, waarbij de auto's nog stilstaan of
            // optrekken. Na terugspoelen (of opstarten) midden in een rijdend veld is ze
            // niet nodig en kost ze alleen tijd: een crash wordt dan te laat gemeld.
            let field_running = self.resumed
                && latest.as_ref().is_some_and(|(cars, _)| field_is_moving(state, cars));
            if !field_running {
                self.grace_until_ms = now_ms.saturating_add(self.config.start_grace_ms);
            }
        }
        if started && latest.is_some() {
            self.resumed = false;
        }
        self.was_started = started;

        // Rode vlag: bij de herstart volgen formatieronde(n); de bewaker blijft
        // aan zolang de vlag wappert en daarna totdat de grid is gezien.
        let red = track_code == "5" || status == "Aborted";
        if is_race && red {
            self.guard_until_ms = now_ms.saturating_add(GUARD_MS);
            self.grid_seen = false;
        }
        self.scan_messages(state, now_ms, is_race, now_secs);
        let now_track = utc.as_deref().and_then(utc_millis);
        if let Some((cars, _)) = latest {
            if let Some(now) = now_track {
                self.note_telemetry(cars, now);
                self.note_caution(state, &track_code, now);
            }
            self.release_moved(state, cars, utc.as_deref());
        }

        let evaluating = started && track_code != "5" && now_ms >= self.grace_until_ms;
        if !evaluating {
            self.reset_streaks();
            return self.alerts();
        }

        let Some((cars, _)) = latest else {
            self.reset_streaks();
            return self.alerts();
        };
        // Dezelfde meting twee keer krijgen telt niet mee (gepauzeerde replay,
        // of sneller pollen dan MultiViewer vernieuwt).
        if let Some(u) = &utc {
            if self.last_utc.as_deref() == Some(u.as_str()) {
                return self.alerts();
            }
            self.last_utc = Some(u.clone());
        }

        let limit = speed_limit(&session_type, &track_code);
        let lines = state.get("TimingData").and_then(|t| t.get("Lines"));
        let field = drivers(state);

        // Hoeveel auto's staan stil en hoeveel rijden er? (Auto's in de pitstraat
        // tellen niet mee.)
        let (mut total, mut stopped, mut moving) = (0usize, 0usize, 0usize);
        for driver in &field {
            let timing = lines.and_then(|l| l.get(&driver.number));
            if flag(timing, "InPit") || (!is_race && flag(timing, "PitOut")) {
                continue;
            }
            let Some(speed) = channel(cars, &driver.number, 2) else { continue };
            total += 1;
            if speed <= SPEED_LIMIT_SLOW {
                stopped += 1;
            }
            if speed > MOVING_SPEED {
                moving += 1;
            }
        }
        let share = |count: usize| count as f64 / total.max(1) as f64;

        // Vangnet: staat het halve veld tegelijk stil, dan is dat de grid of een
        // rode vlag en geen crash, ook zonder bericht van de wedstrijdleiding.
        let mass_stop = stopped >= 6 && share(stopped) >= 0.6;
        if mass_stop {
            self.arm_guard(now_ms, GUARD_MS);
            self.grid_seen = true;
        } else if self.guard_active(now_ms) && stopped >= 5 && share(stopped) >= 0.5 {
            // De grid is aan het vollopen.
            self.arm_guard(now_ms, GUARD_MS);
            self.grid_seen = true;
        }
        // Lichten uit: de grid was vol en loopt nu leeg terwijl het veld wegrijdt.
        if self.guard_active(now_ms)
            && self.grid_seen
            && total >= 6
            && share(stopped) <= 0.15
            && share(moving) >= 0.5
        {
            self.grid_seen = false;
            if self.extra_laps > 0 {
                // Dit is het wegrijden voor een extra formatieronde, niet de start.
                self.extra_laps -= 1;
                self.arm_guard(now_ms, GUARD_MS);
            } else {
                self.guard_until_ms = 0;
                self.grace_until_ms = now_ms.saturating_add(self.config.start_grace_ms);
            }
        }
        if self.guard_active(now_ms) || now_ms < self.grace_until_ms {
            self.reset_streaks();
            return self.alerts();
        }

        // Hangen er veel auto's tegelijk, dan hapert de verbinding en is het geen crash.
        let motions: HashMap<String, Motion> = field
            .iter()
            .filter(|d| !flag(lines.and_then(|l| l.get(&d.number)), "InPit"))
            .map(|d| (d.number.clone(), self.motion(&d.number, now_track)))
            .collect();
        let count = |wanted: Motion| motions.values().filter(|m| **m == wanted).count();
        let (stuck, confirmed) = (count(Motion::Stuck), count(Motion::Confirmed));
        let feed_hangs = stuck >= 5 || (stuck >= 2 && stuck * 2 >= motions.len());

        let is_race_session = is_race;
        let assume_moving = self.assume_moving;
        for driver in field {
            let timing = lines.and_then(|l| l.get(&driver.number));
            let in_pit = flag(timing, "InPit");
            let pit_out = flag(timing, "PitOut");
            let track = self.tracks.entry(driver.number.clone()).or_insert_with(|| DriverTrack {
                seen_moving: assume_moving,
                ..DriverTrack::default()
            });

            let Some(speed) = channel(cars, &driver.number, 2) else {
                track.weird = 0;
                track.ok = 0;
                continue;
            };
            let rpm = channel(cars, &driver.number, 0);

            // In de pitstraat mag een auto stilstaan; bij training/kwalificatie
            // geldt dat ook voor het wachten bij het pituitrijlicht.
            if in_pit || (!is_race_session && pit_out) {
                track.weird = 0;
                track.ok = 0;
                track.latched = false;
                continue;
            }

            let motion = motions.get(&driver.number).copied().unwrap_or(Motion::Unknown);
            let stuck = !feed_hangs
                && (motion == Motion::Stuck || (motion == Motion::Confirmed && confirmed <= MAX_CONFIRMED));
            let weird = stuck || rpm == Some(0.0) || speed <= limit;
            if weird {
                track.ok = 0;
                if track.weird == 0 {
                    track.excused = flag(timing, "Retired") || flag(timing, "Stopped");
                }
                track.weird = track.weird.saturating_add(1);
                if stuck {
                    // De lange stilstand is al de bevestiging.
                    track.weird = track.weird.max(self.config.samples_to_confirm);
                }
                if track.weird >= self.config.samples_to_confirm {
                    self.standing.entry(driver.number.clone()).or_insert(0);
                }
                if track.weird >= self.config.samples_to_confirm
                    && !track.latched
                    && !track.excused
                    && track.seen_moving
                {
                    track.latched = true;
                    let alert = CrashAlert {
                        id: self.next_id,
                        number: driver.number.clone(),
                        name: driver.name.clone(),
                        tla: driver.tla.clone(),
                        color: driver.color.clone(),
                    };
                    self.next_id += 1;
                    // Nooit twee regels voor dezelfde auto.
                    self.shown.retain(|s| s.alert.number != alert.number);
                    self.shown.push(Shown {
                        alert,
                        until_ms: now_ms.saturating_add(self.display_ms()),
                        until_secs: now_secs.map(|n| n + self.display_ms() as f64 / 1000.0),
                        moving: 0,
                    });
                }
            } else {
                track.weird = 0;
                if !matches!(motion, Motion::Unknown | Motion::Driving) {
                    // De snelheid zegt "rijdt", maar de positie of een hangende waarde niet.
                    track.ok = 0;
                    continue;
                }
                track.ok = track.ok.saturating_add(1);
                if track.ok >= self.config.samples_to_recover {
                    track.latched = false;
                    track.seen_moving = true;
                }
            }
        }

        self.alerts()
    }
}

/// Tijdstip in ms sinds 1970, zoals `CarPositions::at`.
fn utc_millis(text: &str) -> Option<i64> {
    utc_seconds(text).map(|t| (t * 1000.0).round() as i64)
}

/// Een bericht dat een herstart met formatieronde(n) aankondigt.
fn is_restart_message(message: &RaceControlMessage) -> bool {
    let text = message.message.to_uppercase();
    ["FORMATION LAP", "STANDING START", "RACE WILL RESUME", "RESTART"]
        .iter()
        .any(|marker| text.contains(marker))
}

/// Een gele vlag in een sector ("YELLOW IN TRACK SECTOR 21", "DOUBLE YELLOW ...").
fn is_yellow_message(message: &RaceControlMessage) -> bool {
    message.message.to_uppercase().contains("YELLOW IN TRACK SECTOR")
}

/// Het bericht dat de race gestart is.
fn is_race_start_message(message: &RaceControlMessage) -> bool {
    message.message.trim().eq_ignore_ascii_case("RACE START")
}

/// Een bericht dat een extra formatieronde aankondigt.
fn is_extra_lap_message(message: &RaceControlMessage) -> bool {
    let text = message.message.to_uppercase();
    text.contains("EXTRA FORMATION LAP") || text.contains("ADDITIONAL FORMATION LAP")
}

/// Tijdstip als seconden sinds 1970, uit `2026-08-23T15:33:47(.123)(Z)`.
/// Alleen om verschillen te meten; de tijdzone maakt niet uit.
pub fn utc_seconds(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches('Z');
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: i64 = d.next()?.parse().ok()?;
    let day: i64 = d.next()?.parse().ok()?;
    if d.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut t = time.split(':');
    let hours: f64 = t.next()?.parse().ok()?;
    let minutes: f64 = t.next()?.parse().ok()?;
    let seconds: f64 = t.next()?.parse().ok()?;
    if t.next().is_some() {
        return None;
    }
    // Dagen sinds 1970 (Howard Hinnant's algoritme).
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as f64 * 86_400.0 + hours * 3_600.0 + minutes * 60.0 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::positions::CarPosition;
    use serde_json::json;

    const STEP_MS: u64 = 250;

    #[derive(Clone)]
    struct Car {
        num: &'static str,
        rpm: f64,
        speed: f64,
        in_pit: bool,
        pit_out: bool,
        retired: bool,
        stopped: bool,
    }

    fn car(num: &'static str, speed: f64) -> Car {
        Car {
            num,
            rpm: 10_500.0,
            speed,
            in_pit: false,
            pit_out: false,
            retired: false,
            stopped: false,
        }
    }

    fn driver_list(cars: &[Car]) -> Value {
        let mut list = serde_json::Map::new();
        for c in cars {
            let entry = match c.num {
                "1" => json!({ "RacingNumber": "1", "Tla": "VER", "FirstName": "Max",
                               "LastName": "Verstappen", "TeamColour": "3671C6" }),
                "44" => json!({ "RacingNumber": "44", "Tla": "HAM", "FirstName": "Lewis",
                                "LastName": "Hamilton", "TeamColour": "27F4D2" }),
                "63" => json!({ "RacingNumber": "63", "Tla": "RUS", "FirstName": "",
                                "LastName": "", "TeamColour": "kapot" }),
                n => json!({ "RacingNumber": n, "Tla": format!("D{n}"), "FirstName": "Driver",
                             "LastName": format!("number {n}"), "TeamColour": "808080" }),
            };
            list.insert(c.num.to_string(), entry);
        }
        Value::Object(list)
    }

    fn state(status: &str, kind: &str, track: &str, utc: &str, cars: &[Car]) -> Value {
        state_with_messages(status, kind, track, utc, cars, &[])
    }

    fn state_with_messages(
        status: &str,
        kind: &str,
        track: &str,
        utc: &str,
        cars: &[Car],
        messages: &[Value],
    ) -> Value {
        let mut channels = serde_json::Map::new();
        let mut lines = serde_json::Map::new();
        for c in cars {
            channels.insert(
                c.num.to_string(),
                json!({ "Channels": { "0": c.rpm, "2": c.speed, "3": 5 } }),
            );
            lines.insert(
                c.num.to_string(),
                json!({ "InPit": c.in_pit, "PitOut": c.pit_out,
                        "Retired": c.retired, "Stopped": c.stopped }),
            );
        }
        json!({
            "DriverList": driver_list(cars),
            "CarData": { "Entries": [ { "Utc": utc, "Cars": channels } ] },
            "TimingData": { "Lines": lines },
            "RaceControlMessages": { "Messages": messages },
            "SessionStatus": { "Status": status },
            "SessionInfo": { "Type": kind },
            "TrackStatus": { "Status": track, "Message": "x" }
        })
    }

    /// Speelt metingen af, 250 ms uit elkaar, met unieke tijdstempels.
    struct Rig {
        det: CrashDetector,
        now: u64,
        n: u32,
        status: &'static str,
        kind: &'static str,
        track: &'static str,
        messages: Vec<Value>,
    }

    /// Tijdstempel van meting `n` (250 ms per meting, vanaf 15:00:00).
    fn iso(n: u32) -> String {
        let total_ms = u64::from(n) * 250;
        let (s, ms) = (total_ms / 1000, total_ms % 1000);
        format!("2026-08-23T{:02}:{:02}:{:02}.{:03}Z", 15 + s / 3600, (s / 60) % 60, s % 60, ms)
    }

    impl Rig {
        fn new(status: &'static str, kind: &'static str, track: &'static str) -> Self {
            Rig {
                det: CrashDetector::default(),
                now: 0,
                n: 0,
                status,
                kind,
                track,
                messages: Vec::new(),
            }
        }
        /// Een lopende race waarvan de start-respijttijd al voorbij is.
        fn race() -> Self {
            let mut rig = Rig::new("Started", "Race", "1");
            for _ in 0..45 {
                rig.tick(&[car("1", 250.0), car("44", 250.0), car("63", 250.0)]);
            }
            rig
        }
        fn tick(&mut self, cars: &[Car]) -> Vec<CrashAlert> {
            self.now += STEP_MS;
            self.n += 1;
            let s = state_with_messages(
                self.status,
                self.kind,
                self.track,
                &iso(self.n),
                cars,
                &self.messages,
            );
            self.det.update(&s, self.now)
        }
        fn ticks(&mut self, count: u32, cars: &[Car]) -> Vec<CrashAlert> {
            let mut last = Vec::new();
            for _ in 0..count {
                last = self.tick(cars);
            }
            last
        }
    }

    fn stopped_one() -> Vec<Car> {
        vec![car("1", 0.0), car("44", 250.0)]
    }

    fn field_with_stopped(stopped: &[&'static str]) -> Vec<Car> {
        ["1", "2", "3", "4", "5", "6", "7", "8"]
            .iter()
            .map(|n| car(n, if stopped.contains(n) { 0.0 } else { 250.0 }))
            .collect()
    }

    #[test]
    fn joining_a_running_field_has_no_start_grace() {
        // Terugspoelen of opstarten midden in de race: geen 10 s wachttijd.
        let mut rig = Rig::new("Started", "Race", "1");
        let cars = field_with_stopped(&["1"]);
        assert!(rig.ticks(2, &cars).is_empty());
        let alerts = rig.tick(&cars);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].number, "1");
    }

    #[test]
    fn a_standing_grid_at_the_start_still_gets_the_grace() {
        let mut rig = Rig::new("Started", "Race", "1");
        let grid = field_with_stopped(&["1", "2", "3", "4", "5", "6", "7", "8"]);
        assert!(rig.ticks(20, &grid).is_empty());
    }

    #[test]
    fn a_stopped_car_right_after_a_seek_into_the_start_is_not_reported_early() {
        // Pas na het wegrijden van de grid (veld rijdt) begint de detectie zonder wachttijd.
        let mut rig = Rig::new("Started", "Race", "1");
        let grid = field_with_stopped(&["1", "2", "3", "4", "5", "6", "7", "8"]);
        rig.ticks(8, &grid);
        let racing = field_with_stopped(&["1"]);
        assert!(rig.ticks(2, &racing).is_empty());
    }

    /// Een meting die `secs` seconden verder in de meettijd ligt (sprong bij spoelen).
    fn jump_forward(rig: &mut Rig, secs: u32) {
        rig.n += secs * 4;
    }

    #[test]
    fn a_car_that_already_stands_still_is_not_reported_again_after_a_seek() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // Doorspoelen: de auto staat nog steeds stil, al minuten.
        jump_forward(&mut rig, 120);
        assert!(rig.ticks(80, &stopped_one()).is_empty());
        jump_forward(&mut rig, 120);
        assert!(rig.ticks(80, &stopped_one()).is_empty());
    }

    #[test]
    fn a_car_counts_as_standing_until_it_drives_off_also_after_the_alert() {
        let mut rig = Rig::race();
        rig.ticks(2, &stopped_one());
        assert!(!rig.det.is_standing("1"));
        // Een minuut later: de melding is weg, de auto staat er nog.
        assert!(rig.ticks(240, &stopped_one()).is_empty());
        assert!(rig.det.is_standing("1"));
        assert!(!rig.det.is_standing("44"));
        // Wegrijden telt ook onder rood, als er niet op crashes gelet wordt.
        rig.track = "5";
        rig.ticks(3, &[car("1", 120.0), car("44", 120.0)]);
        assert!(rig.det.is_standing("1"));
        rig.tick(&[car("1", 120.0), car("44", 120.0)]);
        assert!(!rig.det.is_standing("1"));
    }

    #[test]
    fn a_car_in_the_pit_lane_is_not_standing_on_track() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        assert!(rig.det.is_standing("1"));
        rig.tick(&[Car { in_pit: true, ..car("1", 0.0) }, car("44", 250.0)]);
        assert!(!rig.det.is_standing("1"));
    }

    #[test]
    fn a_car_that_already_stood_still_is_standing_after_a_seek_without_an_alert() {
        let mut rig = Rig::race();
        jump_forward(&mut rig, 120);
        let cars = field_with_stopped(&["1"]);
        assert!(rig.ticks(20, &cars).is_empty());
        assert!(rig.det.is_standing("1"));
    }

    #[test]
    fn after_a_seek_a_car_that_drives_and_then_stops_is_reported() {
        let mut rig = Rig::race();
        jump_forward(&mut rig, 120);
        rig.ticks(8, &field_with_stopped(&[]));
        let stopped = field_with_stopped(&["1"]);
        assert!(rig.ticks(2, &stopped).is_empty());
        assert_eq!(rig.tick(&stopped).len(), 1);
    }

    #[test]
    fn an_alert_goes_away_after_the_set_time_in_session_time_even_when_played_fast() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // Een uur snel afspelen: in echte tijd nog maar een paar seconden verder, in
        // meettijd ruim voorbij de 30 seconden (maar zonder sprong groter dan 10 s).
        let mut alerts = rig.det.alerts();
        for _ in 0..30 {
            rig.n += 4 * 8;
            rig.now += STEP_MS;
            let s = state_with_messages(rig.status, rig.kind, rig.track, &iso(rig.n),
                                        &stopped_one(), &rig.messages);
            alerts = rig.det.update(&s, rig.now);
            if alerts.is_empty() {
                break;
            }
        }
        assert!(alerts.is_empty());
    }

    #[test]
    fn needs_three_measurements_not_two() {
        let mut rig = Rig::race();
        assert!(rig.ticks(2, &stopped_one()).is_empty());
        let alerts = rig.tick(&stopped_one());
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].number, "1");
        assert_eq!(alerts[0].name, "Max VERSTAPPEN");
        assert_eq!(alerts[0].tla, "VER");
        assert_eq!(alerts[0].color, "#3671C6");
    }

    #[test]
    fn an_interrupted_streak_starts_over() {
        let mut rig = Rig::race();
        rig.ticks(2, &stopped_one());
        rig.tick(&[car("1", 120.0), car("44", 250.0)]);
        assert!(rig.ticks(2, &stopped_one()).is_empty());
        assert_eq!(rig.tick(&stopped_one()).len(), 1);
    }

    #[test]
    fn zero_rpm_counts_even_at_high_speed() {
        let mut rig = Rig::race();
        let mut dead = car("1", 180.0);
        dead.rpm = 0.0;
        assert_eq!(rig.ticks(4, &[dead]).len(), 1);
    }

    #[test]
    fn no_detection_during_formation_lap_or_on_the_grid() {
        // Voor de start staat de sessie op Inactive; de auto's staan stil op de grid.
        let mut rig = Rig::new("Inactive", "Race", "1");
        let grid = [car("1", 0.0), car("44", 0.0), car("63", 0.0)];
        assert!(rig.ticks(200, &grid).is_empty());
    }

    #[test]
    fn grid_start_is_ignored_for_the_grace_period_then_checked() {
        let mut rig = Rig::new("Inactive", "Race", "1");
        let grid = [car("1", 0.0), car("44", 0.0)];
        rig.ticks(20, &grid);
        rig.status = "Started";
        // Lichten uit: nog 10 seconden respijt, ook als een auto blijft staan.
        assert!(rig.ticks(39, &grid).is_empty());
        // Daarna telt het wel: auto's die blijven staan worden gemeld.
        let alerts = rig.ticks(6, &grid);
        assert_eq!(alerts.len(), 2);
    }

    #[test]
    fn grace_starts_again_after_a_restart() {
        // Een sessie die zonder rode vlag opnieuw begint (bijvoorbeeld afgebroken
        // training): 10 seconden respijt, daarna telt het weer.
        let mut rig = Rig::race();
        rig.status = "Inactive";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
        rig.status = "Started";
        assert!(rig.ticks(39, &stopped_one()).is_empty());
        assert_eq!(rig.ticks(5, &stopped_one()).len(), 1);
    }

    #[test]
    fn nothing_under_red_flag_or_after_the_finish() {
        let mut rig = Rig::race();
        rig.track = "5";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
        rig.track = "1";
        rig.status = "Finished";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
        rig.status = "Finalised";
        assert!(rig.ticks(40, &stopped_one()).is_empty());
    }

    #[test]
    fn cars_in_the_pit_lane_are_excused_and_can_be_reported_later() {
        let mut rig = Rig::race();
        let mut pit = car("1", 0.0);
        pit.in_pit = true;
        assert!(rig.ticks(40, &[pit]).is_empty());
        // Weer de baan op en daar stilvallen: nu wel.
        assert_eq!(rig.ticks(4, &[car("1", 0.0)]).len(), 1);
    }

    #[test]
    fn pit_exit_wait_is_excused_in_practice_but_not_in_a_race() {
        let mut practice = Rig::new("Started", "Practice", "1");
        practice.ticks(45, &[car("1", 200.0)]);
        let mut waiting = car("1", 0.0);
        waiting.pit_out = true;
        assert!(practice.ticks(40, &[waiting.clone()]).is_empty());

        let mut race = Rig::race();
        assert_eq!(race.ticks(4, &[waiting]).len(), 1);
    }

    #[test]
    fn already_retired_cars_are_not_news() {
        let mut rig = Rig::race();
        let mut old = car("1", 0.0);
        old.retired = true;
        assert!(rig.ticks(40, &[old]).is_empty());
        let mut old = car("1", 0.0);
        old.stopped = true;
        let mut rig = Rig::race();
        assert!(rig.ticks(40, &[old]).is_empty());
    }

    #[test]
    fn a_retired_flag_that_appears_during_the_stop_does_not_hide_the_crash() {
        let mut rig = Rig::race();
        rig.ticks(2, &stopped_one());
        let mut late = car("1", 0.0);
        late.retired = true;
        rig.tick(&[late.clone()]);
        assert_eq!(rig.tick(&[late]).len(), 1);
    }

    #[test]
    fn an_alert_is_not_repeated_while_the_car_stays_put() {
        let mut rig = Rig::race();
        assert_eq!(rig.ticks(4, &stopped_one()).len(), 1);
        // Na de weergavetijd verdwijnt hij en komt niet terug.
        assert!(rig.ticks(130, &stopped_one()).is_empty());
        assert_eq!(rig.det.next_id, 2);
    }

    #[test]
    fn a_car_that_drives_off_can_be_reported_again() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        rig.ticks(4, &[car("1", 150.0), car("44", 250.0)]);
        rig.ticks(4, &stopped_one());
        assert!(rig.det.alerts().iter().any(|a| a.id == 2));
    }

    #[test]
    fn an_alert_stays_for_exactly_thirty_seconds_while_the_car_stands_still() {
        let mut rig = Rig::race();
        rig.ticks(3, &stopped_one());
        let shown_at = rig.now;
        // Net voor de 30 seconden: nog zichtbaar.
        let mut alerts = Vec::new();
        while rig.now + STEP_MS < shown_at + DISPLAY_MS {
            alerts = rig.tick(&stopped_one());
        }
        assert_eq!(rig.now, shown_at + DISPLAY_MS - STEP_MS);
        assert_eq!(alerts.len(), 1);
        // Op 30 seconden is hij weg.
        let alerts = rig.tick(&stopped_one());
        assert_eq!(rig.now, shown_at + DISPLAY_MS);
        assert!(alerts.is_empty());
    }

    #[test]
    fn an_alert_goes_away_when_the_car_drives_off() {
        let mut rig = Rig::race();
        assert_eq!(rig.ticks(4, &stopped_one()).len(), 1);
        let driving = [car("1", 120.0), car("44", 250.0)];
        assert_eq!(rig.ticks(3, &driving).len(), 1);
        assert!(rig.tick(&driving).is_empty());
    }

    #[test]
    fn crawling_or_a_single_speed_spike_keeps_the_alert() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.ticks(20, &[car("1", 27.0), car("44", 250.0)]).len(), 1);
        rig.ticks(3, &[car("1", 90.0), car("44", 250.0)]);
        assert_eq!(rig.ticks(3, &stopped_one()).len(), 1);
        rig.ticks(3, &[car("1", 90.0), car("44", 250.0)]);
        assert_eq!(rig.tick(&stopped_one()).len(), 1);
    }

    #[test]
    fn an_alert_goes_away_under_red_when_the_car_drives_off_or_is_in_the_pits() {
        for in_pit in [false, true] {
            let mut rig = Rig::race();
            rig.ticks(4, &stopped_one());
            rig.status = "Aborted";
            rig.track = "5";
            assert_eq!(rig.ticks(8, &stopped_one()).len(), 1);
            let mut gone = car("1", if in_pit { 0.0 } else { 80.0 });
            gone.in_pit = in_pit;
            assert!(rig.ticks(4, &[gone, car("44", 80.0)]).is_empty());
        }
    }

    #[test]
    fn stopping_again_under_the_safety_car_gives_one_line_only() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        rig.track = "4";
        rig.ticks(8, &[car("1", 20.0), car("44", 90.0)]);
        assert_eq!(rig.ticks(6, &[car("1", 0.0), car("44", 90.0)]).len(), 1);
    }

    fn rc(second: u32, text: &str) -> Value {
        json!({ "Utc": format!("2026-08-23T15:00:{second:02}"), "Category": "Other", "Message": text })
    }

    #[test]
    fn after_race_start_a_seek_needs_only_the_short_grace_period() {
        let mut rig = Rig::new("Started", "Race", "1");
        rig.messages = vec![rc(0, "STANDING START"), rc(1, "RACE START")];
        rig.ticks(41, &[car("1", 200.0), car("44", 250.0)]);
        assert_eq!(rig.ticks(4, &stopped_one()).len(), 1);
    }

    #[test]
    fn a_restart_message_after_race_start_still_guards() {
        let mut rig = Rig::new("Started", "Race", "1");
        rig.messages = vec![rc(0, "RACE START"), rc(1, "STANDING START")];
        rig.ticks(41, &[car("1", 200.0), car("44", 250.0)]);
        assert!(rig.ticks(40, &stopped_one()).is_empty());
    }

    #[test]
    fn a_race_start_message_that_arrives_lifts_the_guard() {
        let mut rig = Rig::new("Started", "Race", "1");
        rig.messages = vec![rc(0, "STANDING START")];
        let driving = [car("1", 200.0), car("44", 250.0)];
        rig.ticks(41, &driving);
        rig.messages.push(rc(11, "RACE START"));
        // Nog 10 seconden respijt na de start.
        assert!(rig.ticks(30, &stopped_one()).is_empty());
        assert_eq!(rig.ticks(16, &stopped_one()).len(), 1);
    }

    #[test]
    fn several_crashes_are_listed_one_below_the_other_in_order() {
        let mut rig = Rig::race();
        rig.ticks(4, &[car("1", 0.0), car("44", 250.0), car("63", 250.0)]);
        rig.ticks(2, &[car("1", 0.0), car("44", 250.0), car("63", 250.0)]);
        let alerts = rig.ticks(
            4,
            &[car("1", 0.0), car("44", 0.0), car("63", 250.0)],
        );
        let numbers: Vec<&str> = alerts.iter().map(|a| a.number.as_str()).collect();
        assert_eq!(numbers, vec!["1", "44"]);
        assert_eq!(alerts[0].id, 1);
        assert_eq!(alerts[1].id, 2);
    }

    #[test]
    fn two_cars_in_the_same_measurement_come_out_in_number_order() {
        let mut rig = Rig::race();
        let alerts = rig.ticks(4, &[car("63", 0.0), car("44", 0.0), car("1", 0.0)]);
        let numbers: Vec<&str> = alerts.iter().map(|a| a.number.as_str()).collect();
        assert_eq!(numbers, vec!["1", "44", "63"]);
    }

    #[test]
    fn thresholds_depend_on_session_and_track() {
        assert_eq!(speed_limit("Race", "1"), 30.0);
        assert_eq!(speed_limit("Race", "2"), 30.0);
        assert_eq!(speed_limit("Race", "4"), 10.0);
        assert_eq!(speed_limit("Race", "6"), 10.0);
        assert_eq!(speed_limit("Race", "7"), 10.0);
        assert_eq!(speed_limit("Qualifying", "1"), 10.0);
        assert_eq!(speed_limit("Practice", "1"), 10.0);
        assert_eq!(speed_limit("", "1"), 10.0);
        assert_eq!(speed_limit(" race ", "1"), 30.0);

        // 20 km/u: in een race onder groen te langzaam, onder de safety car niet.
        let mut green = Rig::race();
        assert_eq!(green.ticks(4, &[car("1", 20.0)]).len(), 1);
        let mut sc = Rig::race();
        sc.track = "4";
        assert!(sc.ticks(20, &[car("1", 20.0)]).is_empty());
        let mut quali = Rig::new("Started", "Qualifying", "1");
        quali.ticks(45, &[car("1", 200.0)]);
        assert!(quali.ticks(20, &[car("1", 20.0)]).is_empty());
        assert_eq!(quali.ticks(4, &[car("1", 5.0)]).len(), 1);
    }

    #[test]
    fn the_same_measurement_twice_counts_once() {
        let mut rig = Rig::race();
        let s = state("Started", "Race", "1", "same", &stopped_one());
        for i in 0..20 {
            rig.det.update(&s, rig.now + i * STEP_MS);
        }
        assert!(rig.det.alerts().is_empty());
    }

    #[test]
    fn uses_the_newest_entry_by_time() {
        let mut rig = Rig::race();
        for i in 0..4 {
            let utc_old = format!("a{i}");
            let utc_new = format!("b{i}");
            let mut s = state("Started", "Race", "1", &utc_new, &stopped_one());
            let old = state("Started", "Race", "1", &utc_old, &[car("1", 250.0), car("44", 250.0)]);
            // Nieuwe regel staat eerst, oude erna: de nieuwste (hoogste Utc) telt.
            let mut entries = s["CarData"]["Entries"].as_array().unwrap().clone();
            entries.push(old["CarData"]["Entries"][0].clone());
            s["CarData"]["Entries"] = Value::Array(entries);
            rig.now += STEP_MS;
            rig.det.update(&s, rig.now);
        }
        // Per meting stond de oude regel (a) achter de nieuwe (b): b is de nieuwste.
        assert_eq!(rig.det.alerts().len(), 1);
    }

    #[test]
    fn channels_can_also_be_a_list() {
        let mut rig = Rig::race();
        for i in 0..4 {
            let s = json!({
                "DriverList": driver_list(&[car("1", 0.0)]),
                "CarData": { "Entries": [ { "Utc": format!("z{i}"),
                    "Cars": { "1": { "Channels": [10500, 0, 0, 5] } } } ] },
                "SessionStatus": { "Status": "Started" },
                "SessionInfo": { "Type": "Race" },
                "TrackStatus": { "Status": "1" }
            });
            rig.now += STEP_MS;
            rig.det.update(&s, rig.now);
        }
        assert_eq!(rig.det.alerts().len(), 1);
    }

    #[test]
    fn missing_data_gives_no_alert_and_no_panic() {
        let mut det = CrashDetector::default();
        for value in [
            Value::Null,
            json!({}),
            json!({ "SessionStatus": { "Status": "Started" } }),
            json!({ "SessionStatus": 5, "CarData": "kapot", "DriverList": [] }),
            json!({ "SessionStatus": { "Status": "Started" }, "CarData": { "Entries": 3 },
                    "DriverList": { "1": "x" } }),
            json!({ "SessionStatus": { "Status": "Started" },
                    "CarData": { "Entries": [ { "Cars": { "1": { "Channels": "x" } } } ] },
                    "DriverList": { "1": { "Tla": "VER" } } }),
        ] {
            for i in 0..60 {
                assert!(det.update(&value, 1_000 + i * STEP_MS).is_empty());
            }
        }
    }

    #[test]
    fn a_car_without_data_is_not_reported() {
        let mut rig = Rig::race();
        // Auto 1 ontbreekt in de autodata.
        assert!(rig.ticks(20, &[car("44", 250.0)]).is_empty());
    }

    #[test]
    fn names_fall_back_to_tla_and_number_and_colors_are_checked() {
        let mut rig = Rig::race();
        let alerts = rig.ticks(4, &[car("63", 0.0)]);
        assert_eq!(alerts[0].name, "RUS");
        assert_eq!(alerts[0].color, "#808080");

        assert_eq!(color_of("#abcdef"), "#ABCDEF");
        assert_eq!(color_of(" 3671c6 "), "#3671C6");
        assert_eq!(color_of("12345"), "#808080");
        assert_eq!(color_of("zzzzzz"), "#808080");
        assert_eq!(color_of(""), "#808080");
    }

    #[test]
    fn reset_forgets_everything() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        rig.det.reset();
        assert!(rig.det.alerts().is_empty());
        // Na een reset geldt de start-respijttijd opnieuw.
        assert!(rig.ticks(30, &stopped_one()).is_empty());
    }

    // ---------- herstart na een rode vlag ----------

    fn nums() -> Vec<&'static str> {
        vec!["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20"]
    }

    /// Een veld van 20 auto's; `speeds` bepaalt per nummer de snelheid.
    fn field(speed_of: impl Fn(usize) -> f64) -> Vec<Car> {
        nums().into_iter().enumerate().map(|(i, n)| car(n, speed_of(i))).collect()
    }

    fn red_flag_and_restart(rig: &mut Rig) {
        rig.status = "Aborted";
        rig.track = "5";
        rig.ticks(40, &field(|_| 0.0));
        rig.status = "Started";
        rig.track = "1";
    }

    /// Auto's die een voor een hun plek op de grid innemen: elke seconde komt er een tot stilstand.
    fn take_grid_places(rig: &mut Rig, alerts: &mut Vec<CrashAlert>) {
        for stopped in 0..=20usize {
            for _ in 0..4 {
                let cars = field(|i| if i < stopped { 0.0 } else { 140.0 });
                alerts.extend(rig.tick(&cars));
            }
        }
    }

    #[test]
    fn standing_restart_after_a_red_flag_gives_no_alerts_on_the_grid() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        let mut alerts = Vec::new();
        // Formatieronde: iedereen rijdt rond.
        for _ in 0..200 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        // Een tijd stilstaan op de grid, dan lichten uit.
        for _ in 0..80 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        for _ in 0..12 {
            alerts.extend(rig.tick(&field(|_| 90.0)));
        }
        assert!(alerts.is_empty(), "onterechte meldingen: {alerts:?}");
    }

    #[test]
    fn a_crash_after_the_standing_restart_is_reported_again() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        let mut alerts = Vec::new();
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        // Lichten uit, het veld rijdt weg.
        for _ in 0..60 {
            alerts.extend(rig.tick(&field(|_| 150.0)));
        }
        assert!(alerts.is_empty());
        // Een auto valt stil: nu wel een melding.
        let alerts = rig.ticks(4, &field(|i| if i == 3 { 0.0 } else { 150.0 }));
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].number, "4");
    }

    #[test]
    fn an_extra_formation_lap_arms_the_guard_again() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        let mut alerts = Vec::new();
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        // De wedstrijdleiding kondigt een extra formatieronde aan: de auto's rijden weer weg
        // (dat lijkt op lichten uit) en nemen daarna opnieuw hun plek in.
        rig.messages.push(json!({ "Utc": iso(rig.n), "Lap": 4, "Category": "Other",
                                  "Message": "EXTRA FORMATION LAP" }));
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        for _ in 0..80 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        for _ in 0..40 {
            alerts.extend(rig.tick(&field(|_| 0.0)));
        }
        for _ in 0..12 {
            alerts.extend(rig.tick(&field(|_| 90.0)));
        }
        assert!(alerts.is_empty(), "onterechte meldingen: {alerts:?}");
    }

    #[test]
    fn a_restart_message_alone_also_guards_the_grid() {
        // Geen rode vlag gezien (bijvoorbeeld de app startte net), maar de
        // wedstrijdleiding meldt een standing start.
        let mut rig = Rig::race();
        rig.messages.push(json!({ "Utc": iso(rig.n), "Lap": 3, "Category": "Other",
                                  "Message": "STANDING START" }));
        let mut alerts = Vec::new();
        for _ in 0..20 {
            alerts.extend(rig.tick(&field(|_| 140.0)));
        }
        take_grid_places(&mut rig, &mut alerts);
        assert!(alerts.is_empty(), "{alerts:?}");
    }

    #[test]
    fn messages_that_were_already_there_do_not_arm_the_guard() {
        let mut rig = Rig::race();
        // Een oud bericht (uren geleden) bij het opstarten.
        rig.det.reset();
        rig.messages.push(json!({ "Utc": "2026-08-23T11:00:00", "Lap": 3,
                                  "Message": "STANDING START" }));
        rig.ticks(45, &field(|_| 140.0));
        assert_eq!(rig.ticks(4, &field(|i| if i == 0 { 0.0 } else { 140.0 })).len(), 1);
    }

    #[test]
    fn a_recent_restart_message_at_startup_guards_for_a_while_only() {
        let mut rig = Rig::race();
        rig.det.reset();
        rig.messages.push(json!({ "Utc": iso(rig.n), "Lap": 3,
                                  "Message": "STANDING START" }));
        // Eerste 2,5 minuten (HISTORY_GUARD_MS): geen meldingen, ook niet voor een stilstaande auto.
        rig.ticks(45, &field(|_| 140.0));
        assert!(rig.ticks(20, &field(|i| if i == 0 { 0.0 } else { 140.0 })).is_empty());
        rig.ticks(600, &field(|_| 140.0));
        assert_eq!(rig.ticks(4, &field(|i| if i == 0 { 0.0 } else { 140.0 })).len(), 1);
    }

    #[test]
    fn mass_stop_is_a_safety_net_without_any_message() {
        // Het halve veld staat tegelijk stil (grid of rode vlag) zonder dat we iets wisten.
        let mut rig = Rig::race();
        let alerts = rig.ticks(40, &field(|_| 0.0));
        assert!(alerts.is_empty());
        rig.ticks(12, &field(|_| 100.0));
        assert!(rig.ticks(40, &field(|_| 100.0)).is_empty());
        assert_eq!(rig.ticks(4, &field(|i| if i == 5 { 0.0 } else { 100.0 })).len(), 1);
    }

    #[test]
    fn a_real_multi_car_crash_below_the_mass_stop_limit_is_still_reported() {
        let mut rig = Rig::race();
        let alerts = rig.ticks(4, &field(|i| if i < 4 { 0.0 } else { 200.0 }));
        assert_eq!(alerts.len(), 4);
    }

    #[test]
    fn without_a_grid_the_guard_expires_after_a_few_minutes() {
        let mut rig = Rig::race();
        red_flag_and_restart(&mut rig);
        // Een herstart zonder dat de grid zich vult (bijvoorbeeld terugspoelen midden in de race).
        assert!(rig.ticks(40, &field(|i| if i == 0 { 0.0 } else { 140.0 })).is_empty());
        rig.ticks(1000, &field(|_| 140.0));
        assert_eq!(rig.ticks(4, &field(|i| if i == 0 { 0.0 } else { 140.0 })).len(), 1);
    }

    #[test]
    fn rewinding_the_replay_starts_over() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // Terugspoelen: de meettijd springt een half uur terug.
        rig.now += STEP_MS;
        let s = state("Started", "Race", "1", "2026-08-23T14:30:00.000Z", &stopped_one());
        assert!(rig.det.update(&s, rig.now).is_empty());
    }

    #[test]
    fn small_steps_in_time_are_not_a_seek() {
        let mut rig = Rig::race();
        rig.ticks(4, &stopped_one());
        assert_eq!(rig.det.alerts().len(), 1);
        // 8 seconden verder (bijvoorbeeld versneld afspelen): geen reset, melding blijft.
        let start = rig.n;
        rig.now += STEP_MS;
        let s = state("Started", "Race", "1", &iso(start + 32), &stopped_one());
        assert_eq!(rig.det.update(&s, rig.now).len(), 1);
    }

    #[test]
    fn restart_messages_are_recognised() {
        let m = |t: &str| RaceControlMessage {
            utc: String::new(), lap: None, category: String::new(), sub_category: None, message: t.to_string(),
            flag: None, scope: None, sector: None,
        };
        for text in ["STANDING START", "EXTRA FORMATION LAP", "RACE WILL RESUME AT 15:33",
                     "standing start", "RESTART"] {
            assert!(is_restart_message(&m(text)), "{text}");
        }
        for text in ["YELLOW IN TRACK SECTOR 13", "SAFETY CAR LIGHTS ON", "TRACK CLEAR", ""] {
            assert!(!is_restart_message(&m(text)), "{text}");
        }
    }

    #[test]
    fn times_are_parsed_to_seconds() {
        assert_eq!(utc_seconds("1970-01-01T00:00:00"), Some(0.0));
        assert_eq!(utc_seconds("1970-01-02T00:00:01Z"), Some(86_401.0));
        assert_eq!(utc_seconds("2026-08-23T15:33:47"), Some(1_787_499_227.0));
        assert_eq!(utc_seconds("2026-08-23T15:33:47.250Z"), Some(1_787_499_227.25));
        // Verschil over middernacht en maandgrens.
        let a = utc_seconds("2026-02-28T23:59:59").unwrap();
        let b = utc_seconds("2026-03-01T00:00:01").unwrap();
        assert_eq!(b - a, 2.0);
        let c = utc_seconds("2028-02-28T23:59:59").unwrap();
        let d = utc_seconds("2028-03-01T00:00:01").unwrap();
        assert_eq!(d - c, 2.0 + 86_400.0); // 2028 is a leap year
        for bad in ["", "kapot", "2026-08-23", "2026-13-01T00:00:00", "2026-08-23T15:33", "x-y-zT1:2:3"] {
            assert_eq!(utc_seconds(bad), None, "{bad}");
        }
    }

    fn at_positions(utc: &str, cars: &[(&str, i32, i32)]) -> CarPositions {
        CarPositions {
            at: utc_millis(utc).unwrap(),
            cars: cars.iter().map(|&(n, x, y)| CarPosition { number: n.into(), x, y }).collect(),
        }
    }

    /// Eén seconde: vier metingen en één keer de posities.
    fn second(rig: &mut Rig, cars: &[Car], places: &[(&str, i32, i32)]) -> Vec<CrashAlert> {
        rig.det.note_positions(&at_positions(&iso(rig.n + 1), places));
        rig.ticks(4, cars)
    }

    /// Een auto met een snelheid en toerental die per meting verschillen, zoals tijdens het rijden.
    fn driving(num: &'static str, n: u32) -> Car {
        Car { rpm: 9_000.0 + f64::from(n % 7) * 100.0, ..car(num, 200.0 + f64::from(n % 5)) }
    }

    /// Bearman, Japan 2026 (OpenF1): vanaf 05:47:50 staat de auto stil, maar tot 05:48:25
    /// blijft de telemetrie hangen op 93 km/u en 9843 toeren.
    fn hanging_crash() -> (Rig, Vec<u32>) {
        hanging_crash_with(|_, _| {})
    }

    /// Hetzelfde, met iets dat elke seconde kan gebeuren (een vlag).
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
        // De melding blijft staan: 93 km/u is geen wegrijden.
        assert_eq!(reported.len() as u32, 21 - reported[0]);
        // Als de telemetrie alsnog op 0 springt, komt er geen tweede melding.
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
        // Zoals bij Bearman: de vlag komt vier seconden na de klap.
        let (_, reported) = hanging_crash_with(|rig, s| {
            if s == 5 {
                let message = yellow(rig);
                rig.messages.push(message);
            }
        });
        assert_eq!(reported[0], 5);
        // Ook als alleen de baanstatus verandert.
        let (_, reported) = hanging_crash_with(|rig, s| if s == 4 { rig.track = "2" });
        assert_eq!(reported[0], 4);
        // Kwam de vlag al eerder, dan is een korte stilstand genoeg.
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
        // Sainz, Oostenrijk 2026: 188 km/u bleef staan en de positie dreef 2,3 m/s weg.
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
        // Groot-Brittannië 2026: drie auto's vielen tegelijk drie seconden weg, vlak bij een gele vlag.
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
                .map(|(i, n)| if lost && i < 3 { Car { rpm: 11_000.0, ..car(n, 310.0) } } else { driving(n, s + i as u32) })
                .collect();
            let places: Vec<_> = cars.iter().enumerate()
                .map(|(i, c)| (c.num, if i < 3 { x } else { s as i32 * 600 }, 0)).collect();
            assert!(second(&mut rig, &cars, &places).is_empty(), "{s}");
        }
    }

    #[test]
    fn a_hanging_position_or_hanging_telemetry_alone_is_no_crash() {
        let mut rig = Rig::race();
        for s in 0..30 {
            // 1: de positie hangt maar de telemetrie leeft. 44: andersom.
            let cars = [driving("1", s), car("44", 250.0)];
            let places = [("1", 100, 100), ("44", s as i32 * 600, 0)];
            assert!(second(&mut rig, &cars, &places).is_empty());
        }
    }

    /// Gasly, Australië 2026: elke paar ronden viel het hele signaal een paar seconden weg.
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
            // De eerste posities na de sprong komen pas na de eerste metingen.
            assert!(second(&mut rig, &cars, &[("1", -11936, 2475), ("44", s as i32 * 600, 0)]).is_empty());
        }
    }

    #[test]
    fn serializes_for_the_frontend() {
        let alert = CrashAlert {
            id: 3,
            number: "1".into(),
            name: "Max VERSTAPPEN".into(),
            tla: "VER".into(),
            color: "#3671C6".into(),
        };
        assert_eq!(
            serde_json::to_value(&alert).unwrap(),
            json!({ "id": 3, "number": "1", "name": "Max VERSTAPPEN",
                    "tla": "VER", "color": "#3671C6" })
        );
    }
}
