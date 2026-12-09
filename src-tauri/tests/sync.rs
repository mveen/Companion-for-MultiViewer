//! Gelijkzetten en terugspoelen tegen een nagebootste MultiViewer.

use companion_for_multiviewer_lib::sync::{SyncState, Syncer, Timing};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Default)]
struct Mock {
    players: Vec<Value>,
    mutations: Vec<(String, Value)>,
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
                    if let Some((_, body)) = text.split_once("\r\n\r\n") {
                        if let Ok(value) = serde_json::from_str(body) {
                            break value;
                        }
                    }
                };
                let query = body["query"].as_str().unwrap_or("").to_string();
                let answer = {
                    let mut m = mock.lock().unwrap();
                    if query.starts_with("mutation") {
                        let name = if query.contains("playerSeekTo") { "seek" } else { "sync" };
                        m.mutations.push((name.to_string(), body["variables"].clone()));
                        json!({ "data": {} })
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
    syncer.jump(900_000, 15).await.unwrap();
    assert!(syncer.status().can_return);
    syncer.jump(800_000, 0).await.unwrap();
    syncer.back().await.unwrap();
    assert!(!syncer.status().can_return);
    let done = mock.lock().unwrap().mutations.clone();
    assert_eq!(done.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["seek", "sync", "seek", "sync", "seek", "sync"]);
    assert_eq!(done[0].1, json!({ "id": "2", "relative": -115.0 }));
    assert_eq!(done[2].1["relative"], json!(-200.0));
    // Terug naar waar je was vóór de eerste sprong.
    assert_eq!(done[4].1["relative"], json!(0.0));
    assert_eq!(syncer.back().await, Err("noReturn".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn live_video_cannot_be_rewound() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", true, false)]).await;
    assert_eq!(syncer.jump(900_000, 15).await, Err("live".to_string()));
    assert!(mock.lock().unwrap().mutations.is_empty());
    assert!(syncer.status().live);
}
