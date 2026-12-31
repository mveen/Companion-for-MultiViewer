//! Starts MultiViewer, so that you only have to open one app. Whether and when is decided by the
//! settings window (`src/lib/config/multiviewer.svelte.ts`).

/// How macOS knows MultiViewer, wherever it is installed and whatever the file is called.
#[cfg(target_os = "macos")]
const BUNDLE_ID: &str = "com.electron.multiviewer-for-f1";

/// Error `notFound` if macOS does not know the app. If it already runs, it only comes to the front.
#[tauri::command]
pub async fn start_multiviewer() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let open = || std::process::Command::new("/usr/bin/open").args(["-b", BUNDLE_ID]).status();
        let status = tauri::async_runtime::spawn_blocking(open).await.map_err(|e| e.to_string())?;
        if status.map_err(|e| e.to_string())?.success() {
            return Ok(());
        }
    }
    Err("notFound".to_string())
}
