//! Asks MultiViewer about its players and its clock, chooses the leader and pauses all screens.

use super::log::chrono_like_now;
use super::{SyncState, Syncer};
use crate::graphql::{self, CLOCK, OLD_CLOCK};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

pub(super) const QUERY: &str = "{ players { id state { paused live currentTime interpolatedCurrentTime } streamData { title } } \
     liveTimingClock: f1LiveTimingClock { paused systemTime trackTime } }";

#[derive(Debug, Clone)]
pub(super) struct Player {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) paused: bool,
    pub(super) live: bool,
    /// Video time in seconds.
    pub(super) time: Option<f64>,
}

fn normalise(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

pub(super) fn parse_players(body: &Value) -> Vec<Player> {
    body.pointer("/data/players")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(Player {
                id: match p.get("id")? {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => return None,
                },
                title: p.pointer("/streamData/title").and_then(Value::as_str).unwrap_or("").to_string(),
                paused: p.pointer("/state/paused").and_then(Value::as_bool).unwrap_or(false),
                live: p.pointer("/state/live").and_then(Value::as_bool).unwrap_or(false),
                time: p
                    .pointer("/state/interpolatedCurrentTime")
                    .and_then(Value::as_f64)
                    .or_else(|| p.pointer("/state/currentTime").and_then(Value::as_f64)),
            })
        })
        .collect()
}

impl Syncer {
    pub(super) async fn post(&self, body: Value) -> Result<Value, String> {
        let response = self.http.post(&self.url).json(&body).send().await.map_err(|e| e.to_string())?;
        let body = graphql::read(response).await?;
        match body.pointer("/errors/0/message").and_then(Value::as_str) {
            Some(message) => Err(message.to_string()),
            None => Ok(body),
        }
    }

    /// A query with the clock in it. If MultiViewer does not know the name of the clock, we try
    /// the other one and remember it.
    pub(super) async fn ask(&self, query: &str) -> Result<Value, String> {
        let with = |old: bool| if old { query.replace(CLOCK, OLD_CLOCK) } else { query.to_string() };
        let old = self.old_clock.load(Ordering::Relaxed);
        match self.post(json!({ "query": with(old) })).await {
            Err(e) if e.contains("iveTimingClock") => {
                let body = self.post(json!({ "query": with(!old) })).await?;
                self.old_clock.store(!old, Ordering::Relaxed);
                Ok(body)
            }
            answer => answer,
        }
    }

    /// Players and clock; updates the status.
    pub(super) async fn look(&self) -> Result<(Vec<Player>, Value), String> {
        let body = match self.ask(QUERY).await {
            Ok(body) => body,
            Err(e) => {
                let mut inner = self.inner();
                inner.status.state = SyncState::Offline;
                inner.status.titles.clear();
                inner.status.followers = 0;
                inner.status.live = false;
                return Err(e);
            }
        };
        let players = parse_players(&body);
        let clock = body.pointer("/data/liveTimingClock").cloned().unwrap_or(Value::Null);
        let lead = self.seek_lead(&players);
        let mut inner = self.inner();
        let titles: BTreeSet<String> = players.iter().map(|p| p.title.clone()).filter(|t| !t.is_empty()).collect();
        inner.status.titles = titles.into_iter().collect();
        inner.status.followers = players.len().saturating_sub(usize::from(lead.is_some()));
        inner.status.live = lead.or(players.first()).is_some_and(|p| p.live);
        inner.status.following = lead.map(|p| p.title.clone());
        inner.status.state = match lead {
            None => SyncState::NoPlayers,
            Some(p) if p.paused => SyncState::Paused,
            Some(_) if inner.status.state == SyncState::Failed => SyncState::Failed,
            Some(_) => SyncState::Ready,
        };
        if players.is_empty() {
            inner.return_to = None;
            inner.status.can_return = false;
        }
        drop(inner);
        self.update_hint(&players);
        Ok((players, clock))
    }

    fn lead_of<'a>(&self, players: &'a [Player]) -> Option<&'a Player> {
        let wanted = normalise(&self.inner().status.lead);
        players.iter().find(|p| normalise(&p.title) == wanted)
    }

    /// The player that jumps: the chosen leader, else the international feed or the first screen.
    pub(super) fn seek_lead<'a>(&self, players: &'a [Player]) -> Option<&'a Player> {
        self.lead_of(players)
            .or_else(|| players.iter().find(|p| normalise(&p.title) == "INTERNATIONAL"))
            .or_else(|| players.first())
    }

    /// Pauses or resumes all screens in one request, so that they react almost at the same
    /// time. If something goes wrong there (for example a screen that has just closed), then once
    /// more per screen: one broken screen does not hold up the others.
    async fn set_paused(&self, players: &[Player], paused: bool) -> Result<(), String> {
        let ids: String = (0..players.len()).map(|i| format!(", $id{i}: ID!")).collect();
        let fields: String =
            (0..players.len()).map(|i| format!(" p{i}: playerSetPaused(id: $id{i}, paused: $paused)")).collect();
        let mut variables = json!({ "paused": paused });
        for (i, p) in players.iter().enumerate() {
            variables[format!("id{i}")] = json!(p.id);
        }
        let query = format!("mutation Pause($paused: Boolean{ids}) {{{fields} }}");
        let Err(together) = self.post(json!({ "query": query, "variables": variables })).await else {
            return Ok(());
        };
        self.note(format!("  pause in one request failed ({together}); one by one"));
        let query = "mutation Pause($id: ID!, $paused: Boolean) { playerSetPaused(id: $id, paused: $paused) }";
        let mut first_error = None;
        for p in players {
            if let Err(e) = self.post(json!({ "query": query, "variables": { "id": p.id, "paused": paused } })).await {
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Pauses all screens, or lets them all run again: whatever the leading player is
    /// not doing now. Then syncs, so that everything is on the same picture (like
    /// Shift+Space in MultiViewer). Returns whether everything is now paused.
    pub async fn pause_all(&self) -> Result<bool, String> {
        let _busy = self.command_turn().await;
        let (players, _) = self.look().await?;
        let lead = self.seek_lead(&players).ok_or("noPlayers")?.clone();
        let pause = !lead.paused;
        let first_error = self.set_paused(&players, pause).await.err();
        self.note(format!(
            "--- {} {} {} screens{}",
            chrono_like_now(),
            if pause { "paused" } else { "resumed" },
            players.len(),
            first_error.as_ref().map_or(String::new(), |e| format!("; ERROR: {e}"))
        ));
        if let Some(e) = first_error {
            self.flush_trace();
            return Err(e);
        }
        let synced = self.sync_to(&lead.id).await;
        self.flush_trace();
        // Update the status (Paused/Ready) for the windows straight away.
        let _ = self.look().await;
        synced.map(|()| pause)
    }
}
