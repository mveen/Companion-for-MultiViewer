//! The laps and the long runs from OpenF1, against a fake OpenF1: what is asked, how often,
//! and what stays when something goes wrong.

use companion_for_multiviewer_lib::lap_archive::LapArchive;
use companion_for_multiviewer_lib::laps::LapMemory;
use companion_for_multiviewer_lib::model::TrackState;
use companion_for_multiviewer_lib::openf1::{self, OpenF1, SessionRef};
use companion_for_multiviewer_lib::quali::QualiTracker;
use companion_for_multiviewer_lib::weekend::State;
use companion_for_multiviewer_lib::weekend_fetch::{self, SharedWeekend};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Default)]
struct Inner {
    /// Per question (`laps?session_key=1`) the status and the answer.
    answers: HashMap<String, (u16, Value)>,
    asked: Vec<(Instant, String)>,
}

#[derive(Clone)]
struct FakeOpenF1 {
    inner: Arc<Mutex<Inner>>,
    url: String,
}

impl FakeOpenF1 {
    async fn start() -> FakeOpenF1 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let inner = Arc::<Mutex<Inner>>::default();
        let state = inner.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let state = state.clone();
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut part = [0u8; 2048];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        match socket.read(&mut part).await {
                            Ok(n) if n > 0 => request.extend_from_slice(&part[..n]),
                            _ => return,
                        }
                    }
                    let text = String::from_utf8_lossy(&request).into_owned();
                    let question = text.split(' ').nth(1).unwrap().trim_start_matches("/v1/").to_string();
                    // Like the real one: 404 if there is nothing (yet).
                    let (status, answer) = {
                        let mut inner = state.lock().unwrap();
                        inner.asked.push((Instant::now(), question.clone()));
                        inner.answers.get(&question).cloned().unwrap_or((404, json!({ "detail": "No results found." })))
                    };
                    let body = answer.to_string();
                    let reply = format!(
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(reply.as_bytes()).await;
                });
            }
        });
        FakeOpenF1 { inner, url }
    }

    fn answer(&self, question: &str, status: u16, body: Value) {
        self.inner.lock().unwrap().answers.insert(question.to_string(), (status, body));
    }

    /// Laps 1 to `count` of car 4, all on one set of mediums.
    fn has_laps(&self, session: u64, count: u32) {
        let laps: Vec<Value> = (1..=count)
            .map(|lap| json!({ "driver_number": 4, "lap_number": lap, "lap_duration": 80.0 + f64::from(lap) / 10.0 }))
            .collect();
        self.answer(&format!("laps?session_key={session}"), 200, json!(laps));
        self.answer(
            &format!("stints?session_key={session}"),
            200,
            json!([{ "driver_number": 4, "stint_number": 1, "lap_start": 1, "lap_end": count, "compound": "MEDIUM", "tyre_age_at_start": 0 }]),
        );
    }

    fn asked(&self) -> Vec<String> {
        self.inner.lock().unwrap().asked.iter().map(|(_, q)| q.clone()).collect()
    }
}

/// The weekend is kept in one file for the whole app, so these tests take turns.
static WEEKEND_FILE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn weekend_folder() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("companion-weekend-{}", std::process::id()))
}

async fn wait_until(what: &str, check: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !check() {
        assert!(Instant::now() < end, "waited too long for: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Without the real waiting times.
fn hasty(openf1: &FakeOpenF1) -> OpenF1 {
    OpenF1::new(&openf1.url).with_spacing(Duration::ZERO).with_second_try(Duration::from_millis(20))
}

/// Car 4 in a session that ended in the year `ended`.
fn state(session: u64, laps: u32, ended: u32) -> Value {
    json!({
        "SessionInfo": {
            "Key": session, "Path": format!("{session}/"), "Name": "Race",
            "StartDate": format!("{ended}-07-05T15:00:00"), "EndDate": format!("{ended}-07-05T17:00:00"),
            "GmtOffset": "02:00:00", "Meeting": { "Circuit": { "Key": 55 } },
        },
        "TimingData": { "Lines": { "4": { "NumberOfLaps": laps, "LastLapTime": { "Value": "1:20.900" } } } },
    })
}

/// Watching a session from lap 1, then jumping to lap 6.
fn jumped(memory: &mut LapMemory, session: u64, ended: u32) -> Value {
    memory.update(&state(session, 1, ended), TrackState::AllClear, None);
    let now = state(session, 6, ended);
    memory.update(&now, TrackState::AllClear, None);
    now
}

/// The laps of car 4 with a time.
fn timed(memory: &LapMemory) -> Vec<u32> {
    memory.laps("4").iter().filter(|r| r.time.is_some()).map(|r| r.lap).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_laps_you_jumped_over_come_from_the_archive_once() {
    let openf1 = FakeOpenF1::start().await;
    openf1.has_laps(1, 9);
    let archive = LapArchive::new(OpenF1::new(&openf1.url));
    let mut memory = LapMemory::default();
    let now = jumped(&mut memory, 1, 2025);
    assert_eq!(timed(&memory), [6]);

    archive.fill(&now, &mut memory, false);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(openf1.asked().is_empty(), "nobody is looking: ask nothing");

    archive.fill(&now, &mut memory, true);
    wait_until("three questions", || openf1.asked().len() == 3).await;
    let end = Instant::now() + Duration::from_secs(5);
    while timed(&memory).len() < 6 {
        assert!(Instant::now() < end, "the laps never arrived");
        archive.fill(&now, &mut memory, true);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // Lap 7 has not been driven yet at the moment shown.
    assert_eq!(timed(&memory), [1, 2, 3, 4, 5, 6]);
    assert_eq!(openf1.asked(), ["laps?session_key=1", "stints?session_key=1", "race_control?session_key=1"]);
    // OpenF1 allows three questions per second.
    for pair in openf1.inner.lock().unwrap().asked.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= Duration::from_millis(334), "too soon after each other");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_laps_the_weekend_and_a_jump_wait_for_each_other() {
    let _file = WEEKEND_FILE.lock().await;
    let openf1 = FakeOpenF1::start().await;
    openf1.has_laps(3, 9);
    openf1.has_laps(1, 9);
    openf1.answer(
        "sessions?meeting_key=9",
        200,
        json!([{ "session_key": 1, "session_name": "Practice 1",
            "date_start": "2025-07-03T10:00:00+00:00", "date_end": "2025-07-03T11:00:00+00:00" }]),
    );
    let spacing = Duration::from_millis(100);
    let connection = OpenF1::new(&openf1.url).with_spacing(spacing);
    let archive = LapArchive::new(connection.clone());
    let mut memory = LapMemory::default();
    let now = jumped(&mut memory, 3, 2025);
    let now_ms = weekend_fetch::utc_ms("2025-07-05T10:30:00Z").unwrap();

    let weekend = SharedWeekend::default();
    // Neither of these two waits itself: they are called in the polling loop.
    let start = Instant::now();
    archive.fill(&now, &mut memory, true);
    weekend_fetch::tick(&weekend, archive.source(), 9, 3, now_ms, true);
    assert!(start.elapsed() < spacing, "the polling loop was held up");
    let session = SessionRef { key: Some(3), year: None, circuit_key: None, name: String::new() };
    let _ = openf1::race_control(&connection.impatient(Duration::from_secs(5)), &session).await;

    // Laps 3, weekend 1 + 4, jump 1.
    wait_until("nine questions", || openf1.asked().len() == 9).await;
    let asked = openf1.inner.lock().unwrap().asked.clone();
    let took = asked.last().unwrap().0 - start;
    assert!(took >= spacing * 8, "nine questions in {took:?}");
    wait_until("the weekend to be saved", || Arc::strong_count(&weekend) == 1).await;
    let _ = std::fs::remove_dir_all(weekend_folder());
}

#[tokio::test(flavor = "multi_thread")]
async fn after_watching_another_session_the_laps_are_fetched_again() {
    let openf1 = FakeOpenF1::start().await;
    openf1.has_laps(1, 9);
    let archive = LapArchive::new(OpenF1::new(&openf1.url));
    let mut memory = LapMemory::default();
    for visit in 1..=2 {
        let now = jumped(&mut memory, 1, 2025);
        let end = Instant::now() + Duration::from_secs(5);
        while timed(&memory).len() < 6 {
            assert!(Instant::now() < end, "visit {visit}: laps missing, asked {:?}", openf1.asked());
            archive.fill(&now, &mut memory, true);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // A session that is live now: that one is never asked for.
        let live = jumped(&mut memory, 2, 2999);
        archive.fill(&live, &mut memory, true);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(openf1.asked().len(), 3 * visit);
        assert_eq!(timed(&memory), [6]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_archive_is_left_alone_for_a_while() {
    let openf1 = FakeOpenF1::start().await;
    openf1.answer("laps?session_key=1", 500, json!({}));
    let archive = LapArchive::new(hasty(&openf1));
    let mut memory = LapMemory::default();
    let now = jumped(&mut memory, 1, 2025);
    archive.fill(&now, &mut memory, true);
    wait_until("the second try", || openf1.asked().len() == 2).await;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        archive.fill(&now, &mut memory, true);
    }
    assert_eq!(openf1.asked().len(), 2);
    assert_eq!(timed(&memory), [6], "what you saw yourself stays");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_hiccup_does_not_cost_the_laps() {
    let openf1 = FakeOpenF1::start().await;
    openf1.answer("laps?session_key=1", 503, json!({}));
    let connection = hasty(&openf1).with_second_try(Duration::from_millis(300));
    let session = SessionRef { key: Some(1), year: None, circuit_key: None, name: String::new() };
    let recover = async {
        wait_until("the first question", || !openf1.asked().is_empty()).await;
        openf1.has_laps(1, 3);
    };
    let (laps, ()) = tokio::join!(openf1::fetch(&connection, &session), recover);
    assert_eq!(laps.unwrap().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_or_a_waiting_user_gets_no_second_try() {
    let openf1 = FakeOpenF1::start().await;
    let session = SessionRef { key: Some(1), year: None, circuit_key: None, name: String::new() };
    openf1.answer("laps?session_key=1", 401, json!({}));
    assert!(openf1::fetch(&hasty(&openf1), &session).await.is_err());
    assert_eq!(openf1.asked().len(), 1);
    openf1.answer("laps?session_key=1", 500, json!({}));
    assert!(openf1::fetch(&hasty(&openf1).impatient(Duration::from_secs(5)), &session).await.is_err());
    assert_eq!(openf1.asked().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_with_another_number_is_found_by_year_circuit_and_name() {
    let openf1 = FakeOpenF1::start().await;
    openf1.has_laps(700, 3);
    openf1.answer("race_control?session_key=700", 200, json!([{ "lap_number": 2, "message": "VSC DEPLOYED" }]));
    openf1.answer(
        "sessions?year=2025&circuit_key=55&session_name=Sprint+Qualifying",
        200,
        json!([{ "session_key": 700 }]),
    );
    let connection = OpenF1::new(&openf1.url);
    let session =
        SessionRef { key: Some(1), year: Some(2025), circuit_key: Some(55), name: "Sprint Qualifying".into() };
    let (laps, messages) =
        tokio::join!(openf1::fetch(&connection, &session), openf1::race_control(&connection, &session));
    assert_eq!(laps.unwrap().len(), 3);
    assert_eq!(messages.unwrap()[0]["message"], "VSC DEPLOYED");

    // Unknown everywhere: nothing, but no error either.
    let unknown = SessionRef { name: "Race".into(), ..session };
    assert_eq!(openf1::fetch(&connection, &unknown).await, Ok(Vec::new()));
}

#[tokio::test(flavor = "multi_thread")]
async fn earlier_practice_sessions_survive_an_error_and_a_restart() {
    let _file = WEEKEND_FILE.lock().await;
    let openf1 = FakeOpenF1::start().await;
    let practice = |key: u64, day: u32| {
        json!({ "session_key": key, "session_name": format!("Practice {key}"),
            "date_start": format!("2025-07-0{day}T10:00:00+00:00"), "date_end": format!("2025-07-0{day}T11:00:00+00:00") })
    };
    openf1.answer("sessions?meeting_key=9", 200, json!([practice(1, 3), practice(2, 4), practice(3, 5)]));
    openf1.has_laps(1, 8);
    openf1.answer(
        "drivers?session_key=1",
        200,
        json!([{ "driver_number": 4, "name_acronym": "NOR", "full_name": "Lando NORRIS" }]),
    );
    openf1.answer("stints?session_key=2", 500, json!({}));

    let dir = weekend_folder();
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("weekend.json");
    // Something damaged from before must not get in the way.
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, "{ half a fi").unwrap();
    weekend_fetch::set_path(file.clone());
    let connection = OpenF1::new(&openf1.url);
    let now_ms = weekend_fetch::utc_ms("2025-07-05T10:30:00Z").unwrap();
    let watch = |weekend: &SharedWeekend| weekend_fetch::tick(weekend, &connection, 9, 3, now_ms, true);

    // Session 3 is on now; 1 succeeds and 2 gives an error.
    let weekend = SharedWeekend::default();
    watch(&weekend);
    wait_until("the weekend on disk", || std::fs::read_to_string(&file).is_ok_and(|t| t.contains("NOR"))).await;

    let again = SharedWeekend::default();
    let before = openf1.asked().len();
    weekend_fetch::tick(&again, &connection, 9, 3, now_ms, false);
    let store = again.lock().unwrap().store.clone();
    let states: Vec<_> = store.sessions.iter().map(|s| (s.key, s.state)).collect();
    assert_eq!(states, [(1, State::Archive), (2, State::Waiting), (3, State::Waiting)]);
    assert_eq!(store.sessions[0].runs["4"][0].count, 7);
    assert_eq!(store.sessions[0].drivers["4"].name, "Lando NORRIS");
    assert_eq!(openf1.asked().len(), before, "not asked without an open window");

    // Now only what is still missing is fetched.
    openf1.has_laps(2, 8);
    watch(&again);
    wait_until("the second practice", || again.lock().unwrap().store.sessions[1].state == State::Archive).await;
    let asked = openf1.asked().split_off(before);
    assert!(asked.iter().all(|q| !q.ends_with("session_key=1")), "{asked:?}");

    // What Companion saw itself is there after a restart too, also when OpenF1 has nothing.
    let seen = json!({
        "SessionInfo": { "Name": "Practice 3", "Type": "Practice" },
        "TimingData": { "Lines": { "4": { "Position": "1" } } },
        "TimingStats": { "Lines": { "4": { "BestSectors": [{ "Value": "20.1" }, { "Value": "25.2" }, { "Value": "30.3" }] } } },
    });
    let practice = QualiTracker::default().update(&seen, None).unwrap();
    weekend_fetch::watch(&again, 9, 4, now_ms, &practice);
    let restarted = SharedWeekend::default();
    weekend_fetch::tick(&restarted, &connection, 9, 5, now_ms, false);
    let store = restarted.lock().unwrap().store.clone();
    assert_eq!(store.sectors_before(9, 5, Some(now_ms + 1)).unwrap()["4"], [20.1, 25.2, 30.3]);
    std::fs::remove_dir_all(dir).unwrap();
}
