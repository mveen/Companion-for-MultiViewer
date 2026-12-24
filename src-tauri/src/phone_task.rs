//! The app side of the phone (`phone`): turning it on and off, saving the pairing, and
//! passing on what the windows get too.

use crate::clicked;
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
const EVENTS: [&str; 12] = [
    "connection",
    "dataIssues",
    "snapshot",
    "remaining",
    "circuit",
    "field",
    "moments",
    "pits",
    "tyres",
    "clicked",
    "sync",
    "away",
];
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
    error: Option<PhoneError>,
}

#[derive(Clone, Default)]
pub struct Phone {
    state: Arc<Mutex<State>>,
    /// Turning on and off goes one at a time.
    turn: Arc<tokio::sync::Mutex<()>>,
    board: Board,
    count: Arc<AtomicUsize>,
}

/// Why the web server for the phone does not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PhoneError {
    /// Another program uses the port.
    Port,
}

/// What the settings window shows. The QR code contains the key; only that window may
/// ask for it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PhoneStatus {
    enabled: bool,
    error: Option<PhoneError>,
    phones: usize,
    addresses: Vec<Door>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PhoneDoor"))]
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

    /// Reads the pairing. Without a valid key the phone stays off.
    fn restore(&self, path: PathBuf) {
        let saved = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Saved>(&t).ok());
        let mut state = self.lock();
        state.saved = saved.filter(|s| phone::is_key(&s.key)).unwrap_or_default();
        state.path = Some(path);
    }

    /// Remembers whether the phone is on. The first time it gets a key; that stays when
    /// turned off.
    fn choose(&self, on: bool) -> Result<(), String> {
        let mut saved = self.lock().saved.clone();
        if on && !phone::is_key(&saved.key) {
            saved.key = phone::new_key()?;
        }
        saved.enabled = on;
        self.save(saved)
    }

    /// A new key: no phone that was paired gets in any more.
    fn renew(&self) -> Result<(), String> {
        let enabled = self.lock().saved.enabled;
        self.save(Saved { enabled, key: phone::new_key()? })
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
                self.lock().error = Some(PhoneError::Port);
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
            Act::Click { number } => {
                let result = clicked::press(&app, &number).map(|_| None);
                Box::pin(async move { result })
            }
            // The Director decides in its own window; that listens to this.
            Act::DirectorHold { on } => director(&app, DirectorRemote::Hold(on)),
            Act::DirectorNext => director(&app, DirectorRemote::Next(true)),
        }
    }

    fn phones(&self, count: usize) {
        self.count.store(count, Ordering::SeqCst);
        // Ask MultiViewer often again at once (see `client::Demand`).
        crate::overlays_changed(&self.app);
        let _ = self.app.emit("phone", count);
    }
}

/// A button for the Director on the phone, as the Director window gets it.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum DirectorRemote {
    Hold(bool),
    Next(bool),
}

fn director(app: &AppHandle, what: DirectorRemote) -> Answer {
    let result = app.emit("director-remote", what).map(|()| None).map_err(|e| e.to_string());
    Box::pin(async move { result })
}

/// Reads the pairing, listens in on what the windows get and starts the server if it
/// was on.
pub fn start(app: &AppHandle) {
    let phone = app.state::<Phone>().inner().clone();
    if let Ok(dir) = app.path().app_config_dir() {
        phone.restore(dir.join("phone.json"));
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

/// Turns the phone on or off.
#[tauri::command]
pub async fn phone_enable(app: AppHandle, phone: tauri::State<'_, Phone>, on: bool) -> Result<PhoneStatus, String> {
    let _turn = phone.turn.lock().await;
    phone.choose(on)?;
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
    phone.renew()?;
    phone.halt();
    phone.open(&app).await;
    Ok(phone.status())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("companion-phone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("phone.json")
    }

    /// As after a start with this file: is it on, and with which key?
    fn started(path: &std::path::Path) -> (bool, String) {
        let phone = Phone::default();
        phone.restore(path.to_path_buf());
        let saved = phone.lock().saved.clone();
        (saved.enabled, saved.key)
    }

    #[test]
    fn the_pairing_survives_turning_off_and_a_restart_until_you_unpair() {
        let path = file("pairing");
        let phone = Phone::default();
        phone.restore(path.clone());
        phone.choose(true).unwrap();
        let (on, key) = started(&path);
        assert!(on && phone::is_key(&key));
        phone.choose(false).unwrap();
        assert_eq!(started(&path), (false, key.clone()));
        phone.choose(true).unwrap();
        assert_eq!(started(&path), (true, key.clone()));
        phone.renew().unwrap();
        let (on, new) = started(&path);
        assert!(on && phone::is_key(&new) && new != key);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn without_a_valid_key_the_phone_stays_off() {
        let path = file("damaged");
        let short = r#"{ "enabled": true, "key": "1234" }"#;
        for text in ["", "{ half a fi", r#"{ "enabled": true }"#, short] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(started(&path), (false, String::new()), "{text}");
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_new_key_that_cannot_be_saved_does_not_count() {
        let path = file("unsaved");
        let phone = Phone::default();
        phone.restore(path.clone());
        phone.choose(true).unwrap();
        let key = phone.lock().saved.key.clone();
        // A folder in the place of the temporary file makes the writing fail.
        std::fs::create_dir(path.with_extension("tmp")).unwrap();
        assert!(phone.renew().is_err());
        assert_eq!(phone.lock().saved.key, key);
        assert_eq!(started(&path), (true, key));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
