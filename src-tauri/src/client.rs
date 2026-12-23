//! Eén centrale verbinding met MultiViewer. Alle vensters krijgen hun gegevens
//! via events van hier; ze doen zelf geen netwerkverzoeken.
//!
//! Dit bestand kent Tauri niet: events gaan via `EventSink`. Daardoor kan de
//! hele verbindingslogica met een gewone `cargo test` worden gecontroleerd.

use crate::circuits::{self, Circuits};
use crate::contract::{self, Issue};
use crate::crash::CrashConfig;
use crate::model::{backoff, parse_snapshot, ConnectionState};
use crate::multiviewer::MultiViewer;
use crate::publish::Publisher;
use crate::session::{Reset, Session};
use crate::sync::TrackHint;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

pub use crate::publish::{EventSink, Shared, SharedState};

const DEFAULT_URL: &str = "http://127.0.0.1:10101/api/graphql";
/// Elke 250 ms. De crashdetectie telt nieuwe `CarData`-metingen, niet deze verzoeken.
pub const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// Antwoordt MultiViewer traag, dan krijgt het tussen twee vragen toch dit deel van de
/// tussenpoos rust (een vijfde).
const MIN_PAUSE: u32 = 5;
/// Zo lang moeten fouten aanhouden voordat een bestaande verbinding als verbroken geldt.
/// Eén haperend antwoord mag de crashmeldingen en de herstartbewaker niet wissen.
const OUTAGE_GRACE: Duration = Duration::from_secs(3);
/// Zonder zichtbare overlay: zo vaak vragen we MultiViewer nog (verbindingsstatus,
/// soort sessie voor het automatisch openen, rijderslijst in de instellingen).
pub const IDLE_INTERVAL: Duration = Duration::from_secs(2);

/// Wie de gegevens nu nodig heeft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// Er is een overlay zichtbaar.
    pub overlay: bool,
    /// De lampen volgen de baanstatus, ook zonder overlay: wel vaak vragen.
    pub lights: bool,
    /// De lampen melden ook crashes: dan is ook `CarData` nodig.
    pub crashes: bool,
}

impl Need {
    pub fn overlay(overlay: bool) -> Self {
        Need { overlay, lights: false, crashes: false }
    }

    fn often(self) -> bool {
        self.overlay || self.lights
    }

    fn cars(self) -> bool {
        self.overlay || self.crashes
    }
}

/// Of er een overlay zichtbaar is of de lampen meedoen. Zo niet, dan vraagt Companion
/// MultiViewer veel minder vaak en zonder `CarData`, om de accu te sparen.
pub struct Demand {
    /// Kijkt wie er nu iets nodig heeft.
    pub need: Box<dyn Fn() -> Need + Send + Sync>,
    /// Een seintje als er een overlay open gaat: dan meteen weer op volle snelheid.
    pub wake: Arc<Notify>,
    /// Tussenpoos als niemand iets nodig heeft.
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

/// Start de verbinding met het adres uit `COMPANION_MV_URL`, of het standaardadres.
/// `hint` geeft de baantijd volgens de leidende speler (zie `sync::TrackHint`).
/// `demand` zegt of er een overlay zichtbaar is (zie `Demand`).
pub async fn run<S: EventSink>(sink: S, shared: SharedState, hint: TrackHint, demand: Demand) {
    poll(sink, shared, url(), POLL_INTERVAL, CrashConfig::default(), circuits::base_url(), Extras { hint: Some(hint), demand: Some(demand) }).await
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
    poll(sink, shared, url, poll_interval, crash_config, circuits::base_url(), Extras { hint: None, demand: Some(demand) }).await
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

/// Zoals `run_with_url`, met eigen instellingen voor de crashdetectie (voor tests).
pub async fn run_with_config<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
) {
    run_with_circuits(sink, shared, url, poll_interval, crash_config, circuits::base_url()).await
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
    poll(sink, shared, url, poll_interval, crash_config, circuit_url, Extras::default()).await
}

/// De lus: steeds een meting ophalen, `Session` bijwerken en wachten.
async fn poll<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
    circuit_url: String,
    extras: Extras,
) {
    let Extras { hint, demand } = extras;
    let out = Publisher::new(sink, shared);
    let mut mv = MultiViewer::new(url);
    let mut session = Session::new(crash_config, Circuits::new(circuit_url), hint);
    let mut outage = Outage::default();
    let mut contract_watch = contract::Watch::default();
    // Zonder `demand` (tests) altijd op volle snelheid.
    let mut need = Need::overlay(true);
    let mut checked: Option<Instant> = None;

    loop {
        let started = Instant::now();
        if let Some(d) = &demand
            && checked.is_none_or(|at| at.elapsed() >= Demand::RECHECK)
        {
            let now_needed = (d.need)();
            if now_needed.cars() && !need.cars() {
                session.reset(Reset::Gap);
            }
            need = now_needed;
            checked = Some(Instant::now());
        }
        let interval = match &demand {
            Some(d) if !need.often() => d.idle_interval,
            _ => poll_interval,
        };
        let wait = match mv.fetch(need.cars()).await {
            Ok(state) => {
                outage = Outage::default();
                out.data_issues(contract_watch.update(Instant::now(), &mv.missing(&state, need.cars())));
                match parse_snapshot(&state) {
                    Some(snapshot) => session.update(state, snapshot, &out, &mv, need.overlay, need.cars()).await,
                    None => session.lost(&state, &out),
                }
                // Elke `interval` een meting: de tijd die het antwoord kostte telt mee.
                interval.saturating_sub(started.elapsed()).max(interval / MIN_PAUSE)
            }
            // Even niets veranderen en snel opnieuw proberen.
            Err(_) if outage.is_short() && out.was_reached() => interval,
            Err(reason) => {
                out.remaining(None);
                session.reset(Reset::Gap);
                out.crashes(Vec::new());
                contract_watch.reset();
                // MultiViewer antwoordt wel, maar weigert de vraag: het schema is veranderd.
                let refused = reason.starts_with("GraphQL");
                out.data_issues(if refused { vec![Issue::Query] } else { Vec::new() });
                if out.connection(ConnectionState::Disconnected { reason: reason.clone() }) {
                    eprintln!("[companion] cannot reach MultiViewer: {reason}");
                }
                outage.next_wait()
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

/// Een reeks mislukte metingen.
#[derive(Default)]
struct Outage {
    since: Option<Instant>,
    failures: u32,
}

impl Outage {
    /// Duurt de storing nog zo kort dat we niets melden? De eerste vraag start de klok.
    fn is_short(&mut self) -> bool {
        self.since.get_or_insert_with(Instant::now).elapsed() < OUTAGE_GRACE
    }

    /// Steeds iets langer wachten.
    fn next_wait(&mut self) -> Duration {
        let wait = backoff(self.failures);
        self.failures = self.failures.saturating_add(1);
        wait
    }
}
