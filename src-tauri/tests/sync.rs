//! Syncing and scrubbing back against a fake MultiViewer.

use companion_for_multiviewer_lib::sync::{Skip, SyncState, Syncer, Timing};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// 2026-07-05T15:00:00Z: the race starts 600 s after the start of the stream.
const RACE_START: i64 = 1_783_263_600_000;
const STREAM_LEAD: f64 = 600.0;

#[derive(Default)]
struct Mock {
    players: Vec<Value>,
    /// An older MultiViewer, which does not know `f1LiveTimingClock` yet; and how often
    /// it was asked for.
    old_clock: bool,
    refused: u32,
    mutations: Vec<(String, Value)>,
    /// Video time (s) of all players at the last jump; `None` = old mock without video time.
    /// The video runs on in real time from `time_at`.
    time: Option<f64>,
    time_at: Option<Instant>,
    /// Computer time (ms) at `clock`; `None` = now (the clock then stands still).
    clock_sys: Option<i64>,
    /// The live timing clock does not follow scrubbing.
    stale_clock: bool,
    /// Track time that the clock states (with `stale_clock` it gets stuck).
    clock: Option<i64>,
    /// Heartbeat in the data.
    beat: bool,
    /// Like the real MultiViewer: the clock only follows at a sync, and only when
    /// the video has loaded.
    clock_on_sync: bool,
    /// For this many player queries after a jump the video still shows the old time (loading).
    load_queries: u32,
    loading: u32,
    old_time: Option<f64>,
    /// This many syncs are ignored.
    ignore_syncs: u32,
    /// Start of the live timing data (ms); `None` = do not include.
    timing_start: Option<i64>,
    /// Red flag from .. to (track time, ms): then the mock includes track and session status.
    red: Option<(i64, i64)>,
    /// Start of the session (track time, ms); before that the session is "Inactive".
    session_start: Option<i64>,
    /// All players are paused (through playerSetPaused).
    paused: bool,
    /// Refuses a request that pauses more than one screen at once.
    refuse_together: bool,
    /// `SessionInfo` as MultiViewer gives it (with `Path` for the F1 archive).
    session_info: Option<Value>,
    /// Race control messages (track time, text); MultiViewer only shows those up to now.
    messages: Vec<(i64, String)>,
}

/// Track time (ms) that belongs to a video time.
fn track_of(time: f64) -> i64 {
    RACE_START + ((time - STREAM_LEAD) * 1000.0) as i64
}

fn utc(ms: i64) -> String {
    let s = (ms - RACE_START) / 1000;
    format!("2026-07-05T{:02}:{:02}:{:02}", 15 + s / 3600, (s / 60) % 60, s % 60)
}

impl Mock {
    /// The video time now.
    fn current(&self) -> Option<f64> {
        Some(self.time? + self.time_at.map_or(0.0, |at| at.elapsed().as_secs_f64()))
    }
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
                        && let Ok(value) = serde_json::from_str(body)
                    {
                        break value;
                    }
                };
                let query = body["query"].as_str().unwrap_or("").to_string();
                let answer = {
                    let mut m = mock.lock().unwrap();
                    if m.old_clock && query.contains("f1LiveTimingClock") {
                        m.refused += 1;
                        json!({ "errors": [{ "message": "Cannot query field \"f1LiveTimingClock\" on type \"Query\"." }] })
                    } else if m.refuse_together && query.matches("playerSetPaused").count() > 1 {
                        m.refused += 1;
                        json!({ "errors": [{ "message": "Player not found" }], "data": null })
                    } else if query.starts_with("mutation") {
                        let name = if query.contains("playerSeekTo") {
                            "seek"
                        } else if query.contains("playerSetPaused") {
                            "pause"
                        } else {
                            "sync"
                        };
                        if name == "pause" {
                            let pause = body["variables"]["paused"].as_bool().unwrap_or(false);
                            if pause != m.paused {
                                // The video stands still where it is now (or runs again from there).
                                m.time = m.current();
                                m.time_at = if pause { None } else { Some(Instant::now()) };
                            }
                            m.paused = pause;
                            // One screen ("id") or all screens in one request ("id0", "id1", ...).
                            let ids: Vec<Value> = body["variables"]
                                .as_object()
                                .map(|v| v.iter().filter(|(k, _)| k.starts_with("id")).map(|(_, id)| id.clone()).collect())
                                .unwrap_or_default();
                            assert_eq!(query.matches("playerSetPaused").count(), ids.len());
                            for p in m.players.iter_mut().filter(|p| ids.contains(&p["id"])) {
                                p["state"]["paused"] = json!(pause);
                            }
                        }
                        m.mutations.push((name.to_string(), body["variables"].clone()));
                        if name == "seek"
                            && let (Some(t), Some(by)) = (m.current(), body["variables"]["relative"].as_f64())
                        {
                            let next = (t + by).max(0.0);
                            m.old_time = Some(t);
                            m.loading = m.load_queries;
                            m.time = Some(next);
                            m.time_at = if m.paused { None } else { Some(Instant::now()) };
                            if !m.stale_clock && !m.clock_on_sync {
                                m.clock = None;
                            }
                        }
                        if name == "sync" && m.clock_on_sync {
                            if m.ignore_syncs > 0 {
                                m.ignore_syncs -= 1;
                            } else if m.loading == 0 && let Some(t) = m.current() {
                                m.clock = Some(track_of(t));
                                m.clock_sys = Some(epoch_ms());
                            }
                        }
                        json!({ "data": {} })
                    } else if query.contains("Heartbeat") {
                        match (m.beat, m.time) {
                            // The heartbeat is a few seconds behind the video.
                            (true, Some(t)) => json!({ "data": { "f1LiveTimingState": { "Heartbeat": { "Utc": utc(track_of(t) - 4_000) } } } }),
                            _ => json!({ "data": { "f1LiveTimingState": null } }),
                        }
                    } else if let Some(real) = m.current() {
                        // While loading, the video still shows the old time.
                        let t = if m.loading > 0 {
                            m.loading -= 1;
                            m.old_time.unwrap_or(real)
                        } else {
                            real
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
                        let sys = if m.clock.is_some() { m.clock_sys.unwrap_or_else(epoch_ms) } else { epoch_ms() };
                        let start = m.timing_start.map(|s| s.to_string());
                        // State of the live timing at the track time of the clock.
                        let at = if m.paused || m.clock.is_none() { clock } else { clock + (epoch_ms() - sys) };
                        let red = m.red.is_some_and(|(from, to)| at >= from && at < to);
                        let session = match m.session_start {
                            Some(s) if at < s => "Inactive",
                            _ if red => "Aborted",
                            _ => "Started",
                        };
                        let messages: Vec<Value> = m
                            .messages
                            .iter()
                            .filter(|(t, _)| *t <= at)
                            .map(|(t, text)| json!({ "Utc": utc(*t), "Message": text }))
                            .collect();
                        let state = json!({
                            "TrackStatus": { "Status": if red { "5" } else { "1" } },
                            "SessionStatus": { "Status": session },
                            "SessionInfo": m.session_info.clone(),
                            "RaceControlMessages": { "Messages": messages },
                        });
                        json!({ "data": { "players": players, "f1LiveTimingState": state, "liveTimingClock": { "paused": m.paused, "systemTime": sys.to_string(), "trackTime": clock.to_string(), "liveTimingStartTime": start } } })
                    } else {
                        // Track time stands still at 1,000,000 ms.
                        json!({ "data": { "players": m.players, "liveTimingClock": { "paused": true, "systemTime": "0", "trackTime": "1000000" } } })
                    }
                }
                .to_string();
                // Like the real MultiViewer: an unknown part gives HTTP 400.
                let status = if answer.starts_with("{\"errors\"") { "400 Bad Request" } else { "200 OK" };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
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
        sample_gap: Duration::from_millis(20),
        after_manual: Duration::from_millis(30),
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
    let (mock, syncer) =
        setup(vec![player("1", "INTERNATIONAL", false, false), player("2", "F1 Live", false, false)]).await;
    run_for(&syncer, 600).await;
    let done = syncs(&mock);
    assert!((2..=5).contains(&done.len()), "{done:?}");
    assert!(done.iter().all(|id| id == "2"), "{done:?}");
    assert_eq!(syncer.status().state, SyncState::Ready);
    assert!(syncer.status().last_sync.is_some());
}

/// Only the first question is refused; after that Companion remembers the old name.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_multiviewer_with_the_old_clock_name_still_syncs() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false)]).await;
    mock.lock().unwrap().old_clock = true;
    run_for(&syncer, 600).await;
    assert!(!syncs(&mock).is_empty());
    assert_eq!(syncer.status().state, SyncState::Ready);
    assert_eq!(mock.lock().unwrap().refused, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_does_nothing_when_off_paused_or_without_screens() {
    for (players, enabled, state) in [
        (vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)], false, SyncState::Ready),
        (vec![player("2", "F1 LIVE", false, true), player("3", "VER", false, false)], true, SyncState::Paused),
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
async fn when_multiviewer_goes_away_the_status_says_so_and_no_screens_are_left() {
    let (_mock, syncer) =
        setup(vec![player("1", "INTERNATIONAL", true, false), player("2", "F1 LIVE", true, false)]).await;
    syncer.sync_now().await.unwrap();
    let status = syncer.status();
    assert!(status.live && status.titles == ["F1 LIVE", "INTERNATIONAL"] && status.followers == 1);

    // Nothing answers at this address.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/graphql", listener.local_addr().unwrap());
    drop(listener);
    let syncer = Syncer::new(url, fast());
    assert!(syncer.sync_now().await.is_err());
    let status = syncer.status();
    assert_eq!(status.state, SyncState::Offline);
    assert!(!status.live && status.titles.is_empty() && status.followers == 0);
}

/// One screen: there is no player to sync, but the live timing (and with it
/// Companion) does have to follow the video.
#[tokio::test(flavor = "multi_thread")]
async fn with_one_screen_the_live_timing_still_follows_the_video() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false)]).await;
    run_for(&syncer, 400).await;
    let done = syncs(&mock);
    assert!(!done.is_empty() && done.iter().all(|id| id == "2"), "{done:?}");
    let status = syncer.status();
    assert_eq!((status.state, status.followers, status.following.as_deref()), (SyncState::Ready, 0, Some("F1 LIVE")));
}

/// If the chosen leader is not open, everything follows the international feed,
/// otherwise the first screen.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_chosen_screen_everything_follows_another_one() {
    for (players, expected) in [
        (vec![player("3", "VER", false, false), player("1", "INTERNATIONAL", false, false)], "1"),
        (vec![player("3", "VER", false, false)], "3"),
    ] {
        let (mock, syncer) = setup(players).await;
        syncer.configure(true, "F1 LIVE");
        run_for(&syncer, 400).await;
        let done = syncs(&mock);
        assert!(!done.is_empty() && done.iter().all(|id| id == expected), "{done:?}");
        assert_eq!(syncer.status().state, SyncState::Ready);
    }
}

/// Scrubbed yourself with only one screen open: the live timing follows within seconds.
#[tokio::test(flavor = "multi_thread")]
async fn after_scrubbing_with_one_screen_the_live_timing_follows() {
    let mock = Arc::new(Mutex::new(Mock {
        players: vec![player("2", "F1 LIVE", false, false)],
        time: Some(3_000.0),
        time_at: Some(Instant::now()),
        clock_on_sync: true,
        ..Mock::default()
    }));
    let url = server(mock.clone()).await;
    let timing = Timing { every: Duration::from_secs(60), settle: Duration::from_millis(30), ..fast() };
    let syncer = Syncer::new(url, timing);
    let hint = syncer.track_hint();
    let s = syncer.clone();
    let task = tokio::spawn(async move { s.run(|_| {}).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(syncs(&mock).len(), 1, "the first sync after start");
    {
        let mut m = mock.lock().unwrap();
        let now = m.current().unwrap();
        m.time = Some(now + 120.0);
        m.time_at = Some(Instant::now());
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    task.abort();
    let m = mock.lock().unwrap();
    let t = m.current().unwrap();
    let clock = m.clock.expect("the live timing did not follow");
    assert!((clock - track_of(t)).abs() < 1_000, "live timing {clock} belongs to video {}", track_of(t));
    drop(m);
    assert_eq!(syncs(&mock).len(), 2);
    assert_eq!(hint.jumps(), 1, "the Companion windows start again");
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
    // First one sync to learn the offset.
    assert_eq!(
        done.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(),
        ["sync", "seek", "sync", "seek", "sync", "seek", "sync"]
    );
    assert_eq!(done[1].1["id"], json!("2"));
    let by = |i: usize| done[i].1["relative"].as_f64().unwrap();
    assert!((by(1) + 115.0).abs() < 0.5, "{}", by(1));
    assert!((by(3) + 85.0).abs() < 0.5, "{}", by(3));
    // Back to where you were before the first jump.
    assert!((by(5) - 200.0).abs() < 0.5, "{}", by(5));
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

/// What the user saw: after the first jump the clock got stuck at the old time,
/// so that the second jump went back much too far.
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
        // First jump: the clock is still right.
        syncer.jump(track_of(4_000.0) + 15_000, 15).await.unwrap();
        let near = |want: f64| (mock.lock().unwrap().time.unwrap() - want).abs() < 0.5;
        assert!(near(4_000.0), "heartbeat {beat}: {:?}", mock.lock().unwrap().time);
        // The clock is still at 5,000 s, the video at 4,000 s.
        syncer.jump(track_of(3_000.0) + 15_000, 15).await.unwrap();
        assert!(near(3_000.0), "heartbeat {beat}: {:?}", mock.lock().unwrap().time);
        syncer.jump(track_of(3_100.0) + 15_000, 15).await.unwrap();
        assert!(near(3_100.0), "heartbeat {beat}: {:?}", mock.lock().unwrap().time);
        // The rest of the app (moments, crashes) gets the same, correct track time.
        run_for(&syncer, 100).await;
        let hint = syncer.track_hint().now().expect("track time known");
        assert!((hint - track_of(3_100.0)).abs() < 1_000, "heartbeat {beat}: {hint}");
    }
}

/// What the user's log showed: the heartbeat was 15 hours off the clock, and
/// the live timing was behind because the user had scrubbed the video themselves. Companion
/// then syncs first, learns the offset and jumps correctly.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_offset_companion_syncs_first_and_then_jumps_right() {
    let (mock, syncer) = setup(vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)]).await;
    {
        let mut m = mock.lock().unwrap();
        m.time = Some(8_100.0);
        m.time_at = Some(Instant::now());
        // The live timing is still 4 hours 42 back.
        m.clock = Some(track_of(8_100.0) - 16_920_000);
        m.clock_sys = Some(epoch_ms());
        m.clock_on_sync = true;
        m.beat = true;
    }
    syncer.jump(track_of(6_000.0) + 15_000, 15).await.unwrap();
    let t = mock.lock().unwrap().time.unwrap();
    assert!((t - 6_000.0).abs() < 0.5, "{t}");
    assert_eq!(syncs(&mock).len(), 2, "first sync to learn, then after the jump");
}

/// Scrubbed yourself in MultiViewer: Companion syncs at once and makes its windows start again.
#[tokio::test(flavor = "multi_thread")]
async fn a_manual_jump_in_the_video_triggers_a_sync() {
    let mock = Arc::new(Mutex::new(Mock {
        players: vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)],
        time: Some(3_000.0),
        time_at: Some(Instant::now()),
        clock_on_sync: true,
        ..Mock::default()
    }));
    let url = server(mock.clone()).await;
    let timing = Timing { every: Duration::from_secs(30), settle: Duration::from_millis(30), ..fast() };
    let syncer = Syncer::new(url, timing);
    let hint = syncer.track_hint();
    let s = syncer.clone();
    let task = tokio::spawn(async move { s.run(|_| {}).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = syncs(&mock).len();
    assert_eq!(before, 1, "the first sync after start");
    assert_eq!(hint.jumps(), 0);
    {
        let mut m = mock.lock().unwrap();
        m.time = Some(m.current().unwrap() - 600.0);
        m.time_at = Some(Instant::now());
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
    task.abort();
    assert_eq!(syncs(&mock).len(), 2);
    assert_eq!(hint.jumps(), 1);
}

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
        assert!((t - target).abs() < 0.5, "{target}: video {t}");
        let clock = m.clock.unwrap();
        assert!((clock - track_of(t)).abs() < 1_000, "{target}: the live timing did not follow");
    }
    let syncs = syncs(&mock).len();
    assert_eq!(syncs, 4, "one extra sync for the ignored one");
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
    for part in [
        "jump to \"SAFETY CAR DEPLOYED\" (lap 48",
        "leader \"F1 LIVE\"",
        "seek -2000.", // the video runs on, so on a busy computer a tenth more
        "video loaded",
        "sync 1: sent",
        "timing follows",
        "result: video",
        "back to where I was",
    ] {
        assert!(log.contains(part), "{part} is missing in:\n{log}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// What the user's log showed: after the end of the race MultiViewer no longer has
/// live timing and the clock states a time far before the start of the data. Companion
/// does not learn an offset from that, and writes the reason in the log.
#[tokio::test(flavor = "multi_thread")]
async fn past_the_end_of_the_timing_data_no_wrong_offset_is_learned() {
    let mock = Arc::new(Mutex::new(Mock {
        players: vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)],
        time: Some(12_000.0),
        time_at: Some(Instant::now()),
        clock: Some(RACE_START - 103_320_000),
        clock_sys: Some(epoch_ms()),
        stale_clock: true,
        timing_start: Some(RACE_START - 3_600_000),
        ..Mock::default()
    }));
    let url = server(mock.clone()).await;
    let timing = Timing { every: Duration::from_secs(30), settle: Duration::from_millis(30), ..fast() };
    let syncer = Syncer::new(url, timing);
    let dir = std::env::temp_dir().join(format!("companion-end-{}", std::process::id()));
    let path = dir.join("jumps.log");
    let _ = std::fs::remove_file(&path);
    syncer.set_log_path(path.clone());
    let hint = syncer.track_hint();
    let s = syncer.clone();
    let task = tokio::spawn(async move { s.run(|_| {}).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    task.abort();
    assert_eq!(syncs(&mock).len(), 1, "the first sync after start");
    assert_eq!(hint.now(), None, "no offset learnt outside the data");
    let log = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(log.contains("outside the live timing data"), "{log}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Scrubbed yourself while the video is still loading: Companion waits until it has loaded and
/// syncs again until the live timing follows, instead of waiting until the next minute.
#[tokio::test(flavor = "multi_thread")]
async fn after_scrubbing_the_live_timing_follows_within_seconds() {
    let mock = Arc::new(Mutex::new(Mock {
        players: vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)],
        time: Some(3_000.0),
        time_at: Some(Instant::now()),
        clock_on_sync: true,
        ..Mock::default()
    }));
    let url = server(mock.clone()).await;
    let timing = Timing { every: Duration::from_secs(60), settle: Duration::from_millis(30), ..fast() };
    let syncer = Syncer::new(url, timing);
    let s = syncer.clone();
    let task = tokio::spawn(async move { s.run(|_| {}).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(syncs(&mock).len(), 1, "the first sync after start");
    {
        let mut m = mock.lock().unwrap();
        let now = m.current().unwrap();
        m.old_time = Some(now);
        m.time = Some(now - 900.0);
        m.time_at = Some(Instant::now());
        // The video keeps loading for a while, and MultiViewer ignores the first sync.
        m.loading = 4;
        m.ignore_syncs = 1;
    }
    tokio::time::sleep(Duration::from_millis(700)).await;
    task.abort();
    let m = mock.lock().unwrap();
    let t = m.current().unwrap();
    let clock = m.clock.expect("the live timing did not follow");
    assert!((clock - track_of(t)).abs() < 1_000, "live timing {clock} belongs to video {}", track_of(t));
    drop(m);
    assert_eq!(syncs(&mock).len(), 3, "synced again when the first did not arrive");
}

/// The Director switches an onboard and syncs it itself: then not all screens again.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_screen_from_the_director_does_not_resync_everything() {
    for quiet in [false, true] {
        let players = vec![player("1", "F1 LIVE", false, false), player("2", "VER", false, false)];
        let mock = Arc::new(Mutex::new(Mock { players, ..Mock::default() }));
        let timing = Timing { every: Duration::from_secs(10), settle: Duration::from_millis(60), ..fast() };
        let syncer = Syncer::new(server(mock.clone()).await, timing);
        let s = syncer.clone();
        let task = tokio::spawn(async move { s.run(|_| {}).await });
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(syncs(&mock).len(), 1, "the first sync after start");
        if quiet {
            syncer.quiet_for(Duration::from_secs(5));
        }
        mock.lock().unwrap().players.push(player("3", "LEC", false, false));
        tokio::time::sleep(Duration::from_millis(400)).await;
        task.abort();
        assert_eq!(syncs(&mock).len(), if quiet { 1 } else { 2 }, "quiet: {quiet}");
    }
}

/// A recording with video and live timing that follows at a sync, like the real MultiViewer.
async fn replay(at: f64, set: impl FnOnce(&mut Mock)) -> (Arc<Mutex<Mock>>, Syncer) {
    let mock = Arc::new(Mutex::new(Mock {
        players: vec![player("2", "F1 LIVE", false, false), player("3", "VER", false, false)],
        time: Some(at),
        time_at: Some(Instant::now()),
        clock_on_sync: true,
        ..Mock::default()
    }));
    set(&mut mock.lock().unwrap());
    let url = server(mock.clone()).await;
    (mock, Syncer::new(url, fast()))
}

fn video(mock: &Arc<Mutex<Mock>>) -> f64 {
    mock.lock().unwrap().current().unwrap()
}

fn count(mock: &Arc<Mutex<Mock>>, name: &str) -> usize {
    mock.lock().unwrap().mutations.iter().filter(|m| m.0 == name).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn pause_all_pauses_every_screen_and_then_resumes_them() {
    let (mock, syncer) = replay(3_000.0, |_| {}).await;
    assert!(syncer.pause_all().await.unwrap(), "everything paused");
    assert_eq!(count(&mock, "pause"), 1, "all screens in one request");
    assert!(mock.lock().unwrap().players.iter().all(|p| p["state"]["paused"] == json!(true)));
    assert_eq!(syncer.status().state, SyncState::Paused);
    assert!(!syncer.pause_all().await.unwrap(), "everything is running again");
    assert_eq!(count(&mock, "pause"), 2);
    assert!(mock.lock().unwrap().players.iter().all(|p| p["state"]["paused"] == json!(false)));
    // A sync after each time, like Shift+Space in MultiViewer.
    assert_eq!(syncs(&mock).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn when_pausing_together_fails_every_screen_is_paused_on_its_own() {
    let (mock, syncer) = replay(3_000.0, |m| m.refuse_together = true).await;
    assert!(syncer.pause_all().await.unwrap());
    assert_eq!(mock.lock().unwrap().refused, 1);
    assert_eq!(count(&mock, "pause"), 2, "one request per screen");
    assert!(mock.lock().unwrap().players.iter().all(|p| p["state"]["paused"] == json!(true)));
    assert_eq!(syncer.status().state, SyncState::Paused);
    assert_eq!(syncs(&mock).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn steps_add_up_and_do_not_change_the_return_point() {
    let (mock, syncer) = replay(3_000.0, |_| {}).await;
    let (a, b, c) = tokio::join!(syncer.step(-10.0), syncer.step(-10.0), syncer.step(-10.0));
    a.unwrap();
    b.unwrap();
    c.unwrap();
    let t = video(&mock);
    assert!((t - 2_970.0).abs() < 2.0, "{t}");
    // Pressing three times: at most two jumps (the first, and the rest together).
    assert!(count(&mock, "seek") <= 2, "{}", count(&mock, "seek"));
    syncer.step(10.0).await.unwrap();
    assert!((video(&mock) - 2_980.0).abs() < 2.0);
    assert!(!syncer.status().can_return);
}

#[tokio::test(flavor = "multi_thread")]
async fn skipping_a_red_flag_lands_just_before_it_ends() {
    // Red flag from video 3,000 s to 4,900 s (a good half hour).
    let (mock, syncer) = replay(3_100.0, |m| m.red = Some((track_of(3_000.0), track_of(4_900.0)))).await;
    syncer.skip(Skip::RedFlag, 30).await.unwrap();
    let t = video(&mock);
    assert!((t - 4_870.0).abs() < 6.0, "landed at {t}");
    // Back to where you were: before the search, not a search step.
    assert!(syncer.status().can_return);
    syncer.back().await.unwrap();
    assert!((video(&mock) - 3_100.0).abs() < 3.0, "{}", video(&mock));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_red_flag_nothing_moves() {
    let (mock, syncer) = replay(3_100.0, |m| m.red = Some((track_of(5_000.0), track_of(6_000.0)))).await;
    assert_eq!(syncer.skip(Skip::RedFlag, 30).await, Err("noRedFlag".to_string()));
    assert_eq!(count(&mock, "seek"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn jumping_to_the_start_works_from_before_and_after_it() {
    // Build-up, without archive and without a planned time: do not look ahead.
    let (mock, syncer) = replay(200.0, |m| m.session_start = Some(track_of(1_800.0))).await;
    assert_eq!(syncer.skip(Skip::SessionStart, 30).await, Err("notStartedYet".to_string()));
    assert!((video(&mock) - 200.0).abs() < 3.0, "{}", video(&mock));
    // Already far into the session, without messages: search backwards (gives nothing away).
    let (mock, syncer) = replay(5_000.0, |m| m.session_start = Some(track_of(1_800.0))).await;
    syncer.skip(Skip::SessionStart, 0).await.unwrap();
    let t = video(&mock);
    assert!((t - 1_800.0).abs() < 6.0, "back: {t}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_press_stops_the_search_and_returns() {
    let (mock, syncer) = replay(3_100.0, |m| m.red = Some((track_of(3_000.0), track_of(9_000.0)))).await;
    let s = syncer.clone();
    let search = tokio::spawn(async move { s.skip(Skip::RedFlag, 30).await });
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert!(syncer.cancel_search());
    assert_eq!(search.await.unwrap(), Err("cancelled".to_string()));
    assert!((video(&mock) - 3_100.0).abs() < 3.0, "{}", video(&mock));
    assert!(!syncer.cancel_search(), "nothing left to stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn live_video_cannot_skip() {
    let (_mock, syncer) = setup(vec![player("2", "F1 LIVE", true, false)]).await;
    assert_eq!(syncer.skip(Skip::RedFlag, 30).await, Err("live".to_string()));
}

/// A fake OpenF1: gives a fixed text per address and counts the requests.
async fn archive_server(files: Vec<(&'static str, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 4096];
            let n = socket.read(&mut buffer).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..n]).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
            seen.lock().unwrap().push(path.clone());
            let body = files.iter().find(|(f, _)| path.contains(f)).map(|(_, b)| b.clone());
            let response = match body {
                Some(b) => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len()),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
            };
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    (url, asked)
}

fn info() -> Value {
    // Planned: 15:00 local time = RACE_START (GmtOffset 0).
    json!({ "Key": 11412, "Name": "Race", "StartDate": utc(RACE_START), "GmtOffset": "00:00:00", "Type": "Race" })
}

/// `race_control` as OpenF1 gives it.
fn control(entries: &[(i64, &str)]) -> String {
    let list: Vec<Value> =
        entries.iter().map(|(t, m)| json!({ "date": format!("{}+00:00", utc(*t)), "message": m })).collect();
    json!(list).to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn with_openf1_the_start_is_found_without_looking_ahead() {
    // Lights out 3 min after the planned start; pit lane open 12 s later.
    let lights = track_of(STREAM_LEAD) + 180_000;
    let (url, asked) = archive_server(vec![(
        "race_control?session_key=11412",
        control(&[
            (lights - 2_400_000, "GREEN LIGHT - PIT EXIT OPEN"),
            (lights, "SESSION STARTED"),
            (lights + 12_000, "GREEN LIGHT - PIT EXIT OPEN"),
        ]),
    )])
    .await;
    let (mock, syncer) = replay(200.0, |m| {
        m.session_info = Some(info());
        m.session_start = Some(lights - 1_000);
    })
    .await;
    syncer.set_archive_url(&url);
    syncer.skip(Skip::SessionStart, 30).await.unwrap();
    let want = STREAM_LEAD + 180.0 - 30.0;
    assert!((video(&mock) - want).abs() < 3.0, "{} vs {want}", video(&mock));
    // One jump, no trial steps: nothing of the race to be seen.
    assert_eq!(count(&mock, "seek"), 1);
    assert_eq!(asked.lock().unwrap().as_slice(), ["/v1/race_control?session_key=11412"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_openf1_a_red_flag_is_skipped_in_one_jump() {
    let (from, to) = (track_of(3_000.0), track_of(4_900.0));
    let (url, _) = archive_server(vec![(
        "race_control?session_key=11412",
        control(&[
            (from - 600_000, "SESSION STARTED"),
            (from, "SESSION ABORTED"),
            (from + 500, "RED FLAG"),
            (to, "SESSION STARTED"),
        ]),
    )])
    .await;
    let (mock, syncer) = replay(3_100.0, |m| {
        m.red = Some((from, to));
        m.session_info = Some(info());
    })
    .await;
    syncer.set_archive_url(&url);
    syncer.skip(Skip::RedFlag, 30).await.unwrap();
    assert!((video(&mock) - 4_870.0).abs() < 3.0, "{}", video(&mock));
    assert_eq!(count(&mock, "seek"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_openf1_the_start_comes_from_the_schedule_or_the_messages() {
    // Archive not reachable. Build-up: to the planned start, in one go.
    let (mock, syncer) = replay(200.0, |m| {
        m.session_info = Some(info());
        m.session_start = Some(track_of(STREAM_LEAD + 180.0));
    })
    .await;
    syncer.set_archive_url("http://127.0.0.1:9/v1");
    syncer.skip(Skip::SessionStart, 30).await.unwrap();
    assert!((video(&mock) - (STREAM_LEAD - 30.0)).abs() < 3.0, "{}", video(&mock));
    assert_eq!(count(&mock, "seek"), 1);
    // Already in the race: the first "PIT EXIT OPEN" after the planned start, from the
    // messages up to now.
    let open = track_of(STREAM_LEAD) + 192_000;
    let (mock, syncer) = replay(5_000.0, |m| {
        m.session_info = Some(info());
        m.messages = vec![
            (track_of(STREAM_LEAD) - 2_400_000, "GREEN LIGHT - PIT EXIT OPEN".into()),
            (open, "GREEN LIGHT - PIT EXIT OPEN".into()),
        ];
    })
    .await;
    syncer.set_archive_url("http://127.0.0.1:9/v1");
    syncer.skip(Skip::SessionStart, 20).await.unwrap();
    assert!((video(&mock) - (STREAM_LEAD + 192.0 - 20.0)).abs() < 3.0, "{}", video(&mock));
    assert_eq!(count(&mock, "seek"), 1);
}

/// Syncing in the background keeps measuring for seconds. A shortcut does not wait for that.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_does_not_wait_for_the_sync_in_the_background() {
    let (mock, _) = replay(3_000.0, |_| {}).await;
    let url = server(mock.clone()).await;
    let slow = Duration::from_secs(20);
    let timing =
        Timing { every: Duration::from_secs(60), settle: Duration::from_millis(30), after_sync: slow, ..fast() };
    let syncer = Syncer::new(url, timing);
    let s = syncer.clone();
    let task = tokio::spawn(async move { s.run(|_| {}).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(syncs(&mock).len(), 1, "the sync is under way");
    let paused = tokio::time::timeout(Duration::from_secs(5), syncer.pause_all()).await;
    assert_eq!(paused.expect("the shortcut waited for the background"), Ok(true));
    // After that the sync simply carries on.
    assert_eq!(tokio::time::timeout(Duration::from_secs(5), syncer.pause_all()).await.unwrap(), Ok(false));
    let before = syncs(&mock).len();
    tokio::time::sleep(Duration::from_millis(400)).await;
    task.abort();
    assert!(syncs(&mock).len() > before, "synced after all, after the command");
}

/// If the offset is known and the live timing follows, a jump does not have to wait it out.
#[tokio::test(flavor = "multi_thread")]
async fn a_jump_is_done_as_soon_as_the_live_timing_follows() {
    let (mock, _) = replay(3_000.0, |_| {}).await;
    let url = server(mock.clone()).await;
    let syncer = Syncer::new(url, Timing { after_sync: Duration::from_secs(3), ..fast() });
    // The first jump learns the offset, so it does take a while.
    syncer.jump(track_of(2_000.0), 0).await.unwrap();
    let started = Instant::now();
    syncer.step(10.0).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    let m = mock.lock().unwrap();
    assert!((m.clock.unwrap() - track_of(m.current().unwrap())).abs() < 1_000);
}

/// The timeline of a finished session does not change: jumping again asks for nothing again.
/// If the session is still going on, it does.
#[tokio::test(flavor = "multi_thread")]
async fn the_timeline_of_a_finished_session_is_fetched_once() {
    let start = track_of(STREAM_LEAD);
    for (end, requests) in [(Some("SESSION FINISHED"), 1), (None, 2)] {
        let mut lines = vec![(start, "SESSION STARTED")];
        lines.extend(end.map(|text| (start + 5_400_000, text)));
        let (url, asked) = archive_server(vec![("race_control?session_key=11412", control(&lines))]).await;
        let (mock, syncer) = replay(3_000.0, |m| m.session_info = Some(info())).await;
        syncer.set_archive_url(&url);
        for _ in 0..2 {
            syncer.skip(Skip::SessionStart, 30).await.unwrap();
            assert!((video(&mock) - (STREAM_LEAD - 30.0)).abs() < 3.0, "{}", video(&mock));
        }
        assert_eq!(asked.lock().unwrap().len(), requests, "{end:?}");
    }
}
