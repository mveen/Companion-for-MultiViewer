//! Eén centrale verbinding met MultiViewer. Alle vensters krijgen hun gegevens
//! via events van hier; ze doen zelf geen netwerkverzoeken.
//!
//! Dit bestand kent Tauri niet: events gaan via `EventSink`. Daardoor kan de
//! hele verbindingslogica met een gewone `cargo test` worden gecontroleerd.

use crate::graphql::{self, CLOCK, OLD_CLOCK};
use crate::contract::{self, Issue};
use crate::crash::{CrashAlert, CrashConfig, CrashDetector};
use crate::model::{
    backoff, circuit_ref, displayable_messages, marshal_sector_count, parse_snapshot,
    sector_overview, session_remaining, CircuitRef, ConnectionState, MessageTracker, SectorOverview, Snapshot, TrackState,
};
use crate::sync::TrackHint;
use crate::profiles::{session_type, SessionType};
use crate::quali::{Quali, QualiTracker};
use crate::pits::{PitBoard, PitLog};
use crate::timing::{Field, LapTracker, Moment, MomentLog, parse_field};
use crate::laps::{LapMemory, LapRecord};
use crate::openf1;
use crate::tyres::{self, TyreBoard};
use crate::weekend::{self, WeekendBoard};
use crate::weekend_fetch;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_URL: &str = "http://127.0.0.1:10101/api/graphql";
/// Elke 250 ms. De crashdetectie telt nieuwe `CarData`-metingen, niet deze verzoeken.
pub const POLL_INTERVAL: Duration = Duration::from_millis(250);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
/// Zo lang moeten fouten aanhouden voordat een bestaande verbinding als verbroken geldt.
/// Eén haperend antwoord mag de crashmeldingen en de herstartbewaker niet wissen.
const OUTAGE_GRACE: Duration = Duration::from_secs(3);
/// Baandata van MultiViewer zelf (zelfde bron als FastF1 gebruikt). Eén verzoek per baan.
const DEFAULT_CIRCUIT_URL: &str = "https://api.multiviewer.app/api/v1/circuits";
const CIRCUIT_TIMEOUT: Duration = Duration::from_secs(10);
/// Na een mislukte poging pas na deze tijd opnieuw proberen.
const CIRCUIT_RETRY: Duration = Duration::from_secs(30);
/// Wat we van MultiViewer vragen. `TimingStats` (beste sectortijden, voor het
/// kwalificatie-afvalbord) en de spelerklok zijn extra: geeft een vraag fouten,
/// dan proberen we de volgende, zodat de rest gewoon blijft werken.
const TOPICS: &str = "TrackStatus SessionStatus SessionInfo \
     RaceControlMessages DriverList TimingData TimingAppData LapCount ExtrapolatedClock";
/// Snelheden van alle auto's: groot, en alleen nodig voor de crashdetectie.
/// Zonder zichtbare overlay vragen we het niet.
const CAR_DATA: &str = " CarData";
const CLOCK_FIELDS: &str = "{ paused systemTime trackTime }";

/// Vanaf deze vraag ontbreken de beste sectortijden, en vanaf deze ook de klok.
const WITHOUT_STATS: usize = 2;
const WITHOUT_CLOCK: usize = 4;

fn queries(active: bool) -> [String; 5] {
    let cars = if active { CAR_DATA } else { "" };
    [
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} TimingStats }} {CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} TimingStats }} {OLD_CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} }} {CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} }} {OLD_CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} }} }}"),
    ]
}

/// Zonder zichtbare overlay: zo vaak vragen we MultiViewer nog (verbindingsstatus,
/// soort sessie voor het automatisch openen, rijderslijst in de instellingen).
pub const IDLE_INTERVAL: Duration = Duration::from_secs(2);

/// Of er een overlay zichtbaar is. Zo niet, dan vraagt Companion MultiViewer veel
/// minder vaak en zonder `CarData`, om de accu te sparen.
pub struct Demand {
    /// Kijkt of er nu een overlay zichtbaar is.
    pub visible: Box<dyn Fn() -> bool + Send + Sync>,
    /// Een seintje als er een overlay open gaat: dan meteen weer op volle snelheid.
    pub wake: Arc<Notify>,
    /// Tussenpoos zonder zichtbare overlay.
    pub idle_interval: Duration,
}

/// Wat alleen de echte app meegeeft: de beeldtijd van de leider en of er een overlay open is.
#[derive(Default)]
struct Extras {
    hint: Option<TrackHint>,
    demand: Option<Demand>,
}

impl Demand {
    /// Zo vaak kijken we opnieuw, ook zonder seintje (vangnet).
    const RECHECK: Duration = Duration::from_secs(2);
}

/// Pitstoptijden van F1 zelf. Niet elke versie van MultiViewer kent deze
/// onderdelen; een onbekend onderdeel geeft een fout, dus vragen we ze apart.
const PIT_TOPICS: [&str; 2] = ["PitLaneTimeCollection", "PitStopSeries"];
const PIT_TOPICS_EVERY: Duration = Duration::from_secs(2);
/// Na een fout pas na deze tijd opnieuw vragen.
const PIT_TOPICS_RETRY: Duration = Duration::from_secs(60);

/// Haalt de losse pitstoponderdelen op, hoogstens elke twee seconden.
#[derive(Default)]
struct PitTopics {
    values: HashMap<&'static str, Value>,
    blocked: HashMap<&'static str, Instant>,
    last: Option<Instant>,
}

impl PitTopics {
    async fn refresh(&mut self, http: &reqwest::Client, url: &str) {
        if self.last.is_some_and(|at| at.elapsed() < PIT_TOPICS_EVERY) {
            return;
        }
        self.last = Some(Instant::now());
        for topic in PIT_TOPICS {
            if self.blocked.get(topic).is_some_and(|at| at.elapsed() < PIT_TOPICS_RETRY) {
                continue;
            }
            let query = format!("{{ f1LiveTimingState {{ {topic} }} }}");
            match request(http, url, &query).await {
                Ok(body) if body.get("errors").is_none() => {
                    self.blocked.remove(topic);
                    match body.pointer(&format!("/data/f1LiveTimingState/{topic}")) {
                        Some(v) if !v.is_null() => {
                            self.values.insert(topic, v.clone());
                        }
                        _ => {
                            self.values.remove(topic);
                        }
                    }
                }
                _ => {
                    self.blocked.insert(topic, Instant::now());
                    self.values.remove(topic);
                }
            }
        }
    }

    /// Voegt de laatst bekende waarden toe aan de toestand.
    fn merge_into(&self, state: &mut Value) {
        if let Some(object) = state.as_object_mut() {
            for (topic, value) in &self.values {
                object.insert((*topic).to_string(), value.clone());
            }
        }
    }
}

/// Waar events naartoe gaan (in de app: de vensters).
pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: &str, payload: Value);
}

/// Laatst bekende toestand, zodat een nieuw venster direct iets kan tonen.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    pub connection: Option<ConnectionState>,
    pub snapshot: Option<Snapshot>,
    pub sectors: Option<SectorOverview>,
    pub crashes: Vec<CrashAlert>,
    /// Resterende sessietijd in seconden.
    pub remaining: Option<u32>,
    /// F1-sleutel van de baan van de laatst geziene sessie (voor de regenradar).
    /// Blijft staan als de sessie stopt: het weer is er dan nog steeds.
    pub circuit: Option<u32>,
    pub field: Option<Field>,
    pub moments: Vec<Moment>,
    /// Alleen tijdens de kwalificatie.
    pub quali: Option<Quali>,
    pub pits: Option<PitBoard>,
    /// Bandenslijtage per coureur (venster "Tyre wear" en "My driver").
    pub tyres: Option<TyreBoard>,
    /// Long runs uit de trainingen en bandensets van het weekend (venster "Long runs" en "My driver").
    pub weekend: Option<WeekendBoard>,
    /// Soort sessie (voor het automatisch openen van een vensterprofiel). Blijft staan
    /// als de sessie stopt, zodat het profiel niet opnieuw opent bij dezelfde sessie.
    pub session_type: Option<SessionType>,
    /// Onderdelen die MultiViewer niet (meer) zoals verwacht levert; zie `contract`.
    pub data_issues: Vec<Issue>,
}

pub type SharedState = Arc<Mutex<Shared>>;

fn to_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Haalt `f1LiveTimingState` op, met `liveTimingClock` erin gevoegd.
/// `working`: de eerste vraag die MultiViewer zonder fouten beantwoordde; daar
/// beginnen we de volgende keer.
async fn fetch(http: &reqwest::Client, url: &str, working: &mut usize, active: bool) -> Result<Value, String> {
    let queries = queries(active);
    let start = (*working).min(queries.len() - 1);
    let mut body = Value::Null;
    for (i, query) in queries.iter().enumerate().skip(start) {
        body = request(http, url, query).await?;
        if body.get("errors").is_none() {
            *working = i;
            break;
        }
    }
    if let Some(errors) = body.get("errors") {
        // Volgende keer weer alles proberen: misschien was het een tijdelijke fout.
        *working = 0;
        return Err(format!("GraphQL: {errors}"));
    }
    let mut state = body
        .pointer("/data/f1LiveTimingState")
        .cloned()
        .unwrap_or(Value::Null);
    if let (Some(object), Some(clock)) = (state.as_object_mut(), body.pointer("/data/liveTimingClock")) {
        object.insert("liveTimingClock".to_string(), clock.clone());
    }
    Ok(state)
}

async fn request(http: &reqwest::Client, url: &str, query: &str) -> Result<Value, String> {
    let response = http
        .post(url)
        .json(&json!({ "query": query }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    graphql::read(response).await
}

/// Verstuurt alleen een event als er echt iets veranderd is.
/// Geeft true terug als de verbindingstoestand veranderde.
fn set_connection<S: EventSink>(
    sink: &S,
    shared: &SharedState,
    connection: ConnectionState,
) -> bool {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.connection.as_ref() == Some(&connection) {
        return false;
    }
    sink.emit("connection", to_json(&connection));
    state.connection = Some(connection);
    true
}

fn set_snapshot<S: EventSink>(sink: &S, shared: &SharedState, snapshot: Option<Snapshot>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.snapshot != snapshot {
        sink.emit("snapshot", to_json(&snapshot));
        state.snapshot = snapshot;
    }
}

fn set_sectors<S: EventSink>(sink: &S, shared: &SharedState, sectors: Option<SectorOverview>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.sectors != sectors {
        sink.emit("sectors", to_json(&sectors));
        state.sectors = sectors;
    }
}

fn set_crashes<S: EventSink>(sink: &S, shared: &SharedState, crashes: Vec<CrashAlert>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.crashes != crashes {
        sink.emit("crashes", to_json(&crashes));
        state.crashes = crashes;
    }
}

fn set_remaining<S: EventSink>(sink: &S, shared: &SharedState, remaining: Option<u32>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.remaining != remaining {
        sink.emit("remaining", to_json(&remaining));
        state.remaining = remaining;
    }
}

fn set_field<S: EventSink>(sink: &S, shared: &SharedState, field: Option<Field>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.field != field {
        sink.emit("field", to_json(&field));
        state.field = field;
    }
}

fn set_moments<S: EventSink>(sink: &S, shared: &SharedState, moments: &[Moment]) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.moments != moments {
        sink.emit("moments", to_json(&moments));
        state.moments = moments.to_vec();
    }
}

fn set_quali<S: EventSink>(sink: &S, shared: &SharedState, quali: Option<Quali>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.quali != quali {
        sink.emit("quali", to_json(&quali));
        state.quali = quali;
    }
}

fn set_pits<S: EventSink>(sink: &S, shared: &SharedState, pits: PitBoard) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.pits.as_ref() != Some(&pits) {
        sink.emit("pits", to_json(&pits));
        state.pits = Some(pits);
    }
}

fn set_tyres<S: EventSink>(sink: &S, shared: &SharedState, tyres: Option<TyreBoard>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.tyres != tyres {
        sink.emit("tyres", to_json(&tyres));
        state.tyres = tyres;
    }
}

fn set_weekend<S: EventSink>(sink: &S, shared: &SharedState, weekend: Option<WeekendBoard>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.weekend != weekend {
        sink.emit("weekend", to_json(&weekend));
        state.weekend = weekend;
    }
}

/// Nummer van het weekend en van de sessie, naam en begin (ms, UTC) uit `SessionInfo`.
fn session_keys(state: &Value) -> Option<(u64, u64, String, Option<i64>)> {
    let info = state.get("SessionInfo")?;
    let num = |v: Option<&Value>| match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    let meeting = num(info.pointer("/Meeting/Key"))?;
    let session = num(info.get("Key"))?;
    let name = info.get("Name").and_then(Value::as_str).unwrap_or("").to_string();
    let offset = info.get("GmtOffset").and_then(Value::as_str).unwrap_or("00:00:00");
    let start = info.get("StartDate").and_then(Value::as_str).and_then(|d| openf1::local_to_utc_ms(d, offset));
    Some((meeting, session, name, start))
}

/// Het weekendbord: eerdere sessies uit het archief, de sessie van nu uit het rondegeheugen.
fn weekend_board(store: &weekend::Store, state: &Value, field: &crate::timing::Field, memory: &LapMemory) -> Option<WeekendBoard> {
    let (_, key, name, start_ms) = session_keys(state)?;
    let cars = field
        .cars
        .iter()
        .map(|c| weekend::NowCar {
            number: c.number.clone(),
            stints: crate::laps::stints(state, &c.number),
            in_pit: c.in_pit,
            driver: weekend::Driver {
                tla: c.tla.clone(),
                name: c.name.clone(),
                team: c.team.clone(),
                colour: c.colour.trim_start_matches('#').to_string(),
            },
        })
        .collect();
    let now = weekend::Now { key, name, start_ms, memory, cars };
    Some(weekend::board(store, Some(&now), tyres::FUEL_S_PER_LAP, epoch_ms() as i64))
}

/// Na een mislukte of lege vraag aan het archief pas na deze tijd opnieuw.
const ARCHIVE_RETRY: Duration = Duration::from_secs(10 * 60);

/// Ontbrekende ronden uit het archief van OpenF1 (alleen bij replays), op de achtergrond.
#[derive(Default)]
struct Archive {
    /// Sessie waarvoor het archief al gelezen is.
    done: Option<String>,
    in_flight: bool,
    last_attempt: Option<(String, Instant)>,
    /// Klaar om in het rondegeheugen te zetten: sessie en ronden.
    ready: Option<(String, Vec<(String, LapRecord)>)>,
}

type SharedArchive = Arc<Mutex<Archive>>;

/// Adres van OpenF1: `COMPANION_OPENF1_URL` of het standaardadres.
fn openf1_base_url() -> String {
    std::env::var("COMPANION_OPENF1_URL").unwrap_or_else(|_| openf1::DEFAULT_URL.to_string())
}

/// Vraagt het archief als er ronden ontbreken, het een replay is en de sessie nog
/// niet gelezen is. Zet klaarstaande ronden in het geheugen.
fn fill_from_archive(archive: &SharedArchive, http: &reqwest::Client, base: &str, state: &Value, memory: &mut LapMemory, active: bool) {
    let Some(session) = memory.session().map(str::to_string) else { return };
    let mut a = archive.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((for_session, records)) = a.ready.take() {
        memory.merge_archive(&for_session, records);
    }
    if !active || a.in_flight || a.done.as_deref() == Some(session.as_str()) || !memory.has_gaps() {
        return;
    }
    if !openf1::archive_ready(state, epoch_ms() as i64) {
        return;
    }
    if let Some((last, at)) = &a.last_attempt
        && *last == session
        && at.elapsed() < ARCHIVE_RETRY
    {
        return;
    }
    let Some(wanted) = openf1::session_ref(state) else { return };
    a.in_flight = true;
    a.last_attempt = Some((session.clone(), Instant::now()));
    drop(a);
    let (archive, http, base) = (archive.clone(), http.clone(), base.to_string());
    tokio::spawn(async move {
        let result = openf1::fetch(&http, &base, &wanted).await;
        let mut a = archive.lock().unwrap_or_else(|e| e.into_inner());
        a.in_flight = false;
        match result {
            Ok(records) if !records.is_empty() => {
                a.done = Some(session.clone());
                a.ready = Some((session, records));
            }
            Ok(_) => eprintln!("[companion] OpenF1 has no laps for this session yet"),
            Err(reason) => eprintln!("[companion] cannot get laps from OpenF1: {reason}"),
        }
    });
}

/// Zo vaak gaat het veld hooguit naar de vensters (gaten veranderen voortdurend).
const FIELD_EVERY: Duration = Duration::from_millis(500);

fn set_circuit<S: EventSink>(sink: &S, shared: &SharedState, circuit: u32) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.circuit != Some(circuit) {
        sink.emit("circuit", to_json(&circuit));
        state.circuit = Some(circuit);
    }
}

fn set_session_type<S: EventSink>(sink: &S, shared: &SharedState, session: SessionType) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.session_type.as_ref() != Some(&session) {
        sink.emit("sessionType", to_json(&session));
        state.session_type = Some(session);
    }
}

fn set_data_issues<S: EventSink>(sink: &S, shared: &SharedState, issues: Vec<Issue>) {
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if state.data_issues != issues {
        if !issues.is_empty() {
            eprintln!("[companion] MultiViewer data not as expected: {issues:?}");
        }
        sink.emit("dataIssues", to_json(&issues));
        state.data_issues = issues;
    }
}

/// Wat er in deze meting ontbreekt, inclusief vragen die MultiViewer weigerde.
/// `active`: zonder zichtbare overlay vragen we geen `CarData`, dus ontbreekt die terecht.
fn current_issues(state: &Value, working_query: usize, active: bool) -> Vec<Issue> {
    if !contract::has_session(state) {
        return Vec::new();
    }
    let mut issues = contract::check(state);
    if !active {
        issues.retain(|i| *i != Issue::CarData);
    }
    if working_query >= WITHOUT_STATS {
        issues.push(Issue::TimingStats);
    }
    if working_query >= WITHOUT_CLOCK {
        issues.push(Issue::Clock);
    }
    issues
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Aantal marshalsectoren per baan, eenmaal opgehaald en daarna onthouden.
#[derive(Default)]
struct CircuitCache {
    known: HashMap<CircuitRef, u32>,
    in_flight: Option<CircuitRef>,
    last_attempt: Option<(CircuitRef, Instant)>,
}

type SharedCircuits = Arc<Mutex<CircuitCache>>;

async fn fetch_sector_count(
    http: &reqwest::Client,
    base: &str,
    circuit: CircuitRef,
) -> Result<u32, String> {
    let url = format!("{}/{}/{}", base.trim_end_matches('/'), circuit.key, circuit.year);
    let response = http.get(&url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
    marshal_sector_count(&body).ok_or_else(|| "no marshal sectors in the answer".to_string())
}

/// Haalt de sectorlijst van de baan op de achtergrond op als die nog niet bekend is.
/// Blokkeert de 250 ms-meting niet; bij een fout wordt na 30 s opnieuw geprobeerd.
fn ensure_circuit(cache: &SharedCircuits, http: &reqwest::Client, base: &str, wanted: CircuitRef) {
    {
        let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
        if c.known.contains_key(&wanted) || c.in_flight.is_some() {
            return;
        }
        if let Some((last, at)) = c.last_attempt
            && last == wanted && at.elapsed() < CIRCUIT_RETRY {
                return;
            }
        c.in_flight = Some(wanted);
        c.last_attempt = Some((wanted, Instant::now()));
    }
    let (cache, http, base) = (cache.clone(), http.clone(), base.to_string());
    tokio::spawn(async move {
        let result = fetch_sector_count(&http, &base, wanted).await;
        let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
        c.in_flight = None;
        match result {
            Ok(count) => {
                c.known.insert(wanted, count);
            }
            Err(reason) => eprintln!(
                "[companion] cannot get sectors for circuit {} ({}): {reason}",
                wanted.key, wanted.year
            ),
        }
    });
}

/// Start de verbinding met het adres uit `COMPANION_MV_URL`, of het standaardadres.
/// `hint` geeft de baantijd volgens de leidende speler (zie `sync::TrackHint`).
/// `demand` zegt of er een overlay zichtbaar is (zie `Demand`).
pub async fn run<S: EventSink>(sink: S, shared: SharedState, hint: TrackHint, demand: Demand) {
    run_inner(sink, shared, url(), POLL_INTERVAL, CrashConfig::default(), circuit_base_url(), Extras { hint: Some(hint), demand: Some(demand) }).await
}

/// Zoals `run_with_config`, maar vraagt minder als `demand` geen zichtbare overlay ziet (voor tests).
pub async fn run_with_demand<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
    demand: Demand,
) {
    run_inner(sink, shared, url, poll_interval, crash_config, circuit_base_url(), Extras { hint: None, demand: Some(demand) }).await
}

/// Adres van MultiViewer: `COMPANION_MV_URL` of het standaardadres.
pub fn url() -> String {
    std::env::var("COMPANION_MV_URL").unwrap_or_else(|_| DEFAULT_URL.to_string())
}

pub async fn run_with_url<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
) {
    run_with_config(sink, shared, url, poll_interval, CrashConfig::default()).await
}

/// Adres van de baandata: `COMPANION_CIRCUIT_URL` of het standaardadres.
fn circuit_base_url() -> String {
    std::env::var("COMPANION_CIRCUIT_URL").unwrap_or_else(|_| DEFAULT_CIRCUIT_URL.to_string())
}

/// Zoals `run_with_url`, met eigen instellingen voor de crashdetectie (voor tests).
pub async fn run_with_config<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
) {
    run_with_circuits(sink, shared, url, poll_interval, crash_config, circuit_base_url()).await
}

/// Zoals `run_with_config`, met een eigen adres voor de baandata (voor tests).
pub async fn run_with_circuits<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
    circuit_url: String,
) {
    run_inner(sink, shared, url, poll_interval, crash_config, circuit_url, Extras::default()).await
}

async fn run_inner<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
    circuit_url: String,
    extras: Extras,
) {
    let Extras { hint, demand } = extras;
    let circuits: SharedCircuits = Arc::default();
    let circuit_http = reqwest::Client::builder()
        .timeout(CIRCUIT_TIMEOUT)
        .build()
        .expect("http-client voor baandata kon niet worden aangemaakt");
    let mut detector = CrashDetector::new(crash_config);
    let started_at = Instant::now();
    let http = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .expect("http-client kon niet worden aangemaakt");
    let mut failures: u32 = 0;
    let mut tracker = MessageTracker::default();
    let mut failing_since: Option<Instant> = None;
    let mut laps = LapTracker::default();
    let mut moments = MomentLog::default();
    let mut passes = crate::passes::PassTracker::default();
    let mut field_sent: Option<Instant> = None;
    let mut quali = QualiTracker::default();
    let mut working_query = 0;
    let mut pit_log = PitLog::default();
    let mut pit_topics = PitTopics::default();
    let mut pits_sent: Option<Instant> = None;
    // Ronden van deze sessie; blijft bij sprongen in de tijd (zie `laps`).
    let mut lap_memory = LapMemory::default();
    let archive: SharedArchive = Arc::default();
    let archive_http = reqwest::Client::builder()
        .timeout(openf1::TIMEOUT)
        .build()
        .expect("http-client voor OpenF1 kon niet worden aangemaakt");
    let archive_url = openf1_base_url();
    let weekend_state: weekend_fetch::SharedWeekend = Arc::default();
    let mut contract_watch = contract::Watch::default();
    // Na een sprong door Companion beginnen alle vensters opnieuw.
    let mut jumps_seen = hint.as_ref().map_or(0, TrackHint::jumps);
    // Zonder `demand` (tests) altijd op volle snelheid.
    let mut active = true;
    let mut checked: Option<Instant> = None;

    loop {
        if let Some(d) = &demand
            && checked.is_none_or(|at| at.elapsed() >= Demand::RECHECK)
        {
            let now_active = (d.visible)();
            if now_active && !active {
                // Er ontbreken metingen: de crashdetectie begint opnieuw.
                detector.reset();
            }
            active = now_active;
            checked = Some(Instant::now());
        }
        let interval = match &demand {
            Some(d) if !active => d.idle_interval,
            _ => poll_interval,
        };
        let wait = match fetch(&http, &url, &mut working_query, active).await {
            Ok(mut state) => {
                failures = 0;
                failing_since = None;
                let issues = current_issues(&state, working_query, active);
                set_data_issues(&sink, &shared, contract_watch.update(Instant::now(), &issues));
                match parse_snapshot(&state) {
                    Some(snapshot) => {
                        let neutralised = matches!(
                            snapshot.track,
                            TrackState::SafetyCar
                                | TrackState::Red
                                | TrackState::VirtualSafetyCar
                                | TrackState::VirtualSafetyCarEnding
                        );
                        let track_state = snapshot.track;
                        let underway = snapshot.underway();
                        set_connection(&sink, &shared, ConnectionState::Connected);
                        set_snapshot(&sink, &shared, Some(snapshot));
                        let jumps = hint.as_ref().map_or(0, TrackHint::jumps);
                        if jumps != jumps_seen {
                            jumps_seen = jumps;
                            // Het race control-bericht laat oude berichten niet opnieuw zien.
                            tracker.reset();
                            detector.reset();
                            laps.reset();
                            passes.reset();
                            quali.reset();
                            pit_log.reset();
                            set_crashes(&sink, &shared, Vec::new());
                            field_sent = None;
                            pits_sent = None;
                        }
                        // Elk nieuw bericht gaat apart naar het race control-venster.
                        for message in tracker.update(&displayable_messages(&state)) {
                            sink.emit("raceControl", to_json(&message));
                        }
                        let mut overview = sector_overview(&state);
                        if let Some(circuit) = circuit_ref(&state) {
                            set_circuit(&sink, &shared, circuit.key);
                            ensure_circuit(&circuits, &circuit_http, &circuit_url, circuit);
                            let cache = circuits.lock().unwrap_or_else(|e| e.into_inner());
                            overview.total = cache.known.get(&circuit).copied();
                        }
                        set_sectors(&sink, &shared, Some(overview));
                        if let Some(session) = session_type(&state) {
                            set_session_type(&sink, &shared, session);
                        }
                        set_remaining(&sink, &shared, session_remaining(&state, epoch_ms()));
                        let now_ms = started_at.elapsed().as_millis() as u64;
                        // Zonder zichtbare overlay geen `CarData`, dus ook geen crashdetectie.
                        let crashes = if active { detector.update(&state, now_ms) } else { Vec::new() };
                        let mut field = parse_field(&state);
                        laps.update(&mut field, neutralised);
                        lap_memory.update(&state, track_state);
                        fill_from_archive(&archive, &archive_http, &archive_url, &state, &mut lap_memory, active);
                        // Liefst de beeldtijd van de leider: de klok kan na een sprong blijven hangen.
                        let track = hint.as_ref().and_then(TrackHint::now).or_else(|| {
                            state.get("liveTimingClock").and_then(|c| crate::sync::track_now(c, epoch_ms()))
                        });
                        crate::away::note_track(track);
                        let overtakes = passes.update(&field, underway, neutralised, track);
                        // Elke meting, want de afvalbord-tracker moet elke sectortijd zien.
                        let qualifying = quali.update(&state, track);
                        crate::lap_log::write(&quali.take_log());
                        if field_sent.is_none_or(|at| at.elapsed() >= FIELD_EVERY) {
                            let board = tyres::board(&state, &field, &lap_memory, tyres::FUEL_S_PER_LAP);
                            set_tyres(&sink, &shared, Some(board));
                            if let Some((meeting, session, _, _)) = session_keys(&state) {
                                weekend_fetch::tick(&weekend_state, &archive_http, &archive_url, meeting, session,
                                    epoch_ms() as i64, active);
                            }
                            let week = {
                                let w = weekend_state.lock().unwrap_or_else(|e| e.into_inner());
                                weekend_board(&w.store, &state, &field, &lap_memory)
                            };
                            set_weekend(&sink, &shared, week);
                            set_field(&sink, &shared, Some(field));
                            set_quali(&sink, &shared, qualifying);
                            field_sent = Some(Instant::now());
                        }
                        moments.update(&state, &crashes, track);
                        for pass in overtakes {
                            moments.add(pass);
                        }
                        // Alleen tot het getoonde moment, zodat terugspoelen klopt.
                        set_moments(&sink, &shared, &moments.visible(&state, track));
                        if active {
                            pit_topics.refresh(&http, &url).await;
                        }
                        pit_topics.merge_into(&mut state);
                        let board = pit_log.update(&state, track, neutralised);
                        if pits_sent.is_none_or(|at| at.elapsed() >= FIELD_EVERY) {
                            set_pits(&sink, &shared, board);
                            pits_sent = Some(Instant::now());
                        }
                        set_crashes(&sink, &shared, crashes);
                    }
                    None => {
                        // Eén keer per wijziging loggen wat MultiViewer echt antwoordde.
                        if set_connection(&sink, &shared, ConnectionState::WaitingForSession) {
                            let raw = state.to_string();
                            let short: String = raw.chars().take(300).collect();
                            eprintln!(
                                "[companion] no usable session data; MultiViewer returned: {short}"
                            );
                        }
                        set_snapshot(&sink, &shared, None);
                        tracker.reset();
                        set_sectors(&sink, &shared, None);
                        set_remaining(&sink, &shared, None);
                        detector.reset();
                        set_crashes(&sink, &shared, Vec::new());
                        // De momentenlijst blijft: bij dezelfde sessie is ze nog geldig.
                        laps.reset();
                        passes.reset();
                        set_field(&sink, &shared, None);
                        set_tyres(&sink, &shared, None);
                        set_weekend(&sink, &shared, None);
                        quali.reset();
                        set_quali(&sink, &shared, None);
                    }
                }
                interval
            }
            Err(reason) => {
                let since = *failing_since.get_or_insert_with(Instant::now);
                let had_connection = matches!(
                    shared.lock().unwrap_or_else(|e| e.into_inner()).connection,
                    Some(ConnectionState::Connected | ConnectionState::WaitingForSession)
                );
                if had_connection && since.elapsed() < OUTAGE_GRACE {
                    // Even niets veranderen en snel opnieuw proberen.
                    interval
                } else {
                    set_remaining(&sink, &shared, None);
                    detector.reset();
                    set_crashes(&sink, &shared, Vec::new());
                    let wait = backoff(failures);
                    failures = failures.saturating_add(1);
                    // MultiViewer antwoordt wel, maar weigert de vraag: het schema is veranderd.
                    contract_watch.reset();
                    let refused = reason.starts_with("GraphQL");
                    set_data_issues(&sink, &shared, if refused { vec![Issue::Query] } else { Vec::new() });
                    if set_connection(
                        &sink,
                        &shared,
                        ConnectionState::Disconnected {
                            reason: reason.clone(),
                        },
                    ) {
                        eprintln!("[companion] cannot reach MultiViewer: {reason}");
                    }
                    wait
                }
            }
        };
        match &demand {
            // Gaat er een overlay open, dan niet uitslapen maar meteen opnieuw kijken.
            Some(d) => {
                if tokio::time::timeout(wait, d.wake.notified()).await.is_ok() {
                    checked = None;
                }
            }
            None => tokio::time::sleep(wait).await,
        }
    }
}

#[cfg(test)]
mod issue_tests {
    use super::*;

    /// A new window reads these names in `live.svelte.ts` (type `Shared`). A name that
    /// differs there is silently missing: the setup then never opened by itself (14 Dec).
    #[test]
    fn the_shared_state_reaches_new_windows_under_camel_case_names() {
        let shared = Shared {
            session_type: Some(SessionType { kind: "race", id: "1|x|race|Race".into() }),
            ..Shared::default()
        };
        let value = to_json(&shared);
        let mut keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["circuit", "connection", "crashes", "dataIssues", "field", "moments",
                          "pits", "quali", "remaining", "sectors", "sessionType", "snapshot", "tyres", "weekend"]);
        assert_eq!(value["sessionType"]["kind"], "race");
        let page = include_str!("../../src/lib/live.svelte.ts");
        for key in keys {
            assert!(page.contains(&format!("current.{key}")), "live.svelte.ts never reads current.{key}");
        }
    }

    #[test]
    fn car_data_is_not_missed_while_no_overlay_asks_for_it() {
        let state = json!({ "TrackStatus": { "Status": "1" }, "SessionStatus": { "Status": "Started" } });
        assert!(current_issues(&state, 0, true).contains(&Issue::CarData));
        assert!(!current_issues(&state, 0, false).contains(&Issue::CarData));
        assert!(current_issues(&state, 0, false).contains(&Issue::Drivers));
    }

    #[test]
    fn refused_extras_are_named() {
        let state = json!({ "TrackStatus": { "Status": "1" } });
        // Alleen de oude naam van de klok: er ontbreekt niets.
        let old_clock = current_issues(&state, 1, true);
        assert!(!old_clock.contains(&Issue::TimingStats) && !old_clock.contains(&Issue::Clock));
        let issues = current_issues(&state, WITHOUT_CLOCK, true);
        assert!(issues.contains(&Issue::TimingStats) && issues.contains(&Issue::Clock));
        assert!(current_issues(&Value::Null, WITHOUT_CLOCK, true).is_empty());
    }
}
