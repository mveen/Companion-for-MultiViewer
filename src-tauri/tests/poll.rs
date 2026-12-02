//! Integratietest: de echte verbindingslogica tegen een nagebootste
//! MultiViewer-server (gewone TCP-server, geen Tauri nodig).

use companion_for_multiviewer_lib::client::{run_with_url, EventSink, SharedState};
use companion_for_multiviewer_lib::model::{ConnectionState, SectorFlag, TrackState};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Wat de nagebootste server antwoordt.
#[derive(Clone)]
enum Mode {
    /// Antwoord met dit JSON-lichaam, HTTP 200.
    Body(Value),
    /// HTTP-foutcode.
    Status(u16),
    /// Verbinding meteen verbreken (MultiViewer niet bereikbaar).
    Close,
}

type SharedMode = Arc<Mutex<Mode>>;

async fn start_server(mode: SharedMode) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let mode = mode.lock().unwrap().clone();
            tokio::spawn(async move {
                if matches!(mode, Mode::Close) {
                    return; // socket wordt gesloten bij het verlaten van dit blok
                }
                // Lees het hele verzoek (koptekst + lichaam), zodat de client niet vastloopt.
                let mut buf = Vec::new();
                let mut chunk = [0u8; 2048];
                loop {
                    let Ok(n) = socket.read(&mut chunk).await else { return };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if buf.len() >= pos + 4 + length {
                            break;
                        }
                    }
                }
                let (status, body) = match mode {
                    Mode::Body(v) => (200, v.to_string()),
                    Mode::Status(code) => (code, String::from("{}")),
                    Mode::Close => unreachable!(),
                };
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/api/graphql")
}

/// Legt alle events vast die de verbindingslogica verstuurt.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<(String, Value)>>>);

impl EventSink for Recorder {
    fn emit(&self, event: &str, payload: Value) {
        self.0.lock().unwrap().push((event.to_string(), payload));
    }
}

impl Recorder {
    fn count(&self, event: &str) -> usize {
        self.0.lock().unwrap().iter().filter(|(e, _)| e == event).count()
    }
    fn last(&self, event: &str) -> Option<Value> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(e, _)| e == event)
            .map(|(_, v)| v.clone())
    }
}

async fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("time-out terwijl er gewacht werd op: {what}");
}

fn state_with(track_code: &str, messages: Vec<&str>) -> Value {
    let items: Vec<Value> = messages
        .into_iter()
        .map(|m| json!({ "Utc": format!("utc-{m}"), "Lap": 1, "Category": "Other", "Message": m }))
        .collect();
    json!({ "data": { "f1LiveTimingState": {
        "TrackStatus": { "Status": track_code, "Message": "x" },
        "SessionStatus": { "Status": "Started" },
        "RaceControlMessages": { "Messages": items }
    } } })
}

#[tokio::test(flavor = "multi_thread")]
async fn follows_multiviewer_through_all_situations() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_with("1", vec!["FIRST"]))));
    let url = start_server(mode.clone()).await;

    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(40),
    ));

    // 1. Gegevens ontvangen.
    wait_until("verbonden met gegevens", || {
        let s = shared.lock().unwrap();
        s.connection == Some(ConnectionState::Connected)
            && s.snapshot.as_ref().map(|x| x.track) == Some(TrackState::AllClear)
    })
    .await;

    // 2. Berichten die er al waren worden niet opnieuw getoond; zonder wijziging geen extra events.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(recorder.count("connection"), 1);
    assert_eq!(recorder.count("snapshot"), 1);
    assert_eq!(recorder.count("raceControl"), 0);

    // 3. Een nieuw bericht komt precies één keer door, samen met de nieuwe baanstatus.
    *mode.lock().unwrap() = Mode::Body(state_with("2", vec!["FIRST", "SECOND"]));
    wait_until("nieuw bericht", || recorder.count("raceControl") == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.count("raceControl"), 1);
    assert_eq!(recorder.count("snapshot"), 2);
    assert_eq!(recorder.last("raceControl").unwrap()["message"], json!("SECOND"));
    assert_eq!(recorder.last("raceControl").unwrap()["kind"], json!("other"));

    // 4. Terugspoelen toont niets; opnieuw voorbij het bericht wel weer.
    *mode.lock().unwrap() = Mode::Body(state_with("1", vec!["FIRST"]));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.count("raceControl"), 1);
    *mode.lock().unwrap() = Mode::Body(state_with("1", vec!["FIRST", "SECOND"]));
    wait_until("opnieuw getoond na terugspoelen", || recorder.count("raceControl") == 2).await;

    // 5. Twee berichten tegelijk: beide komen door, in volgorde.
    *mode.lock().unwrap() = Mode::Body(state_with("1", vec!["FIRST", "SECOND", "THIRD", "FOURTH"]));
    wait_until("twee nieuwe berichten", || recorder.count("raceControl") == 4).await;
    let events = recorder.0.lock().unwrap().clone();
    let texts: Vec<String> = events
        .iter()
        .filter(|(e, _)| e == "raceControl")
        .map(|(_, v)| v["message"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(texts, vec!["SECOND", "SECOND", "THIRD", "FOURTH"]);

    // 6. MultiViewer draait, maar er is geen sessie.
    *mode.lock().unwrap() = Mode::Body(json!({ "data": { "f1LiveTimingState": null } }));
    wait_until("wachten op sessie", || {
        let s = shared.lock().unwrap();
        s.connection == Some(ConnectionState::WaitingForSession) && s.snapshot.is_none()
    })
    .await;
    assert_eq!(recorder.last("snapshot").unwrap(), Value::Null);

    // 7. MultiViewer niet bereikbaar.
    *mode.lock().unwrap() = Mode::Close;
    wait_until("verbinding verbroken", || {
        matches!(
            shared.lock().unwrap().connection,
            Some(ConnectionState::Disconnected { .. })
        )
    })
    .await;

    // 8. Herstel: de berichten van de nieuwe sessie zijn het nieuwe beginpunt, dus niet "nieuw".
    *mode.lock().unwrap() = Mode::Body(state_with("4", vec!["BACK"]));
    wait_until("hersteld", || {
        let s = shared.lock().unwrap();
        s.connection == Some(ConnectionState::Connected)
            && s.snapshot.as_ref().map(|x| x.track) == Some(TrackState::SafetyCar)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.count("raceControl"), 4);

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn reports_http_errors_and_graphql_errors() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Status(500)));
    let url = start_server(mode.clone()).await;
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(
        Recorder::default(),
        shared.clone(),
        url,
        Duration::from_millis(40),
    ));

    wait_until("HTTP 500 gemeld", || {
        matches!(
            &shared.lock().unwrap().connection,
            Some(ConnectionState::Disconnected { reason }) if reason.contains("500")
        )
    })
    .await;

    *mode.lock().unwrap() = Mode::Body(json!({ "errors": [{ "message": "boom" }] }));
    wait_until("GraphQL-fout gemeld", || {
        matches!(
            &shared.lock().unwrap().connection,
            Some(ConnectionState::Disconnected { reason }) if reason.contains("GraphQL") && reason.contains("boom")
        )
    })
    .await;

    task.abort();
}

fn state_with_sector_flags(items: Vec<Value>) -> Value {
    json!({ "data": { "f1LiveTimingState": {
        "TrackStatus": { "Status": "2", "Message": "Yellow" },
        "SessionStatus": { "Status": "Started" },
        "RaceControlMessages": { "Messages": items }
    } } })
}

fn sector_message(message: &str, flag: &str, scope: &str, sector: Option<u32>) -> Value {
    let mut v = json!({ "Utc": "2026-08-23T12:30:39", "Lap": 1, "Category": "Flag",
        "Flag": flag, "Scope": scope, "Message": message });
    if let Some(n) = sector {
        v["Sector"] = json!(n);
    }
    v
}

#[tokio::test(flavor = "multi_thread")]
async fn sector_overview_follows_flags_and_replay_seeking() {
    let yellow14 = sector_message("YELLOW IN TRACK SECTOR 14", "YELLOW", "Sector", Some(14));
    let double7 = sector_message("DOUBLE YELLOW IN TRACK SECTOR 7", "DOUBLE YELLOW", "Sector", Some(7));
    let clear14 = sector_message("CLEAR IN TRACK SECTOR 14", "CLEAR", "Sector", Some(14));

    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_with_sector_flags(vec![
        yellow14.clone(),
        double7.clone(),
    ]))));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(40),
    ));

    // 1. Twee sectoren met een vlag.
    wait_until("twee gevlagde sectoren", || {
        shared
            .lock()
            .unwrap()
            .sectors
            .as_ref()
            .map(|o| o.flagged.len())
            == Some(2)
    })
    .await;
    {
        let s = shared.lock().unwrap();
        let o = s.sectors.as_ref().unwrap();
        assert_eq!(o.highest, 14);
        assert_eq!((o.flagged[0].sector, o.flagged[0].flag), (7, SectorFlag::DoubleYellow));
        assert_eq!((o.flagged[1].sector, o.flagged[1].flag), (14, SectorFlag::Yellow));
    }

    // 2. Zonder wijziging geen extra events.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.count("sectors"), 1);

    // 3. Sector 14 wordt weer vrij.
    *mode.lock().unwrap() = Mode::Body(state_with_sector_flags(vec![
        yellow14.clone(),
        double7.clone(),
        clear14,
    ]));
    wait_until("sector 14 vrij", || {
        shared
            .lock()
            .unwrap()
            .sectors
            .as_ref()
            .map(|o| o.flagged.len())
            == Some(1)
    })
    .await;
    assert_eq!(recorder.count("sectors"), 2);

    // 4. Terugspoelen: alleen het eerste bericht bestaat nog.
    *mode.lock().unwrap() = Mode::Body(state_with_sector_flags(vec![yellow14]));
    wait_until("teruggespoeld", || {
        let s = shared.lock().unwrap();
        let o = s.sectors.as_ref();
        o.map(|o| o.flagged.len()) == Some(1) && o.map(|o| o.flagged[0].sector) == Some(14)
    })
    .await;

    // 5. Geen sessie: overzicht verdwijnt.
    *mode.lock().unwrap() = Mode::Body(json!({ "data": { "f1LiveTimingState": null } }));
    wait_until("geen overzicht zonder sessie", || shared.lock().unwrap().sectors.is_none()).await;
    assert_eq!(recorder.last("sectors").unwrap(), Value::Null);

    task.abort();
}
