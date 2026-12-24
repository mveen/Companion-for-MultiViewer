//! One central connection to MultiViewer. All windows get their data through events from
//! here; they make no network requests themselves.
//!
//! This file does not know Tauri: events go through `EventSink`. This means the whole
//! connection logic can be checked with an ordinary `cargo test`.

use crate::circuits::{self, Circuits};
use crate::contract::{self, Issue};
use crate::crash::CrashConfig;
use crate::model::{ConnectionState, backoff, parse_snapshot};
use crate::multiviewer::MultiViewer;
use crate::publish::Publisher;
use crate::session::{Reset, Session};
use crate::sync::TrackHint;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

pub use crate::publish::{EventSink, Shared, SharedState};

const DEFAULT_URL: &str = "http://127.0.0.1:10101/api/graphql";
/// Every 250 ms. The crash detection counts new `CarData` measurements, not these requests.
pub const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// If MultiViewer answers slowly, it still gets this part of the interval as rest between two
/// requests (one fifth).
const MIN_PAUSE: u32 = 5;
/// Errors must last this long before an existing connection counts as lost. One faltering
/// answer must not wipe the crash alerts and the restart guard.
const OUTAGE_GRACE: Duration = Duration::from_secs(3);
/// Without a visible overlay: we still ask MultiViewer this often (connection status, kind of
/// session for opening automatically, driver list in the settings).
pub const IDLE_INTERVAL: Duration = Duration::from_secs(2);

/// Who needs the data now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// An overlay is visible.
    pub overlay: bool,
    /// The lights follow the track status, even without an overlay: so do ask often.
    pub lights: bool,
    /// The lights also report crashes: then `CarData` is needed too.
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

/// Whether an overlay is visible or the lights take part. If not, Companion asks MultiViewer
/// much less often and without `CarData`, to save the battery.
pub struct Demand {
    /// Checks who needs something now.
    pub need: Box<dyn Fn() -> Need + Send + Sync>,
    /// A signal when an overlay opens: then back to full speed immediately.
    pub wake: Arc<Notify>,
    /// Interval when nobody needs anything.
    pub idle_interval: Duration,
}

/// What only the real app passes in: the leader's video time and whether an overlay is open.
#[derive(Default)]
struct Extras {
    hint: Option<TrackHint>,
    demand: Option<Demand>,
}

impl Demand {
    /// We check again this often, even without a signal (safety net).
    const RECHECK: Duration = Duration::from_secs(2);
}

/// Starts the connection with the address from `COMPANION_MV_URL`, or the default address.
/// `hint` gives the track time according to the leading player (see `sync::TrackHint`).
/// `demand` says whether an overlay is visible (see `Demand`).
pub async fn run<S: EventSink>(sink: S, shared: SharedState, hint: TrackHint, demand: Demand) {
    poll(
        sink,
        shared,
        url(),
        POLL_INTERVAL,
        CrashConfig::default(),
        circuits::base_url(),
        Extras { hint: Some(hint), demand: Some(demand) },
    )
    .await
}

/// Like `run_with_config`, but asks less if `demand` sees no visible overlay (for tests).
pub async fn run_with_demand<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
    demand: Demand,
) {
    poll(
        sink,
        shared,
        url,
        poll_interval,
        crash_config,
        circuits::base_url(),
        Extras { hint: None, demand: Some(demand) },
    )
    .await
}

/// Address of MultiViewer: `COMPANION_MV_URL` or the default address.
pub fn url() -> String {
    std::env::var("COMPANION_MV_URL").unwrap_or_else(|_| DEFAULT_URL.to_string())
}

pub async fn run_with_url<S: EventSink>(sink: S, shared: SharedState, url: String, poll_interval: Duration) {
    run_with_config(sink, shared, url, poll_interval, CrashConfig::default()).await
}

/// Like `run_with_url`, with its own settings for the crash detection (for tests).
pub async fn run_with_config<S: EventSink>(
    sink: S,
    shared: SharedState,
    url: String,
    poll_interval: Duration,
    crash_config: CrashConfig,
) {
    run_with_circuits(sink, shared, url, poll_interval, crash_config, circuits::base_url()).await
}

/// Like `run_with_config`, with its own address for the circuit data (for tests).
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

/// The loop: keep fetching a measurement, update `Session` and wait.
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
    // Without `demand` (tests) always at full speed.
    let mut need = Need::overlay(true);
    let mut checked: Option<Instant> = None;

    loop {
        let started = Instant::now();
        if let Some(d) = &demand
            && checked.is_none_or(|at| at.elapsed() >= Demand::RECHECK)
        {
            let now_needed = (d.need)();
            if now_needed.cars() && !need.cars() {
                session.reset(Reset::Unwatched);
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
                let mut issues = mv.missing(&state, need.cars());
                if contract_watch.stands_still(&state) {
                    issues.push(Issue::Stalled);
                }
                out.data_issues(contract_watch.update(Instant::now(), &issues));
                match parse_snapshot(&state) {
                    Some(snapshot) => session.update(state, snapshot, &out, &mv, need.overlay, need.cars()).await,
                    None => session.lost(&state, &out),
                }
                // One measurement every `interval`: the time that the answer took is
                // included.
                interval.saturating_sub(started.elapsed()).max(interval / MIN_PAUSE)
            }
            // Change nothing for now and try again quickly.
            Err(_) if outage.is_short() && out.was_reached() => interval,
            Err(reason) => {
                out.remaining(None);
                session.reset(Reset::Gap);
                out.crashes(Vec::new());
                contract_watch.reset();
                // MultiViewer does answer, but refuses the query: the schema has changed.
                let refused = reason.starts_with("GraphQL");
                out.data_issues(if refused { vec![Issue::Query] } else { Vec::new() });
                if out.connection(ConnectionState::Disconnected { reason: reason.clone() }) {
                    eprintln!("[companion] cannot reach MultiViewer: {reason}");
                }
                outage.next_wait()
            }
        };
        match &demand {
            // If an overlay opens, do not sleep on but look again immediately.
            Some(d) => {
                if tokio::time::timeout(wait, d.wake.notified()).await.is_ok() {
                    checked = None;
                }
            }
            None => tokio::time::sleep(wait).await,
        }
    }
}

/// A series of failed measurements.
#[derive(Default)]
struct Outage {
    since: Option<Instant>,
    failures: u32,
}

impl Outage {
    /// Is the outage still so short that we report nothing? The first call starts the clock.
    fn is_short(&mut self) -> bool {
        self.since.get_or_insert_with(Instant::now).elapsed() < OUTAGE_GRACE
    }

    /// Wait a little longer each time.
    fn next_wait(&mut self) -> Duration {
        let wait = backoff(self.failures);
        self.failures = self.failures.saturating_add(1);
        wait
    }
}
