//! Integration test: the real lights loop against a fake Hue Bridge (https with its own
//! certificate, like a real one). No lights and no Tauri needed.

use companion_for_multiviewer_lib::client::SharedState;
use companion_for_multiviewer_lib::hue::{self, Bridge, HueError, Link};
use companion_for_multiviewer_lib::lights::{Base, LightsConfig, Rule, Situation, What};
use companion_for_multiviewer_lib::lights_task::{Lights, Pace};
use companion_for_multiviewer_lib::model::{ConnectionState, Snapshot, TrackState};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::{self, pki_types::PrivateKeyDer};

const KEY: &str = "secret-key";

#[derive(Default)]
struct Inner {
    /// Has the button been pressed?
    button: bool,
    /// Does not answer (network gone).
    down: bool,
    /// Carries out a command at once, but answers this much later.
    slow: Duration,
    /// No longer knows the key.
    forgotten: bool,
    /// Every command: when, address and content.
    puts: Vec<(Instant, String, Value)>,
    asked_key: u32,
    /// Something else that answers over https: gives this to every question.
    stranger: Option<Value>,
}

type Made = rcgen::CertifiedKey<rcgen::KeyPair>;

fn certificate() -> Made {
    rcgen::generate_simple_self_signed(vec!["ecb5fafffe000001".to_string()]).unwrap()
}

#[derive(Clone)]
struct FakeBridge {
    inner: Arc<Mutex<Inner>>,
    address: String,
}

impl FakeBridge {
    async fn start() -> FakeBridge {
        FakeBridge::on("127.0.0.1:0").await
    }

    async fn on(address: &str) -> FakeBridge {
        let made = certificate();
        // A Bridge speaks TLS 1.2.
        FakeBridge::with(address, &rustls::version::TLS12, &made, &made).await
    }

    /// Shows the certificate of `shown`, but signs with the key of `signed`.
    async fn with(
        address: &str,
        version: &'static rustls::SupportedProtocolVersion,
        shown: &Made,
        signed: &Made,
    ) -> FakeBridge {
        let key = PrivateKeyDer::Pkcs8(signed.signing_key.serialize_der().into());
        let key = rustls::crypto::ring::sign::any_supported_type(&key).unwrap();
        let certified = rustls::sign::CertifiedKey::new(vec![shown.cert.der().clone()], key);
        #[allow(deprecated)] // As in hue.rs.
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[version])
            .unwrap()
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(rustls::sign::SingleCertAndKey::from(certified)));
        let acceptor = TlsAcceptor::from(Arc::new(tls));
        let listener = TcpListener::bind(address).await.unwrap();
        let bridge = FakeBridge { address: listener.local_addr().unwrap().to_string(), inner: Arc::default() };
        let inner = bridge.inner.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let (acceptor, inner) = (acceptor.clone(), inner.clone());
                tokio::spawn(async move {
                    if inner.lock().unwrap().down {
                        return;
                    }
                    let Ok(mut socket) = acceptor.accept(socket).await else { return };
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 2048];
                    loop {
                        let Ok(n) = socket.read(&mut chunk).await else { return };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                        let head = String::from_utf8_lossy(&buf[..end]).to_string();
                        let length = head
                            .to_lowercase()
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if buf.len() >= end + 4 + length {
                            let body = serde_json::from_slice(&buf[end + 4..]).unwrap_or(Value::Null);
                            let (status, answer) = respond(&inner, &head, body);
                            let slow = inner.lock().unwrap().slow;
                            tokio::time::sleep(slow).await;
                            let text = answer.to_string();
                            let reply = format!(
                                "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                                text.len()
                            );
                            let _ = socket.write_all(reply.as_bytes()).await;
                            let _ = socket.shutdown().await;
                            return;
                        }
                    }
                });
            }
        });
        bridge
    }

    fn set(&self, change: impl FnOnce(&mut Inner)) {
        change(&mut self.inner.lock().unwrap());
    }

    /// The commands so far, in short.
    fn log(&self) -> Vec<String> {
        self.inner.lock().unwrap().puts.iter().map(|(_, path, body)| short(path, body)).collect()
    }
}

/// "g1 0.6401,0.33 80%", "scene s1" or "g1 off".
fn short(path: &str, body: &Value) -> String {
    let id = path.rsplit('/').next().unwrap();
    if path.contains("scene") {
        return format!("scene {id}");
    }
    if body["on"]["on"] == false {
        return format!("{id} off");
    }
    format!("{id} {},{} {}%", body["color"]["xy"]["x"], body["color"]["xy"]["y"], body["dimming"]["brightness"])
}

fn respond(inner: &Mutex<Inner>, head: &str, body: Value) -> (u16, Value) {
    let mut inner = inner.lock().unwrap();
    let mut first = head.lines().next().unwrap().split(' ');
    let (method, path) = (first.next().unwrap(), first.next().unwrap());
    if let Some(answer) = &inner.stranger {
        return (200, answer.clone());
    }
    if path == "/api/config" {
        return (200, json!({ "name": "Hue Bridge", "bridgeid": "ECB5FAFFFE000001", "modelid": "BSB002" }));
    }
    if (method, path) == ("POST", "/api") {
        inner.asked_key += 1;
        return (
            200,
            if inner.button {
                json!([{ "success": { "username": KEY } }])
            } else {
                json!([{ "error": { "type": 101 } }])
            },
        );
    }
    if inner.forgotten || !head.contains(&format!("hue-application-key: {KEY}")) {
        return (403, json!({ "errors": [] }));
    }
    if method == "PUT" {
        if path.ends_with("/deleted") {
            return (404, json!({ "errors": [] }));
        }
        inner.puts.push((Instant::now(), path.to_string(), body));
        return (200, json!({ "data": [], "errors": [] }));
    }
    let data = match path.rsplit('/').next().unwrap() {
        "room" => {
            json!([{ "id": "r1", "metadata": { "name": "Living room" }, "services": [{ "rid": "g1", "rtype": "grouped_light" }] }])
        }
        "scene" => json!([{ "id": "s1", "metadata": { "name": "Relax" }, "group": { "rid": "r1", "rtype": "room" } }]),
        _ => json!([]),
    };
    (200, json!({ "data": data, "errors": [] }))
}

const PACE: Pace = Pace {
    look: Duration::from_millis(10),
    between: Duration::from_millis(100),
    retry: Duration::from_millis(50),
    retry_max: Duration::from_millis(200),
    // Do not really go searching the network here.
    search: Duration::ZERO,
};

fn config() -> LightsConfig {
    let rule = |colour: &str, hold, seconds| Rule { on: true, colour: colour.into(), brightness: 80, hold, seconds };
    LightsConfig {
        enabled: true,
        group: "g1".into(),
        base: Some(Base::Scene { id: "s1".into(), smart: false }),
        rules: HashMap::from([
            (Situation::Red, rule("#ff0000", true, 5)),
            (Situation::Green, rule("#00ff00", false, 1)),
        ]),
    }
}

const RED: &str = "g1 0.6401,0.33 80%";
const GREEN: &str = "g1 0.3,0.6 80%";

struct Rig {
    bridge: FakeBridge,
    lights: Lights,
    shared: SharedState,
    file: std::path::PathBuf,
}

impl Rig {
    /// A paired Bridge, and the loop that is running.
    async fn new(name: &str) -> Rig {
        let rig = Rig::unpaired(name).await;
        rig.bridge.set(|b| b.button = true);
        rig.lights.pair(&rig.bridge.address, Duration::ZERO).await.unwrap();
        rig.lights.configure(config());
        rig.run();
        rig
    }

    async fn unpaired(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("companion-lights-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rig = Rig {
            bridge: FakeBridge::start().await,
            lights: Lights::default(),
            shared: SharedState::default(),
            file: dir.join("hue-bridge.json"),
        };
        rig.lights.restore(rig.file.clone());
        rig
    }

    fn run(&self) {
        let (lights, shared) = (self.lights.clone(), self.shared.clone());
        tokio::spawn(async move { lights.run(shared, PACE, |_| {}).await });
    }

    fn track(&self, track: TrackState) {
        let mut shared = self.shared.lock().unwrap();
        shared.connection = Some(ConnectionState::Connected);
        shared.snapshot =
            Some(Snapshot { track, track_message: String::new(), session: "Started".into(), safety_car_ending: false });
    }
}

async fn wait_until(what: &str, check: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(8);
    while !check() {
        assert!(Instant::now() < end, "waited too long for: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pairing_waits_for_the_button_and_keeps_the_key_private() {
    let rig = Rig::unpaired("pair").await;
    assert_eq!(rig.lights.pair(&rig.bridge.address, Duration::ZERO).await, Err(HueError::LinkButton));
    assert_eq!(rig.lights.rooms().await, Err(HueError::NotPaired));

    let (lights, address) = (rig.lights.clone(), rig.bridge.address.clone());
    let pairing = tokio::spawn(async move { lights.pair(&address, Duration::from_secs(5)).await });
    wait_until("a request for the key", || rig.bridge.inner.lock().unwrap().asked_key >= 2).await;
    rig.bridge.set(|b| b.button = true);
    assert_eq!(pairing.await.unwrap(), Ok(()));

    let status = serde_json::to_string(&rig.lights.status()).unwrap();
    assert!(status.contains("Hue Bridge") && !status.contains(KEY), "{status}");
    let rooms = rig.lights.rooms().await.unwrap();
    assert_eq!((rooms[0].id.as_str(), rooms[0].scenes[0].name.as_str()), ("g1", "Relax"));

    // Still paired after a restart; no longer after forgetting.
    let again = Lights::default();
    again.restore(rig.file.clone());
    assert_eq!(again.rooms().await.unwrap(), rooms);
    again.forget().await.unwrap();
    assert!(!rig.file.exists() && again.status().bridge.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_red_flag_then_green_then_your_own_scene() {
    let rig = Rig::new("flags").await;
    rig.track(TrackState::AllClear);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(rig.bridge.log().is_empty(), "without a situation the lights stay yours");

    rig.track(TrackState::Red);
    wait_until("red", || rig.bridge.log() == [RED]).await;
    wait_until("status", || rig.lights.status().showing == Some(What::Situation(Situation::Red))).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    rig.track(TrackState::AllClear);
    wait_until("green and back", || rig.bridge.log() == [RED, GREEN, "scene s1"]).await;
    wait_until("yours again", || rig.lights.status().showing.is_none()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(rig.bridge.log().len(), 3, "no more commands after that");
}

#[tokio::test(flavor = "multi_thread")]
async fn quick_changes_are_spread_out_and_the_last_one_counts() {
    let rig = Rig::new("quick").await;
    for i in 0..40 {
        rig.track(if i % 2 == 0 { TrackState::Red } else { TrackState::AllClear });
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    rig.track(TrackState::Red);
    wait_until("calm", || {
        rig.lights.status().showing == Some(What::Situation(Situation::Red)) && rig.bridge.log().last().unwrap() == RED
    })
    .await;
    let inner = rig.bridge.inner.lock().unwrap();
    for pair in inner.puts.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= PACE.between, "too soon after each other");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn after_an_outage_the_lights_catch_up() {
    let rig = Rig::new("outage").await;
    rig.bridge.set(|b| b.down = true);
    rig.track(TrackState::Red);
    wait_until("the error", || rig.lights.status().error == Some(HueError::Unreachable)).await;
    rig.bridge.set(|b| b.down = false);
    wait_until("red after all", || rig.bridge.log() == [RED]).await;
    wait_until("no more error", || rig.lights.status().error.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn another_certificate_is_refused() {
    let rig = Rig::new("certificate").await;
    let other = FakeBridge::start().await;
    // The same pairing, but something else now answers at that address.
    let text = std::fs::read_to_string(&rig.file).unwrap().replace(&rig.bridge.address, &other.address);
    std::fs::write(&rig.file, text).unwrap();
    let lights = Lights::default();
    lights.restore(rig.file.clone());
    assert_eq!(lights.rooms().await, Err(HueError::Certificate));
    assert_eq!(rig.lights.rooms().await.unwrap().len(), 1);
}

/// A certificate is public: whoever copies it still does not have its key.
#[tokio::test(flavor = "multi_thread")]
async fn a_copied_certificate_without_its_key_is_refused() {
    for version in [&rustls::version::TLS12, &rustls::version::TLS13] {
        let (real, thief) = (certificate(), certificate());
        let bridge = FakeBridge::with("127.0.0.1:0", version, &real, &real).await;
        bridge.set(|b| b.button = true);
        let paired = hue::pair(&bridge.address, Duration::ZERO).await.unwrap();
        assert!(Link::to(&paired).unwrap().check().await.is_ok());

        let copy = FakeBridge::with("127.0.0.1:0", version, &real, &thief).await;
        let fooled = Bridge { address: copy.address.clone(), ..paired };
        assert!(Link::to(&fooled).unwrap().check().await.is_err(), "{version:?}");
        assert!(hue::pair(&copy.address, Duration::ZERO).await.is_err(), "{version:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn something_that_is_not_a_bridge_is_not_paired() {
    let rig = Rig::unpaired("stranger").await;
    let odd = json!([{ "error": { "type": 7 } }]);
    for answer in [json!({}), json!("hello"), odd] {
        rig.bridge.set(|b| b.stranger = Some(answer.clone()));
        assert_eq!(rig.lights.pair(&rig.bridge.address, Duration::ZERO).await, Err(HueError::NotHue), "{answer}");
    }
    assert!(!rig.file.exists() && rig.lights.status().bridge.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_or_changed_pairing_file_never_leads_to_another_place() {
    let rig = Rig::new("file").await;
    let good = std::fs::read_to_string(&rig.file).unwrap();
    for text in ["", "{ half a fi", "{}", &good.replace(&rig.bridge.address, "8.8.8.8")] {
        std::fs::write(&rig.file, text).unwrap();
        let lights = Lights::default();
        lights.restore(rig.file.clone());
        lights.configure(config());
        assert_eq!(lights.rooms().await, Err(HueError::NotPaired), "{text}");
        assert!(!lights.wants_live(), "{text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn says_why_the_bridge_refuses() {
    let rig = Rig::new("refused").await;
    rig.lights.configure(LightsConfig { base: Some(Base::Scene { id: "deleted".into(), smart: false }), ..config() });
    rig.lights.preview(None);
    wait_until("scene gone", || rig.lights.status().error == Some(HueError::Gone)).await;
    rig.bridge.set(|b| b.forgotten = true);
    wait_until("pairing gone", || rig.lights.status().error == Some(HueError::Refused)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_switching_off_or_forgetting_brings_the_scene_back() {
    for how in ["quit", "off", "forget"] {
        let rig = Rig::new(how).await;
        rig.track(TrackState::Red);
        wait_until("red", || rig.lights.status().showing.is_some()).await;
        match how {
            "quit" => rig.lights.close().await,
            "off" => rig.lights.configure(LightsConfig { enabled: false, ..config() }),
            _ => rig.lights.forget().await.unwrap(),
        }
        wait_until(how, || rig.bridge.log() == [RED, "scene s1"]).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(rig.bridge.log().len(), 2, "{how}: nothing more after that");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_room_puts_the_old_one_back_first() {
    let rig = Rig::new("room").await;
    rig.track(TrackState::Red);
    wait_until("red", || rig.lights.status().showing.is_some()).await;
    rig.lights.configure(LightsConfig { group: "g2".into(), base: Some(Base::Off), ..config() });
    wait_until("the new room", || rig.bridge.log() == [RED, "scene s1", "g2 0.6401,0.33 80%"]).await;
    rig.shared.lock().unwrap().connection = Some(ConnectionState::WaitingForSession);
    wait_until("that one back too", || rig.bridge.log().last().unwrap() == "g2 off").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_works_without_a_session() {
    let rig = Rig::new("preview").await;
    rig.lights.configure(LightsConfig { enabled: false, ..config() });
    rig.lights.preview(Some(Situation::Green));
    wait_until("green and back", || rig.bridge.log() == [GREEN, "scene s1"]).await;
    // The Bridge has the command before Companion handles the answer: wait for that too.
    wait_until("the answer", || rig.lights.status().showing.is_none()).await;
    rig.lights.preview(None);
    wait_until("the default", || rig.bridge.log().len() == 3).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_or_forgetting_while_a_command_is_on_its_way_also_puts_the_scene_back() {
    for how in ["quit-early", "forget-early"] {
        let rig = Rig::new(how).await;
        rig.bridge.set(|b| b.slow = Duration::from_millis(300));
        rig.track(TrackState::Red);
        wait_until("red on its way", || rig.bridge.log() == [RED]).await;
        assert_eq!(rig.lights.status().showing, None, "not answered yet");
        match how {
            "quit-early" => rig.lights.close().await,
            _ => rig.lights.forget().await.unwrap(),
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(rig.bridge.log(), [RED, "scene s1"], "{how}");
    }
}
