//! The Philips Hue Bridge: finding, pairing, reading rooms and scenes and setting the light.
//! Everything goes directly over your own network (CLIP API v2, https); no account
//! and no server of Signify is involved.
//!
//! A Bridge's certificate is not issued by a known authority. That is why
//! we remember its fingerprint when pairing, and after that only talk to a
//! Bridge that has exactly that certificate.

use crate::lights::{Base, Order, What, colour_xy};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, ring as provider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, SignatureScheme};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(4);
/// This is Companion's name in the Bridge's list of apps.
const DEVICE_TYPE: &str = "companion_multiviewer#mac";
/// In this many ms the light goes to a colour, and back to the default. No hard jump.
const FADE_MS: u32 = 400;
const FADE_BACK_MS: u32 = 1500;

/// What went wrong. The texts are under `lights.error.*` in the translations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum HueError {
    Unreachable,
    /// A different certificate than when pairing.
    Certificate,
    /// The button on the Bridge has not been pressed.
    LinkButton,
    /// The Bridge no longer knows our key.
    Refused,
    /// The room or scene no longer exists.
    Gone,
    /// Not an address in your own network.
    Address,
    /// Something answers, but not a Hue Bridge we know.
    NotHue,
    NotPaired,
    Other,
}

/// A Bridge we found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "FoundBridge"))]
pub struct Found {
    pub id: String,
    pub address: String,
}

/// The paired Bridge, as saved in `hue-bridge.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bridge {
    pub id: String,
    pub name: String,
    pub model: String,
    pub address: String,
    /// The key with which Companion may control the light: stays on this Mac.
    pub key: String,
    /// SHA-256 of the certificate.
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "HueScene"))]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub smart: bool,
}

/// A room or zone from the Hue app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "HueRoom"))]
pub struct Room {
    /// `grouped_light`: all lights of the room in one command.
    pub id: String,
    pub name: String,
    pub zone: bool,
    pub scenes: Vec<Scene>,
}

/// Only an address in your own network, never a name or an address on the internet.
pub fn local_address(text: &str) -> Result<String, HueError> {
    let text = text.trim();
    let ip = text
        .parse::<Ipv4Addr>()
        .or_else(|_| text.parse::<SocketAddrV4>().map(|a| *a.ip()))
        .map_err(|_| HueError::Address)?;
    if ip.is_private() || ip.is_link_local() || ip.is_loopback() {
        Ok(text.to_string())
    } else {
        Err(HueError::Address)
    }
}

/// Looks for Bridges in your own network (mDNS, `_hue._tcp`).
pub async fn discover(wait: Duration) -> Vec<Found> {
    tokio::task::spawn_blocking(move || browse(wait)).await.unwrap_or_default()
}

fn browse(wait: Duration) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let Ok(daemon) = mdns_sd::ServiceDaemon::new() else { return found };
    if let Ok(events) = daemon.browse("_hue._tcp.local.") {
        let end = Instant::now() + wait;
        while let Ok(event) = events.recv_timeout(end.saturating_duration_since(Instant::now())) {
            let mdns_sd::ServiceEvent::ServiceResolved(service) = event else { continue };
            let Some(ip) = service.get_addresses_v4().into_iter().next() else { continue };
            let id = service.get_property_val_str("bridgeid").unwrap_or_default().to_lowercase();
            let bridge = Found { id, address: ip.to_string() };
            if local_address(&bridge.address).is_ok() && !found.contains(&bridge) {
                found.push(bridge);
            }
        }
    }
    let _ = daemon.shutdown();
    found
}

/// Checks that it is the same certificate every time. The first time (`expected` is
/// `None`) it only remembers which certificate it saw.
#[derive(Debug)]
struct Pinned {
    expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
    provider: CryptoProvider,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let got = fingerprint(cert);
        if self.expected.as_ref().is_some_and(|e| *e != got) {
            return Err(CertificateError::ApplicationVerificationFailure.into());
        }
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(got);
        Ok(ServerCertVerified::assertion())
    }

    // We do check that the Bridge really has the key of this certificate.
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

fn fingerprint(cert: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, cert).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// The connection to one Bridge.
#[derive(Debug, Clone)]
pub struct Link {
    http: reqwest::Client,
    address: String,
    key: String,
    seen: Arc<Mutex<Option<String>>>,
}

impl Link {
    pub fn to(bridge: &Bridge) -> Result<Link, HueError> {
        Link::new(&bridge.address, bridge.key.clone(), Some(bridge.fingerprint.clone()))
    }

    fn new(address: &str, key: String, expected: Option<String>) -> Result<Link, HueError> {
        let address = local_address(address)?;
        let seen = Arc::new(Mutex::new(None));
        // rustls calls ring outdated because it has no post-quantum encryption. A Bridge has none
        // either, and what we send stays in your own network.
        #[allow(deprecated)]
        let provider = provider::default_provider();
        let verifier = Pinned { expected, seen: seen.clone(), provider: provider.clone() };
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .map_err(|_| HueError::Other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .use_preconfigured_tls(tls)
            .build()
            .map_err(|_| HueError::Other)?;
        Ok(Link { http, address, key, seen })
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, HueError> {
        let mut request = self.http.request(method, format!("https://{}{path}", self.address));
        if !self.key.is_empty() {
            request = request.header("hue-application-key", &self.key);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|e| failure(&e))?;
        match response.status().as_u16() {
            200..=299 => response.json().await.map_err(|_| HueError::NotHue),
            401 | 403 => Err(HueError::Refused),
            404 => Err(HueError::Gone),
            _ => Err(HueError::Other),
        }
    }

    async fn list(&self, kind: &str) -> Result<Vec<Value>, HueError> {
        let body = self.send(reqwest::Method::GET, &format!("/clip/v2/resource/{kind}"), None).await?;
        body.get("data").and_then(Value::as_array).cloned().ok_or(HueError::NotHue)
    }

    /// Does the Bridge still know us?
    pub async fn check(&self) -> Result<(), HueError> {
        self.list("bridge").await.map(|_| ())
    }

    pub async fn rooms(&self) -> Result<Vec<Room>, HueError> {
        let (rooms, zones, scenes) = tokio::try_join!(self.list("room"), self.list("zone"), self.list("scene"))?;
        // A Bridge with old software does not know smart scenes yet.
        let smart = self.list("smart_scene").await.unwrap_or_default();
        Ok(read_rooms(&rooms, &zones, &scenes, &smart))
    }

    pub async fn apply(&self, order: &Order) -> Result<(), HueError> {
        let (path, body) = request_for(order).ok_or(HueError::Other)?;
        self.send(reqwest::Method::PUT, &path, Some(body)).await.map(|_| ())
    }
}

fn failure(e: &reqwest::Error) -> HueError {
    let mut cause = std::error::Error::source(e);
    while let Some(c) = cause {
        if c.to_string().contains("certificate") {
            return HueError::Certificate;
        }
        cause = c.source();
    }
    HueError::Unreachable
}

/// The address and content of one command.
fn request_for(order: &Order) -> Option<(String, Value)> {
    // The names come from the settings and go into the address: only what can be an id.
    let safe = |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let fade = if order.what == What::Base { FADE_BACK_MS } else { FADE_MS };
    let group = safe(&order.group).then(|| format!("/clip/v2/resource/grouped_light/{}", order.group));
    match &order.light {
        Base::Scene { id, smart } if safe(id) => Some(if *smart {
            (format!("/clip/v2/resource/smart_scene/{id}"), json!({ "recall": { "action": "activate" } }))
        } else {
            (format!("/clip/v2/resource/scene/{id}"), json!({ "recall": { "action": "active", "duration": fade } }))
        }),
        Base::Scene { .. } => None,
        Base::Colour { colour, brightness } => {
            let (x, y) = colour_xy(colour)?;
            Some((
                group?,
                json!({
                    "on": { "on": true },
                    "dimming": { "brightness": (*brightness).clamp(1, 100) },
                    "color": { "xy": { "x": x, "y": y } },
                    "dynamics": { "duration": fade },
                }),
            ))
        }
        Base::Off => Some((group?, json!({ "on": { "on": false }, "dynamics": { "duration": fade } }))),
    }
}

fn text(value: &Value, pointer: &str) -> String {
    value.pointer(pointer).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn read_rooms(rooms: &[Value], zones: &[Value], scenes: &[Value], smart: &[Value]) -> Vec<Room> {
    let scenes_of = |room: &str| {
        let pick = |list: &[Value], smart: bool| {
            list.iter()
                .filter(|s| text(s, "/group/rid") == room)
                .map(|s| Scene { id: text(s, "/id"), name: text(s, "/metadata/name"), smart })
                .collect::<Vec<_>>()
        };
        let mut all = pick(scenes, false);
        all.extend(pick(smart, true));
        all.sort_by_key(|s| s.name.to_lowercase());
        all
    };
    let read = |list: &[Value], zone: bool| {
        let mut out: Vec<Room> = list
            .iter()
            .filter_map(|room| {
                let services = room.get("services")?.as_array()?;
                let group = services.iter().find(|s| text(s, "/rtype") == "grouped_light")?;
                Some(Room {
                    id: text(group, "/rid"),
                    name: text(room, "/metadata/name"),
                    zone,
                    scenes: scenes_of(&text(room, "/id")),
                })
            })
            .collect();
        out.sort_by_key(|r| r.name.to_lowercase());
        out
    };
    let mut out = read(rooms, false);
    out.extend(read(zones, true));
    out
}

/// Pairs: asks for a key every second, until you press the button on the Bridge or
/// time runs out.
pub async fn pair(address: &str, wait: Duration) -> Result<Bridge, HueError> {
    let first = Link::new(address, String::new(), None)?;
    let about = first.send(reqwest::Method::GET, "/api/config", None).await?;
    let id = text(&about, "/bridgeid").to_lowercase();
    if id.is_empty() {
        return Err(HueError::NotHue);
    }
    let fingerprint = first.seen.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or(HueError::Certificate)?;
    // From here on only with exactly this Bridge.
    let link = Link::new(address, String::new(), Some(fingerprint.clone()))?;
    let end = Instant::now() + wait;
    loop {
        let answer = link.send(reqwest::Method::POST, "/api", Some(json!({ "devicetype": DEVICE_TYPE }))).await?;
        let key = text(&answer, "/0/success/username");
        if !key.is_empty() {
            return Ok(Bridge {
                id,
                name: text(&about, "/name"),
                model: text(&about, "/modelid"),
                address: link.address,
                key,
                fingerprint,
            });
        }
        match answer.pointer("/0/error/type").and_then(Value::as_u64) {
            Some(101) if Instant::now() < end => tokio::time::sleep(Duration::from_secs(1)).await,
            Some(101) => return Err(HueError::LinkButton),
            _ => return Err(HueError::NotHue),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lights::Situation;

    #[test]
    fn only_addresses_in_the_own_network() {
        for ok in ["192.168.1.20", " 10.0.0.2 ", "172.16.4.4", "169.254.1.1", "127.0.0.1:8443"] {
            assert!(local_address(ok).is_ok(), "{ok}");
        }
        for wrong in ["8.8.8.8", "example.com", "192.168.1.20/evil", "192.168.1.20@evil.com", "", "::1"] {
            assert_eq!(local_address(wrong), Err(HueError::Address), "{wrong}");
        }
    }

    fn order(what: What, light: Base) -> Order {
        Order { what, group: "g-1".into(), light }
    }

    #[test]
    fn orders_become_requests() {
        let red = Base::Colour { colour: "#ff0000".into(), brightness: 100 };
        let (path, body) = request_for(&order(What::Situation(Situation::Red), red.clone())).unwrap();
        assert_eq!(path, "/clip/v2/resource/grouped_light/g-1");
        assert_eq!(body["dimming"]["brightness"], 100);
        assert_eq!(body["color"]["xy"], json!({ "x": 0.6401, "y": 0.33 }));
        assert_eq!(body["dynamics"]["duration"], 400);

        let (path, body) = request_for(&order(What::Base, Base::Scene { id: "s-1".into(), smart: false })).unwrap();
        assert_eq!(path, "/clip/v2/resource/scene/s-1");
        assert_eq!(body, json!({ "recall": { "action": "active", "duration": 1500 } }));
        let (path, body) = request_for(&order(What::Base, Base::Scene { id: "s-2".into(), smart: true })).unwrap();
        assert_eq!(
            (path.as_str(), body),
            ("/clip/v2/resource/smart_scene/s-2", json!({ "recall": { "action": "activate" } }))
        );
        assert_eq!(request_for(&order(What::Base, Base::Off)).unwrap().1["on"]["on"], false);

        // An odd name never ends up in the address.
        assert!(request_for(&order(What::Base, Base::Scene { id: "../light/1".into(), smart: false })).is_none());
        assert!(request_for(&Order { group: "a/b".into(), ..order(What::Base, red) }).is_none());
    }

    #[test]
    fn rooms_come_with_their_own_scenes() {
        let room = |id: &str, name: &str, group: &str| json!({ "id": id, "metadata": { "name": name }, "services": [{ "rid": "x", "rtype": "motion" }, { "rid": group, "rtype": "grouped_light" }] });
        let scene = |id: &str, name: &str, room: &str| json!({ "id": id, "metadata": { "name": name }, "group": { "rid": room, "rtype": "room" } });
        let rooms = read_rooms(
            &[
                room("r2", "Study", "g2"),
                room("r1", "Living room", "g1"),
                json!({ "id": "r3", "metadata": { "name": "Empty" }, "services": [] }),
            ],
            &[room("z1", "Beamer", "g3")],
            &[scene("s1", "Relax", "r1"), scene("s2", "Bright", "r1"), scene("s3", "Read", "r2")],
            &[scene("s4", "Natural light", "r1")],
        );
        let names: Vec<_> = rooms.iter().map(|r| (r.name.as_str(), r.zone)).collect();
        assert_eq!(names, [("Living room", false), ("Study", false), ("Beamer", true)]);
        let scenes = |i: usize| rooms[i].scenes.iter().map(|s| (s.name.as_str(), s.smart)).collect::<Vec<_>>();
        assert_eq!(scenes(0), [("Bright", false), ("Natural light", true), ("Relax", false)]);
        assert_eq!(scenes(1), [("Read", false)]);
        assert!(scenes(2).is_empty());
        assert_eq!(rooms[0].id, "g1");
    }
}
