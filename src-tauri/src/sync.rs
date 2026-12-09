//! Spelers van MultiViewer gelijk houden en terugspoelen. Zonder Tauri.
//!
//! - Elke minuut (en kort nadat er schermen bij komen of weggaan) worden alle
//!   spelers gelijkgezet op de leidende speler, normaal "F1 LIVE".
//! - Terugspoelen: de leidende speler springt, daarna volgen de andere.
//!
//! Waar je in de race bent, leiden we af uit de beeldtijd van de leidende speler plus
//! een vaste verschuiving tussen beeld en baantijd. Die verschuiving leren we uit de
//! klok van de live timing, maar alleen als die klopt met de hartslag in de gegevens:
//! na een grote sprong kan die klok op de oude tijd blijven hangen.

use crate::model::as_millis;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_LEAD: &str = "F1 LIVE";
const QUERY: &str = "{ players { id state { paused live currentTime interpolatedCurrentTime } streamData { title } } \
     liveTimingClock { paused systemTime trackTime } }";
/// Apart gevraagd: zonder sessie mag de rest niet mislukken.
const BEAT_QUERY: &str = "{ f1LiveTimingState { Heartbeat } }";
/// De klok klopt als hij zoveel vóór of na de laatste hartslag ligt (ms).
/// De hartslag komt ongeveer elke 5 tot 15 s, dus hij loopt achter op de echte tijd.
const BEAT_BEFORE: i64 = 10_000;
const BEAT_AFTER: i64 = 40_000;
/// Schatting als alleen de hartslag bekend is: halverwege tussen twee hartslagen.
const BEAT_MIDDLE: i64 = 7_500;
/// Het beeld is "aangekomen" binnen zoveel seconden van het doel.
const ARRIVED_S: f64 = 3.0;
/// De live timing loopt mee als de klok zo dicht (ms) bij de beeldtijd ligt.
const FOLLOW_MS: i64 = 5_000;
/// Zo vaak proberen we gelijk te zetten na een sprong.
const SYNC_TRIES: u32 = 3;
/// Zo lang na een sprong leren we niets bij: MultiViewer moet eerst bijkomen.
const QUIET_AFTER_SEEK: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Hoe vaak de spelerlijst wordt bekeken.
    pub check: Duration,
    /// Hoe vaak er wordt gelijkgezet.
    pub every: Duration,
    /// Wachttijd nadat er schermen bij kwamen, zodat de nieuwe speler geladen is.
    pub settle: Duration,
    /// Minimale wachttijd tussen springen en gelijkzetten.
    pub after_seek: Duration,
    /// Zo lang wachten we hooguit tot het beeld na een sprong geladen is.
    pub video_max: Duration,
    /// Zo vaak kijken we of het beeld er al is.
    pub poll: Duration,
    /// Wachttijd na gelijkzetten voordat we controleren of de live timing meeging.
    pub after_sync: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            check: Duration::from_secs(3),
            every: Duration::from_secs(60),
            settle: Duration::from_secs(8),
            after_seek: Duration::from_millis(500),
            video_max: Duration::from_secs(10),
            poll: Duration::from_millis(300),
            after_sync: Duration::from_millis(2000),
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
    /// Beeldtijd in seconden.
    time: Option<f64>,
}

/// Verschuiving tussen beeldtijd en baantijd voor één speler.
#[derive(Debug, Clone, PartialEq)]
struct Mapping {
    player: String,
    title: String,
    /// baantijd (ms) = offset + beeldtijd (s) * 1000
    offset: f64,
}

#[derive(Debug, Clone, Copy)]
struct Hint {
    track: f64,
    at: Instant,
    paused: bool,
}

/// De baantijd van de leidende speler, gelezen uit zijn beeldtijd. Betrouwbaarder dan
/// `liveTimingClock`, die na een sprong op de oude tijd kan blijven hangen.
#[derive(Clone, Default)]
pub struct TrackHint(Arc<Mutex<Option<Hint>>>);

impl TrackHint {
    /// Baantijd nu (ms sinds 1970), of `None` als die niet (recent) bekend is.
    pub fn now(&self) -> Option<i64> {
        let hint = (*self.0.lock().unwrap_or_else(|e| e.into_inner()))?;
        let elapsed = hint.at.elapsed();
        if elapsed > Duration::from_secs(10) {
            return None;
        }
        let extra = if hint.paused { 0.0 } else { elapsed.as_secs_f64() * 1000.0 };
        Some((hint.track + extra) as i64)
    }
}

/// Klopt de klok met de hartslag uit de gegevens?
pub fn plausible(track_ms: i64, beat_ms: i64) -> bool {
    (-BEAT_BEFORE..=BEAT_AFTER).contains(&(track_ms - beat_ms))
}

/// Hartslag (ms sinds 1970) uit `{ f1LiveTimingState { Heartbeat } }`.
fn heartbeat(body: &Value) -> Option<i64> {
    let utc = body.pointer("/data/f1LiveTimingState/Heartbeat/Utc")?.as_str()?;
    Some((crate::crash::utc_seconds(utc)? * 1000.0) as i64)
}

struct Inner {
    status: SyncStatus,
    /// Beeldtijd (s) van de leidende speler vóór de eerste sprong.
    return_to: Option<(String, f64)>,
    mapping: Option<Mapping>,
    /// Laatste sprong door Companion.
    last_seek: Option<Instant>,
}

/// Gedeeld tussen de achtergrondtaak en de opdrachten uit de vensters.
#[derive(Clone)]
pub struct Syncer {
    url: String,
    http: reqwest::Client,
    timing: Timing,
    inner: Arc<Mutex<Inner>>,
    hint: Arc<Mutex<Option<Hint>>>,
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
                time: p
                    .pointer("/state/interpolatedCurrentTime")
                    .and_then(Value::as_f64)
                    .or_else(|| p.pointer("/state/currentTime").and_then(Value::as_f64)),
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
                mapping: None,
                last_seek: None,
            })),
            hint: Arc::default(),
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
        drop(inner);
        self.update_hint(&players);
        Ok((players, clock))
    }

    /// Werkt de baantijd bij die de andere onderdelen (momenten, crashes) gebruiken.
    fn update_hint(&self, players: &[Player]) {
        let mapping = self.inner().mapping.clone();
        let hint = self.seek_lead(players).and_then(|lead| {
            let m = mapping.filter(|m| m.player == lead.id && m.title == lead.title)?;
            Some(Hint { track: m.offset + lead.time? * 1000.0, at: Instant::now(), paused: lead.paused })
        });
        *self.hint.lock().unwrap_or_else(|e| e.into_inner()) = hint;
    }

    /// Baantijd volgens de leidende speler, voor de rest van de app.
    pub fn track_hint(&self) -> TrackHint {
        TrackHint(self.hint.clone())
    }

    fn lead_of<'a>(&self, players: &'a [Player]) -> Option<&'a Player> {
        let wanted = normalise(&self.inner().status.lead);
        players.iter().find(|p| normalise(&p.title) == wanted)
    }

    /// De speler die springt: de gekozen leider, anders de internationale feed of het eerste scherm.
    fn seek_lead<'a>(&self, players: &'a [Player]) -> Option<&'a Player> {
        self.lead_of(players)
            .or_else(|| players.iter().find(|p| normalise(&p.title) == "INTERNATIONAL"))
            .or_else(|| players.first())
    }

    async fn beat(&self) -> Option<i64> {
        self.post(json!({ "query": BEAT_QUERY })).await.ok().as_ref().and_then(heartbeat)
    }

    /// Is de verschuiving voor deze speler al bekend?
    fn mapped(&self, lead: &Player) -> Option<Mapping> {
        self.inner().mapping.clone().filter(|m| m.player == lead.id && m.title == lead.title)
    }

    /// Leert de verschuiving tussen beeld en baan, als de klok te vertrouwen is.
    ///
    /// Eén keer per speler: bij een opname is de verschuiving vast. Later opnieuw leren
    /// zou fout gaan als de live timing (nog) niet met het beeld meeloopt.
    fn learn(&self, lead: &Player, clock: &Value, beat: Option<i64>, now_ms: u64) {
        if self.mapped(lead).is_some() {
            return;
        }
        let (Some(time), Some(track)) = (lead.time, track_now(clock, now_ms)) else { return };
        if lead.live || lead.paused || clock.get("paused").and_then(Value::as_bool) != Some(false) {
            return;
        }
        let mut inner = self.inner();
        let trusted = match beat {
            Some(b) => plausible(track, b),
            // Zonder hartslag alleen zolang Companion nog niet heeft gesprongen.
            None => inner.last_seek.is_none(),
        };
        if !trusted || inner.last_seek.is_some_and(|t| t.elapsed() < QUIET_AFTER_SEEK) {
            return;
        }
        inner.mapping = Some(Mapping { player: lead.id.clone(), title: lead.title.clone(), offset: track as f64 - time * 1000.0 });
        drop(inner);
        self.update_hint(std::slice::from_ref(lead));
    }

    /// Waar de leider nu is in baantijd (ms), zo betrouwbaar mogelijk.
    fn where_now(&self, lead: &Player, clock: &Value, beat: Option<i64>, now_ms: u64) -> Result<i64, String> {
        if let (Some(m), Some(time)) = (self.mapped(lead), lead.time) {
            return Ok((m.offset + time * 1000.0) as i64);
        }
        let clock_now = track_now(clock, now_ms);
        let clock_ok = match (clock_now, beat) {
            (Some(t), Some(b)) => plausible(t, b),
            (Some(_), None) => self.inner().last_seek.is_none(),
            (None, _) => false,
        };
        if let (true, Some(t)) = (clock_ok, clock_now) {
            if let Some(time) = lead.time {
                self.inner().mapping =
                    Some(Mapping { player: lead.id.clone(), title: lead.title.clone(), offset: t as f64 - time * 1000.0 });
            }
            return Ok(t);
        }
        match beat {
            Some(b) => Ok(b + BEAT_MIDDLE),
            None => clock_now.ok_or_else(|| "noClock".to_string()),
        }
    }

    /// Wacht tot de leider na een sprong op `expected` (s) staat en weer loopt.
    async fn wait_for_video(&self, lead_id: &str, expected: Option<f64>) {
        let Some(expected) = expected else {
            tokio::time::sleep(self.timing.after_seek).await;
            return;
        };
        let deadline = Instant::now() + self.timing.video_max;
        let mut last: Option<f64> = None;
        tokio::time::sleep(self.timing.after_seek).await;
        while Instant::now() < deadline {
            if let Ok(body) = self.post(json!({ "query": QUERY })).await
                && let Some(p) = parse_players(&body).into_iter().find(|p| p.id == lead_id)
                && let Some(t) = p.time
            {
                // Er, en loopt weer (of staat op pauze): het beeld is geladen.
                let arrived = (t - expected).abs() <= ARRIVED_S;
                let running = p.paused || last.is_some_and(|l| t > l);
                if arrived && running {
                    return;
                }
                last = Some(t);
            }
            tokio::time::sleep(self.timing.poll).await;
        }
        eprintln!("[companion] the video did not settle after the jump; syncing anyway");
    }

    /// Volgt de live timing de leider? `None` als dat niet te zien is.
    async fn timing_follows(&self, lead: &Player) -> Option<bool> {
        let (players, clock) = self.look().await.ok()?;
        let now = players.iter().find(|p| p.id == lead.id)?;
        let mapped = (self.mapped(now)?.offset + now.time? * 1000.0) as i64;
        let clock = track_now(&clock, epoch_ms())?;
        Some((clock - mapped).abs() <= FOLLOW_MS)
    }

    /// Zet de andere schermen gelijk na een sprong, en herhaalt dat tot de live
    /// timing meeloopt (na een grote sprong mist de eerste keer soms).
    async fn sync_after_seek(&self, lead: &Player) -> Result<(), String> {
        let mut result = Ok(());
        for attempt in 1..=SYNC_TRIES {
            result = self.sync_to(&lead.id).await;
            tokio::time::sleep(self.timing.after_sync).await;
            match self.timing_follows(lead).await {
                Some(false) if attempt < SYNC_TRIES => {
                    eprintln!("[companion] live timing did not follow the jump (try {attempt}); syncing again");
                }
                _ => break,
            }
        }
        result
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
        let lead = self.seek_lead(&players).ok_or("noPlayers")?.clone();
        if lead.live {
            return Err("live".to_string());
        }
        let seconds = match target_ms {
            Some(target) => {
                let beat = self.beat().await;
                let now = self.where_now(&lead, &clock, beat, epoch_ms())?;
                (target - now) as f64 / 1000.0
            }
            None => {
                let (player, time) = self.inner().return_to.clone().ok_or("noReturn")?;
                let now = lead.time.ok_or("noClock")?;
                if player != lead.id {
                    return Err("noReturn".to_string());
                }
                time - now
            }
        };
        let query = "mutation Seek($id: ID!, $relative: Float) { playerSeekTo(id: $id, relative: $relative) }";
        self.post(json!({ "query": query, "variables": { "id": lead.id, "relative": seconds } })).await?;
        {
            let mut inner = self.inner();
            inner.last_seek = Some(Instant::now());
            *self.hint.lock().unwrap_or_else(|e| e.into_inner()) = None;
            if from_return {
                inner.return_to = None;
            } else if inner.return_to.is_none() {
                inner.return_to = lead.time.map(|t| (lead.id.clone(), t));
            }
            inner.status.can_return = inner.return_to.is_some();
        }
        if players.len() > 1 {
            self.wait_for_video(&lead.id, lead.time.map(|t| (t + seconds).max(0.0))).await;
            self.sync_after_seek(&lead).await?;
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
            if let Ok((players, clock)) = &looked
                && let Some(lead) = self.seek_lead(players)
                && lead.time.is_some()
                && !lead.live
            {
                let beat = self.beat().await;
                self.learn(lead, clock, beat, epoch_ms());
            }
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
