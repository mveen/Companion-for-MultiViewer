pub mod client;
pub mod model;

use client::{EventSink, Shared, SharedState};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

/// Stuurt events van de verbindingslogica naar alle vensters.
struct TauriSink(AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.0.emit(event, payload);
    }
}

/// Geeft de laatst bekende toestand aan een venster dat net is geopend.
#[tauri::command]
fn current_state(state: tauri::State<'_, SharedState>) -> Shared {
    state.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(SharedState::default())
        .setup(|app| {
            let sink = TauriSink(app.handle().clone());
            let shared = app.state::<SharedState>().inner().clone();
            tauri::async_runtime::spawn(client::run(sink, shared));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![current_state])
        .run(tauri::generate_context!())
        .expect("fout bij het starten van de applicatie");
}
