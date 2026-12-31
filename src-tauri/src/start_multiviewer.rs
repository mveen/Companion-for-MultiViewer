//! Starts MultiViewer, so that you only have to open one app, and then opens the session that is live
//! (`live_session.rs`). Whether and when is decided by the settings window
//! (`src/lib/config/multiviewer.svelte.ts`).

use crate::common::epoch_ms;
use crate::director::Director;
use crate::live_session::{self, Readiness};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// How macOS knows MultiViewer, wherever it is installed and whatever the file is called.
#[cfg(target_os = "macos")]
const BUNDLE_ID: &str = "com.electron.multiviewer-for-f1";
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// Downloading an update can take a while; after this you have long chosen a session yourself.
const GIVE_UP: Duration = Duration::from_secs(10 * 60);
/// Between two links, so that the first window is there.
const BETWEEN_LINKS: Duration = Duration::from_secs(2);

/// Starts MultiViewer, or brings it to the front, and with `link` opens that in it. Error `notFound` if
/// macOS does not know the app.
async fn open(link: Option<String>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let run = move || std::process::Command::new("/usr/bin/open").args(["-b", BUNDLE_ID]).args(link).status();
        let status = tauri::async_runtime::spawn_blocking(run).await.map_err(|e| e.to_string())?;
        if status.map_err(|e| e.to_string())?.success() {
            return Ok(());
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = link;
    Err("notFound".to_string())
}

/// `live`: afterwards also open the session that is live now, if there is one.
#[tauri::command]
pub async fn start_multiviewer(app: AppHandle, live: bool) -> Result<(), String> {
    static WAITING: AtomicBool = AtomicBool::new(false);
    open(None).await?;
    if live && !WAITING.swap(true, Ordering::SeqCst) {
        tauri::async_runtime::spawn(async move {
            if let Err(e) = open_live_session(&app.state::<Director>()).await {
                eprintln!("[companion] could not open the live session: {e}");
            }
            WAITING.store(false, Ordering::SeqCst);
        });
    }
    Ok(())
}

async fn open_live_session(director: &Director) -> Result<(), String> {
    let start = Instant::now();
    let mut ready = Readiness::default();
    loop {
        tokio::time::sleep(LOOK_EVERY).await;
        let players = director.players().await;
        // You were quicker.
        if players.as_ref().is_ok_and(|p| !p.is_empty()) || start.elapsed() >= GIVE_UP {
            return Ok(());
        }
        if ready.look(LOOK_EVERY, players.is_ok(), &director.system_windows()) {
            break;
        }
    }
    let Some(id) = live_session::find(live_session::DEFAULT_URL, epoch_ms() as i64).await? else { return Ok(()) };
    open(Some(format!("multiviewer://app/content/{id}"))).await?;
    tokio::time::sleep(BETWEEN_LINKS).await;
    // Everything Companion shows comes from Live Timing.
    open(Some("multiviewer://app/live-timing".to_string())).await
}
