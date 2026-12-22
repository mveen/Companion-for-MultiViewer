//! Houdt de lampen bij: kijkt naar de sessie (`lights`) en stuurt de Hue Bridge aan (`hue`).
//! Draait los van de overlay-vensters. Doet niets zolang de koppeling uit staat.

use crate::client::SharedState;
use crate::hue::{self, Bridge, Found, HueError, Link, Room};
use crate::lights::{LightDirector, LightsConfig, Order, Seen, Situation, What};
use crate::storage;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

/// Wachttijden; in de tests korter.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// Zo vaak kijken we naar de sessie.
    pub look: Duration,
    /// Een kamer mag van Hue hooguit één opdracht per seconde krijgen.
    pub between: Duration,
    /// Na een fout; daarna steeds langer, tot `retry_max`.
    pub retry: Duration,
    pub retry_max: Duration,
    /// Zo vaak zoeken we de Bridge hooguit opnieuw als hij niet antwoordt.
    pub search: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Pace {
            look: Duration::from_millis(200),
            between: Duration::from_secs(1),
            retry: Duration::from_secs(2),
            retry_max: Duration::from_secs(30),
            search: Duration::from_secs(60),
        }
    }
}

const DISCOVER_FOR: Duration = Duration::from_secs(4);
/// Zo lang heb je om op de knop van de Bridge te drukken.
const PAIR_FOR: Duration = Duration::from_secs(30);
/// Bij het afsluiten wachten we hooguit zo lang op de Bridge.
const EXIT_WAIT: Duration = Duration::from_millis(1500);

/// Wat het configuratievenster toont. De sleutel zit er bewust niet in.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LightsStatus {
    pub bridge: Option<BridgeInfo>,
    /// `None`: de laatste opdracht lukte (of er was er nog geen).
    pub error: Option<HueError>,
    /// Wat er nu door Companion brandt; `None` als het licht van jou is.
    pub showing: Option<What>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BridgeInfo {
    pub name: String,
    pub model: String,
    pub address: String,
}

#[derive(Default)]
struct State {
    config: LightsConfig,
    director: LightDirector,
    bridge: Option<Bridge>,
    link: Option<Link>,
    path: Option<PathBuf>,
    error: Option<HueError>,
    /// De laatste opdracht die nog geldt, en hoe het licht daarna terug moet.
    sent: Option<(Order, Order)>,
    /// Voor het eerst na het starten of koppelen vragen of de Bridge ons nog kent.
    checked: bool,
    closing: bool,
}

impl State {
    fn use_bridge(&mut self, bridge: Option<Bridge>) {
        self.link = bridge.as_ref().and_then(|b| Link::to(b).ok());
        self.bridge = bridge;
        self.error = None;
        self.checked = false;
    }

    fn working(&self) -> bool {
        self.link.is_some() && self.config.enabled && self.config.complete()
    }

    fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else { return Ok(()) };
        match &self.bridge {
            Some(b) => {
                let text = serde_json::to_string_pretty(b).map_err(|e| e.to_string())?;
                storage::write_private(path, &text).map_err(|e| e.to_string())
            }
            None => match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            },
        }
    }
}

#[derive(Clone, Default)]
pub struct Lights {
    state: Arc<Mutex<State>>,
    wake: Arc<Notify>,
    started: Arc<std::sync::OnceLock<Instant>>,
}

impl Lights {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn now(&self) -> u64 {
        self.started.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    /// Leest de gekoppelde Bridge.
    pub fn restore(&self, path: PathBuf) {
        let bridge = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok());
        let mut state = self.lock();
        state.path = Some(path);
        state.use_bridge(bridge);
    }

    pub fn configure(&self, config: LightsConfig) {
        self.lock().config = config;
        self.wake.notify_one();
    }

    /// MultiViewer moet ook zonder open overlay vaak bevraagd worden.
    pub fn wants_live(&self) -> bool {
        self.lock().working()
    }

    /// En ook de snelheden van de auto's, voor de crashmelding.
    pub fn wants_crashes(&self) -> bool {
        let state = self.lock();
        state.working() && state.config.wants_crashes()
    }

    pub fn status(&self) -> LightsStatus {
        let state = self.lock();
        LightsStatus {
            bridge: state.bridge.as_ref().map(|b| BridgeInfo {
                name: b.name.clone(),
                model: b.model.clone(),
                address: b.address.clone(),
            }),
            error: state.error,
            showing: state.sent.as_ref().map(|(o, _)| o.what),
        }
    }

    pub async fn pair(&self, address: &str, wait: Duration) -> Result<(), HueError> {
        let bridge = hue::pair(address, wait).await?;
        let mut state = self.lock();
        state.use_bridge(Some(bridge));
        state.save().map_err(|e| {
            eprintln!("[companion] could not save the Hue Bridge: {e}");
            HueError::Other
        })
    }

    /// Vergeet de Bridge, nadat het licht terug is gezet.
    pub async fn forget(&self) -> Result<(), String> {
        self.put_back().await;
        let mut state = self.lock();
        state.use_bridge(None);
        state.sent = None;
        state.director = LightDirector::default();
        state.save()
    }

    pub async fn rooms(&self) -> Result<Vec<Room>, HueError> {
        let link = self.lock().link.clone().ok_or(HueError::NotPaired)?;
        let rooms = link.rooms().await;
        self.lock().error = rooms.as_ref().err().copied();
        rooms
    }

    /// Laat een situatie even zien; zonder situatie: zet de standaard aan.
    pub fn preview(&self, situation: Option<Situation>) {
        let now = self.now();
        let mut state = self.lock();
        let State { config, director, .. } = &mut *state;
        match situation {
            Some(s) => director.preview(s, config, now),
            None => director.preview_base(),
        }
        drop(state);
        self.wake.notify_one();
    }

    /// Zet het licht terug als Companion het veranderd had.
    async fn put_back(&self) {
        let (link, back) = {
            let mut state = self.lock();
            let back = state.sent.take().filter(|(o, _)| o.what != What::Base).map(|(_, back)| back);
            (state.link.clone(), back)
        };
        if let (Some(link), Some(back)) = (link, back) {
            let _ = link.apply(&back).await;
        }
    }

    /// Bij het afsluiten: je kamer mag niet rood blijven.
    pub async fn close(&self) {
        self.lock().closing = true;
        let _ = tokio::time::timeout(EXIT_WAIT, self.put_back()).await;
    }

    /// De lus. `changed` hoort het als de status verandert.
    pub async fn run(&self, shared: SharedState, pace: Pace, changed: impl Fn(&LightsStatus)) {
        let mut told = LightsStatus::default();
        let mut quiet_until = Instant::now();
        let mut retry = pace.retry;
        let mut searched: Option<Instant> = None;
        loop {
            let active = {
                let state = self.lock();
                state.link.is_some() && (state.config.enabled || state.director.busy())
            };
            let status = self.status();
            if status != told {
                changed(&status);
                told = status;
            }
            if active {
                let _ = tokio::time::timeout(pace.look, self.wake.notified()).await;
            } else {
                self.wake.notified().await;
            }
            // `shared` en onze eigen toestand nooit tegelijk vasthouden.
            let seen = Seen::read(&shared.lock().unwrap_or_else(|e| e.into_inner()));
            let Some((link, job)) = self.next(seen, Instant::now() >= quiet_until) else { continue };
            let result = match &job {
                Job::Check => link.check().await,
                Job::Light(order, _) => link.apply(order).await,
            };
            quiet_until = Instant::now() + pace.between;
            match result {
                Ok(()) => {
                    retry = pace.retry;
                    self.done(job);
                }
                Err(e) => {
                    self.lock().error = Some(e);
                    quiet_until = Instant::now() + retry;
                    retry = (retry * 2).min(pace.retry_max);
                    if e == HueError::Unreachable && searched.is_none_or(|at| at.elapsed() >= pace.search) {
                        searched = Some(Instant::now());
                        self.find_again().await;
                    }
                }
            }
        }
    }

    /// Wat er nu te doen is.
    fn next(&self, seen: Seen, may_send: bool) -> Option<(Link, Job)> {
        let now = self.now();
        let mut state = self.lock();
        let State { config, director, .. } = &mut *state;
        director.update(seen, config, now);
        let wanted = director.wanted(config, now);
        if !may_send || state.closing {
            return None;
        }
        let link = state.link.clone()?;
        if let Some(order) = wanted {
            let back = Order { what: What::Base, light: state.config.base.clone()?, group: order.group.clone() };
            let job = match &state.sent {
                Some((sent, _)) if *sent == order => None,
                // Een andere kamer gekozen terwijl de vorige nog een vlagkleur heeft: die eerst terug.
                Some((sent, old_back)) if sent.group != order.group => Some(Job::Light(old_back.clone(), old_back.clone())),
                _ => Some(Job::Light(order, back)),
            };
            if let Some(job) = job {
                return Some((link, job));
            }
        }
        (state.working() && !state.checked).then_some((link, Job::Check))
    }

    fn done(&self, job: Job) {
        let mut state = self.lock();
        state.error = None;
        state.checked = true;
        if let Job::Light(order, back) = job {
            if order.what != What::Base {
                state.sent = Some((order, back));
                return;
            }
            state.sent = None;
            // Alleen klaar als dit de kamer van nu was; anders volgt die nog.
            if order.group == state.config.group {
                state.director.restored();
            }
        }
    }

    /// De Bridge kan van de router een ander adres hebben gekregen.
    async fn find_again(&self) {
        let Some(id) = self.lock().bridge.as_ref().map(|b| b.id.clone()) else { return };
        let Some(found) = hue::discover(DISCOVER_FOR).await.into_iter().find(|f| f.id == id) else { return };
        let mut state = self.lock();
        if let Some(bridge) = state.bridge.clone().filter(|b| b.id == id && b.address != found.address) {
            state.use_bridge(Some(Bridge { address: found.address, ..bridge }));
            if let Err(e) = state.save() {
                eprintln!("[companion] could not save the Hue Bridge: {e}");
            }
        }
    }
}

enum Job {
    Check,
    /// De opdracht, en hoe het licht daarna terug moet.
    Light(Order, Order),
}

/// Leest de gekoppelde Bridge bij het starten.
pub fn restore(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        app.state::<Lights>().restore(dir.join("hue-bridge.json"));
    }
}

#[tauri::command]
pub fn set_lights_config(app: AppHandle, lights: tauri::State<'_, Lights>, config: LightsConfig) {
    lights.configure(config);
    // MultiViewer misschien vaker (of juist minder vaak) bevragen.
    crate::overlays_changed(&app);
}

#[tauri::command]
pub fn lights_status(lights: tauri::State<'_, Lights>) -> LightsStatus {
    lights.status()
}

#[tauri::command]
pub async fn lights_find() -> Vec<Found> {
    hue::discover(DISCOVER_FOR).await
}

#[tauri::command]
pub async fn lights_pair(app: AppHandle, lights: tauri::State<'_, Lights>, address: String) -> Result<LightsStatus, HueError> {
    lights.pair(&address, PAIR_FOR).await?;
    lights.wake.notify_one();
    crate::overlays_changed(&app);
    Ok(lights.status())
}

#[tauri::command]
pub async fn lights_forget(lights: tauri::State<'_, Lights>) -> Result<LightsStatus, String> {
    lights.forget().await?;
    Ok(lights.status())
}

#[tauri::command]
pub async fn lights_rooms(lights: tauri::State<'_, Lights>) -> Result<Vec<Room>, HueError> {
    lights.rooms().await
}

#[tauri::command]
pub fn lights_preview(lights: tauri::State<'_, Lights>, situation: Option<Situation>) {
    lights.preview(situation);
}
