//! Spelers van MultiViewer gelijk houden en terugspoelen. Zonder Tauri.
//!
//! - Elke minuut (en kort nadat er schermen bij komen of weggaan) worden alle
//!   spelers gelijkgezet op de leidende speler, normaal "F1 LIVE".
//! - Terugspoelen: de leidende speler springt, daarna volgen de andere.

use crate::model::as_millis;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_LEAD: &str = "F1 LIVE";
const QUERY: &str = "{ players { id state { paused live } streamData { title } } \
     liveTimingClock { paused systemTime trackTime } }";

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Hoe vaak de spelerlijst wordt bekeken.
    pub check: Duration,
    /// Hoe vaak er wordt gelijkgezet.
    pub every: Duration,
    /// Wachttijd nadat er schermen bij kwamen, zodat de nieuwe speler geladen is.
    pub settle: Duration,
    /// Wachttijd tussen springen en gelijkzetten.
    pub after_seek: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            check: Duration::from_secs(3),
            every: Duration::from_secs(60),
            settle: Duration::from_secs(8),
            after_seek: Duration::from_millis(1500),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncState {
    /// MultiViewer niet bereikbaar.
    #[default]
    Offline,
    /// Geen enkele speler open.
    NoPlayers,
    /// De leidende speler staat niet open.
    NoLead,
    /// Alleen de leidende speler: niets gelijk te zetten.
    Alone,
    /// De leidende speler staat op pauze.
    Paused,
    Ready,
    /// Het gelijkzetten gaf een fout.
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub enabled: bool,
    pub lead: String,
    pub state: SyncState,
    /// Titels van de open schermen (om een andere leider te kiezen).
    pub titles: Vec<String>,
    /// Aantal andere schermen dat de leider volgt.
    pub followers: usize,
    /// Moment (ms sinds 1970) van de laatste geslaagde gelijkzetting.
    pub last_sync: Option<u64>,
    /// De leidende speler toont live beeld: terugspoelen kan niet.
    pub live: bool,
    /// Er is een punt om naar terug te keren.
    pub can_return: bool,
}

#[derive(Debug, Clone)]
struct Player {
    id: String,
    title: String,
    paused: bool,
    live: bool,
}

struct Inner {
    status: SyncStatus,
    /// Baantijd (ms) waar je was vóór de eerste sprong.
    return_to: Option<i64>,
}

/// Gedeeld tussen de achtergrondtaak en de opdrachten uit de vensters.
#[derive(Clone)]
pub struct Syncer {
    url: String,
    http: reqwest::Client,
    timing: Timing,
    inner: Arc<Mutex<Inner>>,
    /// Er loopt maar één actie tegelijk op de spelers.
    busy: Arc<tokio::sync::Mutex<()>>,
}

fn epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn normalise(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

fn parse_players(body: &Value) -> Vec<Player> {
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
            })
        })
        .collect()
}

/// De baantijd die MultiViewer nu toont (ms sinds 1970).
pub fn track_now(clock: &Value, now_ms: u64) -> Option<i64> {
    let track = as_millis(clock.get("trackTime"))?;
    let paused = clock.get("paused").and_then(Value::as_bool)?;
    let extra = if paused { 0.0 } else { (now_ms as f64 - as_millis(clock.get("systemTime"))?).max(0.0) };
    Some((track + extra) as i64)
}

impl Syncer {
    pub fn new(url: String, timing: Timing) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("http-client voor synchroniseren kon niet worden aangemaakt");
        Syncer {
            url,
            http,
            timing,
            inner: Arc::new(Mutex::new(Inner {
                status: SyncStatus { enabled: true, lead: DEFAULT_LEAD.to_string(), ..SyncStatus::default() },
                return_to: None,
            })),
            busy: Arc::default(),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> SyncStatus {
        self.inner().status.clone()
    }

    pub fn configure(&self, enabled: bool, lead: &str) {
        let lead = lead.trim();
        let mut inner = self.inner();
        inner.status.enabled = enabled;
        inner.status.lead = if lead.is_empty() { DEFAULT_LEAD.to_string() } else { lead.to_string() };
    }

    async fn post(&self, body: Value) -> Result<Value, String> {
        let response = self.http.post(&self.url).json(&body).send().await.map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status()));
        }
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        match body.pointer("/errors/0/message").and_then(Value::as_str) {
            Some(message) => Err(message.to_string()),
            None => Ok(body),
        }
    }

    /// Spelers en klok; werkt de status bij.
    async fn look(&self) -> Result<(Vec<Player>, Value), String> {
        let body = match self.post(json!({ "query": QUERY })).await {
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
        let mut inner = self.inner();
        let wanted = normalise(&inner.status.lead);
        let lead = players.iter().find(|p| normalise(&p.title) == wanted);
        let titles: BTreeSet<String> = players.iter().map(|p| p.title.clone()).filter(|t| !t.is_empty()).collect();
        inner.status.titles = titles.into_iter().collect();
        inner.status.followers = players.len().saturating_sub(usize::from(lead.is_some()));
        inner.status.live = lead.or(players.first()).is_some_and(|p| p.live);
        inner.status.state = match lead {
            _ if players.is_empty() => SyncState::NoPlayers,
            None => SyncState::NoLead,
            Some(_) if players.len() == 1 => SyncState::Alone,
            Some(p) if p.paused => SyncState::Paused,
            Some(_) if inner.status.state == SyncState::Failed => SyncState::Failed,
            Some(_) => SyncState::Ready,
        };
        if players.is_empty() {
            inner.return_to = None;
            inner.status.can_return = false;
        }
        Ok((players, clock))
    }

    fn lead_of<'a>(&self, players: &'a [Player]) -> Option<&'a Player> {
        let wanted = normalise(&self.inner().status.lead);
        players.iter().find(|p| normalise(&p.title) == wanted)
    }

    async fn sync_to(&self, id: &str) -> Result<(), String> {
        let query = "mutation Sync($id: ID!) { playerSync(id: $id) }";
        let result = self.post(json!({ "query": query, "variables": { "id": id } })).await;
        let mut inner = self.inner();
        match result {
            Ok(_) => {
                inner.status.last_sync = Some(epoch_ms());
                inner.status.state = SyncState::Ready;
                Ok(())
            }
            Err(e) => {
                inner.status.state = SyncState::Failed;
                Err(e)
            }
        }
    }

    /// Zet nu alle schermen gelijk met de leider.
    pub async fn sync_now(&self) -> Result<(), String> {
        let _busy = self.busy.lock().await;
        let (players, _) = self.look().await?;
        let lead = self.lead_of(&players).ok_or("noLead")?;
        if players.len() < 2 {
            return Ok(());
        }
        self.sync_to(&lead.id.clone()).await
    }

    async fn seek(&self, target_ms: Option<i64>, from_return: bool) -> Result<(), String> {
        let _busy = self.busy.lock().await;
        let (players, clock) = self.look().await?;
        // Zonder de gekozen leider doen de internationale feed of het eerste scherm dienst.
        let lead = self
            .lead_of(&players)
            .or_else(|| players.iter().find(|p| normalise(&p.title) == "INTERNATIONAL"))
            .or_else(|| players.first())
            .ok_or("noPlayers")?;
        if lead.live {
            return Err("live".to_string());
        }
        let now = track_now(&clock, epoch_ms()).ok_or("noClock")?;
        let target = match target_ms {
            Some(t) => t,
            None => self.inner().return_to.ok_or("noReturn")?,
        };
        let seconds = (target - now) as f64 / 1000.0;
        let query = "mutation Seek($id: ID!, $relative: Float) { playerSeekTo(id: $id, relative: $relative) }";
        self.post(json!({ "query": query, "variables": { "id": lead.id, "relative": seconds } })).await?;
        {
            let mut inner = self.inner();
            if from_return {
                inner.return_to = None;
            } else if inner.return_to.is_none() {
                inner.return_to = Some(now);
            }
            inner.status.can_return = inner.return_to.is_some();
        }
        if players.len() > 1 {
            tokio::time::sleep(self.timing.after_seek).await;
            self.sync_to(&lead.id.clone()).await?;
        }
        Ok(())
    }

    /// Springt alle schermen naar `at_ms` (baantijd), `before` seconden eerder.
    pub async fn jump(&self, at_ms: i64, before: u32) -> Result<(), String> {
        self.seek(Some(at_ms - i64::from(before.min(600)) * 1000), false).await
    }

    /// Terug naar waar je was vóór de eerste sprong.
    pub async fn back(&self) -> Result<(), String> {
        self.seek(None, true).await
    }

    /// De achtergrondtaak. `changed` krijgt elke nieuwe status.
    pub async fn run(&self, changed: impl Fn(SyncStatus) + Send) {
        let mut sent: Option<SyncStatus> = None;
        let mut known: BTreeSet<String> = BTreeSet::new();
        let mut due = Instant::now() + self.timing.settle;
        loop {
            let enabled = self.status().enabled;
            let looked = {
                let _busy = self.busy.lock().await;
                self.look().await
            };
            if let Ok((players, _)) = looked {
                let ids: BTreeSet<String> = players.iter().map(|p| p.id.clone()).collect();
                if ids != known {
                    known = ids;
                    due = Instant::now() + self.timing.settle;
                }
                let state = self.status().state;
                if enabled && matches!(state, SyncState::Ready | SyncState::Failed) && Instant::now() >= due {
                    if let Err(e) = self.sync_now().await {
                        eprintln!("[companion] could not sync the players: {e}");
                    }
                    due = Instant::now() + self.timing.every;
                }
            } else {
                known.clear();
            }
            let status = self.status();
            if sent.as_ref() != Some(&status) {
                changed(status.clone());
                sent = Some(status);
            }
            tokio::time::sleep(self.timing.check).await;
        }
    }
}
