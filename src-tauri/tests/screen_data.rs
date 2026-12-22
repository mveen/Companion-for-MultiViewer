//! Maakt de voorbeelddata voor de schermtests (`src/screens/data`): draait de echte
//! kern tegen `tools/mock-multiviewer.mjs` en bewaart wat de vensters zouden krijgen.
//! Geen gewone test; `npm run screens:data` start hem.

use companion_for_multiviewer_lib::client::{run_with_url, EventSink, SharedState};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Onthoudt de race control-berichten; de rest staat in de gedeelde toestand.
#[derive(Clone, Default)]
struct Messages(Arc<Mutex<Vec<Value>>>);

impl EventSink for Messages {
    fn emit(&self, event: &str, payload: Value) {
        if event == "raceControl" {
            self.0.lock().unwrap().push(payload);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "alleen via npm run screens:data"]
async fn write_screen_data() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} ontbreekt"));
    let seconds: u64 = var("COMPANION_MOCK_SECONDS").parse().unwrap();
    let messages = Messages::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(
        messages.clone(),
        shared.clone(),
        var("COMPANION_MOCK_URL"),
        Duration::from_millis(250),
    ));
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    task.abort();
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let state = shared.lock().unwrap().clone();
    assert!(state.field.is_some(), "geen gegevens van de nagebootste MultiViewer");
    let out = json!({ "at": at, "shared": state, "raceControl": *messages.0.lock().unwrap() });
    std::fs::write(var("COMPANION_SCREEN_DATA"), serde_json::to_string(&out).unwrap() + "\n").unwrap();
}
