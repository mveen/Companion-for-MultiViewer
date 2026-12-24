//! The phone as a remote control and third screen: a small web server for your own
//! network. Is off until the user turns it on (see `phone_task` for the app side).
//!
//! This file does not know Tauri; the app is behind `Host`. That way the security can be
//! checked with an ordinary `cargo test` (tests/phone.rs):
//! - only devices with a private address, and only over the real network (not a VPN);
//! - the `Host` header must be our own address, so that a website posing as us
//!   (DNS rebinding) gets nothing;
//! - data and commands are encrypted with the key from the QR code, which itself is never
//!   sent (`phone_seal`). Only the page itself is open: it holds nothing;
//! - only the commands from `Act`. MultiViewer itself stays out of reach.

use crate::phone_seal::{self, Id, RANDOM, Sealer, Sessions, Stream};
use http_body_util::{BodyExt, Channel, Full, Limited, combinators::BoxBody};
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};

/// Fixed, so that a bookmark on the phone keeps working.
pub const PORT: u16 = 10133;
/// The page on the phone.
pub const PAGE: &str = "/phone";
/// A browser opens about six; this is enough for a few phones.
const MAX_CONNECTIONS: usize = 32;
/// A command is a few characters, filled up to 512 bytes; we do not read more.
const MAX_BODY: usize = 2048;
/// For the headers, and again for what comes after them.
const READ_WAIT: Duration = Duration::from_secs(10);
/// New data to a phone at most this often: enough for the eye, easy on the battery.
const PACE: Duration = Duration::from_millis(500);
/// Without news an empty message, so that the phone notices that the connection is still there.
const HEARTBEAT: Duration = Duration::from_secs(5);

/// Everything a phone may have done.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub enum Act {
    PauseAll,
    Back,
    Forward,
    SkipRedFlag,
    Return,
    Away,
    /// To a moment: `before` seconds before the track time `at`.
    Jump {
        at: i64,
        before: u32,
    },
    DirectorHold {
        on: bool,
    },
    DirectorNext,
    /// A tap on a driver: he lights up in all windows (`clicked`).
    Click {
        number: String,
    },
}

/// A command as the phone sends it, next to the clock that `phone_seal` checks.
#[derive(Deserialize)]
struct Press {
    act: Act,
}

pub type Answer = Pin<Box<dyn Future<Output = Result<Option<String>, String>> + Send>>;

/// The app behind the server.
pub trait Host: Send + Sync + 'static {
    /// A file of the pages in the app: content and type.
    fn asset(&self, path: &str) -> Option<(Vec<u8>, String)>;
    fn act(&self, act: Act) -> Answer;
    /// A phone was added, or one went away.
    fn phones(&self, count: usize);
}

// ---- What the phone gets to see ----

/// The latest state of each kind of data, with a sequence number. That way a phone that is
/// behind (or has just woken up) always gets only the newest.
#[derive(Default)]
struct Latest {
    count: u64,
    events: BTreeMap<String, (u64, Arc<str>)>,
}

#[derive(Clone)]
pub struct Board {
    latest: Arc<Mutex<Latest>>,
    changed: watch::Sender<u64>,
}

impl Default for Board {
    fn default() -> Self {
        Board { latest: Arc::default(), changed: watch::Sender::new(0) }
    }
}

impl Board {
    fn lock(&self) -> MutexGuard<'_, Latest> {
        self.latest.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `json`: the content as JSON, without line breaks (as serde_json writes it).
    pub fn note(&self, event: &str, json: &str) {
        let count = {
            let mut latest = self.lock();
            if latest.events.get(event).is_some_and(|(_, known)| &**known == json) {
                return;
            }
            latest.count += 1;
            let count = latest.count;
            latest.events.insert(event.to_string(), (count, json.into()));
            count
        };
        self.changed.send_replace(count);
    }

    /// Everything newer than `seen`, as a list in JSON; and the new sequence number.
    fn since(&self, seen: u64) -> (String, u64) {
        let latest = self.lock();
        let mut news: Vec<_> = latest.events.iter().filter(|(_, (n, _))| *n > seen).collect();
        news.sort_by_key(|(_, (n, _))| *n);
        let news: Vec<_> =
            news.iter().map(|(event, (_, json))| format!("{{\"event\":\"{event}\",\"payload\":{json}}}")).collect();
        (format!("[{}]", news.join(",")), latest.count)
    }
}

// ---- The key ----

fn random() -> Option<[u8; RANDOM]> {
    use ring::rand::SecureRandom;
    let mut bytes = [0; RANDOM];
    ring::rand::SystemRandom::new().fill(&mut bytes).ok()?;
    Some(bytes)
}

/// 256 bits of randomness, as 64 hexadecimal characters.
pub fn new_key() -> Result<String, String> {
    let bytes = random().ok_or("no random numbers")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn is_key(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn key_bytes(text: &str) -> Option<Vec<u8>> {
    let pairs = is_key(text).then(|| text.as_bytes().chunks(2))?;
    pairs.map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()).collect()
}

// ---- The network ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Address {
    pub interface: String,
    pub ip: Ipv4Addr,
}

/// Names of VPNs and virtual networks: your phone is not on those.
const VIRTUAL: [&str; 18] = [
    "utun", "tun", "tap", "ppp", "ipsec", "wg", "gif", "stf", "awdl", "llw", "anpi", "bridge", "vmnet", "vnic", "feth",
    "docker", "veth", "zt",
];

fn is_real(name: &str) -> bool {
    !VIRTUAL.iter().any(|v| name.starts_with(v))
}

/// Chooses the addresses a phone in the house can reach, the ordinary one (en0) first.
pub fn usable(mut found: Vec<Address>) -> Vec<Address> {
    found.retain(|a| a.ip.is_private() && is_real(&a.interface));
    found.sort_by_key(|a| (!a.interface.starts_with("en"), a.interface.len(), a.interface.clone()));
    found
}

pub fn addresses() -> Vec<Address> {
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    usable(
        all.into_iter()
            .filter(|i| i.is_oper_up() && !i.is_p2p())
            .filter_map(|i| match i.ip() {
                IpAddr::V4(ip) => Some(Address { interface: i.name, ip }),
                IpAddr::V6(_) => None,
            })
            .collect(),
    )
}

/// Is this connection allowed? `ours`: the addresses from `addresses`. Loopback is allowed
/// too: that is the Mac itself.
fn allowed(peer: IpAddr, local: IpAddr, ours: &[Address]) -> bool {
    let (IpAddr::V4(peer), IpAddr::V4(local)) = (peer.to_canonical(), local.to_canonical()) else { return false };
    if peer.is_loopback() && local.is_loopback() {
        return true;
    }
    peer.is_private() && ours.iter().any(|a| a.ip == local)
}

/// The address in the QR code. The key comes after `#`: a browser does not send that part.
pub fn link(ip: Ipv4Addr, port: u16, key: &str) -> String {
    format!("http://{ip}:{port}{PAGE}#{key}")
}

/// A QR code as a path for an SVG, and the number of squares per side (without white border).
pub fn qr(text: &str) -> Option<(String, i32)> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let mut path = String::new();
    for y in 0..code.size() {
        for x in 0..code.size() {
            if code.get_module(x, y) {
                path.push_str(&format!("M{x} {y}h1v1h-1z"));
            }
        }
    }
    Some((path, code.size()))
}

// ---- The server ----

type Body = BoxBody<Bytes, Infallible>;

struct Server<H> {
    host: Arc<H>,
    board: Board,
    sessions: Mutex<Sessions>,
    /// How many are watching. Held while telling the host, so that the counts arrive in order.
    phones: Mutex<usize>,
    stop: watch::Receiver<bool>,
}

impl<H: Host> Server<H> {
    fn count(&self, change: impl FnOnce(usize) -> usize) {
        let mut phones = self.phones.lock().unwrap_or_else(|e| e.into_inner());
        *phones = change(*phones);
        self.host.phones(*phones);
    }
}

/// Counts a watching phone until the connection is gone; then its session ends too.
struct Watching<H: Host>(Arc<Server<H>>, Id);

impl<H: Host> Watching<H> {
    fn new(server: Arc<Server<H>>, id: Id) -> Self {
        server.count(|n| n + 1);
        Watching(server, id)
    }
}

impl<H: Host> Drop for Watching<H> {
    fn drop(&mut self) {
        self.0.sessions().close(&self.1);
        self.0.count(|n| n - 1);
    }
}

fn plain(status: StatusCode, text: &str) -> Response<Body> {
    answer(status, "text/plain; charset=utf-8", Bytes::copy_from_slice(text.as_bytes()))
}

fn answer(status: StatusCode, kind: &str, body: Bytes) -> Response<Body> {
    let mut response = Response::new(Full::new(body).boxed());
    *response.status_mut() = status;
    if let Ok(kind) = HeaderValue::from_str(kind) {
        response.headers_mut().insert(header::CONTENT_TYPE, kind);
    }
    response
}

/// Always the same, whatever was wrong with it: who has the key knows more already.
fn refused() -> Response<Body> {
    plain(StatusCode::FORBIDDEN, "refused")
}

fn bytes(body: Bytes) -> Response<Body> {
    answer(StatusCode::OK, "application/octet-stream", body)
}

fn stream(body: Channel<Bytes, Infallible>) -> Response<Body> {
    let mut response = Response::new(body.boxed());
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    response
}

/// One message in the stream: its length, and the news with our clock, encrypted.
fn message(events: &Sealer, number: u64, clock: u64, news: &str) -> Option<Bytes> {
    let sealed = events.seal(number, &format!("{{\"clock\":{clock},\"news\":{news}}}"))?;
    let length = u32::try_from(sealed.len()).ok()?;
    Some([&length.to_be_bytes()[..], &sealed].concat().into())
}

/// The page may only load itself and only talk to us. The one small script that SvelteKit
/// puts in the page itself is allowed by its fingerprint.
fn policy(html: &str) -> String {
    let mut hashes = String::new();
    for part in html.split("<script").skip(1) {
        let Some((tag, rest)) = part.split_once('>') else { continue };
        let Some((code, _)) = rest.split_once("</script>") else { continue };
        if !tag.contains("src=") {
            let digest = ring::digest::digest(&ring::digest::SHA256, code.as_bytes());
            hashes.push_str(&format!(" 'sha256-{}'", base64(digest.as_ref())));
        }
    }
    format!(
        "default-src 'none'; script-src 'self'{hashes}; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
         media-src data:; font-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    )
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| (n << 8) | u32::from(part.get(i).copied().unwrap_or(0)));
        for i in 0..4 {
            let sign = SIGNS[(n >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= part.len() { sign } else { '=' });
        }
    }
    out
}

impl<H: Host> Server<H> {
    fn sessions(&self) -> MutexGuard<'_, Sessions> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn page(&self) -> Response<Body> {
        let Some((bytes, _)) = self.host.asset("index.html") else {
            return plain(StatusCode::NOT_FOUND, "not found");
        };
        let policy = policy(&String::from_utf8_lossy(&bytes));
        let mut response = answer(StatusCode::OK, "text/html; charset=utf-8", bytes.into());
        if let Ok(policy) = HeaderValue::from_str(&policy) {
            response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, policy);
        }
        response
    }

    fn file(&self, path: &str) -> Response<Body> {
        let known = path == "/app-icon.png" || path.starts_with("/_app/");
        if !known || path.contains("..") || path.contains('%') || path.contains('\\') {
            return plain(StatusCode::NOT_FOUND, "not found");
        }
        match self.host.asset(&path[1..]) {
            Some((bytes, kind)) => {
                let mut response = answer(StatusCode::OK, &kind, bytes.into());
                // The name of these files changes along with their content.
                if path.starts_with("/_app/immutable/") {
                    response.headers_mut().insert(
                        header::CACHE_CONTROL,
                        HeaderValue::from_static("private, max-age=31536000, immutable"),
                    );
                }
                response
            }
            None => plain(StatusCode::NOT_FOUND, "not found"),
        }
    }

    /// A phone wants to start: our random part, if it knows the key.
    fn hello(&self, body: &[u8]) -> Response<Body> {
        let Some(ours) = random() else { return refused() };
        match self.sessions().hello(body, ours, Instant::now()) {
            Some(()) => bytes(Bytes::copy_from_slice(&ours)),
            None => plain(StatusCode::UNAUTHORIZED, "not paired"),
        }
    }

    /// The data: first everything, then what changes.
    fn events(self: &Arc<Self>, body: &[u8]) -> Response<Body> {
        let Some(Stream { id, born, events }) = self.sessions().open(body, Instant::now()) else { return refused() };
        let (mut out, body) = Channel::<Bytes, Infallible>::new(1);
        let watching = Watching::new(self.clone(), id);
        let mut stop = self.stop.clone();
        let send = async move {
            let board = &watching.0.board;
            let mut changed = board.changed.subscribe();
            let mut seen = 0;
            for number in 0.. {
                changed.borrow_and_update();
                let (news, now) = board.since(seen);
                seen = now;
                let clock = phone_seal::clock_at(born, Instant::now());
                let Some(message) = message(&events, number, clock, &news) else { return };
                if out.send_data(message).await.is_err() {
                    return;
                }
                tokio::time::sleep(PACE).await;
                if let Ok(Err(_)) = tokio::time::timeout(HEARTBEAT, changed.changed()).await {
                    return;
                }
            }
        };
        tokio::spawn(async move {
            tokio::select! {
                _ = stop.changed() => {}
                () = send => {}
            }
        });
        stream(body)
    }

    /// A button. The start of the answer says that it arrived, so that the phone can send the
    /// next one; the result follows when it is done, which can take a while.
    fn act(&self, body: &[u8]) -> Response<Body> {
        let Some(pressed) = self.sessions().press(body, Instant::now()) else { return refused() };
        let Ok(Press { act }) = serde_json::from_slice(&pressed.text) else { return refused() };
        let doing = self.host.act(act);
        let (mut out, body) = Channel::<Bytes, Infallible>::new(1);
        // Separate from the connection: if that drops, pausing or jumping does not get stuck halfway.
        tokio::spawn(async move {
            let value = match doing.await {
                Ok(detail) => serde_json::json!({ "ok": true, "detail": detail }),
                Err(error) => serde_json::json!({ "ok": false, "error": error }),
            };
            if let Some(sealed) = pressed.answer.seal(pressed.number, &value.to_string()) {
                let _ = out.send_data(sealed.into()).await;
            }
        });
        stream(body)
    }

    /// What a phone sends: small, and all of it at once.
    async fn asked(self: &Arc<Self>, path: &str, request: Request<Incoming>) -> Response<Body> {
        let body = Limited::new(request.into_body(), MAX_BODY).collect();
        let body = match tokio::time::timeout(READ_WAIT, body).await {
            Ok(Ok(body)) => body.to_bytes(),
            Ok(Err(_)) => return plain(StatusCode::PAYLOAD_TOO_LARGE, "too large"),
            Err(_) => return plain(StatusCode::REQUEST_TIMEOUT, "too slow"),
        };
        match path {
            "/api/hello" => self.hello(&body),
            "/api/events" => self.events(&body),
            _ => self.act(&body),
        }
    }

    async fn respond(self: Arc<Self>, request: Request<Incoming>, local: SocketAddr) -> Response<Body> {
        let named = request.headers().get(header::HOST).and_then(|h| h.to_str().ok());
        let mut response = if named != Some(local.to_string().as_str()) {
            plain(StatusCode::MISDIRECTED_REQUEST, "wrong address")
        } else {
            let path = request.uri().path().to_string();
            match (request.method(), path.as_str()) {
                (&Method::GET, "/") => {
                    let mut response = plain(StatusCode::FOUND, "");
                    response.headers_mut().insert(header::LOCATION, HeaderValue::from_static(PAGE));
                    response
                }
                (&Method::GET, PAGE) => self.page(),
                (&Method::POST, "/api/hello" | "/api/events" | "/api/do") => self.asked(&path, request).await,
                // A page from before the encryption, still open on a phone, asks for these with
                // the key in a header. Never 401: that would make it forget the key.
                (&Method::GET, path) => self.file(path),
                _ => plain(StatusCode::METHOD_NOT_ALLOWED, "not allowed"),
            }
        };
        let headers = response.headers_mut();
        headers.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
        headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        headers.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
        response
    }
}

/// Serves phones until `stop` changes (or its sender is gone); then every open connection
/// also closes at once. That way an old key no longer works anywhere after pairing again.
pub async fn serve<H: Host>(
    listener: TcpListener,
    host: Arc<H>,
    board: Board,
    key: String,
    mut stop: watch::Receiver<bool>,
) {
    let Some(sessions) = key_bytes(&key).and_then(Sessions::new) else {
        return eprintln!("[companion] phone: no valid key");
    };
    let sessions = Mutex::new(sessions);
    let server = Arc::new(Server { host, board, sessions, phones: Mutex::new(0), stop: stop.clone() });
    let room = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let (stream, peer) = tokio::select! {
            _ = stop.changed() => return,
            accepted = listener.accept() => match accepted {
                Ok(pair) => pair,
                Err(e) => {
                    eprintln!("[companion] phone: {e}");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            },
        };
        let Ok(local) = stream.local_addr() else { continue };
        if !allowed(peer.ip(), local.ip(), &addresses()) {
            continue;
        }
        let Ok(place) = room.clone().try_acquire_owned() else { continue };
        let _ = stream.set_nodelay(true);
        let (server, mut ending) = (server.clone(), server.stop.clone());
        tokio::spawn(async move {
            let _place = place;
            let service = hyper::service::service_fn(move |request| {
                let server = server.clone();
                async move { Ok::<_, Infallible>(server.respond(request, local).await) }
            });
            let connection = hyper::server::conn::http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(READ_WAIT)
                .serve_connection(TokioIo::new(stream), service);
            tokio::select! {
                _ = ending.changed() => {}
                _ = connection => {}
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(interface: &str, ip: [u8; 4]) -> Address {
        Address { interface: interface.into(), ip: ip.into() }
    }

    #[test]
    fn picks_the_home_network_and_not_the_vpn() {
        let found = vec![
            at("utun4", [10, 2, 0, 2]),
            at("lo0", [127, 0, 0, 1]),
            at("bridge100", [192, 168, 64, 1]),
            at("en7", [192, 168, 1, 21]),
            at("en0", [192, 168, 1, 20]),
            at("en5", [169, 254, 3, 4]),
            at("en8", [80, 60, 1, 1]),
        ];
        let names: Vec<_> = usable(found).into_iter().map(|a| a.interface).collect();
        assert_eq!(names, ["en0", "en7"]);
    }

    #[test]
    fn only_devices_at_home_get_in() {
        let ours = [at("en0", [192, 168, 1, 20])];
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(allowed(ip("192.168.1.33"), ip("192.168.1.20"), &ours));
        assert!(allowed(ip("127.0.0.1"), ip("127.0.0.1"), &[]));
        // From the internet, through the VPN, or over IPv6.
        assert!(!allowed(ip("8.8.8.8"), ip("192.168.1.20"), &ours));
        assert!(!allowed(ip("10.2.0.1"), ip("10.2.0.2"), &ours));
        assert!(!allowed(ip("fe80::1"), ip("fe80::2"), &ours));
    }

    #[test]
    fn keys_are_random_and_read_whole() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert!(is_key(&a) && a != b);
        assert_eq!(key_bytes(&"0fa0".repeat(16)), Some([15, 160].repeat(16)));
        // Without a valid key the server does not even start.
        for bad in ["", &a[..63], &"é".repeat(32), &"+1".repeat(32)] {
            assert_eq!(key_bytes(bad), None);
        }
    }

    #[test]
    fn a_phone_that_lags_gets_only_the_newest() {
        let board = Board::default();
        board.note("a", "1");
        board.note("b", "1");
        let (all, seen) = board.since(0);
        assert_eq!(all, "[{\"event\":\"a\",\"payload\":1},{\"event\":\"b\",\"payload\":1}]");
        board.note("b", "1");
        assert_eq!(board.since(seen), ("[]".to_string(), seen));
        board.note("a", "2");
        board.note("a", "3");
        assert_eq!(board.since(seen).0, "[{\"event\":\"a\",\"payload\":3}]");
    }

    #[test]
    fn unknown_actions_are_refused() {
        let read = |s: &str| serde_json::from_str::<Act>(s).ok();
        assert_eq!(read(r#"{"do":"pauseAll"}"#), Some(Act::PauseAll));
        assert_eq!(read(r#"{"do":"jump","at":5,"before":10}"#), Some(Act::Jump { at: 5, before: 10 }));
        assert_eq!(read(r#"{"do":"click","number":"16"}"#), Some(Act::Click { number: "16".into() }));
        assert_eq!(read(r#"{"do":"directorHold","on":true}"#), Some(Act::DirectorHold { on: true }));
        for bad in
            [r#"{"do":"restart_app"}"#, r#"{"do":"jump","at":5}"#, r#"{"do":"jump","at":5,"before":-1}"#, "{}", "[]"]
        {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_page_may_only_run_its_own_scripts() {
        assert_eq!([base64(b"M"), base64(b"Ma"), base64(b"Man")], ["TQ==", "TWE=", "TWFu"]);
        let text = policy("<script src=\"/a.js\"></script><script>1</script>");
        // sha256("1")
        assert!(text.contains("script-src 'self' 'sha256-a4ayc/80/OGda4BO/1o/V0etpOqiLx1JwB5S3beHW0s=';"), "{text}");
    }

    #[test]
    fn the_qr_code_holds_the_link() {
        let link = link([192, 168, 1, 20].into(), PORT, &"a".repeat(64));
        assert!(link.starts_with("http://192.168.1.20:10133/phone#aaaa"));
        let (path, size) = qr(&link).unwrap();
        assert!(path.starts_with("M0 0h1v1h-1z") && size > 30);
    }
}
