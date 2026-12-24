//! Integration test: the real connection logic against a fake
//! MultiViewer server (ordinary TCP server, no Tauri needed).

use companion_for_multiviewer_lib::client::{
    Demand, EventSink, Need, SharedState, run_with_circuits, run_with_config, run_with_demand, run_with_url,
};
use companion_for_multiviewer_lib::contract::Issue;
use companion_for_multiviewer_lib::crash::CrashConfig;
use companion_for_multiviewer_lib::model::{ConnectionState, SectorFlag, TrackState};
use companion_for_multiviewer_lib::multiviewer::MultiViewer;
use companion_for_multiviewer_lib::positions;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Notify;

/// What the fake server answers.
#[derive(Clone)]
enum Mode {
    /// Answer with this JSON body, HTTP 200.
    Body(Value),
    /// GraphQL error as soon as the player clock is asked for; otherwise this body.
    NoClock(Value),
    /// Like the real MultiViewer (HTTP 400) that does not know the new name of the clock.
    OldClock(Value),
    /// GraphQL error as soon as `TimingStats` is asked for; otherwise this body.
    NoStats(Value),
    /// The separate question for the pit lane times takes long; the rest gets this body at once.
    SlowPits(Value),
    /// The separate question for the car positions takes this long; the rest gets this body at once.
    SlowPositions(Value, Duration),
    /// HTTP error code.
    Status(u16),
    /// Drop the connection at once (MultiViewer not reachable).
    Close,
}

type SharedMode = Arc<Mutex<Mode>>;

async fn start_server(mode: SharedMode) -> String {
    start_logged_server(mode).await.0
}

/// Like `start_server`, and remembers every request received (with body) and when.
async fn start_logged_server(mode: SharedMode) -> (String, RequestLog) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let log = RequestLog::default();
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let mode = mode.lock().unwrap().clone();
            let seen = seen.clone();
            tokio::spawn(async move {
                if matches!(mode, Mode::Close) {
                    return; // socket is closed on leaving this block
                }
                // Read the whole request (header + body), so that the client does not get stuck.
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
                seen.lock().unwrap().push((Instant::now(), String::from_utf8_lossy(&buf).to_string()));
                let asked_clock = String::from_utf8_lossy(&buf).contains("liveTimingClock");
                let asked_stats = String::from_utf8_lossy(&buf).contains("TimingStats");
                if matches!(mode, Mode::SlowPits(_)) && String::from_utf8_lossy(&buf).contains("PitLaneTimeCollection")
                {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                if let Mode::SlowPositions(_, wait) = &mode
                    && String::from_utf8_lossy(&buf).contains("{ Position }")
                {
                    tokio::time::sleep(*wait).await;
                }
                let (status, body) = match mode {
                    Mode::NoClock(_) if asked_clock => {
                        (200, json!({"errors": [{"message": "no clock"}], "data": null}).to_string())
                    }
                    Mode::NoClock(v) => (200, v.to_string()),
                    Mode::OldClock(_) if String::from_utf8_lossy(&buf).contains("f1LiveTimingClock") => (
                        400,
                        json!({"errors": [{"message": "Cannot query field \"f1LiveTimingClock\" on type \"Query\"."}]})
                            .to_string(),
                    ),
                    Mode::OldClock(v) => (200, v.to_string()),
                    Mode::NoStats(_) if asked_stats => {
                        (200, json!({"errors": [{"message": "unknown field"}], "data": null}).to_string())
                    }
                    Mode::NoStats(v) => (200, v.to_string()),
                    Mode::Body(v) | Mode::SlowPits(v) | Mode::SlowPositions(v, _) => (200, v.to_string()),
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
    (format!("http://{addr}/api/graphql"), log)
}

type RequestLog = Arc<Mutex<Vec<(Instant, String)>>>;

/// Records all events that the connection logic sends.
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
        self.0.lock().unwrap().iter().rev().find(|(e, _)| e == event).map(|(_, v)| v.clone())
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
    panic!("timed out while waiting for: {what}");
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
    let task = tokio::spawn(run_with_url(recorder.clone(), shared.clone(), url, Duration::from_millis(40)));

    // 1. Receiving data.
    wait_until("connected with data", || {
        let s = shared.lock().unwrap();
        s.connection == Some(ConnectionState::Connected)
            && s.snapshot.as_ref().map(|x| x.track) == Some(TrackState::AllClear)
    })
    .await;

    // 2. Messages that were already there are not shown again; without a change no extra events.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(recorder.count("connection"), 1);
    assert_eq!(recorder.count("snapshot"), 1);
    assert_eq!(recorder.count("raceControl"), 0);

    // 3. A new message comes through exactly once, together with the new track status.
    *mode.lock().unwrap() = Mode::Body(state_with("2", vec!["FIRST", "SECOND"]));
    wait_until("new message", || recorder.count("raceControl") == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.count("raceControl"), 1);
    assert_eq!(recorder.count("snapshot"), 2);
    assert_eq!(recorder.last("raceControl").unwrap()["message"], json!("SECOND"));
    assert_eq!(recorder.last("raceControl").unwrap()["kind"], json!("other"));

    // 4. Scrubbing back shows nothing; passing the message again does show it again.
    *mode.lock().unwrap() = Mode::Body(state_with("1", vec!["FIRST"]));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.count("raceControl"), 1);
    *mode.lock().unwrap() = Mode::Body(state_with("1", vec!["FIRST", "SECOND"]));
    wait_until("shown again after scrubbing back", || recorder.count("raceControl") == 2).await;

    // 5. Two messages at once: both come through, in order.
    *mode.lock().unwrap() = Mode::Body(state_with("1", vec!["FIRST", "SECOND", "THIRD", "FOURTH"]));
    wait_until("two new messages", || recorder.count("raceControl") == 4).await;
    let events = recorder.0.lock().unwrap().clone();
    let texts: Vec<String> = events
        .iter()
        .filter(|(e, _)| e == "raceControl")
        .map(|(_, v)| v["message"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(texts, vec!["SECOND", "SECOND", "THIRD", "FOURTH"]);

    // 6. MultiViewer is running, but there is no session.
    *mode.lock().unwrap() = Mode::Body(json!({ "data": { "f1LiveTimingState": null } }));
    wait_until("waiting for session", || {
        let s = shared.lock().unwrap();
        s.connection == Some(ConnectionState::WaitingForSession) && s.snapshot.is_none()
    })
    .await;
    assert_eq!(recorder.last("snapshot").unwrap(), Value::Null);

    // 7. MultiViewer not reachable.
    *mode.lock().unwrap() = Mode::Close;
    wait_until("connection lost", || {
        matches!(shared.lock().unwrap().connection, Some(ConnectionState::Disconnected { .. }))
    })
    .await;

    // 8. Recovery: the messages of the new session are the new starting point, so not "new".
    *mode.lock().unwrap() = Mode::Body(state_with("4", vec!["BACK"]));
    wait_until("recovered", || {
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
    let task = tokio::spawn(run_with_url(Recorder::default(), shared.clone(), url, Duration::from_millis(40)));

    wait_until("HTTP 500 reported", || {
        matches!(
            &shared.lock().unwrap().connection,
            Some(ConnectionState::Disconnected { reason }) if reason.contains("500")
        )
    })
    .await;

    *mode.lock().unwrap() = Mode::Body(json!({ "errors": [{ "message": "boom" }] }));
    wait_until("GraphQL error reported", || {
        matches!(
            &shared.lock().unwrap().connection,
            Some(ConnectionState::Disconnected { reason }) if reason.contains("GraphQL") && reason.contains("boom")
        )
    })
    .await;
    // MultiViewer answers, but refuses the question: the settings window must report that.
    assert_eq!(shared.lock().unwrap().data_issues, vec![Issue::Query]);

    *mode.lock().unwrap() = Mode::Status(500);
    wait_until("report gone again when MultiViewer does not answer at all", || {
        shared.lock().unwrap().data_issues.is_empty()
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

    let mode: SharedMode =
        Arc::new(Mutex::new(Mode::Body(state_with_sector_flags(vec![yellow14.clone(), double7.clone()]))));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(recorder.clone(), shared.clone(), url, Duration::from_millis(40)));

    // 1. Two sectors with a flag.
    wait_until("two flagged sectors", || shared.lock().unwrap().sectors.as_ref().map(|o| o.flagged.len()) == Some(2))
        .await;
    {
        let s = shared.lock().unwrap();
        let o = s.sectors.as_ref().unwrap();
        assert_eq!(o.highest, 14);
        assert_eq!((o.flagged[0].sector, o.flagged[0].flag), (7, SectorFlag::DoubleYellow));
        assert_eq!((o.flagged[1].sector, o.flagged[1].flag), (14, SectorFlag::Yellow));
    }

    // 2. Without a change no extra events.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(recorder.count("sectors"), 1);

    // 3. Sector 14 becomes clear again.
    *mode.lock().unwrap() = Mode::Body(state_with_sector_flags(vec![yellow14.clone(), double7.clone(), clear14]));
    wait_until("sector 14 clear", || shared.lock().unwrap().sectors.as_ref().map(|o| o.flagged.len()) == Some(1)).await;
    assert_eq!(recorder.count("sectors"), 2);

    // 4. Scrubbing back: only the first message still exists.
    *mode.lock().unwrap() = Mode::Body(state_with_sector_flags(vec![yellow14]));
    wait_until("scrubbed back", || {
        let s = shared.lock().unwrap();
        let o = s.sectors.as_ref();
        o.map(|o| o.flagged.len()) == Some(1) && o.map(|o| o.flagged[0].sector) == Some(14)
    })
    .await;

    // 5. No session: the overview disappears.
    *mode.lock().unwrap() = Mode::Body(json!({ "data": { "f1LiveTimingState": null } }));
    wait_until("no overview without a session", || shared.lock().unwrap().sectors.is_none()).await;
    assert_eq!(recorder.last("sectors").unwrap(), Value::Null);

    task.abort();
}

// --- sectors of the circuit ---

fn state_on_circuit(key: u32, start_date: &str, items: Vec<Value>) -> Value {
    json!({ "data": { "f1LiveTimingState": {
        "TrackStatus": { "Status": "1", "Message": "AllClear" },
        "SessionStatus": { "Status": "Started" },
        "SessionInfo": { "Type": "Race", "StartDate": start_date,
            "Meeting": { "Circuit": { "Key": key } } },
        "RaceControlMessages": { "Messages": items }
    } } })
}

fn circuit_body(count: u32) -> Value {
    let sectors: Vec<Value> = (1..=count).map(|n| json!({ "number": n })).collect();
    json!({ "marshalSectors": sectors, "circuitKey": 55 })
}

/// Like `start_server`, but counts the requests and remembers the last path.
async fn start_counting_server(body: Value) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let requests: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = requests.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let (body, seen) = (body.to_string(), seen.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 2048];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(n) = socket.read(&mut chunk).await else { return };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let line = String::from_utf8_lossy(&buf).lines().next().unwrap_or("").to_string();
                seen.lock().unwrap().push(line);
                let response = format!(
                    "HTTP/1.1 200 X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (format!("http://{addr}/api/v1/circuits"), requests)
}

#[tokio::test(flavor = "multi_thread")]
async fn sector_total_comes_from_the_circuit_data_and_is_fetched_once() {
    let yellow3 = sector_message("YELLOW IN TRACK SECTOR 3", "YELLOW", "Sector", Some(3));
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_on_circuit(55, "2025-08-29T12:30:00", vec![yellow3]))));
    let url = start_server(mode).await;
    let (circuit_url, requests) = start_counting_server(circuit_body(19)).await;

    let shared = SharedState::default();
    let task = tokio::spawn(run_with_circuits(
        Recorder::default(),
        shared.clone(),
        url,
        Duration::from_millis(20),
        CrashConfig::default(),
        circuit_url,
    ));

    wait_until("sector total from the circuit data", || {
        shared.lock().unwrap().sectors.as_ref().and_then(|o| o.total) == Some(19)
    })
    .await;
    // Meanwhile the overview simply keeps following the flags.
    assert_eq!(shared.lock().unwrap().sectors.as_ref().unwrap().flagged.len(), 1);

    // Keep polling a little longer: the circuit is not fetched again.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let seen = requests.lock().unwrap().clone();
    assert_eq!(seen.len(), 1, "circuit data must be fetched once: {seen:?}");
    assert!(seen[0].starts_with("GET /api/v1/circuits/55/2025 "), "{seen:?}");

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn session_circuit_is_shared_once_and_survives_losing_multiviewer() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_on_circuit(10, "2026-03-08T04:00:00", vec![]))));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_circuits(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(20),
        CrashConfig::default(),
        "http://127.0.0.1:1/api/v1/circuits".to_string(),
    ));

    wait_until("circuit of the session", || shared.lock().unwrap().circuit == Some(10)).await;
    *mode.lock().unwrap() = Mode::Close;
    wait_until("connection gone", || {
        matches!(shared.lock().unwrap().connection, Some(ConnectionState::Disconnected { .. }))
    })
    .await;
    assert_eq!(shared.lock().unwrap().circuit, Some(10));
    assert_eq!(recorder.count("circuit"), 1);

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_session_type_is_sent_once_per_session() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_on_circuit(10, "2026-03-07T05:00:00", vec![]))));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_circuits(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(20),
        CrashConfig::default(),
        "http://127.0.0.1:1/api/v1/circuits".to_string(),
    ));

    wait_until("kind of session", || recorder.count("sessionType") == 1).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(recorder.count("sessionType"), 1, "same session: not again");
    assert_eq!(recorder.last("sessionType").unwrap()["kind"], "race");

    // Another session (another start time) is reported again.
    *mode.lock().unwrap() = Mode::Body(state_on_circuit(10, "2026-03-08T04:00:00", vec![]));
    wait_until("new session", || recorder.count("sessionType") == 2).await;
    assert_eq!(shared.lock().unwrap().session_type.as_ref().unwrap().kind.name(), "race");

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn unreachable_circuit_data_does_not_disturb_the_rest() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_on_circuit(55, "2025-08-29T12:30:00", vec![]))));
    let url = start_server(mode).await;
    // Nothing listens on this address: the circuit data is not reachable.
    let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_url = format!("http://{}/api/v1/circuits", dead.local_addr().unwrap());
    drop(dead);

    let shared = SharedState::default();
    let task = tokio::spawn(run_with_circuits(
        Recorder::default(),
        shared.clone(),
        url,
        Duration::from_millis(20),
        CrashConfig::default(),
        dead_url,
    ));

    wait_until("overview without circuit data", || shared.lock().unwrap().sectors.is_some()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let state = shared.lock().unwrap();
    assert_eq!(state.connection, Some(ConnectionState::Connected));
    assert_eq!(state.sectors.as_ref().unwrap().total, None);
    drop(state);

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shape_of_the_circuit_and_the_cars_on_it_reach_the_window_that_asks() {
    let mut body = state_on_circuit(55, "2025-08-29T12:30:00", vec![]);
    body["data"]["f1LiveTimingState"]["Position"] = json!({ "Position": [
        { "Timestamp": "2025-08-31T14:10:00.500Z", "Entries": { "16": { "Status": "OnTrack", "X": 1500, "Y": 2700, "Z": 5 } } }
    ] });
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(body)));
    let url = start_server(mode.clone()).await;
    let line: Vec<u32> = (0..60).collect();
    let sectors: Vec<Value> = (1..=3).map(|n| json!({ "number": n, "trackPosition": { "x": n, "y": n } })).collect();
    let (circuit_url, _) =
        start_counting_server(json!({ "x": line, "y": line, "rotation": 0, "marshalSectors": sectors })).await;

    let shared = SharedState::default();
    let recorder = Recorder::default();
    let task = tokio::spawn(run_with_circuits(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(20),
        CrashConfig::default(),
        circuit_url,
    ));
    wait_until("track shape", || shared.lock().unwrap().track_shape.is_some()).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(recorder.count("trackShape"), 1);
    // Nobody asked for the cars yet.
    assert_eq!(recorder.count("positions"), 0);

    positions::set_wanted(true);
    wait_until("car positions", || shared.lock().unwrap().positions.is_some()).await;
    assert_eq!(recorder.last("positions").unwrap()["cars"], json!([{ "number": "16", "x": 1500, "y": 2700 }]));
    positions::set_wanted(false);
    wait_until("no more positions", || shared.lock().unwrap().positions.is_none()).await;
    task.abort();
}

// --- crash detection ---

fn crash_body(utc: u32, speed: f64) -> Value {
    json!({ "data": { "f1LiveTimingState": {
        "TrackStatus": { "Status": "1", "Message": "AllClear" },
        "SessionStatus": { "Status": "Started" },
        "SessionInfo": { "Type": "Race" },
        "RaceControlMessages": { "Messages": [] },
        "DriverList": { "1": { "RacingNumber": "1", "Tla": "VER", "FirstName": "Max",
                               "LastName": "Verstappen", "TeamColour": "3671C6" } },
        "CarData": { "Entries": [ { "Utc": format!("u{utc:06}"),
                                    "Cars": { "1": { "Channels": { "0": 10500, "2": speed, "3": 5 } } } } ] },
        "TimingData": { "Lines": { "1": { "Position": "1", "InPit": false, "PitOut": false } } }
    } } })
}

/// Puts a new measurement ready `times` times, slightly faster than the poll interval (40 ms).
async fn drive(mode: &SharedMode, counter: &mut u32, speed: f64, times: u32) {
    for _ in 0..times {
        *counter += 1;
        *mode.lock().unwrap() = Mode::Body(crash_body(*counter, speed));
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

fn crash_config(display_ms: u64) -> CrashConfig {
    CrashConfig { display_ms, start_grace_ms: 0, ..CrashConfig::default() }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_car_is_reported_once_and_disappears_after_the_display_time() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(crash_body(0, 250.0))));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_config(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(40),
        crash_config(400),
    ));
    let mut n = 0;

    // 1. Driving normally: no alert.
    drive(&mode, &mut n, 250.0, 12).await;
    assert!(shared.lock().unwrap().crashes.is_empty());
    assert_eq!(recorder.count("crashes"), 0);

    // 2. Coming to a stop: after a few measurements the driver appears.
    drive(&mode, &mut n, 0.0, 2).await;
    assert!(shared.lock().unwrap().crashes.is_empty(), "reported too early");
    drive(&mode, &mut n, 0.0, 4).await;
    wait_until("alert", || shared.lock().unwrap().crashes.len() == 1).await;
    let event = recorder.last("crashes").unwrap();
    assert_eq!(event[0]["name"], json!("Max VERSTAPPEN"));
    assert_eq!(event[0]["tla"], json!("VER"));
    assert_eq!(event[0]["color"], json!("#3671C6"));
    assert_eq!(event[0]["id"], json!(1));

    // 3. After the display time the driver is gone, and does not come back while the car
    // stands still.
    drive(&mode, &mut n, 0.0, 25).await;
    wait_until("alert gone", || shared.lock().unwrap().crashes.is_empty()).await;
    drive(&mode, &mut n, 0.0, 25).await;
    assert!(shared.lock().unwrap().crashes.is_empty());
    assert_eq!(recorder.count("crashes"), 2); // appearing + disappearing
    // In the field (My driver) the car stays stopped until it drives off.
    let stopped = || shared.lock().unwrap().field.as_ref().is_some_and(|f| f.cars[0].stopped);
    wait_until("stopped in the field", stopped).await;

    // 4. Driving again and coming to a stop again: a new alert with a new number.
    drive(&mode, &mut n, 250.0, 8).await;
    drive(&mode, &mut n, 0.0, 8).await;
    wait_until("second alert", || shared.lock().unwrap().crashes.len() == 1).await;
    assert_eq!(recorder.last("crashes").unwrap()[0]["id"], json!(2));

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pit_stops_go_with_the_session() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(crash_body(0, 250.0))));
    let url = start_server(mode.clone()).await;
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(Recorder::default(), shared.clone(), url, Duration::from_millis(40)));
    wait_until("pit stops", || shared.lock().unwrap().pits.is_some()).await;
    *mode.lock().unwrap() = Mode::Body(json!({ "data": { "f1LiveTimingState": null } }));
    wait_until("no pit stops", || shared.lock().unwrap().pits.is_none()).await;
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn alerts_are_cleared_when_multiviewer_goes_away_or_has_no_session() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(crash_body(0, 250.0))));
    let url = start_server(mode.clone()).await;
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_config(
        Recorder::default(),
        shared.clone(),
        url,
        Duration::from_millis(40),
        crash_config(60_000),
    ));
    let mut n = 0;

    drive(&mode, &mut n, 250.0, 8).await;
    drive(&mode, &mut n, 0.0, 8).await;
    wait_until("alert", || shared.lock().unwrap().crashes.len() == 1).await;

    *mode.lock().unwrap() = Mode::Body(json!({ "data": { "f1LiveTimingState": null } }));
    wait_until("cleared without a session", || shared.lock().unwrap().crashes.is_empty()).await;

    drive(&mode, &mut n, 250.0, 8).await;
    drive(&mode, &mut n, 0.0, 8).await;
    wait_until("an alert again", || shared.lock().unwrap().crashes.len() == 1).await;

    *mode.lock().unwrap() = Mode::Close;
    wait_until("cleared without a connection", || shared.lock().unwrap().crashes.is_empty()).await;

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn session_time_is_sent_and_removed_when_multiviewer_disappears() {
    let body = json!({"data": {
        "f1LiveTimingState": {
            "TrackStatus": {"Status": "1", "Message": "AllClear"},
            "SessionStatus": {"Status": "Started"},
            "ExtrapolatedClock": {"Utc": "2026-08-23T13:30:00.500Z", "Remaining": "01:58:00", "Extrapolating": true}
        },
        "liveTimingClock": {"paused": true, "systemTime": "1796301945615", "trackTime": "1787492230696"}
    }});
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(body)));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(recorder.clone(), shared.clone(), url, Duration::from_millis(20)));

    let wait_for = |wanted: Option<u32>| {
        let shared = shared.clone();
        async move {
            let start = Instant::now();
            while shared.lock().unwrap().remaining != wanted {
                assert!(start.elapsed() < Duration::from_secs(5), "waiting for {wanted:?}");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
    };
    wait_for(Some(6650)).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(recorder.count("remaining"), 1, "a paused replay sends the time once");
    *mode.lock().unwrap() = Mode::Close;
    wait_for(None).await;
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_multiviewer_still_gives_the_clock_under_its_old_name() {
    let body = json!({"data": {
        "f1LiveTimingState": {
            "TrackStatus": {"Status": "1", "Message": "AllClear"},
            "SessionStatus": {"Status": "Started"},
            "ExtrapolatedClock": {"Utc": "2026-08-23T13:33:00Z", "Remaining": "01:58:00", "Extrapolating": true}
        },
        "liveTimingClock": {"paused": true, "systemTime": "1796301945615", "trackTime": "1787492230696"}
    }});
    let url = start_server(Arc::new(Mutex::new(Mode::OldClock(body)))).await;
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(Recorder::default(), shared.clone(), url, Duration::from_millis(20)));
    wait_until("remaining time", || shared.lock().unwrap().remaining.is_some()).await;
    assert_eq!(shared.lock().unwrap().connection, Some(ConnectionState::Connected));
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_on_the_player_clock_does_not_break_the_rest() {
    let body = json!({"data": {"f1LiveTimingState": {
        "TrackStatus": {"Status": "1", "Message": "AllClear"},
        "SessionStatus": {"Status": "Started"},
        "ExtrapolatedClock": {"Utc": "2026-08-23T13:33:00Z", "Remaining": "01:58:00", "Extrapolating": true}
    }}});
    let url = start_server(Arc::new(Mutex::new(Mode::NoClock(body)))).await;
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(Recorder::default(), shared.clone(), url, Duration::from_millis(20)));
    tokio::time::sleep(Duration::from_millis(500)).await;
    {
        let state = shared.lock().unwrap();
        assert_eq!(state.connection, Some(ConnectionState::Connected));
        assert_eq!(state.remaining, None, "a running clock without player time is not guessed");
    }
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_short_hiccup_keeps_the_alert_but_a_long_outage_clears_it() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(crash_body(0, 250.0))));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_config(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(40),
        crash_config(60_000),
    ));
    let mut n = 0;
    drive(&mode, &mut n, 250.0, 8).await;
    drive(&mode, &mut n, 0.0, 8).await;
    wait_until("alert", || shared.lock().unwrap().crashes.len() == 1).await;
    let (crashes, connections) = (recorder.count("crashes"), recorder.count("connection"));

    // Half a second of errors: nothing changes, not afterwards either.
    *mode.lock().unwrap() = Mode::Status(500);
    tokio::time::sleep(Duration::from_millis(500)).await;
    drive(&mode, &mut n, 0.0, 20).await;
    assert_eq!(recorder.count("crashes"), crashes);
    assert_eq!(recorder.count("connection"), connections);
    assert_eq!(shared.lock().unwrap().crashes[0].id, 1);

    // If the errors persist, the connection is gone and so is the alert.
    *mode.lock().unwrap() = Mode::Status(500);
    let began = Instant::now();
    wait_until("lost", || matches!(shared.lock().unwrap().connection, Some(ConnectionState::Disconnected { .. })))
        .await;
    assert!(began.elapsed() >= Duration::from_millis(2_900), "lost too soon");
    assert!(shared.lock().unwrap().crashes.is_empty());

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn qualifying_is_shared_and_works_without_timing_stats() {
    let body = json!({"data": {"f1LiveTimingState": {
        "TrackStatus": {"Status": "1", "Message": "AllClear"},
        "SessionStatus": {"Status": "Started"},
        "SessionInfo": {"Type": "Qualifying", "Name": "Qualifying"},
        "DriverList": {"44": {"Tla": "HAM", "LastName": "Hamilton"}},
        "TimingData": {"SessionPart": 2, "NoEntries": [22, 16, 10], "Lines": {
            "44": {"Position": "1", "NumberOfLaps": 4, "BestLapTimes": [{"Value": "1:28.0"}, {"Value": "1:27.5"}]}
        }}
    }}});
    let url = start_server(Arc::new(Mutex::new(Mode::NoStats(body)))).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(recorder.clone(), shared.clone(), url, Duration::from_millis(20)));
    wait_until("quali event", || recorder.last("quali").is_some_and(|q| !q.is_null())).await;
    let q = recorder.last("quali").unwrap();
    assert_eq!(q["through"], json!(10));
    assert_eq!(q["cars"][0]["best"], json!(87.5));
    assert_eq!(shared.lock().unwrap().connection, Some(ConnectionState::Connected));
    task.abort();
}

// --- taking it easier without a visible overlay ---

/// A `Demand` that does what `open` says, with a signal that the test gives itself.
fn demand(open: &Arc<AtomicBool>, wake: &Arc<Notify>, idle: Duration) -> Demand {
    let open = open.clone();
    Demand {
        need: Box::new(move || Need::overlay(open.load(Ordering::SeqCst))),
        wake: wake.clone(),
        idle_interval: idle,
    }
}

fn asks_car_data(log: &RequestLog) -> Vec<bool> {
    log.lock().unwrap().iter().map(|(_, r)| r.contains("CarData")).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_visible_overlay_it_asks_less_and_without_car_data() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_on_circuit(10, "2026-03-07T05:00:00", vec![]))));
    let (url, log) = start_logged_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let open = Arc::new(AtomicBool::new(false));
    let wake = Arc::new(Notify::new());
    let task = tokio::spawn(run_with_demand(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(20),
        CrashConfig::default(),
        demand(&open, &wake, Duration::from_millis(400)),
    ));

    // Connection status, kind of session and drivers simply arrive.
    wait_until("connected", || matches!(shared.lock().unwrap().connection, Some(ConnectionState::Connected))).await;
    wait_until("kind of session", || recorder.count("sessionType") == 1).await;
    assert!(shared.lock().unwrap().field.is_some(), "driver list for the settings");

    // In 1.1 s at most 4 requests (at full speed there would be ~50), no CarData.
    log.lock().unwrap().clear();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let idle = asks_car_data(&log);
    assert!((2..=4).contains(&idle.len()), "requests without an overlay: {}", idle.len());
    assert!(idle.iter().all(|asked| !asked), "no CarData without an overlay");

    // Overlay open: fast again at once (not only after 400 ms) and with CarData.
    log.lock().unwrap().clear();
    open.store(true, Ordering::SeqCst);
    wake.notify_one();
    let opened = Instant::now();
    wait_until("fast with CarData", || asks_car_data(&log).iter().filter(|a| **a).count() >= 5).await;
    assert!(opened.elapsed() < Duration::from_millis(400), "after {:?}", opened.elapsed());

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lights_get_live_data_without_any_overlay() {
    for crashes in [false, true] {
        let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(state_on_circuit(10, "2026-03-07T05:00:00", vec![]))));
        let (url, log) = start_logged_server(mode).await;
        let need = move || Need { overlay: false, lights: true, crashes };
        let task = tokio::spawn(run_with_demand(
            Recorder::default(),
            SharedState::default(),
            url,
            Duration::from_millis(20),
            CrashConfig::default(),
            Demand { need: Box::new(need), wake: Arc::default(), idle_interval: Duration::from_secs(60) },
        ));
        wait_until("fast, without an overlay", || log.lock().unwrap().len() >= 6).await;
        // The very first question may already be under way; the speeds only if the crash alert is on.
        let cars = asks_car_data(&log);
        assert_eq!(cars.last(), Some(&crashes), "{cars:?}");
        task.abort();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_is_still_detected_after_an_overlay_opens() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(crash_body(1, 200.0))));
    let url = start_server(mode.clone()).await;
    let recorder = Recorder::default();
    let shared = SharedState::default();
    let open = Arc::new(AtomicBool::new(false));
    let wake = Arc::new(Notify::new());
    let task = tokio::spawn(run_with_demand(
        recorder.clone(),
        shared.clone(),
        url,
        Duration::from_millis(20),
        crash_config(60_000),
        demand(&open, &wake, Duration::from_millis(100)),
    ));

    // Without an overlay: a stationary car gives no alert (no CarData asked for).
    let mut counter = 1;
    drive(&mode, &mut counter, 200.0, 5).await;
    drive(&mode, &mut counter, 0.0, 20).await;
    assert_eq!(recorder.count("crashes"), 0);

    // Crash window open: the detection works as always again.
    open.store(true, Ordering::SeqCst);
    wake.notify_one();
    drive(&mode, &mut counter, 200.0, 10).await;
    drive(&mode, &mut counter, 0.0, 20).await;
    wait_until("crash alert", || !shared.lock().unwrap().crashes.is_empty()).await;

    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_hiccup_the_full_question_comes_back() {
    let body = state_with("1", vec![]);
    let mode: SharedMode = Arc::new(Mutex::new(Mode::Body(body.clone())));
    let (url, log) = start_logged_server(mode.clone()).await;
    let asked_stats = || log.lock().unwrap().last().unwrap().1.contains("TimingStats");
    let mut mv = MultiViewer::with_recheck(url, Duration::from_millis(300));
    mv.fetch(true).await.unwrap();
    assert!(asked_stats());
    *mode.lock().unwrap() = Mode::NoStats(body.clone());
    tokio::time::sleep(Duration::from_millis(10)).await;
    mv.fetch(true).await.unwrap();
    *mode.lock().unwrap() = Mode::Body(body);
    // Do not try again at every measurement, but do after a while.
    mv.fetch(true).await.unwrap();
    assert!(!asked_stats());
    tokio::time::sleep(Duration::from_millis(350)).await;
    mv.fetch(true).await.unwrap();
    assert!(asked_stats());
}

/// The pit lane times come in the background: a slow answer does not hold up the measurements.
#[tokio::test(flavor = "multi_thread")]
async fn slow_pit_lane_times_do_not_hold_up_the_rest() {
    let mode: SharedMode = Arc::new(Mutex::new(Mode::SlowPits(state_with("1", vec!["FIRST"]))));
    let (url, log) = start_logged_server(mode.clone()).await;
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(Recorder::default(), shared.clone(), url, Duration::from_millis(40)));
    wait_until("question for the pit lane times", || {
        log.lock().unwrap().iter().any(|(_, r)| r.contains("PitLaneTimeCollection"))
    })
    .await;
    let asked = Instant::now();
    *mode.lock().unwrap() = Mode::SlowPits(state_with("5", vec!["FIRST"]));
    wait_until("red flag", || shared.lock().unwrap().snapshot.as_ref().map(|s| s.track) == Some(TrackState::Red)).await;
    assert!(asked.elapsed() < Duration::from_secs(1), "after {:?}", asked.elapsed());
    task.abort();
}

/// The car positions too: a slow answer costs a measurement at most a fraction of a second.
#[tokio::test(flavor = "multi_thread")]
async fn slow_car_positions_do_not_hold_up_the_rest() {
    let slow = |track| Mode::SlowPositions(state_with(track, vec!["FIRST"]), Duration::from_secs(2));
    let mode: SharedMode = Arc::new(Mutex::new(slow("1")));
    let (url, log) = start_logged_server(mode.clone()).await;
    let shared = SharedState::default();
    let task = tokio::spawn(run_with_url(Recorder::default(), shared.clone(), url, Duration::from_millis(40)));
    let questions = || log.lock().unwrap().iter().filter(|(_, r)| r.contains("{ Position }")).count();
    wait_until("question for the positions", || questions() > 0).await;
    let asked = Instant::now();
    *mode.lock().unwrap() = slow("5");
    wait_until("red flag", || shared.lock().unwrap().snapshot.as_ref().map(|s| s.track) == Some(TrackState::Red)).await;
    assert!(asked.elapsed() < Duration::from_secs(1), "after {:?}", asked.elapsed());
    assert_eq!(questions(), 1, "one question at a time");
    task.abort();
}
