//! The Director: puts another driver's onboard on the Director's screen.
//!
//! MultiViewer cannot change the driver of an open player. So switching works like this:
//! open a new onboard in exactly the same place but hidden behind the old one (which is
//! briefly on top), muted, wait until it plays, sync it with the main picture using
//! MultiViewer's sync and check that this worked (a new player often starts at the
//! beginning of the broadcast), let it play again, take over the sound, bring it to the front
//! and then close the old one. That way you do not see the loading: the old onboard stays on
//! screen until the new one is ready. If it does not get in sync, the switch does not go
//! ahead: better no switch than the beginning of the broadcast on screen.
//!
//! MultiViewer always opens a new window on the visible desktop. If the onboard is on
//! another desktop, the Director does not switch until you are back (`desktops.rs`).
//!
//! Which driver comes up is decided by the Director window (`src/lib/director.ts`).

use crate::common::{http_client, normalise};
use crate::desktops::{self, SystemWindow};
use crate::geometry::Rect;
use crate::graphql;
use crate::reading::text;
use crate::sync::Syncer;
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PLAYERS: &str = "{ players { id type fullscreen alwaysOnTop maintainAspectRatio \
     bounds { x y width height } \
     state { paused muted volume live currentTime interpolatedCurrentTime } \
     driverData { tla } streamData { contentId title } } }";

/// How long we wait at most until the new player is in the list.
const APPEAR_MAX: Duration = Duration::from_secs(10);
/// How long we wait at most until it is really playing.
const PLAY_MAX: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(150);
/// For this long after a switch the normal synchronisation does not sync everything again.
const QUIET_SYNC: Duration = Duration::from_secs(30);
/// How long to wait after a sync before we check whether it arrived.
const AFTER_SYNC: Duration = Duration::from_millis(1500);
/// How often we try to sync the new onboard.
const SYNC_TRIES: u32 = 3;
/// Within this many seconds of the main picture the new onboard counts as in sync.
const LINED_UP_S: f64 = 5.0;
/// How long new and old briefly overlap, so that the new picture has already been drawn.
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
                tla: text(p.pointer("/driverData/tla")).to_string(),
                title: text(p.pointer("/streamData/title")).to_string(),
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

/// The Director's screen: the chosen onboard, otherwise the first open onboard.
pub fn pick_screen<'a>(players: &'a [MvPlayer], chosen: Option<&str>) -> Option<&'a MvPlayer> {
    chosen
        .and_then(|id| players.iter().find(|p| p.onboard && p.id == id))
        .or_else(|| players.iter().find(|p| p.onboard))
}

/// The screen the onboard has to be in sync with: the screen Companion follows,
/// otherwise the international feed, otherwise the first screen that is not an onboard.
pub fn pick_lead<'a>(players: &'a [MvPlayer], lead_title: &str) -> Option<&'a MvPlayer> {
    let wanted = normalise(lead_title);
    let others = || players.iter().filter(|p| !p.onboard);
    others()
        .find(|p| normalise(&p.title) == wanted)
        .or_else(|| others().find(|p| normalise(&p.title) == "INTERNATIONAL"))
        .or_else(|| others().next())
}

/// What MultiViewer needs to open an onboard of `tla` in the place of `old`.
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

/// Can this onboard be seen now, or is it on another desktop (or minimised)?
/// When in doubt (place unknown, full screen) it counts as visible.
pub fn is_on_screen(player: &MvPlayer, windows: &[SystemWindow]) -> bool {
    let num = |k: &str| player.bounds.get(k).and_then(Value::as_f64);
    let (Some(x), Some(y), Some(w), Some(h)) = (num("x"), num("y"), num("width"), num("height")) else { return true };
    player.fullscreen || desktops::on_screen(windows, &Rect::new(x, y, w, h)).unwrap_or(true)
}

/// A driver code as F1 uses it: three letters.
pub fn valid_tla(tla: &str) -> bool {
    tla.len() == 3 && tla.chars().all(|c| c.is_ascii_uppercase())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "DirectorScreen"))]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub id: String,
    pub tla: String,
    /// This is the Director's screen.
    pub director: bool,
    /// Is on a desktop that can be seen now.
    pub on_screen: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "DirectorCut"))]
#[serde(rename_all = "camelCase")]
pub struct Cut {
    pub tla: String,
    /// How long the switch took, in milliseconds.
    pub ms: u64,
    /// Seconds the new player was seeked to catch up (0 = not needed or live).
    pub seeked: f64,
}

#[derive(Clone)]
pub struct Director {
    url: String,
    http: reqwest::Client,
    screen: Arc<Mutex<Option<String>>>,
    /// Also held while `player_layout` arranges the video windows.
    pub(crate) busy: Arc<tokio::sync::Mutex<()>>,
    pub(crate) appear_max: Duration,
    pub(crate) play_max: Duration,
    pub(crate) poll: Duration,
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
            poll: POLL,
            after_sync: AFTER_SYNC,
            windows: desktops::multiviewer_windows,
        }
    }

    /// With shorter waiting times, and independent of what is open on this computer (for tests).
    pub fn with_limits(url: String, appear_max: Duration, play_max: Duration) -> Self {
        Director {
            appear_max,
            play_max,
            after_sync: Duration::from_millis(200),
            windows: Vec::new,
            ..Director::new(url)
        }
    }

    /// With a simulated list of windows (for tests).
    pub fn with_windows(self, windows: fn() -> Vec<SystemWindow>) -> Self {
        Director { windows, ..self }
    }

    pub(crate) async fn post(&self, query: &str, variables: Value) -> Result<Value, String> {
        let body = json!({ "query": query, "variables": variables });
        let response = self.http.post(&self.url).json(&body).send().await.map_err(|e| e.to_string())?;
        let body = graphql::read(response).await?;
        match body.pointer("/errors/0/message").and_then(Value::as_str) {
            Some(message) => Err(message.to_string()),
            None => Ok(body),
        }
    }

    pub(crate) async fn players(&self) -> Result<Vec<MvPlayer>, String> {
        Ok(parse_players(&self.post(PLAYERS, Value::Null).await?))
    }

    /// The windows of MultiViewer as macOS knows them, all kinds.
    pub(crate) fn system_windows(&self) -> Vec<SystemWindow> {
        (self.windows)()
    }

    fn chosen(&self) -> Option<String> {
        self.screen.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_chosen(&self, id: Option<String>) {
        *self.screen.lock().unwrap_or_else(|e| e.into_inner()) = id;
    }

    /// The open onboards, with which one is the Director's screen.
    pub async fn screens(&self) -> Result<Vec<Screen>, String> {
        let players = self.players().await?;
        let chosen = self.chosen();
        let screen = pick_screen(&players, chosen.as_deref()).map(|p| p.id.clone());
        let windows = (self.windows)();
        Ok(players
            .iter()
            .filter(|p| p.onboard)
            .map(|p| Screen {
                id: p.id.clone(),
                tla: p.tla.clone(),
                director: Some(&p.id) == screen.as_ref(),
                on_screen: is_on_screen(p, &windows),
            })
            .collect())
    }

    /// Makes this onboard the Director's screen.
    pub fn choose(&self, id: String) {
        self.set_chosen(Some(id));
    }

    /// Puts the onboard of `tla` on the Director's screen.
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
        let content =
            old.content_id.clone().or_else(|| before.iter().find_map(|p| p.content_id.clone())).ok_or("noContent")?;
        let lead = pick_lead(&before, &syncer.status().lead).cloned();

        // The normal synchronisation would sync all screens again in 8 s: we do that ourselves.
        syncer.quiet_for(QUIET_SYNC);
        // The new onboard loads hidden behind the old one, which has to be on top briefly for this.
        if !old.always_on_top {
            let _ = self.set_on_top(&old.id, true).await;
        }
        let mut input = create_input(&old, &content, tla);
        input["alwaysOnTop"] = json!(false);
        if let Err(e) = self.create(input).await {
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
            // If it does not play while it is covered, it has to come to the front. First tell it
            // where it has to be, so that the beginning of the broadcast does not come on screen.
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
                // Never show an onboard that is somewhere else in the broadcast.
                None => return self.abandon(&old, Some(fresh.id.clone()), "notSynced".to_string()).await,
            }
            // After seeking, first let it really play again: else you briefly see the old picture.
            let _ = self.wait_moving(&fresh.id, self.play_max / 3).await;
        }
        // Sound as the old onboard had it, so that an engine does not suddenly roar through the room.
        let _ = self.set_muted(&fresh.id, old.muted).await;
        let _ = self.set_volume(&fresh.id, old.volume).await;
        // Only now on screen: on top of the old one, then the old one goes.
        let _ = self.set_on_top(&fresh.id, true).await;
        tokio::time::sleep(REVEAL_PAUSE).await;
        if !self.close(&old.id).await {
            // The old one does not close: better to keep the old one than to leave two onboards open.
            return self.abandon(&old, Some(fresh.id.clone()), "notClosed".to_string()).await;
        }
        if !old.always_on_top {
            let _ = self.set_on_top(&fresh.id, false).await;
        }
        self.set_chosen(Some(fresh.id.clone()));
        Ok(Cut { tla: tla.to_string(), ms: started.elapsed().as_millis() as u64, seeked })
    }

    pub(crate) async fn create(&self, input: Value) -> Result<(), String> {
        let query = "mutation($input: PlayerCreateInput!) { playerCreate(input: $input) }";
        self.post(query, json!({ "input": input })).await.map(|_| ())
    }

    pub(crate) async fn set_volume(&self, id: &str, volume: Option<f64>) -> Result<(), String> {
        let Some(volume) = volume else { return Ok(()) };
        let query = "mutation($id: ID!, $v: Float!) { playerSetVolume(id: $id, volume: $v) }";
        self.post(query, json!({ "id": id, "v": volume })).await.map(|_| ())
    }

    pub(crate) async fn set_on_top(&self, id: &str, on: bool) -> Result<Value, String> {
        self.post(
            "mutation($id: ID!, $on: Boolean) { playerSetAlwaysOnTop(id: $id, alwaysOnTop: $on) }",
            json!({ "id": id, "on": on }),
        )
        .await
    }

    pub(crate) async fn set_muted(&self, id: &str, muted: bool) -> Result<Value, String> {
        self.post(
            "mutation($id: ID!, $m: Boolean) { playerSetMuted(id: $id, muted: $m) }",
            json!({ "id": id, "m": muted }),
        )
        .await
    }

    /// Failed: close the half-opened player again, the old one stays as it was.
    async fn abandon(&self, old: &MvPlayer, id: Option<String>, why: String) -> Result<Cut, String> {
        if let Some(id) = id {
            let _ = self.delete(&id).await;
        }
        self.restore_old(old).await;
        Err(why)
    }

    /// After a failed switch: the old onboard as it was.
    async fn restore_old(&self, old: &MvPlayer) {
        if !old.always_on_top {
            let _ = self.set_on_top(&old.id, false).await;
        }
    }

    /// How far player `id` is ahead of (or behind) the main picture, in seconds.
    async fn ahead(&self, id: &str, lead: &str) -> Option<f64> {
        let now = self.players().await.ok()?;
        let a = now.iter().find(|p| p.id == id)?.time?;
        let b = now.iter().find(|p| p.id == lead)?.time?;
        Some(a - b)
    }

    pub(crate) async fn sync(&self, lead: &str) {
        let _ = self.post("mutation($id: ID!) { playerSync(id: $id) }", json!({ "id": lead })).await;
        tokio::time::sleep(self.after_sync).await;
    }

    /// Syncs the new onboard with the main picture: with MultiViewer's own sync, and
    /// checked. A new player often starts at the beginning of the broadcast and sometimes ignores
    /// the first sync. If sync does not work, we seek it to the time of the main picture
    /// ourselves and sync once more. Returns how many seconds we seeked ourselves, or
    /// nothing if it did not get in sync.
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

    /// Closes a player, with a second attempt if needed. If it is already gone (the user closed
    /// it), that is fine too.
    pub(crate) async fn close(&self, id: &str) -> bool {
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

    /// Waits until the new onboard of `tla` is there (muted at once) and its picture is running.
    /// Other new screens belong to the user: we leave those alone. If it is not running yet after
    /// a third of the waiting time, we return it with `false`: perhaps MultiViewer does not load
    /// a covered window. On an error: the id (if it was already there) and the reason.
    async fn wait_until_playing(
        &self,
        known: &[String],
        tla: &str,
    ) -> Result<(MvPlayer, bool), (Option<String>, String)> {
        let start = Instant::now();
        let fresh = loop {
            tokio::time::sleep(self.poll).await;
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

    /// Waits until the picture of player `id` is running: the time moves on two measurements in a
    /// row. Live, or if everything is paused, a known time is enough.
    pub(crate) async fn wait_moving(&self, id: &str, max: Duration) -> Option<MvPlayer> {
        let start = Instant::now();
        let mut last: Option<f64> = None;
        let mut steady = 0u32;
        while start.elapsed() < max {
            tokio::time::sleep(self.poll).await;
            let players = self.players().await.unwrap_or_default();
            let Some(p) = players.iter().find(|p| p.id == id) else { continue };
            let all_paused = players.iter().any(|o| o.id != id && o.paused)
                && players.iter().filter(|o| o.id != id).all(|o| o.paused);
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

/// Is the new onboard in sync with the main picture? Onboards and main picture of the same
/// session run within a few seconds of each other after a sync; a new player at the
/// beginning of the broadcast is an hour or more off.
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
        // Chosen screen is closed, or is not an onboard: the first onboard.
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
        // Without a known place MultiViewer chooses itself.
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
