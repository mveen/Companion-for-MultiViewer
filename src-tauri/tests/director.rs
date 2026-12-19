//! De regisseur wisselt een onboard tegen een nagebootste MultiViewer.

use companion_for_multiviewer_lib::director::Director;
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
    /// Beeldtijd = sinds het begin van de mock + `ahead`.
    ahead: f64,
    born: Instant,
    muted: bool,
    volume: f64,
    bounds: Value,
}

struct Mock {
    started: Instant,
    players: Vec<P>,
    next: u32,
    /// Zo lang na `playerCreate` verschijnt de nieuwe speler.
    appear_after: Option<Duration>,
    /// Zo lang na verschijnen heeft hij nog geen beeldtijd.
    load: Duration,
    /// Na laden staat het beeld van een nieuwe speler zoveel voor of achter.
    new_ahead: f64,
    pending: Vec<(Instant, P)>,
    log: Vec<String>,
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
        }
    }

    fn json(&self, p: &P) -> Value {
        let loaded = p.born.elapsed() >= self.load;
        let time = loaded.then(|| self.started.elapsed().as_secs_f64() + p.ahead);
        json!({
            "id": p.id, "type": if p.onboard { "OBC" } else { "ADDITIONAL" },
            "fullscreen": false, "alwaysOnTop": true, "maintainAspectRatio": true, "bounds": p.bounds,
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
                    // Spelers die inmiddels zijn verschenen.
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
                        m.log.push(format!("create {tla}"));
                        let new_id = m.next.to_string();
                        m.next += 1;
                        if let Some(after) = m.appear_after {
                            let mut p = onboard(&new_id, &tla);
                            p.ahead = m.new_ahead;
                            p.muted = false;
                            p.volume = 100.0;
                            p.bounds = input["bounds"].clone();
                            m.pending.push((Instant::now() + after, p));
                        }
                        json!({ "data": { "playerCreate": new_id } })
                    } else if query.contains("playerDelete") {
                        m.log.push(format!("delete {id}"));
                        m.players.retain(|p| p.id != id);
                        json!({ "data": { "playerDelete": true } })
                    } else if query.contains("playerSeekTo") {
                        let by = v["by"].as_f64().unwrap_or(0.0);
                        m.log.push(format!("seek {id} {by:.1}"));
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id) {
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
                    } else if query.contains("playerSetVolume") {
                        let volume = v["v"].as_f64().unwrap_or(0.0);
                        m.log.push(format!("volume {id} {volume}"));
                        if let Some(p) = m.players.iter_mut().find(|p| p.id == id) {
                            p.volume = volume;
                        }
                        json!({ "data": { "playerSetVolume": true } })
                    } else if query.contains("playerSync") {
                        m.log.push(format!("sync {id}"));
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
    let director = Director::with_limits(url.clone(), Duration::from_millis(800), Duration::from_millis(800));
    (mock, director, Syncer::new(url, Timing::default()))
}

fn log(mock: &Arc<Mutex<Mock>>) -> Vec<String> {
    mock.lock().unwrap().log.clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_opens_the_new_onboard_in_place_lines_it_up_and_closes_the_old_one() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    let cut = director.cut(&syncer, "LEC").await.unwrap();
    assert_eq!(cut.tla, "LEC");
    assert!((cut.seeked - 2.3).abs() < 0.2, "only the new player is moved: {}", cut.seeked);
    assert_eq!(log(&mock), ["create LEC", &format!("seek 10 {:.1}", cut.seeked), "muted 10 true", "volume 10 40", "delete 2"]);
    {
        let m = mock.lock().unwrap();
        let ids: Vec<(&str, &str)> = m.players.iter().map(|p| (p.id.as_str(), p.tla.as_str())).collect();
        assert_eq!(ids, [("1", ""), ("10", "LEC")]);
        assert_eq!(m.players[1].bounds, json!({ "x": 1280, "y": 0, "width": 640, "height": 360 }));
        assert!((m.players[1].ahead - 0.3).abs() < 0.2, "runs like the old onboard did");
    }

    // De volgende wissel gaat weer naar hetzelfde scherm (nu speler 10).
    director.cut(&syncer, "NOR").await.unwrap();
    assert_eq!(log(&mock).last().unwrap(), "delete 10");
    let screens = director.screens().await.unwrap();
    assert_eq!(screens.len(), 1);
    assert_eq!((screens[0].tla.as_str(), screens[0].director), ("NOR", true));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_screen_is_switched_and_other_onboards_stay() {
    let (mock, director, syncer) =
        setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER"), onboard("3", "HAM")]).await;
    director.choose("3".into());
    director.cut(&syncer, "PIA").await.unwrap();
    let tlas: Vec<String> = mock.lock().unwrap().players.iter().map(|p| p.tla.clone()).collect();
    assert_eq!(tlas, ["", "VER", "PIA"]);
    // Een coureur die al op een ander scherm staat, komt er niet nog eens bij.
    assert_eq!(director.cut(&syncer, "VER").await.unwrap_err(), "shown");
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

    // Verschijnt hij wel maar speelt hij niet: de half geopende weer dicht, de oude blijft.
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    mock.lock().unwrap().load = Duration::from_secs(60);
    assert_eq!(director.cut(&syncer, "LEC").await.unwrap_err(), "notPlaying");
    assert_eq!(log(&mock), ["create LEC", "delete 10"]);
    assert_eq!(mock.lock().unwrap().players.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_small_difference_is_left_alone() {
    let (mock, director, syncer) = setup(vec![feed("1", "F1 LIVE"), onboard("2", "VER")]).await;
    mock.lock().unwrap().new_ahead = 0.35;
    let cut = director.cut(&syncer, "LEC").await.unwrap();
    assert_eq!(cut.seeked, 0.0);
    assert!(!log(&mock).iter().any(|l| l.starts_with("seek")));
}
