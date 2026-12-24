//! The app side of the phone (`phone`): turning it on and off, saving the pairing, and
//! passing on what the windows get too.

use crate::client::SharedState;
use crate::phone::{self, Act, Answer, Board, Host};
use crate::shortcuts::{self, Action};
use crate::storage;
use crate::sync::Syncer;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Listener, Manager};
use tokio::net::TcpListener;
use tokio::sync::watch;

/// What the phone shows; the windows get it under these names too.
const EVENTS: [&str; 10] =
    ["connection", "snapshot", "remaining", "circuit", "field", "moments", "pits", "tyres", "sync", "away"];
/// Comes from a window and rarely changes: also keep track of it when the phone is off,
/// because it is not sent again.
const KEPT: [&str; 3] = ["settings-changed", "locale-changed", "director-state"];
/// A jump starts at most this many seconds before the moment.
const MAX_BEFORE: u32 = 120;

/// What is in phone.json.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Saved {
    enabled: bool,
    #[serde(default)]
    key: String,
}

#[derive(Default)]
struct State {
    saved: Saved,
    path: Option<PathBuf>,
    /// As long as the server runs; changing it stops the server.
    stop: Option<watch::Sender<bool>>,
    /// Why it is not running while it is turned on.
    error: Option<&'static str>,
}

#[derive(Clone, Default)]
pub struct Phone {
    state: Arc<Mutex<State>>,
    /// Turning on and off goes one at a time.
    turn: Arc<tokio::sync::Mutex<()>>,
    board: Board,
    count: Arc<AtomicUsize>,
}

/// What the settings window shows. The QR code contains the key; only that window may
/// ask for it.
#[derive(Debug, Clone, Serialize)]
pub struct PhoneStatus {
    enabled: bool,
    error: Option<&'static str>,
    phones: usize,
    addresses: Vec<Door>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Door {
    interface: String,
    address: String,
    /// Path for an SVG, and the number of squares per side.
    qr: String,
    size: i32,
}

impl Phone {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Is a phone watching now?
    pub fn watching(&self) -> bool {
        self.count.load(Ordering::SeqCst) > 0
    }

    fn running(&self) -> bool {
        self.lock().stop.is_some()
    }

    fn status(&self) -> PhoneStatus {
        let state = self.lock();
        let doors = if state.stop.is_some() { phone::addresses() } else { Vec::new() };
        PhoneStatus {
            enabled: state.saved.enabled,
            error: state.error,
            phones: self.count.load(Ordering::SeqCst),
            addresses: doors
                .into_iter()
                .filter_map(|a| {
                    let (qr, size) = phone::qr(&phone::link(a.ip, phone::PORT, &state.saved.key))?;
                    Some(Door { interface: a.interface, address: format!("{}:{}", a.ip, phone::PORT), qr, size })
                })
                .collect(),
        }
    }

    fn save(&self, saved: Saved) -> Result<(), String> {
        let mut state = self.lock();
        if let Some(path) = &state.path {
            let text = serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?;
            storage::write_private(path, &text).map_err(|e| e.to_string())?;
        }
        state.saved = saved;
        Ok(())
    }

    fn halt(&self) {
        if let Some(stop) = self.lock().stop.take() {
            stop.send_replace(true);
        }
    }

    /// Starts the server, if it is turned on and not running yet.
    async fn open(&self, app: &AppHandle) {
        let Saved { enabled, key } = self.lock().saved.clone();
        if !enabled || self.running() {
            return;
        }
        // Just stopped (pairing again): the port is sometimes only free a second later.
        let mut listener = TcpListener::bind(("0.0.0.0", phone::PORT)).await;
        for _ in 0..5 {
            if listener.is_ok() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            listener = TcpListener::bind(("0.0.0.0", phone::PORT)).await;
        }
        let listener = match listener {
            Ok(listener) => listener,
            Err(e) => {
                eprintln!("[companion] phone: port {}: {e}", phone::PORT);
                self.lock().error = Some("port");
                return;
            }
        };
        let (stop, stopped) = watch::channel(false);
        {
            let mut state = self.lock();
            state.error = None;
            state.stop = Some(stop);
        }
        self.fill(app);
        let host = AppHost { app: app.clone(), count: self.count.clone() };
        tauri::async_runtime::spawn(phone::serve(listener, Arc::new(host), self.board.clone(), key, stopped));
    }

    /// The state of now, because nobody kept track of it while the phone was off.
    fn fill(&self, app: &AppHandle) {
        {
            // Held until everything is on the board: otherwise a newer message can come in between.
            let shared = app.state::<SharedState>();
            let shared = shared.lock().unwrap_or_else(|e| e.into_inner());
            let all = serde_json::to_value(&*shared).unwrap_or_default();
            for event in EVENTS {
                if let Some(value) = all.get(event) {
                    self.board.note(event, &value.to_string());
                }
            }
        }
        self.tell("sync", &app.state::<Syncer>().status());
        self.tell("away", &app.state::<crate::away::Away>().status());
        let director = app.get_webview_window("director").and_then(|w| w.is_visible().ok()).unwrap_or(false);
        self.tell("directorOpen", &director);
    }

    fn tell(&self, event: &str, value: &impl Serialize) {
        if let Ok(json) = serde_json::to_string(value) {
            self.board.note(event, &json);
        }
    }
}

struct AppHost {
    app: AppHandle,
    count: Arc<AtomicUsize>,
}

impl Host for AppHost {
    fn asset(&self, path: &str) -> Option<(Vec<u8>, String)> {
        self.app.asset_resolver().get(path.to_string()).map(|a| (a.bytes, a.mime_type))
    }

    fn act(&self, act: Act) -> Answer {
        let app = self.app.clone();
        let shortcut = |action| -> Answer {
            let app = app.clone();
            Box::pin(async move { shortcuts::perform(&app, action).await.map(|d| d.map(str::to_string)) })
        };
        match act {
            Act::PauseAll => shortcut(Action::PauseAll),
            Act::Back => shortcut(Action::Back),
            Act::Forward => shortcut(Action::Forward),
            Act::SkipRedFlag => shortcut(Action::SkipRedFlag),
            Act::Return => shortcut(Action::Return),
            Act::Away => shortcut(Action::Away),
            Act::Jump { at, before } => Box::pin(async move {
                let syncer = app.state::<Syncer>().inner().clone();
                let result = syncer.jump_with(at, before.min(MAX_BEFORE), None).await;
                let _ = app.emit("sync", syncer.status());
                result.map(|()| None)
            }),
            // The Director decides in its own window; that listens to this.
            Act::DirectorHold { on } => director(&app, serde_json::json!({ "hold": on })),
            Act::DirectorNext => director(&app, serde_json::json!({ "next": true })),
        }
    }

    fn phones(&self, count: usize) {
        self.count.store(count, Ordering::SeqCst);
        // Ask MultiViewer often again at once (see `client::Demand`).
        crate::overlays_changed(&self.app);
        let _ = self.app.emit("phone", count);
    }
}

fn director(app: &AppHandle, what: serde_json::Value) -> Answer {
    let result = app.emit("director-remote", what).map(|()| None).map_err(|e| e.to_string());
    Box::pin(async move { result })
}

/// Reads the pairing, listens in on what the windows get and starts the server if it
/// was on.
pub fn start(app: &AppHandle) {
    let phone = app.state::<Phone>().inner().clone();
    if let Ok(dir) = app.path().app_config_dir() {
        let path = dir.join("phone.json");
        let saved = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Saved>(&t).ok());
        let mut state = phone.lock();
        state.saved = saved.filter(|s| phone::is_key(&s.key)).unwrap_or_default();
        state.path = Some(path);
    }
    for event in EVENTS {
        let phone = phone.clone();
        app.listen_any(event, move |e| {
            if phone.running() {
                phone.board.note(event, e.payload());
            }
        });
    }
    for event in KEPT {
        let phone = phone.clone();
        app.listen_any(event, move |e| phone.board.note(event, e.payload()));
    }
    let windows = phone.clone();
    app.listen_any("overlay-visibility", move |e| {
        let Ok(what) = serde_json::from_str::<serde_json::Value>(e.payload()) else { return };
        if what["label"] == "director" {
            windows.tell("directorOpen", &what["visible"]);
        }
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move { phone.open(&app).await });
}

#[tauri::command]
pub fn phone_status(phone: tauri::State<'_, Phone>) -> PhoneStatus {
    phone.status()
}

/// Turns the phone on or off. The first time it gets a key; that stays when turned off.
#[tauri::command]
pub async fn phone_enable(app: AppHandle, phone: tauri::State<'_, Phone>, on: bool) -> Result<PhoneStatus, String> {
    let _turn = phone.turn.lock().await;
    let mut saved = phone.lock().saved.clone();
    if on && !phone::is_key(&saved.key) {
        saved.key = phone::new_key()?;
    }
    saved.enabled = on;
    phone.save(saved)?;
    if on {
        phone.open(&app).await;
    } else {
        phone.halt();
        phone.lock().error = None;
    }
    Ok(phone.status())
}

/// Unpairs all phones: a new key, so also a new QR code.
#[tauri::command]
pub async fn phone_unpair(app: AppHandle, phone: tauri::State<'_, Phone>) -> Result<PhoneStatus, String> {
    let _turn = phone.turn.lock().await;
    let enabled = phone.lock().saved.enabled;
    phone.save(Saved { enabled, key: phone::new_key()? })?;
    phone.halt();
    phone.open(&app).await;
    Ok(phone.status())
}
