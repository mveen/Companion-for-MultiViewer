//! De regisseur: zet de onboard van een andere coureur op het regisseurscherm.
//!
//! MultiViewer kan de coureur van een open speler niet veranderen. Wisselen gaat dus zo:
//! een nieuwe onboard openen op precies dezelfde plek maar verborgen achter de oude (die
//! ligt even bovenop), gedempt, wachten tot hij speelt, met MultiViewer's sync gelijkzetten
//! met het hoofdbeeld en controleren dat dat lukte (een nieuwe speler begint vaak bij het
//! begin van de uitzending), weer laten spelen, geluid overnemen, naar voren halen en dan de
//! oude sluiten. Het laden zie je zo niet: de oude onboard blijft in beeld tot de nieuwe klaar
//! is. Komt hij niet gelijk te staan, dan gaat de wissel niet door: liever geen wissel dan het
//! begin van de uitzending in beeld.
//!
//! MultiViewer opent een nieuw venster altijd op het zichtbare bureaublad. Staat de onboard op
//! een ander bureaublad, dan wisselt de regisseur niet tot je terug bent (`desktops.rs`).
//!
//! Welke coureur er komt, beslist het regisseurvenster (`src/lib/director.ts`).

use crate::common::http_client;
use crate::desktops::{self, SystemWindow};
use crate::geometry::Rect;
use crate::graphql;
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
/// Zo lang na een wissel zet de gewone synchronisatie niet alles opnieuw gelijk.
const QUIET_SYNC: Duration = Duration::from_secs(30);
/// Na een sync zo lang wachten voordat we kijken of hij aankwam.
const AFTER_SYNC: Duration = Duration::from_millis(1500);
/// Zo vaak proberen we de nieuwe onboard gelijk te zetten.
const SYNC_TRIES: u32 = 3;
/// Binnen zoveel seconden van het hoofdbeeld telt de nieuwe onboard als gelijk.
const LINED_UP_S: f64 = 5.0;
/// Zo lang liggen nieuw en oud even op elkaar, zodat het nieuwe beeld al getekend is.
const REVEAL_PAUSE: Duration = Duration::from_millis(500);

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

/// Is deze onboard nu te zien, of staat hij op een ander bureaublad (of geminimaliseerd)?
/// Bij twijfel (plek onbekend, schermvullend) telt hij als zichtbaar.
pub fn is_on_screen(player: &MvPlayer, windows: &[SystemWindow]) -> bool {
    let num = |k: &str| player.bounds.get(k).and_then(Value::as_f64);
    let (Some(x), Some(y), Some(w), Some(h)) = (num("x"), num("y"), num("width"), num("height")) else { return true };
    player.fullscreen || desktops::on_screen(windows, &Rect::new(x, y, w, h)).unwrap_or(true)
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
    /// Staat op een bureaublad dat nu te zien is.
    pub on_screen: bool,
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
    after_sync: Duration,
    windows: fn() -> Vec<SystemWindow>,
}

impl Director {
    pub fn new(url: String) -> Self {
        Director {
            url,
            http: http_client(Duration::from_secs(5)),
            screen: Arc::default(),
            busy: Arc::default(),
            appear_max: APPEAR_MAX,
            play_max: PLAY_MAX,
            after_sync: AFTER_SYNC,
            windows: desktops::multiviewer_windows,
        }
    }

    /// Met kortere wachttijden, en los van wat er op deze computer open staat (voor tests).
    pub fn with_limits(url: String, appear_max: Duration, play_max: Duration) -> Self {
        Director { appear_max, play_max, after_sync: Duration::from_millis(200), windows: Vec::new, ..Director::new(url) }
    }

    /// Met een nagebootste lijst vensters (voor tests).
    pub fn with_windows(self, windows: fn() -> Vec<SystemWindow>) -> Self {
        Director { windows, ..self }
    }

    async fn post(&self, query: &str, variables: Value) -> Result<Value, String> {
        let body = json!({ "query": query, "variables": variables });
        let response = self.http.post(&self.url).json(&body).send().await.map_err(|e| e.to_string())?;
        let body = graphql::read(response).await?;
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
        let windows = (self.windows)();
        Ok(players
            .iter()
            .filter(|p| p.onboard)
            .map(|p| Screen { id: p.id.clone(), tla: p.tla.clone(), director: Some(&p.id) == screen.as_ref(), on_screen: is_on_screen(p, &windows) })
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
        if !is_on_screen(&old, &(self.windows)()) {
            return Err("otherDesktop".to_string());
        }
        let content = old
            .content_id
            .clone()
            .or_else(|| before.iter().find_map(|p| p.content_id.clone()))
            .ok_or("noContent")?;
        let lead = pick_lead(&before, &syncer.status().lead).cloned();

        // De gewone synchronisatie zou over 8 s alle schermen opnieuw gelijkzetten: dat doen we zelf.
        syncer.quiet_for(QUIET_SYNC);
        // De nieuwe onboard laadt verborgen achter de oude: die moet daarvoor even bovenop liggen.
        if !old.always_on_top {
            let _ = self.set_on_top(&old.id, true).await;
        }
        let mut input = create_input(&old, &content, tla);
        input["alwaysOnTop"] = json!(false);
        if let Err(e) = self
            .post("mutation($input: PlayerCreateInput!) { playerCreate(input: $input) }", json!({ "input": input }))
            .await
        {
            self.restore_old(&old).await;
            return Err(e);
        }

        let known: Vec<String> = before.iter().map(|p| p.id.clone()).collect();
        let (mut fresh, playing) = match self.wait_until_playing(&known, tla).await {
            Ok(found) => found,
            Err((id, why)) => return self.abandon(&old, id, why).await,
        };
        let sync_lead = lead.as_ref().filter(|_| !fresh.live);
        if !playing {
            // Speelt hij niet zolang hij bedekt is, dan moet hij naar voren. Eerst nog zeggen
            // waar hij moet zijn, zodat het begin van de uitzending niet in beeld komt.
            if let Some(lead) = sync_lead {
                self.sync(&lead.id).await;
            }
            let _ = self.set_on_top(&fresh.id, true).await;
            match self.wait_moving(&fresh.id, self.play_max).await {
                Some(p) => fresh = p,
                None => return self.abandon(&old, Some(fresh.id.clone()), "notPlaying".to_string()).await,
            }
        }
        let mut seeked = 0.0;
        if let Some(lead) = sync_lead {
            match self.line_up(&fresh.id, lead).await {
                Some(by) => seeked = by,
                // Nooit een onboard laten zien die ergens anders in de uitzending zit.
                None => return self.abandon(&old, Some(fresh.id.clone()), "notSynced".to_string()).await,
            }
            // Na het spoelen eerst weer echt laten spelen: anders zie je nog even het oude beeld.
            let _ = self.wait_moving(&fresh.id, self.play_max / 3).await;
        }
        // Geluid zoals de oude onboard had, zodat er niet ineens een motor door de kamer brult.
        let _ = self.set_muted(&fresh.id, old.muted).await;
        if let Some(volume) = old.volume {
            let _ = self
                .post("mutation($id: ID!, $v: Float!) { playerSetVolume(id: $id, volume: $v) }", json!({ "id": fresh.id, "v": volume }))
                .await;
        }
        // Nu pas in beeld: bovenop de oude, dan de oude weg.
        let _ = self.set_on_top(&fresh.id, true).await;
        tokio::time::sleep(REVEAL_PAUSE).await;
        if !self.close(&old.id).await {
            // De oude gaat niet dicht: liever de oude houden dan twee onboards open laten staan.
            return self.abandon(&old, Some(fresh.id.clone()), "notClosed".to_string()).await;
        }
        if !old.always_on_top {
            let _ = self.set_on_top(&fresh.id, false).await;
        }
        self.set_chosen(Some(fresh.id.clone()));
        Ok(Cut { tla: tla.to_string(), ms: started.elapsed().as_millis() as u64, seeked })
    }

    async fn set_on_top(&self, id: &str, on: bool) -> Result<Value, String> {
        self.post("mutation($id: ID!, $on: Boolean) { playerSetAlwaysOnTop(id: $id, alwaysOnTop: $on) }", json!({ "id": id, "on": on }))
            .await
    }

    async fn set_muted(&self, id: &str, muted: bool) -> Result<Value, String> {
        self.post("mutation($id: ID!, $m: Boolean) { playerSetMuted(id: $id, muted: $m) }", json!({ "id": id, "m": muted })).await
    }

    /// Mislukt: de half geopende speler weer sluiten, de oude blijft staan zoals hij was.
    async fn abandon(&self, old: &MvPlayer, id: Option<String>, why: String) -> Result<Cut, String> {
        if let Some(id) = id {
            let _ = self.delete(&id).await;
        }
        self.restore_old(old).await;
        Err(why)
    }

    /// Na een mislukte wissel: de oude onboard zoals hij was.
    async fn restore_old(&self, old: &MvPlayer) {
        if !old.always_on_top {
            let _ = self.set_on_top(&old.id, false).await;
        }
    }

    /// Hoe ver de speler `id` voor (of achter) het hoofdbeeld loopt, in seconden.
    async fn ahead(&self, id: &str, lead: &str) -> Option<f64> {
        let now = self.players().await.ok()?;
        let a = now.iter().find(|p| p.id == id)?.time?;
        let b = now.iter().find(|p| p.id == lead)?.time?;
        Some(a - b)
    }

    async fn sync(&self, lead: &str) {
        let _ = self.post("mutation($id: ID!) { playerSync(id: $id) }", json!({ "id": lead })).await;
        tokio::time::sleep(self.after_sync).await;
    }

    /// Zet de nieuwe onboard gelijk met het hoofdbeeld: met MultiViewer's eigen sync, en
    /// gecontroleerd. Een nieuwe speler begint vaak bij het begin van de uitzending en negeert
    /// soms de eerste sync. Lukt het met sync niet, dan spoelen we hem zelf naar de tijd van het
    /// hoofdbeeld en syncen nog eens. Geeft terug hoeveel seconden er zelf gespoeld is, of
    /// niets als hij niet gelijk kwam te staan.
    async fn line_up(&self, id: &str, lead: &MvPlayer) -> Option<f64> {
        let mut seeked = 0.0;
        for attempt in 1..=SYNC_TRIES {
            self.sync(&lead.id).await;
            let ahead = self.ahead(id, &lead.id).await;
            if lined_up(ahead) {
                return Some(seeked);
            }
            if attempt == SYNC_TRIES - 1
                && let Some(by) = ahead.map(|a| -a)
            {
                let query = "mutation($id: ID!, $by: Float) { playerSeekTo(id: $id, relative: $by) }";
                if self.post(query, json!({ "id": id, "by": by })).await.is_ok() {
                    seeked += by;
                    tokio::time::sleep(self.after_sync).await;
                }
            }
        }
        None
    }

    async fn delete(&self, id: &str) -> Result<Value, String> {
        self.post("mutation($id: ID!) { playerDelete(id: $id) }", json!({ "id": id })).await
    }

    /// Sluit een speler, zo nodig met een tweede poging. Is hij al weg (de gebruiker sloot
    /// hem), dan is dat ook goed.
    async fn close(&self, id: &str) -> bool {
        for _ in 0..2 {
            if self.delete(id).await.is_ok() {
                return true;
            }
            if self.players().await.is_ok_and(|all| all.iter().all(|p| p.id != id)) {
                return true;
            }
        }
        false
    }

    /// Wacht tot de nieuwe onboard van `tla` er is (meteen gedempt) en zijn beeld loopt. Andere
    /// nieuwe schermen zijn van de gebruiker: daar blijven we af. Loopt het na
    /// een derde van de wachttijd nog niet, dan geven we hem terug met `false`: misschien laadt
    /// MultiViewer een bedekt venster niet. Bij een fout: de id (als die er al was) en de reden.
    async fn wait_until_playing(&self, known: &[String], tla: &str) -> Result<(MvPlayer, bool), (Option<String>, String)> {
        let start = Instant::now();
        let fresh = loop {
            tokio::time::sleep(POLL).await;
            let players = self.players().await.unwrap_or_default();
            if let Some(p) = players.into_iter().find(|p| p.onboard && p.tla == tla && !known.contains(&p.id)) {
                break p;
            }
            if start.elapsed() >= self.appear_max {
                return Err((None, "notOpened".to_string()));
            }
        };
        let _ = self.set_muted(&fresh.id, true).await;
        match self.wait_moving(&fresh.id, self.play_max / 3).await {
            Some(p) => Ok((p, true)),
            None => Ok((fresh, false)),
        }
    }

    /// Wacht tot het beeld van speler `id` loopt: de tijd loopt twee metingen achter elkaar
    /// door. Live, of als alles op pauze staat, is een bekende tijd genoeg.
    async fn wait_moving(&self, id: &str, max: Duration) -> Option<MvPlayer> {
        let start = Instant::now();
        let mut last: Option<f64> = None;
        let mut steady = 0u32;
        while start.elapsed() < max {
            tokio::time::sleep(POLL).await;
            let players = self.players().await.unwrap_or_default();
            let Some(p) = players.iter().find(|p| p.id == id) else { continue };
            let all_paused = players.iter().any(|o| o.id != id && o.paused) && players.iter().filter(|o| o.id != id).all(|o| o.paused);
            let moving = matches!((p.time, last), (Some(t), Some(before)) if t > before + 0.02);
            let still_ok = p.time.is_some() && (p.live || all_paused);
            steady = if moving || still_ok { steady + 1 } else { 0 };
            if steady >= 2 {
                return Some(p.clone());
            }
            last = p.time.or(last);
        }
        None
    }
}

/// Loopt de nieuwe onboard gelijk met het hoofdbeeld? Onboards en hoofdbeeld van dezelfde
/// sessie lopen na een sync binnen een paar seconden van elkaar; een nieuwe speler bij het
/// begin van de uitzending staat er een uur of meer naast.
pub fn lined_up(ahead: Option<f64>) -> bool {
    ahead.is_some_and(|a| a.abs() <= LINED_UP_S)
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
    fn a_new_onboard_at_the_start_of_the_broadcast_is_not_lined_up() {
        assert!(lined_up(Some(0.3)));
        assert!(lined_up(Some(-4.0)));
        assert!(!lined_up(Some(-3600.0)));
        assert!(!lined_up(None));
    }

    #[test]
    fn only_real_driver_codes_are_sent() {
        assert!(valid_tla("VER"));
        assert!(!valid_tla("ver"));
        assert!(!valid_tla("VE"));
        assert!(!valid_tla("VER\" }"));
    }
}
