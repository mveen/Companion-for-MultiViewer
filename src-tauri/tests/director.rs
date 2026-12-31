//! The Director switches an onboard against a fake MultiViewer.

use companion_for_multiviewer_lib::desktops::SystemWindow;
use companion_for_multiviewer_lib::director::Director;
use companion_for_multiviewer_lib::geometry::Rect;
use companion_for_multiviewer_lib::player_layout::SavedPlayer;
use companion_for_multiviewer_lib::sync::{Syncer, Timing};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Clone)]
struct P {
    id: String,
    onboard: bool,
    tla: String,
    title: String,
    /// Video time = since the start of the mock + `ahead`.
    ahead: f64,
    born: Instant,
    muted: bool,
    volume: f64,
    bounds: Value,
    on_top: bool,
    fullscreen: bool,
}

struct Mock {
    started: Instant,
    players: Vec<P>,
    next: u32,
    /// This long after `playerCreate` the new player appears.
    appear_after: Option<Duration>,
    /// This long after appearing it has no video time yet.
    load: Duration,
    /// After loading, the video of a new player is this much ahead or behind.
    new_ahead: f64,
    pending: Vec<(Instant, P)>,
    log: Vec<String>,
    /// A new player ignores this many syncs (as MultiViewer sometimes does).
    ignore_syncs: u32,
    /// A covered window (not on top) does not load.
    covered_stalls: bool,
    /// Closing a player fails this many times.
    refuse_deletes: u32,
    /// Seeking does nothing.
    ignore_seeks: bool,
}

impl Mock {
    fn new(players: Vec<P>) -> Self {
        Mock {
            started: Instant::now(),
            players,
            next: 10,
            appear_after: Some(Duration::from_millis(200)),
            load: Duration::from_millis(300),
            new_ahead: -2.0,
            pending: Vec::new(),
            log: Vec::new(),
            ignore_syncs: 0,
            covered_stalls: false,
            ignore_seeks: false,
            refuse_deletes: 0,
        }
    }

    fn json(&self, p: &P) -> Value {
        let stalled = self.covered_stalls && p.onboard && !p.on_top;
        let loaded = p.born.elapsed() >= self.load && !stalled;
        let time = loaded.then(|| self.started.elapsed().as_secs_f64() + p.ahead);
        json!({
            "id": p.id, "type": if p.onboard { "OBC" } else { "ADDITIONAL" },
            "fullscreen": p.fullscreen, "alwaysOnTop": p.on_top, "maintainAspectRatio": true, "bounds": p.bounds,
            "state": { "paused": false, "muted": p.muted, "volume": p.volume, "live": false,
                       "currentTime": time, "interpolatedCurrentTime": time },
            "driverData": if p.onboard { json!({ "tla": p.tla }) } else { Value::Null },
            "streamData": { "contentId": "1000001067", "title": p.title }
        })
    }
}

fn feed(id: &str, title: &str) -> P {
    P {
        id: id.into(),
        onboard: false,
        tla: String::new(),
        title: title.into(),
        ahead: 0.0,
        born: Instant::now() - Duration::from_secs(60),
        muted: false,
        volume: 100.0,
        bounds: json!({ "x": 0, "y": 0, "width": 1280, "height": 720 }),
        on_top: false,
        fullscreen: false,
    }
}

fn onboard(id: &str, tla: &str) -> P {
    P {
        onboard: true,
        tla: tla.into(),
        title: tla.into(),
        ahead: 0.3,
        muted: true,
        volume: 40.0,
        bounds: json!({ "x": 1280, "y": 0, "width": 640, "height": 360 }),
        on_top: true,
        ..feed(id, tla)
    }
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
                let v = &body["variables"];
                let answer = {
                    let mut m = mock.lock().unwrap();
                    // Players that have appeared by now.
                    let now = Instant::now();
                    let (ready, waiting): (Vec<_>, Vec<_>) = m.pending.drain(..).partition(|(at, _)| *at <= now);
                    m.pending = waiting;
                    for (_, mut p) in ready {
                        p.born = Instant::now();
                        m.players.push(p);
                    }
                    let id = v["id"].as_str().unwrap_or("").to_string();
                    if query.contains("playerCreate") {
                        let input = &v["input"];
                        let tla = input["driverTla"].as_str().unwrap_or("").to_string();
                        let title = input["streamTitle"].as_str().unwrap_or("").to_string();
                        m.log.push(format!("create {tla}{title}"));
                        let new_id = m.next.to_string();
                        m.next += 1;
                        if let Some(after) = m.appear_after {
                            let mut p = if tla.is_empty() { feed(&new_id, &title) } else { onboard(&new_id, &tla) };
                            p.ahead = m.new_ahead;
                            p.muted = false;
                            p.volume = 100.0;
                            p.bounds = input["bounds"].clone();
                            p.on_top = input["alwaysOnTop"].as_bool().unwrap_or(false);
                            m.pending.push((Instant::now() + after, p));
                        }
                        json!({ "data": { "playerCreate": new_id } })
                    } else if query.contains("playerDelete") && m.refuse_deletes > 0 {
                        m.refuse_deletes -= 1;
                        json!({ "errors": [{ "message": "cannot close" }] })
                    } else if query.contains("playerDelete") {
                        m.log.push(format!("delete {id}"));
                        m.players.retain(|p| p.id != id);
                        json!({ "data": { "playerDelete": true } })
                    } else if query.contains("playerSeekTo") {
                        let by = v["by"].as_f64().unwrap_or(0.0);
                        m.log.push(format!("seek {id} {by:.1}"));
                        let ignore = m.ignore_seeks;
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id).filter(|_| !ignore) {
                            p.ahead += by;
                        }
                        json!({ "data": { "playerSeekTo": 0.0 } })
                    } else if query.contains("playerSetMuted") {
                        let muted = v["m"].as_bool().unwrap_or(false);
                        m.log.push(format!("muted {id} {muted}"));
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id) {
                            p.muted = muted;
                        }
                        json!({ "data": { "playerSetMuted": true } })
                    } else if query.contains("playerSetBounds") {
                        let bounds = v["bounds"].clone();
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id) {
                            // As on a Mac: a window in full screen does not move.
                            if !p.fullscreen {
                                p.bounds = bounds.clone();
                            }
                        }
                        m.log.push(format!("bounds {id} {},{}", bounds["x"], bounds["y"]));
                        json!({ "data": { "playerSetBounds": bounds } })
                    } else if query.contains("playerSetFullscreen") {
                        let on = v["on"].as_bool().unwrap_or(false);
                        m.log.push(format!("fullscreen {id} {on}"));
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id) {
                            p.fullscreen = on;
                        }
                        json!({ "data": { "playerSetFullscreen": on } })
                    } else if query.contains("playerSetVolume") {
                        let volume = v["v"].as_f64().unwrap_or(0.0);
                        m.log.push(format!("volume {id} {volume}"));
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id) {
                            p.volume = volume;
                        }
                        json!({ "data": { "playerSetVolume": true } })
                    } else if query.contains("playerSetAlwaysOnTop") {
                        let on = v["on"].as_bool().unwrap_or(false);
                        m.log.push(format!("top {id} {on}"));
                        let stalls = m.covered_stalls;
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id) {
                            p.on_top = on;
                            // A player that is catching up on loading only starts now.
                            if stalls && on {
                                p.born = Instant::now();
                            }
                        }
                        json!({ "data": { "playerSetAlwaysOnTop": on } })
                    } else if query.contains("playerSync") {
                        m.log.push(format!("sync {id}"));
                        if m.ignore_syncs > 0 {
                            m.ignore_syncs -= 1;
                        } else {
                            for p in m.players.iter_mut().filter(|p| p.id != id) {
                                p.ahead = 0.3;
                            }
                        }
                        json!({ "data": { "playerSync": true } })
                    } else {
                        let players: Vec<Value> = m.players.iter().map(|p| m.json(p)).collect();
                        json!({ "data": { "players": players, "liveTimingClock": { "paused": true, "systemTime": "0", "trackTime": "1000000" } } })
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

async fn setup(players: Vec<P>) -> (Arc<Mutex<Mock>>, Director, Syncer) {
    let mock = Arc::new(Mutex::new(Mock::new(players)));
    let url = server(mock.clone()).await;
    let director = Director::with_limits(url.clone(), Duration::from_millis(800), Duration::from_millis(1500));
    (mock, director, Syncer::new(url, Timing::default()))
}

fn log(mock: &Arc<Mutex<Mock>>) -> Vec<String> {
    mock.lock().unwrap().log.clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_loads_the_new_onboard_hidden_lines_it_up_with_sync_and_then_shows_it() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    // A new onboard starts at the beginning of the broadcast.
    mock.lock().unwrap().new_ahead = -3600.0;
    let cut = director.cut(&syncer, "LEC").await.unwrap();
    assert_eq!(cut.tla, "LEC");
    assert_eq!(cut.seeked, 0.0, "the sync did it");
    assert_eq!(
        log(&mock),
        ["create LEC", "muted 10 true", "sync 1", "muted 10 true", "volume 10 40", "top 10 true", "delete 2"]
    );
    {
        let m = mock.lock().unwrap();
        let ids: Vec<(&str, &str)> = m.players.iter().map(|p| (p.id.as_str(), p.tla.as_str())).collect();
        assert_eq!(ids, [("1", ""), ("10", "LEC")]);
        assert_eq!(m.players[1].bounds, json!({ "x": 1280, "y": 0, "width": 640, "height": 360 }));
        assert!((m.players[1].ahead - 0.3).abs() < 0.01, "lined up with the main feed");
        assert!(m.players[1].on_top && m.players[1].muted);
    }

    // The next switch goes to the same screen again (now player 10).
    director.cut(&syncer, "NOR").await.unwrap();
    assert_eq!(log(&mock).last().unwrap(), "delete 10");
    let screens = director.screens().await.unwrap();
    assert_eq!(screens.len(), 1);
    assert_eq!((screens[0].tla.as_str(), screens[0].director), ("NOR", true));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_onboard_that_ignores_sync_is_moved_by_hand_and_synced_again() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    {
        let mut m = mock.lock().unwrap();
        m.new_ahead = -3600.0;
        m.ignore_syncs = 2;
    }
    let cut = director.cut(&syncer, "LEC").await.unwrap();
    assert!((cut.seeked - 3600.0).abs() < 2.0, "{}", cut.seeked);
    let syncs = log(&mock).iter().filter(|l| l.starts_with("sync")).count();
    assert_eq!(syncs, 3);
    assert!((mock.lock().unwrap().players[1].ahead - 0.3).abs() < 0.01);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_onboard_that_does_not_load_is_synced_first_and_then_brought_forward() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    {
        let mut m = mock.lock().unwrap();
        m.covered_stalls = true;
        m.new_ahead = -3600.0;
    }
    director.cut(&syncer, "LEC").await.unwrap();
    let l = log(&mock);
    let top = l.iter().position(|x| x == "top 10 true").unwrap();
    assert!(l.iter().position(|x| x == "sync 1").unwrap() < top, "told where to be before it shows: {l:?}");
    assert!(l[top + 1..].iter().any(|x| x == "sync 1"), "checked again once it plays: {l:?}");
    assert!((mock.lock().unwrap().players[1].ahead - 0.3).abs() < 0.01);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_onboard_that_does_not_line_up_is_never_shown() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    {
        let mut m = mock.lock().unwrap();
        m.new_ahead = -3600.0;
        m.ignore_syncs = 99;
        m.ignore_seeks = true;
    }
    assert_eq!(director.cut(&syncer, "LEC").await.unwrap_err(), "notSynced");
    let l = log(&mock);
    assert!(!l.iter().any(|x| x == "top 10 true"), "{l:?}");
    assert_eq!(l.last().unwrap(), "delete 10");
    let tlas: Vec<String> = mock.lock().unwrap().players.iter().map(|p| p.tla.clone()).collect();
    assert_eq!(tlas, ["", "VER"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_onboard_that_was_not_on_top_is_raised_while_loading_and_put_back() {
    let mut old = onboard("2", "VER");
    old.on_top = false;
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), old]).await;
    director.cut(&syncer, "LEC").await.unwrap();
    let l = log(&mock);
    assert_eq!(l.first().unwrap(), "top 2 true");
    assert_eq!(l.last().unwrap(), "top 10 false");
    assert!(!mock.lock().unwrap().players[1].on_top);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_screen_is_switched_and_other_onboards_stay() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER"), onboard("3", "HAM")]).await;
    director.choose("3".into());
    director.cut(&syncer, "PIA").await.unwrap();
    let tlas: Vec<String> = mock.lock().unwrap().players.iter().map(|p| p.tla.clone()).collect();
    assert_eq!(tlas, ["", "VER", "PIA"]);
    // A driver who is already on another screen is not added again.
    assert_eq!(director.cut(&syncer, "VER").await.unwrap_err(), "shown");
}

/// The onboard from `onboard()` is on a desktop that is not showing.
fn on_another_desktop() -> Vec<SystemWindow> {
    vec![SystemWindow { rect: Rect::new(1280.0, 0.0, 640.0, 360.0), on_screen: false }]
}

fn on_this_desktop() -> Vec<SystemWindow> {
    vec![SystemWindow { on_screen: true, ..on_another_desktop()[0].clone() }]
}

#[tokio::test(flavor = "multi_thread")]
async fn an_onboard_on_another_desktop_is_left_alone_until_you_are_back() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    let away = director.clone().with_windows(on_another_desktop);
    assert!(!away.screens().await.unwrap()[0].on_screen);
    assert_eq!(away.cut(&syncer, "LEC").await.unwrap_err(), "otherDesktop");
    assert!(log(&mock).is_empty(), "nothing opened or changed");
    let back = director.with_windows(on_this_desktop);
    assert!(back.screens().await.unwrap()[0].on_screen);
    assert_eq!(back.cut(&syncer, "LEC").await.unwrap().tla, "LEC");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_driver_or_no_onboard_changes_nothing() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    assert_eq!(director.cut(&syncer, "VER").await.unwrap().ms, 0);
    assert_eq!(director.cut(&syncer, "x\"y").await.unwrap_err(), "unknown driver: x\"y");
    assert!(log(&mock).is_empty());
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE")]).await;
    assert_eq!(director.cut(&syncer, "LEC").await.unwrap_err(), "noOnboard");
    assert!(log(&mock).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn when_the_new_onboard_does_not_come_the_old_one_stays() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    mock.lock().unwrap().appear_after = None;
    assert_eq!(director.cut(&syncer, "LEC").await.unwrap_err(), "notOpened");
    assert_eq!(log(&mock), ["create LEC"]);

    // If it does appear but does not play: the half-opened one closes again, the old one stays.
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    mock.lock().unwrap().load = Duration::from_secs(60);
    assert_eq!(director.cut(&syncer, "LEC").await.unwrap_err(), "notPlaying");
    assert_eq!(log(&mock), ["create LEC", "muted 10 true", "sync 1", "top 10 true", "delete 10"]);
    assert_eq!(mock.lock().unwrap().players.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_the_user_opens_during_a_cut_is_left_alone() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    let m = mock.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(60)).await;
        let mut m = m.lock().unwrap();
        m.players.push(feed("98", "TRACKER"));
        m.players.push(onboard("99", "HAM"));
    });
    director.cut(&syncer, "LEC").await.unwrap();
    let l = log(&mock);
    assert!(!l.iter().any(|x| x.contains(" 98") || x.contains(" 99")), "{l:?}");
    let ids: Vec<String> = mock.lock().unwrap().players.iter().map(|p| p.id.clone()).collect();
    assert_eq!(ids, ["1", "98", "99", "10"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_onboards_never_stay_open_when_the_old_one_does_not_close() {
    let ids = |mock: &Arc<Mutex<Mock>>| -> Vec<String> {
        mock.lock().unwrap().players.iter().map(|p| p.id.clone()).collect()
    };
    // Failed once: the second attempt works.
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    mock.lock().unwrap().refuse_deletes = 1;
    director.cut(&syncer, "LEC").await.unwrap();
    assert_eq!(ids(&mock), ["1", "10"]);
    // If it keeps failing, the new one closes again.
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    mock.lock().unwrap().refuse_deletes = 2;
    assert_eq!(director.cut(&syncer, "LEC").await.unwrap_err(), "notClosed");
    assert_eq!(ids(&mock), ["1", "2"]);
}

// --- The video windows in a setup (player_layout.rs) ---

fn screens() -> [Rect; 1] {
    [Rect::new(0.0, 0.0, 1920.0, 1080.0)]
}

/// The setup: F1 LIVE on the left, VER and the data channel on the right.
async fn saved() -> Vec<SavedPlayer> {
    let (_, director, _) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER"), feed("3", "DATA")]).await;
    director.saved_players().await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_moves_what_is_open_opens_what_is_missing_and_closes_the_rest() {
    let mut main = feed("5", "F1 LIVE");
    main.bounds = json!({ "x": 300, "y": 200, "width": 800, "height": 450 });
    let (mock, director, syncer) = setup(vec![onboard("4", "LEC"), main]).await;
    mock.lock().unwrap().new_ahead = -3600.0;
    assert!(director.arrange(&syncer, &saved().await, &screens()).await.unwrap().is_empty());
    let done = log(&mock);
    assert_eq!(done[..3], ["bounds 5 0,0", "create VER", "create DATA"]);
    assert_eq!(done.last().unwrap(), "delete 4", "closed only when all is there");
    let m = mock.lock().unwrap();
    let mut now: Vec<_> = m.players.iter().map(|p| (p.title.as_str(), p.muted, p.volume)).collect();
    now.sort_by_key(|p| p.0);
    assert_eq!(now, [("DATA", false, 100.0), ("F1 LIVE", false, 100.0), ("VER", true, 40.0)], "sound as saved");
    assert!(m.players.iter().all(|p| p.ahead.abs() < 1.0), "at the same moment as the main feed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_that_is_already_there_changes_nothing() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER"), feed("3", "DATA")]).await;
    assert!(director.arrange(&syncer, &saved().await, &screens()).await.unwrap().is_empty());
    assert_eq!(log(&mock), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_in_full_screen_leaves_it_before_it_moves() {
    let mut main = feed("1", "F1 LIVE");
    main.fullscreen = true;
    main.bounds = json!({ "x": 0, "y": 0, "width": 1920, "height": 1080 });
    let (mock, director, syncer) = setup(vec![main]).await;
    assert!(director.arrange(&syncer, &saved().await[..1], &screens()).await.unwrap().is_empty());
    assert_eq!(log(&mock), ["fullscreen 1 false", "bounds 1 0,0"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_closes_when_a_window_does_not_come() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("4", "LEC")]).await;
    mock.lock().unwrap().appear_after = None;
    assert_eq!(director.arrange(&syncer, &saved().await, &screens()).await.unwrap(), ["VER", "DATA"]);
    assert_eq!(mock.lock().unwrap().players.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_waits_for_a_first_video_and_one_without_video_leaves_them_alone() {
    let (_, director, syncer) = setup(vec![]).await;
    assert_eq!(director.arrange(&syncer, &saved().await, &screens()).await.unwrap_err(), "noPlayers");
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE")]).await;
    assert!(director.arrange(&syncer, &[], &screens()).await.unwrap().is_empty());
    assert_eq!(log(&mock), Vec::<String>::new());
}
