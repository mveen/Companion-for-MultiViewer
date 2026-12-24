//! The server for the phone, seen from outside: who gets in, and what do they get?
//! The encryption itself is tested in src/phone_seal.rs.

use companion_for_multiviewer_lib::phone::{self, Act, Answer, Board, Host};
use companion_for_multiviewer_lib::phone_seal::testing::{self, PhoneSide};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

#[derive(Default)]
struct App {
    acts: Mutex<Vec<Act>>,
    phones: Mutex<Vec<usize>>,
}

struct Shared(Arc<App>);

impl Host for Shared {
    fn asset(&self, path: &str) -> Option<(Vec<u8>, String)> {
        match path {
            "index.html" => Some((b"<script>go()</script>".to_vec(), "text/html".into())),
            "_app/immutable/a.js" => Some((b"go".to_vec(), "text/javascript".into())),
            // If another file is asked for after all, we see it.
            other => Some((other.as_bytes().to_vec(), "secret".into())),
        }
    }
    fn act(&self, act: Act) -> Answer {
        self.0.acts.lock().unwrap().push(act.clone());
        Box::pin(async move {
            match act {
                Act::Return => Err("noReturn".into()),
                Act::SkipRedFlag => std::future::pending().await,
                _ => Ok(Some("paused".into())),
            }
        })
    }
    fn phones(&self, count: usize) {
        self.0.phones.lock().unwrap().push(count);
    }
}

struct Phone {
    address: String,
    key: String,
    app: Arc<App>,
    board: Board,
    stop: watch::Sender<bool>,
}

async fn start() -> Phone {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (app, board, key) = (Arc::new(App::default()), Board::default(), phone::new_key().unwrap());
    let (stop, stopped) = watch::channel(false);
    tokio::spawn(phone::serve(listener, Arc::new(Shared(app.clone())), board.clone(), key.clone(), stopped));
    Phone { address, key, app, board, stop }
}

const PAUSE: &str = r#"{"do":"pauseAll"}"#;
/// The first part of an answer: line, headers and body.
type Reply = (String, Vec<u8>);

fn bytes(key: &str) -> Vec<u8> {
    (0..key.len()).step_by(2).map(|i| u8::from_str_radix(&key[i..i + 2], 16).unwrap()).collect()
}

/// The data out of a body that came in chunks, as far as it is there.
fn chunks(mut body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(end) = body.windows(2).position(|w| w == b"\r\n") {
        let length = usize::from_str_radix(std::str::from_utf8(&body[..end]).unwrap(), 16).unwrap();
        let from = end + 2;
        out.extend_from_slice(&body[from..body.len().min(from + length)]);
        if length == 0 || body.len() < from + length + 2 {
            break;
        }
        body = &body[from + length + 2..];
    }
    out
}

fn split(raw: &[u8]) -> Reply {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").map_or(raw.len(), |i| i + 4);
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let chunked = head.to_lowercase().contains("transfer-encoding: chunked");
    let body = if chunked { chunks(&raw[end..]) } else { raw[end..].to_vec() };
    (head, body)
}

/// A phone that watches.
struct Watcher {
    side: PhoneSide,
    stream: TcpStream,
    raw: Vec<u8>,
    /// Read so far, and the number of the next message.
    read: usize,
    number: u64,
    clock: u64,
}

impl Watcher {
    /// The news in the next message.
    async fn next(&mut self) -> Vec<serde_json::Value> {
        loop {
            let (head, body) = split(&self.raw);
            let rest = &body[self.read.min(body.len())..];
            if let Some((length, sealed)) = rest.split_first_chunk::<4>() {
                let length = u32::from_be_bytes(*length) as usize;
                if sealed.len() >= length {
                    assert_eq!((length - 16) % 512, 0, "the length tells what is in it");
                    let text = self.side.event(self.number, &sealed[..length]).expect("does not open");
                    let message: serde_json::Value = serde_json::from_str(&text).unwrap();
                    self.read += 4 + length;
                    self.number += 1;
                    self.clock = message["clock"].as_u64().unwrap();
                    return message["news"].as_array().unwrap().clone();
                }
            }
            let mut part = [0u8; 4096];
            let n = tokio::time::timeout(Duration::from_secs(8), self.stream.read(&mut part)).await.unwrap().unwrap();
            assert!(n > 0, "closed: {head}");
            self.raw.extend_from_slice(&part[..n]);
        }
    }

    /// Reads until there is news, and gives the first payload.
    async fn payload(&mut self) -> serde_json::Value {
        loop {
            if let Some(news) = self.next().await.first() {
                return news["payload"].clone();
            }
        }
    }
}

impl Phone {
    async fn raw(&self, request: &[u8]) -> Reply {
        let mut stream = TcpStream::connect(&self.address).await.unwrap();
        stream.write_all(request).await.unwrap();
        let mut out = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut out)).await;
        split(&out)
    }

    fn request(&self, line: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let (address, length) = (&self.address, body.len());
        let head = format!("{line} HTTP/1.1\r\nHost: {address}\r\nContent-Length: {length}\r\n{headers}\r\n");
        [head.as_bytes(), body].concat()
    }

    async fn post(&self, path: &str, body: &[u8]) -> Reply {
        self.raw(&self.request(&format!("POST {path}"), "Connection: close\r\n", body)).await
    }

    async fn ask(&self, line: &str) -> String {
        self.raw(&self.request(line, "Connection: close\r\n", b"")).await.0
    }

    /// Up to and including the answer of Companion, without opening the stream.
    async fn hello(&self) -> PhoneSide {
        let (key, ours) = (bytes(&self.key), bytes(&phone::new_key().unwrap()).try_into().unwrap());
        let (head, body) = self.post("/api/hello", &testing::hello(&key, &ours)).await;
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        PhoneSide::new(&key, &ours, body.try_into().unwrap())
    }

    async fn watch(&self) -> Watcher {
        let side = self.hello().await;
        let mut stream = TcpStream::connect(&self.address).await.unwrap();
        stream.write_all(&self.request("POST /api/events", "", &side.open())).await.unwrap();
        Watcher { side, stream, raw: Vec::new(), read: 0, number: 0, clock: 0 }
    }

    fn acts(&self) -> MutexGuard<'_, Vec<Act>> {
        self.app.acts.lock().unwrap()
    }
}

#[tokio::test]
async fn the_page_opens_without_a_key_but_holds_nothing() {
    let phone = start().await;
    let page = phone.ask("GET /phone").await;
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("content-security-policy: default-src 'none'; script-src 'self' 'sha256-"));
    assert!(page.contains("frame-ancestors 'none'") && page.contains("cache-control: no-store"));
    assert!(phone.ask("GET /").await.contains("location: /phone"));
    assert!(phone.ask("GET /_app/immutable/a.js").await.contains("immutable"));
    // The icon on the home screen of an iPhone.
    assert!(phone.ask("GET /app-icon.png").await.starts_with("HTTP/1.1 200"));
    for path in ["/config", "/licences.json", "/_app/../secret", "/_app/%2e%2e/secret", "//etc/passwd"] {
        let answer = phone.ask(&format!("GET {path}")).await;
        assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
    }
}

#[tokio::test]
async fn without_the_key_nobody_gets_in() {
    let phone = start().await;
    phone.board.note("field", "{\"cars\":[]}");
    let ours = [1; 32];
    let wrong = bytes(&phone::new_key().unwrap());
    for hello in [Vec::new(), vec![0; 64], testing::hello(&wrong, &ours)] {
        let (head, body) = phone.post("/api/hello", &hello).await;
        assert!(head.starts_with("HTTP/1.1 401") && body == b"not paired", "{head}");
    }
    // Someone who copied the first message of a real phone gets an answer, and is stuck.
    let copy = testing::hello(&bytes(&phone.key), &ours);
    let (_, id) = phone.post("/api/hello", &copy).await;
    let guess = PhoneSide::new(&wrong, &ours, id.try_into().unwrap());
    for (path, body) in [("/api/events", guess.open()), ("/api/do", guess.press(0, 0, PAUSE)), ("/api/do", Vec::new())]
    {
        let (head, body) = phone.post(path, &body).await;
        assert!(head.starts_with("HTTP/1.1 403") && body == b"refused", "{path}: {head}");
    }
    assert!(phone.acts().is_empty() && phone.app.phones.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_old_way_without_encryption_is_gone_but_does_not_unpair() {
    let phone = start().await;
    let paired = format!("Connection: close\r\nAuthorization: Bearer {}\r\n", phone.key);
    let (events, _) = phone.raw(&phone.request("GET /api/events", &paired, b"")).await;
    assert!(events.starts_with("HTTP/1.1 404"), "{events}");
    let (act, _) = phone.raw(&phone.request("POST /api/do", &paired, PAUSE.as_bytes())).await;
    assert!(act.starts_with("HTTP/1.1 403"), "{act}");
    assert!(phone.acts().is_empty());
}

#[tokio::test]
async fn a_website_cannot_pretend_to_be_companion() {
    let phone = start().await;
    let watcher = phone.watch().await;
    let body = watcher.side.press(0, 0, PAUSE);
    let head = format!(
        "POST /api/do HTTP/1.1\r\nHost: evil.example:10133\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let (answer, _) = phone.raw(&[head.as_bytes(), &body].concat()).await;
    assert!(answer.starts_with("HTTP/1.1 421"), "{answer}");
    // A browser's question beforehand (CORS) never gets permission.
    let origin = "Connection: close\r\nOrigin: http://evil.example\r\nAccess-Control-Request-Headers: content-type\r\n";
    let (asked, _) = phone.raw(&phone.request("OPTIONS /api/do", origin, b"")).await;
    assert!(!asked.to_lowercase().contains("access-control-allow"), "{asked}");
    assert!(phone.acts().is_empty());
}

#[tokio::test]
async fn a_paired_phone_can_do_what_is_on_the_list_and_nothing_else() {
    let phone = start().await;
    let mut watcher = phone.watch().await;
    watcher.next().await;
    let side = &watcher.side;
    let (head, done) = phone.post("/api/do", &side.press(0, watcher.clock, PAUSE)).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert_eq!(side.answer(0, &done).unwrap(), r#"{"detail":"paused","ok":true}"#);
    let (_, failed) = phone.post("/api/do", &side.press(1, watcher.clock, r#"{"do":"return"}"#)).await;
    assert_eq!(side.answer(1, &failed).unwrap(), r#"{"error":"noReturn","ok":false}"#);
    let refused = [
        side.press(2, watcher.clock, r#"{"do":"apply_backup"}"#),
        side.press(3, watcher.clock, "\"pauseAll\""),
        // A copy of what already worked.
        side.press(0, watcher.clock, PAUSE),
        PAUSE.into(),
    ];
    for bad in refused {
        assert!(phone.post("/api/do", &bad).await.0.starts_with("HTTP/1.1 403"));
    }
    assert!(phone.post("/api/do", &[0; 5000]).await.0.starts_with("HTTP/1.1 413"));
    assert!(phone.ask("GET /api/do").await.starts_with("HTTP/1.1 404"));
    assert_eq!(*phone.acts(), [Act::PauseAll, Act::Return]);
}

#[tokio::test]
async fn a_button_has_arrived_before_it_is_done() {
    let phone = start().await;
    let mut watcher = phone.watch().await;
    watcher.next().await;
    // Skipping a red flag takes a while, and pressing again stops it.
    let slow = phone.request("POST /api/do", "", &watcher.side.press(0, 0, r#"{"do":"skipRedFlag"}"#));
    let mut stream = TcpStream::connect(&phone.address).await.unwrap();
    stream.write_all(&slow).await.unwrap();
    let mut part = [0u8; 4096];
    let n = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut part)).await.unwrap().unwrap();
    let (head, body) = split(&part[..n]);
    assert!(head.starts_with("HTTP/1.1 200") && body.is_empty(), "{head}");
    assert_eq!(*phone.acts(), [Act::SkipRedFlag]);
}

#[tokio::test]
async fn a_phone_sees_everything_and_then_what_changes() {
    let phone = start().await;
    phone.board.note("field", "1");
    let mut watcher = phone.watch().await;
    assert_eq!(watcher.next().await, [serde_json::json!({ "event": "field", "payload": 1 })]);
    assert!(watcher.raw.starts_with(b"HTTP/1.1 200"));
    assert!(!watcher.raw.windows(5).any(|w| w == b"field"), "not encrypted");
    phone.board.note("sync", "2");
    assert_eq!(watcher.next().await, [serde_json::json!({ "event": "sync", "payload": 2 })]);
    assert_eq!(*phone.app.phones.lock().unwrap(), [1]);
    let Watcher { side, stream, clock, .. } = watcher;
    drop(stream);
    phone.board.note("sync", "3");
    tokio::time::sleep(Duration::from_millis(900)).await;
    phone.board.note("sync", "4");
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(*phone.app.phones.lock().unwrap(), [1, 0]);
    // The session ended with the stream.
    assert!(phone.post("/api/do", &side.press(0, clock, PAUSE)).await.0.starts_with("HTTP/1.1 403"));
}

#[tokio::test]
async fn several_phones_each_have_their_own_session() {
    let phone = start().await;
    phone.board.note("field", "1");
    let (mut one, mut two) = (phone.watch().await, phone.watch().await);
    assert_eq!(one.payload().await, 1);
    assert_eq!(two.payload().await, 1);
    for watcher in [&one, &two] {
        let (_, done) = phone.post("/api/do", &watcher.side.press(0, 0, PAUSE)).await;
        assert!(watcher.side.answer(0, &done).is_some());
    }
    assert_eq!(phone.acts().len(), 2);
}

#[tokio::test]
async fn unpairing_closes_open_connections_at_once() {
    let phone = start().await;
    phone.board.note("field", "1");
    let mut watcher = phone.watch().await;
    watcher.payload().await;
    phone.stop.send_replace(true);
    let mut rest = Vec::new();
    let end = watcher.stream.read_to_end(&mut rest);
    let _ = tokio::time::timeout(Duration::from_secs(2), end).await.expect("still open");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(TcpStream::connect(&phone.address).await.is_err());
}

#[tokio::test]
async fn too_many_connections_do_not_wear_the_app_out() {
    let phone = start().await;
    phone.board.note("field", "1");
    let mut watching = Vec::new();
    // The last place is needed to say hello.
    for _ in 0..31 {
        let mut watcher = phone.watch().await;
        assert_eq!(watcher.payload().await, 1);
        watching.push(watcher);
    }
    let last = TcpStream::connect(&phone.address).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(phone.ask("GET /phone").await, "", "one too many gets nothing");
    // Who is already in, stays; and a place that comes free can be used again.
    phone.board.note("field", "2");
    assert_eq!(watching[30].payload().await, 2);
    drop(last);
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !phone.ask("GET /phone").await.starts_with("HTTP/1.1 200") {
        assert!(std::time::Instant::now() < end, "no place came free");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn only_reading_the_page_and_sending_an_action_is_possible() {
    let phone = start().await;
    for line in ["POST /phone", "DELETE /phone", "PUT /_app/immutable/a.js", "PUT /api/do", "DELETE /api/events"] {
        let answer = phone.ask(line).await;
        assert!(answer.starts_with("HTTP/1.1 405"), "{line}: {answer}");
    }
    assert!(phone.acts().is_empty());
}
