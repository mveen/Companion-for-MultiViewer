//! The server for the phone, seen from outside: who gets in, and what do they get?

use companion_for_multiviewer_lib::phone::{self, Act, Answer, Board, Host};
use std::sync::{Arc, Mutex};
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
        Box::pin(async move { if act == Act::Return { Err("noReturn".into()) } else { Ok(Some("paused".into())) } })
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

impl Phone {
    async fn raw(&self, request: String) -> String {
        let mut stream = TcpStream::connect(&self.address).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut out)).await;
        String::from_utf8_lossy(&out).into_owned()
    }

    async fn ask(&self, line: &str, headers: &str, body: &str) -> String {
        let (address, length) = (&self.address, body.len());
        self.raw(format!(
            "{line} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: {length}\r\n{headers}\r\n{body}"
        ))
        .await
    }

    fn paired(&self) -> String {
        format!("Authorization: Bearer {}\r\n", self.key)
    }

    /// Watches; gives back the connection.
    async fn watch(&self) -> TcpStream {
        let mut stream = TcpStream::connect(&self.address).await.unwrap();
        let ask = format!("GET /api/events HTTP/1.1\r\nHost: {}\r\n{}\r\n", self.address, self.paired());
        stream.write_all(ask.as_bytes()).await.unwrap();
        stream
    }
}

async fn read_until(stream: &mut TcpStream, wanted: &str) -> String {
    let mut text = String::new();
    let mut part = [0u8; 4096];
    while !text.contains(wanted) {
        let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut part)).await.expect(wanted).unwrap();
        assert!(n > 0, "closed before {wanted}: {text}");
        text.push_str(&String::from_utf8_lossy(&part[..n]));
    }
    text
}

#[tokio::test]
async fn the_page_opens_without_a_key_but_holds_nothing() {
    let phone = start().await;
    let page = phone.ask("GET /phone", "", "").await;
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("content-security-policy: default-src 'none'; script-src 'self' 'sha256-"));
    assert!(page.contains("frame-ancestors 'none'") && page.contains("cache-control: no-store"));
    assert!(phone.ask("GET /", "", "").await.contains("location: /phone"));
    assert!(phone.ask("GET /_app/immutable/a.js", "", "").await.contains("immutable"));
    // The icon on the home screen of an iPhone.
    assert!(phone.ask("GET /app-icon.png", "", "").await.starts_with("HTTP/1.1 200"));
    for path in ["/config", "/licences.json", "/_app/../secret", "/_app/%2e%2e/secret", "//etc/passwd"] {
        let answer = phone.ask(&format!("GET {path}"), "", "").await;
        assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
    }
}

#[tokio::test]
async fn data_and_actions_need_the_key() {
    let phone = start().await;
    phone.board.note("field", "{\"cars\":[]}");
    let pause = r#"{"do":"pauseAll"}"#;
    let wrong = format!("Authorization: Bearer {}\r\n", phone::new_key().unwrap());
    for headers in ["", "Authorization: Bearer \r\n", wrong.as_str()] {
        let events = phone.ask("GET /api/events", headers, "").await;
        assert!(events.starts_with("HTTP/1.1 401") && !events.contains("cars"), "{events}");
        assert!(phone.ask("POST /api/do", headers, pause).await.starts_with("HTTP/1.1 401"));
    }
    // The key in the address does not count: that ends up in history and logs.
    assert!(phone.ask(&format!("POST /api/do?key={}", phone.key), "", pause).await.starts_with("HTTP/1.1 401"));
    assert!(phone.app.acts.lock().unwrap().is_empty());
    assert!(phone.app.phones.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_website_cannot_pretend_to_be_companion() {
    let phone = start().await;
    let answer = phone
        .raw(format!("POST /api/do HTTP/1.1\r\nHost: evil.example:10133\r\nConnection: close\r\nContent-Length: 17\r\n{}\r\n{{\"do\":\"pauseAll\"}}", phone.paired()))
        .await;
    assert!(answer.starts_with("HTTP/1.1 421"), "{answer}");
    // A browser's question beforehand (CORS) never gets permission.
    let asked = phone
        .ask("OPTIONS /api/do", "Origin: http://evil.example\r\nAccess-Control-Request-Headers: authorization\r\n", "")
        .await;
    assert!(!asked.to_lowercase().contains("access-control-allow"), "{asked}");
    assert!(phone.app.acts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_paired_phone_can_do_what_is_on_the_list_and_nothing_else() {
    let phone = start().await;
    let done = phone.ask("POST /api/do", &phone.paired(), r#"{"do":"pauseAll"}"#).await;
    assert!(done.ends_with(r#"{"detail":"paused","ok":true}"#), "{done}");
    let failed = phone.ask("POST /api/do", &phone.paired(), r#"{"do":"return"}"#).await;
    assert!(failed.ends_with(r#"{"error":"noReturn","ok":false}"#), "{failed}");
    for bad in [r#"{"do":"apply_backup"}"#, "pauseAll", ""] {
        assert!(phone.ask("POST /api/do", &phone.paired(), bad).await.starts_with("HTTP/1.1 400"), "{bad}");
    }
    let huge = format!(r#"{{"do":"{}"}}"#, "x".repeat(5000));
    assert!(phone.ask("POST /api/do", &phone.paired(), &huge).await.starts_with("HTTP/1.1 413"));
    assert!(phone.ask("GET /api/do", &phone.paired(), "").await.starts_with("HTTP/1.1 404"));
    assert_eq!(*phone.app.acts.lock().unwrap(), [Act::PauseAll, Act::Return]);
}

#[tokio::test]
async fn a_phone_sees_everything_and_then_what_changes() {
    let phone = start().await;
    phone.board.note("field", "1");
    let mut stream = phone.watch().await;
    let first = read_until(&mut stream, "\"payload\":1").await;
    assert!(first.starts_with("HTTP/1.1 200") && first.contains("application/x-ndjson"));
    phone.board.note("sync", "2");
    let next = read_until(&mut stream, "\"payload\":2").await;
    assert!(!next.contains("field"));
    assert_eq!(*phone.app.phones.lock().unwrap(), [1]);
    drop(stream);
    phone.board.note("sync", "3");
    tokio::time::sleep(Duration::from_millis(900)).await;
    phone.board.note("sync", "4");
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(*phone.app.phones.lock().unwrap(), [1, 0]);
}

#[tokio::test]
async fn unpairing_closes_open_connections_at_once() {
    let phone = start().await;
    phone.board.note("field", "1");
    let mut stream = phone.watch().await;
    read_until(&mut stream, "\"payload\":1").await;
    phone.stop.send_replace(true);
    let mut rest = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(2), stream.read_to_end(&mut rest)).await.expect("still open");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(TcpStream::connect(&phone.address).await.is_err());
}

#[tokio::test]
async fn too_many_connections_do_not_wear_the_app_out() {
    let phone = start().await;
    phone.board.note("field", "1");
    let mut watching = Vec::new();
    for _ in 0..32 {
        let mut stream = phone.watch().await;
        read_until(&mut stream, "\"payload\":1").await;
        watching.push(stream);
    }
    assert_eq!(phone.ask("GET /phone", "", "").await, "", "one too many gets nothing");
    // Who is already in, stays; and a place that comes free can be used again.
    phone.board.note("field", "2");
    read_until(&mut watching[31], "\"payload\":2").await;
    phone.board.note("field", "3");
    watching.truncate(31);
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !phone.ask("GET /phone", "", "").await.starts_with("HTTP/1.1 200") {
        assert!(std::time::Instant::now() < end, "no place came free");
        phone.board.note("field", "4");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn only_reading_the_page_and_sending_an_action_is_possible() {
    let phone = start().await;
    for line in ["POST /phone", "DELETE /phone", "PUT /_app/immutable/a.js", "PUT /api/do", "POST /api/events"] {
        let answer = phone.ask(line, &phone.paired(), r#"{"do":"pauseAll"}"#).await;
        assert!(answer.starts_with("HTTP/1.1 405"), "{line}: {answer}");
    }
    assert!(phone.app.acts.lock().unwrap().is_empty());
}
