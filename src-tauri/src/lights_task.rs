//! Keeps the lights up to date: watches the session (`lights`) and controls the Hue Bridge (`hue`).
//! Runs separately from the overlay windows. Does nothing as long as the link is turned off.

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

/// Waiting times; shorter in the tests.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// This is how often we look at the session.
    pub look: Duration,
    /// Hue allows a room at most one command per second.
    pub between: Duration,
    /// After an error; then longer each time, up to `retry_max`.
    pub retry: Duration,
    pub retry_max: Duration,
    /// At most this often we look for the Bridge again if it does not answer.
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
/// This is how long you have to press the button on the Bridge.
const PAIR_FOR: Duration = Duration::from_secs(30);
/// On quitting we wait at most this long for the Bridge.
const EXIT_WAIT: Duration = Duration::from_millis(1500);

/// What the settings window shows. The key is deliberately not in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LightsStatus {
    pub bridge: Option<BridgeInfo>,
    /// `None`: the last command worked (or there was none yet).
    pub error: Option<HueError>,
    /// What Companion has on now; `None` if the light is yours.
    pub showing: Option<What>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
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
    /// The last command that still applies, and how the light should go back afterwards.
    sent: Option<(Order, Order)>,
    /// Ask for the first time after starting or pairing whether the Bridge still knows us.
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
    /// Held while a command is on its way: only after that is known what has to be put back.
    sending: Arc<tokio::sync::Mutex<()>>,
    started: Arc<std::sync::OnceLock<Instant>>,
}

impl Lights {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn now(&self) -> u64 {
        self.started.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    /// Reads the paired Bridge.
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

    /// MultiViewer must also be asked often without an open overlay.
    pub fn wants_live(&self) -> bool {
        self.lock().working()
    }

    /// And also the speeds of the cars, for the crash alert.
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

    /// Forgets the Bridge, after the light has been put back.
    pub async fn forget(&self) -> Result<(), String> {
        let _sending = self.sending.lock().await;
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

    /// Shows a situation briefly; without a situation: turns the default on.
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

    /// Puts the light back if Companion had changed it. Hold `sending`.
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

    /// On quitting: your room must not stay red.
    pub async fn close(&self) {
        self.lock().closing = true;
        let _ = tokio::time::timeout(EXIT_WAIT, async {
            let _sending = self.sending.lock().await;
            self.put_back().await;
        })
        .await;
    }

    /// The loop. `changed` hears it when the status changes.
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
            // Never hold `shared` and our own state at the same time.
            let seen = Seen::read(&shared.lock().unwrap_or_else(|e| e.into_inner()));
            let sending = self.sending.lock().await;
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
                    drop(sending);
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

    /// What there is to do now.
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
                // Another room chosen while the previous one still has a flag colour:
                // put that one back first.
                Some((sent, old_back)) if sent.group != order.group => {
                    Some(Job::Light(old_back.clone(), old_back.clone()))
                }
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
            // Only done if this was the current room; otherwise that one is still to come.
            if order.group == state.config.group {
                state.director.restored();
            }
        }
    }

    /// The Bridge may have been given another address by the router.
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
    /// The command, and how the light should go back afterwards.
    Light(Order, Order),
}

/// Reads the paired Bridge at start.
pub fn restore(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        app.state::<Lights>().restore(dir.join("hue-bridge.json"));
    }
}

#[tauri::command]
pub fn set_lights_config(app: AppHandle, lights: tauri::State<'_, Lights>, config: LightsConfig) {
    lights.configure(config);
    // Perhaps ask MultiViewer more often (or less often).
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
pub async fn lights_pair(
    app: AppHandle,
    lights: tauri::State<'_, Lights>,
    address: String,
) -> Result<LightsStatus, HueError> {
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
