//! Eén centrale verbinding met MultiViewer. Alle vensters krijgen hun gegevens
//! via events van hier; ze doen zelf geen netwerkverzoeken.
//!
//! Dit bestand kent Tauri niet: events gaan via `EventSink`. Daardoor kan de
//! hele verbindingslogica met een gewone `cargo test` worden gecontroleerd.

use crate::crash::{CrashAlert, CrashConfig, CrashDetector};
use crate::model::{
    backoff, displayable_messages, parse_snapshot, sector_overview, ConnectionState,
    MessageTracker, SectorOverview, Snapshot,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DEFAULT_URL: &str = "http://127.0.0.1:10101/api/graphql";
/// Elke 250 ms: de crashdetectie telt metingen (4 achter elkaar is ongeveer 1 seconde).
pub const POLL_INTERVAL: Duration = Duration::from_millis(250);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const QUERY: &str = "{ f1LiveTimingState { TrackStatus SessionStatus SessionInfo \
     RaceControlMessages DriverList CarData TimingData } }";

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
}

pub type SharedState = Arc<Mutex<Shared>>;

fn to_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

async fn fetch(http: &reqwest::Client, url: &str) -> Result<Value, String> {
    let response = http
        .post(url)
        .json(&json!({ "query": QUERY }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
    if let Some(errors) = body.get("errors") {
        return Err(format!("GraphQL: {errors}"));
    }
    Ok(body
        .pointer("/data/f1LiveTimingState")
        .cloned()
        .unwrap_or(Value::Null))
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

/// Start de verbinding met het adres uit `COMPANION_MV_URL`, of het standaardadres.
pub async fn run<S: EventSink>(sink: S, shared: SharedState) {
    let url = std::env::var("COMPANION_MV_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    run_with_url(sink, shared, url, POLL_INTERVAL).await
}

pub async fn run_with_url<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
) {
    run_with_config(sink, shared, url, poll_interval, CrashConfig::default()).await
}

/// Zoals `run_with_url`, met eigen instellingen voor de crashdetectie (voor tests).
pub async fn run_with_config<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
) {
    let mut detector = CrashDetector::new(crash_config);
    let started_at = Instant::now();
    let http = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .expect("http-client kon niet worden aangemaakt");
    let mut failures: u32 = 0;
    let mut tracker = MessageTracker::default();

    loop {
        let wait = match fetch(&http, &url).await {
            Ok(state) => {
                failures = 0;
                match parse_snapshot(&state) {
                    Some(snapshot) => {
                        set_connection(&sink, &shared, ConnectionState::Connected);
                        set_snapshot(&sink, &shared, Some(snapshot));
                        // Elk nieuw bericht gaat apart naar het race control-venster.
                        for message in tracker.update(&displayable_messages(&state)) {
                            sink.emit("raceControl", to_json(&message));
                        }
                        set_sectors(&sink, &shared, Some(sector_overview(&state)));
                        let now_ms = started_at.elapsed().as_millis() as u64;
                        set_crashes(&sink, &shared, detector.update(&state, now_ms));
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
                        detector.reset();
                        set_crashes(&sink, &shared, Vec::new());
                    }
                }
                poll_interval
            }
            Err(reason) => {
                detector.reset();
                set_crashes(&sink, &shared, Vec::new());
                let wait = backoff(failures);
                failures = failures.saturating_add(1);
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
        };
        tokio::time::sleep(wait).await;
    }
}
