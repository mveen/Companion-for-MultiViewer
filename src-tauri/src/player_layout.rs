//! MultiViewer's video windows in a setup: which feeds and onboards are open, where, and putting them
//! back. MultiViewer only gives other apps its video windows; Live Timing, the track map and the rest it
//! can only arrange itself. The setups are in `profiles.rs`, the talking to MultiViewer is shared
//! with `director.rs`.

use crate::common::normalise;
use crate::director::{Director, MvPlayer, lined_up, pick_lead, valid_tla};
use crate::geometry::{Rect, visible_enough};
use crate::sync::Syncer;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// More video windows than this nobody has; a damaged file does not open a hundred.
const PLAYERS_MAX: usize = 30;
/// A place that differs less than this (points) is the same place.
const TOLERANCE: f64 = 2.0;
/// Leaving full screen has an animation in macOS; this long we wait for it at most.
const LEAVE_FULL_SCREEN_MAX: Duration = Duration::from_secs(3);
/// How often we try to sync the new video windows.
const SYNC_TRIES: u32 = 3;
/// While this runs, the normal synchronisation does not start because windows were added.
const QUIET_SYNC: Duration = Duration::from_secs(30);

/// A video window as it was when the setup was saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPlayer {
    /// The driver of an onboard; empty for another feed.
    #[serde(default)]
    pub tla: String,
    /// The name of the feed, such as "INTERNATIONAL".
    #[serde(default)]
    pub title: String,
    pub place: Rect,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default = "yes")]
    pub maintain_aspect_ratio: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub volume: Option<f64>,
}

fn yes() -> bool {
    true
}

impl SavedPlayer {
    fn of(p: &MvPlayer) -> Option<SavedPlayer> {
        let saved = SavedPlayer {
            tla: if p.onboard { p.tla.clone() } else { String::new() },
            title: p.title.clone(),
            place: place(p)?,
            fullscreen: p.fullscreen,
            always_on_top: p.always_on_top,
            maintain_aspect_ratio: p.maintain_aspect_ratio,
            muted: p.muted,
            volume: p.volume,
        };
        saved.usable().then_some(saved)
    }

    fn usable(&self) -> bool {
        let r = &self.place;
        let named = if self.tla.is_empty() { !self.title.trim().is_empty() } else { valid_tla(&self.tla) };
        named && [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w > 0.0 && r.h > 0.0
    }

    /// As the settings window calls it.
    pub fn name(&self) -> &str {
        if self.tla.is_empty() { &self.title } else { &self.tla }
    }

    /// The same feed, or the onboard of the same driver.
    fn is(&self, p: &MvPlayer) -> bool {
        if self.tla.is_empty() {
            !p.onboard && normalise(&p.title) == normalise(&self.title)
        } else {
            p.onboard && p.tla == self.tla
        }
    }

    /// What MultiViewer needs to open this window for the broadcast `content_id`. On a screen that is not
    /// connected we give no place: MultiViewer then chooses one itself.
    fn create_input(&self, content_id: &str, monitors: &[Rect]) -> Value {
        let mut input = json!({
            "contentId": content_id,
            "fullscreen": self.fullscreen,
            "alwaysOnTop": self.always_on_top,
            "maintainAspectRatio": self.maintain_aspect_ratio,
        });
        if self.tla.is_empty() {
            input["streamTitle"] = json!(self.title);
        } else {
            input["driverTla"] = json!(self.tla);
        }
        if visible_enough(&self.place, monitors) {
            input["bounds"] = bounds(&self.place);
        }
        input
    }
}

fn place(p: &MvPlayer) -> Option<Rect> {
    let num = |k: &str| p.bounds.get(k).and_then(Value::as_f64);
    Some(Rect::new(num("x")?, num("y")?, num("width")?, num("height")?))
}

/// MultiViewer only takes whole points.
fn bounds(r: &Rect) -> Value {
    let whole = |v: f64| v.round() as i64;
    json!({ "x": whole(r.x), "y": whole(r.y), "width": whole(r.w), "height": whole(r.h) })
}

fn same_place(a: &Rect, b: &Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    near(a.x, b.x) && near(a.y, b.y) && near(a.w, b.w) && near(a.h, b.h)
}

/// The open video windows, to save. What cannot be found again (no name, no place) is left out.
pub fn to_save(players: &[MvPlayer]) -> Vec<SavedPlayer> {
    players.iter().filter_map(SavedPlayer::of).take(PLAYERS_MAX).collect()
}

/// Reads them from the file with setups; damaged ones are skipped.
pub fn parse(value: Option<&Value>) -> Vec<SavedPlayer> {
    let list = value.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    list.iter()
        .filter_map(|v| serde_json::from_value::<SavedPlayer>(v.clone()).ok())
        .filter(SavedPlayer::usable)
        .take(PLAYERS_MAX)
        .collect()
}

/// Which open window becomes which saved one. Every window is used once; of two windows with the same
/// feed, one that is already in the right place goes first.
#[derive(Debug, PartialEq)]
pub struct Matched {
    /// (saved, open), as positions in the two lists.
    pub keep: Vec<(usize, usize)>,
    /// Saved, but not open.
    pub open: Vec<usize>,
    /// Open, but not in the setup.
    pub close: Vec<usize>,
}

pub fn matched(saved: &[SavedPlayer], players: &[MvPlayer]) -> Matched {
    let mut target: Vec<Option<usize>> = vec![None; saved.len()];
    let mut free: Vec<bool> = vec![true; players.len()];
    for exact in [true, false] {
        for (s, want) in saved.iter().enumerate().filter(|(s, _)| target[*s].is_none()).collect::<Vec<_>>() {
            let fits = |p: &MvPlayer| want.is(p) && (!exact || place(p).is_some_and(|r| same_place(&r, &want.place)));
            if let Some(found) = (0..players.len()).find(|i| free[*i] && fits(&players[*i])) {
                free[found] = false;
                target[s] = Some(found);
            }
        }
    }
    Matched {
        keep: target.iter().enumerate().filter_map(|(s, t)| t.map(|t| (s, t))).collect(),
        open: (0..saved.len()).filter(|s| target[*s].is_none()).collect(),
        close: (0..players.len()).filter(|i| free[*i]).collect(),
    }
}

impl Director {
    /// The open video windows, to save in a setup.
    pub async fn saved_players(&self) -> Result<Vec<SavedPlayer>, String> {
        Ok(to_save(&self.players().await?))
    }

    /// Puts MultiViewer's video windows as they were saved: moves what is open, opens what is missing (in
    /// the broadcast that is open now) and then closes the rest. Nothing is closed as long as
    /// something is missing. Gives the names of what could not be put in place; `noPlayers` if no video
    /// is open, because then we do not know which broadcast to open.
    pub async fn arrange(
        &self,
        syncer: &Syncer,
        saved: &[SavedPlayer],
        monitors: &[Rect],
    ) -> Result<Vec<String>, String> {
        if saved.is_empty() {
            return Ok(Vec::new());
        }
        let _busy = self.busy.lock().await;
        let (before, content) = self.broadcast().await?;
        let plan = matched(saved, &before);
        let mut failed: Vec<String> = Vec::new();

        syncer.quiet_for(QUIET_SYNC);
        for (s, i) in &plan.keep {
            if self.put(&before[*i], &saved[*s], monitors).await.is_err() {
                failed.push(saved[*s].name().to_string());
            }
        }
        let mut wanted = Vec::new();
        for s in &plan.open {
            let input = saved[*s].create_input(&content, monitors);
            match self.create(input).await {
                Ok(()) => wanted.push(&saved[*s]),
                Err(_) => failed.push(saved[*s].name().to_string()),
            }
        }
        let (fresh, missing) = self.wait_for(wanted, &before).await;
        failed.extend(missing);
        self.catch_up(&fresh, &before, &syncer.status().lead).await;
        for (id, want) in &fresh {
            let _ = self.set_volume(id, want.volume).await;
            let _ = self.set_muted(id, want.muted).await;
        }
        if failed.is_empty() {
            for i in &plan.close {
                self.close(&before[*i].id).await;
            }
        }
        Ok(failed)
    }

    /// The open video windows and their broadcast. One that has just opened does not know it yet.
    async fn broadcast(&self) -> Result<(Vec<MvPlayer>, String), String> {
        let start = Instant::now();
        loop {
            let players = self.players().await?;
            if let Some(content) = players.iter().find_map(|p| p.content_id.clone()) {
                return Ok((players, content));
            }
            if players.is_empty() || start.elapsed() >= self.appear_max {
                return Err("noPlayers".to_string());
            }
            tokio::time::sleep(self.poll).await;
        }
    }

    /// Puts an open video window in its place.
    async fn put(&self, p: &MvPlayer, want: &SavedPlayer, monitors: &[Rect]) -> Result<(), String> {
        let move_it =
            visible_enough(&want.place, monitors) && place(p).is_none_or(|now| !same_place(&now, &want.place));
        // A window in full screen cannot be moved, also not to another screen.
        let mut fullscreen = p.fullscreen;
        if fullscreen && (move_it || !want.fullscreen) {
            self.set_fullscreen(&p.id, false).await?;
            fullscreen = false;
        }
        if move_it {
            self.post(
                "mutation($id: ID!, $bounds: RectangleInput!) { playerSetBounds(id: $id, bounds: $bounds) { x } }",
                json!({ "id": p.id, "bounds": bounds(&want.place) }),
            )
            .await?;
        }
        if want.fullscreen && !fullscreen {
            self.set_fullscreen(&p.id, true).await?;
        }
        if want.always_on_top != p.always_on_top {
            self.set_on_top(&p.id, want.always_on_top).await?;
        }
        Ok(())
    }

    async fn set_fullscreen(&self, id: &str, on: bool) -> Result<(), String> {
        self.post(
            "mutation($id: ID!, $on: Boolean) { playerSetFullscreen(id: $id, fullscreen: $on) }",
            json!({ "id": id, "on": on }),
        )
        .await?;
        let start = Instant::now();
        while !on && start.elapsed() < LEAVE_FULL_SCREEN_MAX {
            tokio::time::sleep(self.poll).await;
            if self.players().await?.iter().all(|p| p.id != id || !p.fullscreen) {
                break;
            }
        }
        Ok(())
    }

    /// Waits until the new windows are there, and mutes each at once: a new one starts loud, and at the
    /// beginning of the broadcast. Gives their ids, and the names of those that did not come.
    async fn wait_for<'a>(
        &self,
        mut wanted: Vec<&'a SavedPlayer>,
        before: &[MvPlayer],
    ) -> (Vec<(String, &'a SavedPlayer)>, Vec<String>) {
        let start = Instant::now();
        let mut fresh: Vec<(String, &SavedPlayer)> = Vec::new();
        while !wanted.is_empty() && start.elapsed() < self.appear_max {
            tokio::time::sleep(self.poll).await;
            for p in self.players().await.unwrap_or_default() {
                if before.iter().any(|b| b.id == p.id) || fresh.iter().any(|(id, _)| *id == p.id) {
                    continue;
                }
                if let Some(i) = wanted.iter().position(|w| w.is(&p)) {
                    let _ = self.set_muted(&p.id, true).await;
                    fresh.push((p.id, wanted.remove(i)));
                }
            }
        }
        (fresh, wanted.iter().map(|w| w.name().to_string()).collect())
    }

    /// Brings the new windows to the moment of the video that was already open. If that does not
    /// work, the normal synchronisation tries again later.
    async fn catch_up(&self, fresh: &[(String, &SavedPlayer)], before: &[MvPlayer], lead_title: &str) {
        let Some(lead) = pick_lead(before, lead_title).or(before.first()) else { return };
        if fresh.is_empty() || lead.live {
            return;
        }
        // They load at the same time, so together they wait no longer than one.
        let start = Instant::now();
        for (id, _) in fresh {
            let _ = self.wait_moving(id, self.play_max.saturating_sub(start.elapsed())).await;
        }
        for _ in 0..SYNC_TRIES {
            self.sync(&lead.id).await;
            let now = self.players().await.unwrap_or_default();
            let time = |id: &str| now.iter().find(|p| p.id == id).and_then(|p| p.time);
            let ahead = |id: &str| Some(time(id)? - time(&lead.id)?);
            if fresh.iter().all(|(id, _)| lined_up(ahead(id))) {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::director::parse_players;

    fn players() -> Vec<MvPlayer> {
        let player = |id: &str, tla: &str, title: &str, x: i32| {
            json!({ "id": id, "type": if tla.is_empty() { "ADDITIONAL" } else { "OBC" },
                "bounds": { "x": x, "y": 0, "width": 640, "height": 360 }, "alwaysOnTop": true,
                "state": { "muted": true, "volume": 40.0 }, "driverData": { "tla": tla },
                "streamData": { "contentId": "1", "title": title } })
        };
        parse_players(&json!({ "data": { "players": [
            player("1", "", "F1 LIVE", 0), player("2", "VER", "VER", 640), player("3", "VER", "VER", 1280),
            { "id": "4", "type": "ADDITIONAL", "bounds": {}, "streamData": { "title": "DATA" } },
        ] } }))
    }

    fn screen() -> Vec<Rect> {
        vec![Rect::new(0.0, 0.0, 1920.0, 1080.0)]
    }

    #[test]
    fn open_windows_are_saved_and_read_back() {
        let saved = to_save(&players());
        assert_eq!(saved.iter().map(SavedPlayer::name).collect::<Vec<_>>(), ["F1 LIVE", "VER", "VER"]);
        assert_eq!(saved[1].place, Rect::new(640.0, 0.0, 640.0, 360.0));
        assert!(saved[1].muted && saved[1].always_on_top);
        assert_eq!(parse(Some(&serde_json::to_value(&saved).unwrap())), saved);
    }

    #[test]
    fn damaged_windows_are_skipped() {
        let place = json!({ "x": 0, "y": 0, "w": 640, "h": 360 });
        let list = json!([
            5, { "title": "F1 LIVE" }, { "place": place }, { "tla": "ver", "place": place },
            { "title": "F1 LIVE", "place": { "x": 0, "y": 0, "w": 0, "h": 360 } },
            { "title": "INTERNATIONAL", "place": place },
        ]);
        assert_eq!(parse(Some(&list)).iter().map(SavedPlayer::name).collect::<Vec<_>>(), ["INTERNATIONAL"]);
        assert!(parse(Some(&json!("x"))).is_empty() && parse(None).is_empty());
    }

    #[test]
    fn open_windows_are_used_again_the_rest_is_opened_or_closed() {
        let open = players();
        let mut saved = to_save(&open);
        // The one that is already in place stays there, also when it is not the first in the list.
        saved.swap(1, 2);
        saved[2].tla = "NOR".into();
        assert_eq!(matched(&saved, &open), Matched { keep: vec![(0, 0), (1, 2)], open: vec![2], close: vec![1, 3] });
    }

    #[test]
    fn a_feed_opens_by_title_and_an_onboard_by_driver() {
        let saved = to_save(&players());
        let feed = saved[0].create_input("99", &screen());
        assert_eq!((&feed["contentId"], &feed["streamTitle"]), (&json!("99"), &json!("F1 LIVE")));
        assert!(feed.get("driverTla").is_none());
        let onboard = saved[1].create_input("99", &screen());
        assert_eq!(onboard["driverTla"], "VER");
        assert_eq!(onboard["bounds"], json!({ "x": 640, "y": 0, "width": 640, "height": 360 }));
        // The screen is not connected: MultiViewer chooses the place.
        assert!(saved[1].create_input("99", &[]).get("bounds").is_none());
    }
}
