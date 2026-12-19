//! De regisseur: zet de onboard van een andere coureur op het regisseurscherm.
//!
//! MultiViewer kan de coureur van een open speler niet veranderen. Wisselen gaat dus zo:
//! een nieuwe onboard openen op precies dezelfde plek, wachten tot hij speelt, alleen
//! die nieuwe speler gelijk spoelen met de oude (de andere schermen haperen dan niet),
//! geluid overnemen en dan de oude sluiten. Zo is er geen zwart gat: de nieuwe speler
//! ligt over de oude heen tot hij klaar is.
//!
//! Welke coureur er komt, beslist het regisseurvenster (`src/lib/director.ts`).

use crate::sync::Syncer;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PLAYERS: &str = "{ players { id type fullscreen alwaysOnTop maintainAspectRatio \
     bounds { x y width height } \
     state { paused muted volume live currentTime interpolatedCurrentTime } \
     driverData { tla } streamData { contentId title } } }";

/// Zo lang wachten we hooguit tot de nieuwe speler in de lijst staat.
const APPEAR_MAX: Duration = Duration::from_secs(10);
/// Zo lang wachten we hooguit tot hij echt speelt.
const PLAY_MAX: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(150);
/// Kleinere verschillen met de oude onboard laten we zo (spoelen geeft zelf een hapering).
const SEEK_FROM_S: f64 = 0.25;
/// Zo lang na een wissel zet de gewone synchronisatie niet alles opnieuw gelijk.
const QUIET_SYNC: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq)]
pub struct MvPlayer {
    pub id: String,
    pub onboard: bool,
    pub tla: String,
    pub title: String,
    pub content_id: Option<String>,
    pub bounds: Value,
    pub fullscreen: bool,
    pub always_on_top: bool,
    pub maintain_aspect_ratio: bool,
    pub paused: bool,
    pub muted: bool,
    pub volume: Option<f64>,
    pub live: bool,
    pub time: Option<f64>,
}

fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

pub fn parse_players(body: &Value) -> Vec<MvPlayer> {
    let Some(list) = body.pointer("/data/players").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|p| {
            let id = match p.get("id")? {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => return None,
            };
            let state = p.get("state").unwrap_or(&Value::Null);
            let time = state
                .get("interpolatedCurrentTime")
                .and_then(Value::as_f64)
                .or_else(|| state.get("currentTime").and_then(Value::as_f64));
            Some(MvPlayer {
                id,
                onboard: p.get("type").and_then(Value::as_str) == Some("OBC"),
                tla: text(p.pointer("/driverData/tla")),
                title: text(p.pointer("/streamData/title")),
                content_id: match p.pointer("/streamData/contentId") {
                    Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
                    Some(Value::Number(n)) => Some(n.to_string()),
                    _ => None,
                },
                bounds: p.get("bounds").cloned().unwrap_or(Value::Null),
                fullscreen: p.get("fullscreen").and_then(Value::as_bool).unwrap_or(false),
                always_on_top: p.get("alwaysOnTop").and_then(Value::as_bool).unwrap_or(false),
                maintain_aspect_ratio: p.get("maintainAspectRatio").and_then(Value::as_bool).unwrap_or(true),
                paused: state.get("paused").and_then(Value::as_bool).unwrap_or(false),
                muted: state.get("muted").and_then(Value::as_bool).unwrap_or(false),
                volume: state.get("volume").and_then(Value::as_f64),
                live: state.get("live").and_then(Value::as_bool).unwrap_or(false),
                time,
            })
        })
        .collect()
}

/// Het regisseurscherm: de gekozen onboard, anders de eerste open onboard.
pub fn pick_screen<'a>(players: &'a [MvPlayer], chosen: Option<&str>) -> Option<&'a MvPlayer> {
    chosen
        .and_then(|id| players.iter().find(|p| p.onboard && p.id == id))
        .or_else(|| players.iter().find(|p| p.onboard))
}

fn normalise(title: &str) -> String {
    title.trim().to_uppercase()
}

/// Het scherm waar de onboard gelijk mee moet lopen: het scherm dat Companion volgt,
/// anders de internationale feed, anders het eerste scherm dat geen onboard is.
pub fn pick_lead<'a>(players: &'a [MvPlayer], lead_title: &str) -> Option<&'a MvPlayer> {
    let wanted = normalise(lead_title);
    let others = || players.iter().filter(|p| !p.onboard);
    others()
        .find(|p| normalise(&p.title) == wanted)
        .or_else(|| others().find(|p| normalise(&p.title) == "INTERNATIONAL"))
        .or_else(|| others().next())
}

/// Wat MultiViewer nodig heeft om een onboard van `tla` op de plek van `old` te openen.
pub fn create_input(old: &MvPlayer, content_id: &str, tla: &str) -> Value {
    let mut input = json!({
        "contentId": content_id,
        "driverTla": tla,
        "alwaysOnTop": old.always_on_top,
        "maintainAspectRatio": old.maintain_aspect_ratio,
        "fullscreen": old.fullscreen,
    });
    let b = &old.bounds;
    let num = |k: &str| b.get(k).and_then(Value::as_f64).map(|v| v.round() as i64);
    if let (Some(x), Some(y), Some(width), Some(height)) = (num("x"), num("y"), num("width"), num("height")) {
        input["bounds"] = json!({ "x": x, "y": y, "width": width, "height": height });
    }
    input
}

/// Hoeveel de nieuwe speler moet spoelen om net zo ver voor of achter het hoofdbeeld te
/// lopen als de oude onboard deed. `None`: niet spoelen.
pub fn seek_by(old_ahead: Option<f64>, new_ahead: Option<f64>) -> Option<f64> {
    let by = old_ahead? - new_ahead?;
    (by.abs() >= SEEK_FROM_S && by.is_finite()).then_some(by)
}

/// Een coureurscode zoals F1 die gebruikt: drie letters.
pub fn valid_tla(tla: &str) -> bool {
    tla.len() == 3 && tla.chars().all(|c| c.is_ascii_uppercase())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub id: String,
    pub tla: String,
    /// Dit is het regisseurscherm.
    pub director: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cut {
    pub tla: String,
    /// Hoe lang de wissel duurde, in milliseconden.
    pub ms: u64,
    /// Seconden dat de nieuwe speler werd bijgespoeld (0 = niet nodig of live).
    pub seeked: f64,
}

#[derive(Clone)]
pub struct Director {
    url: String,
    http: reqwest::Client,
    screen: Arc<Mutex<Option<String>>>,
    busy: Arc<tokio::sync::Mutex<()>>,
    appear_max: Duration,
    play_max: Duration,
}

impl Director {
    pub fn new(url: String) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("http-client voor de regisseur kon niet worden aangemaakt");
        Director { url, http, screen: Arc::default(), busy: Arc::default(), appear_max: APPEAR_MAX, play_max: PLAY_MAX }
    }

    /// Met kortere wachttijden (voor tests).
    pub fn with_limits(url: String, appear_max: Duration, play_max: Duration) -> Self {
        Director { appear_max, play_max, ..Director::new(url) }
    }

    async fn post(&self, query: &str, variables: Value) -> Result<Value, String> {
        let body = json!({ "query": query, "variables": variables });
        let response = self.http.post(&self.url).json(&body).send().await.map_err(|e| e.to_string())?;
        if !response.status().is_success() && response.status().as_u16() != 400 {
            return Err(format!("HTTP {}", response.status()));
        }
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        match body.pointer("/errors/0/message").and_then(Value::as_str) {
            Some(message) => Err(message.to_string()),
            None => Ok(body),
        }
    }

    async fn players(&self) -> Result<Vec<MvPlayer>, String> {
        Ok(parse_players(&self.post(PLAYERS, Value::Null).await?))
    }

    fn chosen(&self) -> Option<String> {
        self.screen.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_chosen(&self, id: Option<String>) {
        *self.screen.lock().unwrap_or_else(|e| e.into_inner()) = id;
    }

    /// De open onboards, met welke het regisseurscherm is.
    pub async fn screens(&self) -> Result<Vec<Screen>, String> {
        let players = self.players().await?;
        let chosen = self.chosen();
        let screen = pick_screen(&players, chosen.as_deref()).map(|p| p.id.clone());
        Ok(players
            .iter()
            .filter(|p| p.onboard)
            .map(|p| Screen { id: p.id.clone(), tla: p.tla.clone(), director: Some(&p.id) == screen.as_ref() })
            .collect())
    }

    /// Maakt deze onboard het regisseurscherm.
    pub fn choose(&self, id: String) {
        self.set_chosen(Some(id));
    }

    /// Zet de onboard van `tla` op het regisseurscherm.
    pub async fn cut(&self, syncer: &Syncer, tla: &str) -> Result<Cut, String> {
        if !valid_tla(tla) {
            return Err(format!("unknown driver: {tla}"));
        }
        let _busy = self.busy.lock().await;
        let started = Instant::now();
        let before = self.players().await?;
        let old = pick_screen(&before, self.chosen().as_deref()).ok_or("noOnboard")?.clone();
        if old.tla == tla {
            self.set_chosen(Some(old.id.clone()));
            return Ok(Cut { tla: tla.to_string(), ms: 0, seeked: 0.0 });
        }
        if before.iter().any(|p| p.onboard && p.tla == tla) {
            return Err("shown".to_string());
        }
        let content = old
            .content_id
            .clone()
            .or_else(|| before.iter().find_map(|p| p.content_id.clone()))
            .ok_or("noContent")?;
        let lead = pick_lead(&before, &syncer.status().lead).cloned();
        let old_ahead = lead.as_ref().and_then(|l| Some(old.time? - l.time?));

        // De gewone synchronisatie zou over 8 s alle schermen opnieuw gelijkzetten: niet nodig.
        syncer.quiet_for(QUIET_SYNC);
        let input = create_input(&old, &content, tla);
        self.post("mutation($input: PlayerCreateInput!) { playerCreate(input: $input) }", json!({ "input": input }))
            .await?;

        let known: Vec<String> = before.iter().map(|p| p.id.clone()).collect();
        let fresh = match self.wait_until_playing(&known).await {
            Ok(fresh) => fresh,
            Err((id, why)) => {
                // Mislukt: de half geopende speler weer sluiten, de oude blijft staan.
                if let Some(id) = id {
                    let _ = self.delete(&id).await;
                }
                return Err(why);
            }
        };

        let mut seeked = 0.0;
        if !fresh.live
            && let Some(lead) = &lead
        {
            let now = self.players().await.unwrap_or_default();
            let new_time = now.iter().find(|p| p.id == fresh.id).and_then(|p| p.time);
            let lead_time = now.iter().find(|p| p.id == lead.id).and_then(|p| p.time);
            let new_ahead = new_time.zip(lead_time).map(|(a, b)| a - b);
            if let Some(by) = seek_by(old_ahead, new_ahead) {
                let query = "mutation($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }";
                if self.post(query, json!({ "id": fresh.id, "by": by })).await.is_ok() {
                    seeked = by;
                }
            }
        }
        // Geluid zoals de oude onboard had, zodat er niet ineens een motor door de kamer brult.
        let _ = self
            .post("mutation($id: ID!, $m: Boolean) { playerSetMuted(id: $id, muted: $m) }", json!({ "id": fresh.id, "m": old.muted }))
            .await;
        if let Some(volume) = old.volume {
            let _ = self
                .post("mutation($id: ID!, $v: Float!) { playerSetVolume(id: $id, volume: $v) }", json!({ "id": fresh.id, "v": volume }))
                .await;
        }
        self.delete(&old.id).await?;
        self.set_chosen(Some(fresh.id.clone()));
        Ok(Cut { tla: tla.to_string(), ms: started.elapsed().as_millis() as u64, seeked })
    }

    async fn delete(&self, id: &str) -> Result<Value, String> {
        self.post("mutation($id: ID!) { playerDelete(id: $id) }", json!({ "id": id })).await
    }

    /// Wacht tot er een nieuwe speler is en zijn beeld loopt. Bij een fout: de id (als die er al
    /// was) en de reden.
    async fn wait_until_playing(&self, known: &[String]) -> Result<MvPlayer, (Option<String>, String)> {
        let start = Instant::now();
        let mut seen: Option<String> = None;
        let mut last: Option<f64> = None;
        loop {
            tokio::time::sleep(POLL).await;
            let players = self.players().await.unwrap_or_default();
            let fresh = players.into_iter().find(|p| !known.contains(&p.id));
            match fresh {
                None if seen.is_none() && start.elapsed() >= self.appear_max => {
                    return Err((None, "notOpened".to_string()));
                }
                None => {}
                Some(p) => {
                    seen = Some(p.id.clone());
                    // Een speler op pauze (de rest staat ook stil) of live beeld: klaar zodra er tijd is.
                    let ready = match (p.time, last) {
                        (Some(_), _) if p.paused || p.live => true,
                        (Some(t), Some(before)) => t > before + 0.05,
                        _ => false,
                    };
                    if ready {
                        return Ok(p);
                    }
                    last = p.time.or(last);
                }
            }
            if start.elapsed() >= self.appear_max + self.play_max {
                return Err((seen, "notPlaying".to_string()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> Value {
        json!({ "data": { "players": [
            { "id": "1", "type": "ADDITIONAL", "fullscreen": false, "alwaysOnTop": false, "maintainAspectRatio": true,
              "bounds": { "x": 0, "y": 0, "width": 1280, "height": 720 },
              "state": { "paused": false, "muted": false, "volume": 80.0, "live": false, "currentTime": 100.0, "interpolatedCurrentTime": 101.5 },
              "driverData": null, "streamData": { "contentId": "1000001067", "title": "F1 LIVE" } },
            { "id": 7, "type": "OBC", "fullscreen": false, "alwaysOnTop": true, "maintainAspectRatio": true,
              "bounds": { "x": 1280.4, "y": 0, "width": 640, "height": 360 },
              "state": { "paused": false, "muted": true, "volume": 50.0, "live": false, "currentTime": 102.0 },
              "driverData": { "tla": "VER" }, "streamData": { "contentId": "1000001067", "title": "VER" } },
            { "id": "9", "type": "OBC", "bounds": {}, "state": {}, "driverData": { "tla": "NOR" }, "streamData": {} },
            { "type": "OBC" }
        ] } })
    }

    #[test]
    fn players_are_read_including_numeric_ids_and_missing_parts() {
        let players = parse_players(&body());
        assert_eq!(players.len(), 3, "a player without id is skipped");
        assert_eq!(players[0].time, Some(101.5), "the interpolated time wins");
        assert_eq!(players[1].id, "7");
        assert_eq!(players[1].time, Some(102.0));
        assert!(players[1].onboard && players[1].muted);
        assert_eq!(players[2].content_id, None);
        assert!(parse_players(&json!({})).is_empty());
    }

    #[test]
    fn the_director_screen_is_the_chosen_onboard_or_the_first() {
        let players = parse_players(&body());
        assert_eq!(pick_screen(&players, None).unwrap().tla, "VER");
        assert_eq!(pick_screen(&players, Some("9")).unwrap().tla, "NOR");
        // Gekozen scherm is dicht, of is geen onboard: de eerste onboard.
        assert_eq!(pick_screen(&players, Some("42")).unwrap().tla, "VER");
        assert_eq!(pick_screen(&players, Some("1")).unwrap().tla, "VER");
        assert!(pick_screen(&players[..1], None).is_none());
    }

    #[test]
    fn the_lead_is_the_followed_screen_then_international_never_an_onboard() {
        let players = parse_players(&body());
        assert_eq!(pick_lead(&players, "f1 live").unwrap().id, "1");
        assert_eq!(pick_lead(&players, "INTERNATIONAL").unwrap().id, "1", "first non-onboard as last resort");
        assert_eq!(pick_lead(&players, "VER").unwrap().id, "1", "an onboard is never the lead");
        assert!(pick_lead(&players[1..], "F1 LIVE").is_none());
    }

    #[test]
    fn the_new_onboard_opens_where_the_old_one_was() {
        let players = parse_players(&body());
        let input = create_input(&players[1], "1000001067", "LEC");
        assert_eq!(input["driverTla"], "LEC");
        assert_eq!(input["contentId"], "1000001067");
        assert_eq!(input["bounds"], json!({ "x": 1280, "y": 0, "width": 640, "height": 360 }));
        assert_eq!(input["alwaysOnTop"], true);
        // Zonder bekende plek laat MultiViewer zelf kiezen.
        assert!(create_input(&players[2], "1", "LEC").get("bounds").is_none());
    }

    #[test]
    fn only_the_new_player_is_moved_and_only_when_it_matters() {
        assert_eq!(seek_by(Some(0.3), Some(-2.0)), Some(2.3));
        assert_eq!(seek_by(Some(0.3), Some(0.4)), None, "a tenth is not worth a stutter");
        assert_eq!(seek_by(None, Some(1.0)), None);
        assert_eq!(seek_by(Some(1.0), None), None);
    }

    #[test]
    fn only_real_driver_codes_are_sent() {
        assert!(valid_tla("VER"));
        assert!(!valid_tla("ver"));
        assert!(!valid_tla("VE"));
        assert!(!valid_tla("VER\" }"));
    }
}
