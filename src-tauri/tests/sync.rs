//! Gelijkzetten en terugspoelen tegen een nagebootste MultiViewer.

use companion_for_multiviewer_lib::sync::{SyncState, Syncer, Timing};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// 2026-07-05T15:00:00Z: de race begint 600 s na het begin van de stream.
const RACE_START: i64 = 1_783_263_600_000;
const STREAM_LEAD: f64 = 600.0;

#[derive(Default)]
struct Mock {
    players: Vec<Value>,
    mutations: Vec<(String, Value)>,
    /// Beeldtijd (s) van alle spelers; `None` = oude mock zonder beeldtijd.
    time: Option<f64>,
    /// De klok van de live timing loopt niet mee met spoelen.
    stale_clock: bool,
    /// Baantijd die de klok noemt (bij `stale_clock` blijft die hangen).
    clock: Option<i64>,
    /// Hartslag in de gegevens.
    beat: bool,
    /// Zoals echte MultiViewer: de klok volgt pas bij een sync, en alleen als het beeld geladen is.
    clock_on_sync: bool,
    /// Zoveel spelervragen na een sprong toont het beeld nog de oude tijd (laden).
    load_queries: u32,
    loading: u32,
    old_time: Option<f64>,
    /// Zoveel syncs worden genegeerd.
    ignore_syncs: u32,
}

/// Baantijd (ms) die bij een beeldtijd hoort.
fn track_of(time: f64) -> i64 {
    RACE_START + ((time - STREAM_LEAD) * 1000.0) as i64
}

fn utc(ms: i64) -> String {
    let s = (ms - RACE_START) / 1000;
    format!("2026-07-05T{:02}:{:02}:{:02}", 15 + s / 3600, (s / 60) % 60, s % 60)
}

fn epoch_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn player(id: &str, title: &str, live: bool, paused: bool) -> Value {
    json!({ "id": id, "state": { "live": live, "paused": paused }, "streamData": { "title": title } })
}

async fn server(mock: Arc<Mutex<Mock>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/graphql", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mock = mock.clone();
            tokio::spawn(async move {
                let mut data = Vec::new();
                let mut buffer = [0u8; 4096];
                let body: Value = loop {
                    let n = socket.read(&mut buffer).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    data.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&data);
                    if let Some((_, body)) = text.split_once("\r\n\r\n")
                        && let Ok(value) = serde_json::from_str(body) {
                            break value;
                        }
                };
                let query = body["query"].as_str().unwrap_or("").to_string();
                let answer = {
                    let mut m = mock.lock().unwrap();
                    if query.starts_with("mutation") {
                        let name = if query.contains("playerSeekTo") { "seek" } else { "sync" };
                        m.mutations.push((name.to_string(), body["variables"].clone()));
                        if name == "seek"
                            && let (Some(t), Some(by)) = (m.time, body["variables"]["relative"].as_f64())
                        {
                            let next = (t + by).max(0.0);
                            m.old_time = Some(t);
                            m.loading = m.load_queries;
                            m.time = Some(next);
                            if !m.stale_clock && !m.clock_on_sync {
                                m.clock = Some(track_of(next));
                            }
                        }
                        if name == "sync" && m.clock_on_sync {
                            if m.ignore_syncs > 0 {
                                m.ignore_syncs -= 1;
                            } else if m.loading == 0 && let Some(t) = m.time {
                                m.clock = Some(track_of(t));
                            }
                        }
                        json!({ "data": {} })
                    } else if query.contains("Heartbeat") {
                        match (m.beat, m.time) {
                            // De hartslag loopt een paar seconden achter op het beeld.
                            (true, Some(t)) => json!({ "data": { "f1LiveTimingState": { "Heartbeat": { "Utc": utc(track_of(t) - 4_000) } } } }),
                            _ => json!({ "data": { "f1LiveTimingState": null } }),
                        }
                    } else if let Some(real) = m.time {
                        // Het beeld loopt (een beetje) door, behalve tijdens het laden.
                        let t = if m.loading > 0 {
                            m.loading -= 1;
                            m.old_time.unwrap_or(real)
                        } else {
                            m.time = Some(real + 0.01);
                            real + 0.01
                        };
                        let players: Vec<Value> = m
                            .players
                            .iter()
                            .map(|p| {
                                let mut p = p.clone();
                                p["state"]["currentTime"] = json!(t);
                                p
                            })
                            .collect();
                        let clock = m.clock.unwrap_or_else(|| track_of(t));
                        json!({ "data": { "players": players, "liveTimingClock": { "paused": false, "systemTime": epoch_ms().to_string(), "trackTime": clock.to_string() } } })
                    } else {
                        // Baantijd staat stil op 1 000 000 ms.
                        json!({ "data": { "players": m.players, "liveTimingClock": { "paused": true, "systemTime": "0", "trackTime": "1000000" } } })
                    }
                }
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    url
}

fn fast() -> Timing {
    Timing {
        check: Duration::from_millis(20),
        every: Duration::from_millis(150),
        settle: Duration::from_millis(60),
        after_seek: Duration::from_millis(10),
        video_max: Duration::from_millis(300),
        poll: Duration::from_millis(10),
        after_sync: Duration::from_millis(10),
    }
}

async fn setup(players: Vec<Value>) -> (Arc<Mutex<Mock>>, Syncer) {
    let mock = Arc::new(Mutex::new(Mock { players, ..Mock::default() }));
    let url = server(mock.clone()).await;
    (mock, Syncer::new(url, fast()))
}

fn syncs(mock: &Arc<Mutex<Mock>>) -> Vec<Value> {
    mock.lock().unwrap().mutations.iter().filter(|m| m.0 == "sync").map(|m| m.1["id"].clone()).collect()
}

async fn run_for(syncer: &Syncer, ms: u64) {
    let s = syncer.clone();
    let task = tokio::spawn(async move { s.run(|_| {}).await });
    tokio::time::sleep(Duration::from_millis(ms)).await;
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn it_keeps_syncing_to_the_f1_live_screen() {
    let (mock, syncer) = setup(vec![player("1", "INTERNATIONAL", false, false), player("2", "F1 Live", false, false)]).await;
    run_for(&syncer, 600).await;
    let done = syncs(&mock);
    assert!((2..=5).contains(&done.len()), "{done:?}");
    assert!(done.iter().all(|id| id == "2"), "{done:?}");
    assert_eq!(syncer.status().state, SyncState::Ready);
    assert!(syncer.status().last_sync.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_does_nothing_without_the_lead_when_off_paused_or_alone() {
    for (players, enabled, state) in [
        (vec![player("1", "INTERNATIONAL", false, false), player("3", "VER", false, false)], true, SyncState::NoLead),
        (vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)], false, SyncState::Ready),
        (vec![player("2", "F1 LIVE", false, true), player("3", "VER", false, false)], true, SyncState::Paused),
        (vec![player("2", "F1 LIVE", false, false)], true, SyncState::Alone),
        (vec![], true, SyncState::NoPlayers),
    ] {
        let (mock, syncer) = setup(players).await;
        syncer.configure(enabled, "F1 LIVE");
        run_for(&syncer, 250).await;
        assert!(syncs(&mock).is_empty(), "{state:?}");
        assert_eq!(syncer.status().state, state);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn jumping_seeks_the_lead_and_then_syncs_and_you_can_go_back() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)]).await;
    mock.lock().unwrap().time = Some(1_000.0);
    let now = track_of(1_000.0);
    syncer.jump(now - 100_000, 15).await.unwrap();
    assert!(syncer.status().can_return);
    syncer.jump(now - 200_000, 0).await.unwrap();
    syncer.back().await.unwrap();
    assert!(!syncer.status().can_return);
    let done = mock.lock().unwrap().mutations.clone();
    assert_eq!(done.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["seek", "sync", "seek", "sync", "seek", "sync"]);
    assert_eq!(done[0].1["id"], json!("2"));
    let by = |i: usize| done[i].1["relative"].as_f64().unwrap();
    assert!((by(0) + 115.0).abs() < 0.5, "{}", by(0));
    assert!((by(2) + 85.0).abs() < 0.5, "{}", by(2));
    // Terug naar waar je was vóór de eerste sprong.
    assert!((by(4) - 200.0).abs() < 0.5, "{}", by(4));
    let t = mock.lock().unwrap().time.unwrap();
    assert!((t - 1_000.0).abs() < 0.5, "{t}");
    assert_eq!(syncer.back().await, Err("noReturn".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn going_back_returns_to_the_video_time_before_the_first_jump() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)]).await;
    mock.lock().unwrap().time = Some(4_000.0);
    syncer.jump(track_of(3_000.0), 15).await.unwrap();
    syncer.jump(track_of(2_000.0), 15).await.unwrap();
    syncer.back().await.unwrap();
    let t = mock.lock().unwrap().time.unwrap();
    assert!((t - 4_000.0).abs() < 0.5, "{t}");
}

/// Wat de gebruiker zag: na de eerste sprong bleef de klok op de oude tijd hangen,
/// waardoor de tweede sprong veel te ver terug ging.
#[tokio::test(flavor = "multi_thread")]
async fn a_stuck_clock_after_a_jump_does_not_throw_later_jumps_off() {
    for beat in [true, false] {
        let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)]).await;
        {
            let mut m = mock.lock().unwrap();
            m.time = Some(5_000.0);
            m.stale_clock = true;
            m.clock = Some(track_of(5_000.0));
            m.beat = beat;
        }
        // Eerste sprong: de klok klopt nog.
        syncer.jump(track_of(4_000.0) + 15_000, 15).await.unwrap();
        let near = |want: f64| (mock.lock().unwrap().time.unwrap() - want).abs() < 0.5;
        assert!(near(4_000.0), "heartbeat {beat}: {:?}", mock.lock().unwrap().time);
        // De klok staat nog op 5 000 s, het beeld op 4 000 s.
        syncer.jump(track_of(3_000.0) + 15_000, 15).await.unwrap();
        assert!(near(3_000.0), "heartbeat {beat}: {:?}", mock.lock().unwrap().time);
        syncer.jump(track_of(3_100.0) + 15_000, 15).await.unwrap();
        assert!(near(3_100.0), "heartbeat {beat}: {:?}", mock.lock().unwrap().time);
        // De rest van de app (momenten, crashes) krijgt dezelfde, juiste baantijd.
        run_for(&syncer, 100).await;
        let hint = syncer.track_hint().now().expect("baantijd bekend");
        assert!((hint - track_of(3_100.0)).abs() < 1_000, "heartbeat {beat}: {hint}");
    }
}

/// Spoelt de gebruiker zelf in MultiViewer en hangt de klok dan, dan merkt de hartslag dat.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_clock_is_caught_by_the_heartbeat() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)]).await;
    {
        let mut m = mock.lock().unwrap();
        m.time = Some(2_000.0);
        m.clock = Some(track_of(5_000.0));
        m.beat = true;
    }
    syncer.jump(track_of(2_100.0), 0).await.unwrap();
    let t = mock.lock().unwrap().time.unwrap();
    // Alleen de hartslag is bekend: op ongeveer 10 s nauwkeurig.
    assert!((t - 2_100.0).abs() <= 10.0, "{t}");
}

/// Wat de gebruiker daarna zag: na een grote sprong liep de live timing niet mee,
/// omdat de sync kwam terwijl het beeld nog laadde.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_jump_the_sync_waits_for_the_video_and_is_repeated_until_timing_follows() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)]).await;
    {
        let mut m = mock.lock().unwrap();
        m.time = Some(5_000.0);
        m.beat = true;
        m.clock = Some(track_of(5_000.0));
        m.clock_on_sync = true;
        m.load_queries = 5;
        m.ignore_syncs = 1;
    }
    for target in [3_000.0, 4_200.0, 1_500.0] {
        syncer.jump(track_of(target) + 15_000, 15).await.unwrap();
        let m = mock.lock().unwrap();
        let t = m.time.unwrap();
        assert!((t - target).abs() < 0.5, "{target}: beeld {t}");
        let clock = m.clock.unwrap();
        assert!((clock - track_of(t)).abs() < 1_000, "{target}: de live timing ging niet mee");
    }
    let syncs = syncs(&mock).len();
    assert_eq!(syncs, 4, "één extra sync voor de genegeerde");
}

#[tokio::test(flavor = "multi_thread")]
async fn live_video_cannot_be_rewound() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", true, false)]).await;
    assert_eq!(syncer.jump(900_000, 15).await, Err("live".to_string()));
    assert!(mock.lock().unwrap().mutations.is_empty());
    assert!(syncer.status().live);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_jump_is_written_to_the_log_and_restarts_the_windows() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)]).await;
    {
        let mut m = mock.lock().unwrap();
        m.time = Some(5_000.0);
        m.clock = Some(track_of(5_000.0));
        m.beat = true;
        m.clock_on_sync = true;
        m.load_queries = 3;
    }
    let dir = std::env::temp_dir().join(format!("companion-log-{}", std::process::id()));
    let path = dir.join("jumps.log");
    let _ = std::fs::remove_file(&path);
    syncer.set_log_path(path.clone());
    let hint = syncer.track_hint();
    let label = companion_for_multiviewer_lib::sync::JumpLabel {
        text: "SAFETY CAR DEPLOYED".into(),
        lap: Some(48),
        tag: Some("safetyCar".into()),
    };
    syncer.jump_with(track_of(3_000.0) + 15_000, 15, Some(label)).await.unwrap();
    syncer.back().await.unwrap();
    assert_eq!(hint.jumps(), 2);
    let log = std::fs::read_to_string(&path).unwrap();
    for part in ["jump to \"SAFETY CAR DEPLOYED\" (lap 48", "leader \"F1 LIVE\"", "seek -2000.0 s", "video loaded", "sync 1: sent", "timing follows", "result: video", "back to where I was"] {
        assert!(log.contains(part), "{part} ontbreekt in:\n{log}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
