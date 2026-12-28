//! Everything that Companion remembers during a session, and what happens to it at every
//! measurement.

use crate::circuits::Circuits;
use crate::common::epoch_ms;
use crate::crash::{CrashAlert, CrashConfig, CrashDetector};
use crate::lap_archive::LapArchive;
use crate::lap_delta::LapDelta;
use crate::lap_estimate;
use crate::laps::LapMemory;
use crate::model::{
    ConnectionState, MessageTracker, Snapshot, TrackState, circuit_ref, displayable_messages, sector_overview,
    session_remaining,
};
use crate::multiviewer::MultiViewer;
use crate::openf1::{self, OpenF1};
use crate::passes::PassTracker;
use crate::pit_topics::PitTopics;
use crate::pits::PitLog;
use crate::positions::{self, Positions};
use crate::profiles::session_type;
use crate::publish::{EventSink, Publisher};
use crate::quali::{self, Quali, QualiTracker};
use crate::sync::{TrackHint, track_now};
use crate::timing::{Field, LapTracker, MomentLog, parse_field};
use crate::tyres;
use crate::weekend::{self, WeekendBoard};
use crate::weekend_fetch::{self, SharedWeekend};
use serde_json::Value;
use std::time::{Duration, Instant};

/// The field goes to the windows at most this often (gaps change all the time): every second
/// measurement. Slightly less than 2 x 250 ms, otherwise, when a measurement comes a fraction
/// too early, it waits for the third.
const FIELD_EVERY: Duration = Duration::from_millis(440);

/// Why (part of) the memory starts again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reset {
    /// Measurements are missing: only the crash detection, with the positions, starts again.
    Gap,
    /// Nobody needed the speeds of the cars for a while, and now someone does. As with a jump:
    /// a car that already stands still is no news.
    Unwatched,
    /// MultiViewer no longer shows a session.
    NoSession,
    /// Companion jumped to another moment in the video.
    Jump,
}

pub struct Session {
    started_at: Instant,
    hint: Option<TrackHint>,
    /// Number of jumps by Companion that have already been processed.
    jumps_seen: u64,
    circuits: Circuits,
    archive: LapArchive,
    weekend: SharedWeekend,
    /// Laps of this session; stays after jumps in time (see `laps`).
    lap_memory: LapMemory,
    /// Stays even without a session: for the same session the list is still valid.
    moments: MomentLog,
    pit_topics: PitTopics,
    positions: Positions,
    detector: CrashDetector,
    messages: MessageTracker,
    laps: LapTracker,
    passes: PassTracker,
    quali: QualiTracker,
    lap_delta: LapDelta,
    pit_log: PitLog,
    field_sent: Option<Instant>,
    pits_sent: Option<Instant>,
}

impl Session {
    pub fn new(crash_config: CrashConfig, circuits: Circuits, hint: Option<TrackHint>) -> Self {
        Session {
            started_at: Instant::now(),
            jumps_seen: hint.as_ref().map_or(0, TrackHint::jumps),
            hint,
            circuits,
            archive: LapArchive::new(OpenF1::shared()),
            weekend: SharedWeekend::default(),
            lap_memory: LapMemory::default(),
            moments: MomentLog::default(),
            pit_topics: PitTopics::default(),
            positions: Positions::default(),
            detector: CrashDetector::new(crash_config),
            messages: MessageTracker::default(),
            laps: LapTracker::default(),
            passes: PassTracker::default(),
            quali: QualiTracker::default(),
            lap_delta: LapDelta::default(),
            pit_log: PitLog::default(),
            field_sent: None,
            pits_sent: None,
        }
    }

    /// The only place where the memory starts again.
    pub fn reset(&mut self, why: Reset) {
        self.positions.reset();
        self.lap_delta.interrupt();
        match why {
            Reset::Gap | Reset::NoSession => self.detector.reset(),
            Reset::Unwatched | Reset::Jump => self.detector.reset_unseen(),
        }
        if matches!(why, Reset::Gap | Reset::Unwatched) {
            return;
        }
        // After this, the race control message window does not show old messages again.
        self.messages.reset();
        self.laps.reset();
        self.passes.reset();
        self.quali.reset();
        if why == Reset::Jump {
            self.pit_log.reset();
            // The windows get to see the new moment immediately.
            self.field_sent = None;
            self.pits_sent = None;
        }
    }

    /// MultiViewer answers, but shows no (usable) session.
    pub fn lost<S: EventSink>(&mut self, state: &Value, out: &Publisher<S>) {
        // Log what MultiViewer really answered, once per change.
        if out.connection(ConnectionState::WaitingForSession) {
            let short: String = state.to_string().chars().take(300).collect();
            eprintln!("[companion] no usable session data; MultiViewer returned: {short}");
        }
        self.reset(Reset::NoSession);
        out.set("snapshot", |s| &mut s.snapshot, None);
        out.set("sectors", |s| &mut s.sectors, None);
        out.set("positions", |s| &mut s.positions, None);
        out.remaining(None);
        out.crashes(Vec::new());
        out.set("field", |s| &mut s.field, None);
        out.set("tyres", |s| &mut s.tyres, None);
        out.set("weekend", |s| &mut s.weekend, None);
        out.set("quali", |s| &mut s.quali, None);
        out.set("pits", |s| &mut s.pits, None);
    }

    /// Processes one measurement and updates the windows. `active`: an overlay is visible;
    /// `cars`: the measurement has `CarData`, for an overlay or for the lights.
    pub async fn update<S: EventSink>(
        &mut self,
        mut state: Value,
        snapshot: Snapshot,
        out: &Publisher<S>,
        mv: &MultiViewer,
        active: bool,
        cars: bool,
    ) {
        let track_state = snapshot.track;
        let neutralised = matches!(
            track_state,
            TrackState::SafetyCar | TrackState::Red | TrackState::VirtualSafetyCar | TrackState::VirtualSafetyCarEnding
        );
        let underway = snapshot.underway();
        out.connection(ConnectionState::Connected);
        out.set("snapshot", |s| &mut s.snapshot, Some(snapshot));
        self.follow_jumps(out);
        // Each new message goes to the race control window separately.
        for message in self.messages.update(&displayable_messages(&state)) {
            out.send("raceControl", &message);
        }
        self.update_circuit(&state, out);
        if let Some(session) = session_type(&state) {
            out.session_type(session);
        }
        // Only if someone uses them.
        if cars {
            let timing = positions::timing() && quali::is_qualifying(&state);
            let positions = self.positions.fetch(mv, timing || positions::wanted()).await;
            if let Some(newest) = positions.last() {
                self.detector.note_positions(newest);
            }
            if timing {
                self.lap_delta.note(&positions);
            }
        }
        let on_map = self.positions.latest().filter(|_| cars && positions::wanted()).cloned();
        out.set("positions", |s| &mut s.positions, on_map);
        out.remaining(session_remaining(&state, epoch_ms()));
        // Without `CarData` no crash detection.
        let now_ms = self.started_at.elapsed().as_millis() as u64;
        let crashes = if cars { self.detector.update(&state, now_ms) } else { Vec::new() };

        let mut field = parse_field(&state);
        for car in &mut field.cars {
            car.stopped = cars && self.detector.is_standing(&car.number);
        }
        self.laps.update(&mut field, neutralised);
        let track = self.track_time(&state);
        self.lap_memory.update(&state, track_state, track);
        self.archive.fill(&state, &mut self.lap_memory, active);
        crate::away::note_track(track);
        let overtakes = self.passes.update(&field, underway, neutralised, track);
        // Every measurement, because the knockout board tracker must see every sector time.
        let mut quali = self.quali.update(&state, track);
        if let Some(quali) = quali.as_mut().filter(|q| !q.practice) {
            self.lap_delta.update(self.quali.session(), quali);
        }
        crate::lap_log::write(&self.quali.take_log());
        if due(self.field_sent) {
            let tyres = tyres::board(&state, &field, &self.lap_memory, tyres::FUEL_S_PER_LAP);
            out.set("tyres", |s| &mut s.tyres, Some(tyres));
            out.set("weekend", |s| &mut s.weekend, self.weekend_board(&state, &field, active));
            out.set("field", |s| &mut s.field, Some(field));
            if let Some(quali) = quali.as_mut() {
                self.estimate_laps(&state, quali);
            }
            out.set("quali", |s| &mut s.quali, quali);
            self.field_sent = Some(Instant::now());
        }

        self.moments.update(&state, &crashes, track);
        for pass in overtakes {
            self.moments.add(pass);
        }
        // Only up to the moment shown, so that scrubbing back is right.
        out.set("moments", |s| &mut s.moments, self.moments.visible(&state, track));
        if active {
            self.pit_topics.refresh(mv);
        }
        self.pit_topics.merge_into(&mut state);
        let pits = self.pit_log.update(&state, track, neutralised);
        if due(self.pits_sent) {
            out.set("pits", |s| &mut s.pits, Some(pits));
            self.pits_sent = Some(Instant::now());
        }
        out.crashes(crashes);
    }

    /// After a jump by Companion all windows start again.
    fn follow_jumps<S: EventSink>(&mut self, out: &Publisher<S>) {
        let jumps = self.hint.as_ref().map_or(0, TrackHint::jumps);
        if jumps != self.jumps_seen {
            self.jumps_seen = jumps;
            self.reset(Reset::Jump);
            out.crashes(Vec::<CrashAlert>::new());
        }
    }

    /// Which circuit it is and where flags are shown.
    fn update_circuit<S: EventSink>(&self, state: &Value, out: &Publisher<S>) {
        let mut overview = sector_overview(state);
        let circuit = circuit_ref(state);
        if let Some(circuit) = circuit {
            out.set("circuit", |s| &mut s.circuit, Some(circuit.key));
        }
        let known = circuit.and_then(|c| self.circuits.get(c)).map(|c| c.matching(overview.highest));
        overview.total = known.as_ref().map(|c| c.sectors);
        out.set("trackShape", |s| &mut s.track_shape, known.and_then(|c| c.shape));
        out.set("sectors", |s| &mut s.sectors, Some(overview));
    }

    /// The moment shown (ms since 1970). Preferably the leader's video time: the clock can
    /// get stuck after a jump.
    fn track_time(&self, state: &Value) -> Option<i64> {
        self.hint
            .as_ref()
            .and_then(TrackHint::now)
            .or_else(|| state.get("liveTimingClock").and_then(|c| track_now(c, epoch_ms())))
    }

    /// What the flying laps in qualifying should become, also from the last session before this one.
    /// Remembers this one for the next.
    fn estimate_laps(&self, state: &Value, quali: &mut Quali) {
        if let Some((meeting, key, _, Some(start_ms))) = session_keys(state) {
            weekend_fetch::watch(&self.weekend, meeting, key, start_ms, quali);
        }
        if quali.practice {
            return;
        }
        let known = self.weekend.lock().unwrap_or_else(|e| e.into_inner());
        let before = session_keys(state)
            .and_then(|(meeting, key, _, start_ms)| known.store.sectors_before(meeting, key, start_ms));
        lap_estimate::fill(quali, &self.lap_memory, before);
    }

    /// The weekend board: earlier sessions from the archive (which we fill in if needed), the
    /// current session from the lap memory.
    fn weekend_board(&self, state: &Value, field: &Field, active: bool) -> Option<WeekendBoard> {
        let (meeting, key, name, start_ms) = session_keys(state)?;
        let now_ms = epoch_ms() as i64;
        weekend_fetch::tick(&self.weekend, self.archive.source(), meeting, key, now_ms, active);
        let cars = field
            .cars
            .iter()
            .map(|c| weekend::NowCar {
                number: c.number.clone(),
                stints: crate::laps::stints(state, &c.number),
                in_pit: c.in_pit,
                driver: weekend::Driver {
                    tla: c.tla.clone(),
                    name: c.name.clone(),
                    team: c.team.clone(),
                    colour: c.colour.trim_start_matches('#').to_string(),
                },
            })
            .collect();
        let now = weekend::Now { meeting, key, name, start_ms, memory: &self.lap_memory, cars };
        let known = self.weekend.lock().unwrap_or_else(|e| e.into_inner());
        Some(weekend::board(&known.store, Some(&now), tyres::FUEL_S_PER_LAP, now_ms))
    }
}

/// Is it time to send something to the windows again?
fn due(sent: Option<Instant>) -> bool {
    sent.is_none_or(|at| at.elapsed() >= FIELD_EVERY)
}

/// Number of the weekend and of the session, name and start (ms, UTC) from `SessionInfo`.
fn session_keys(state: &Value) -> Option<(u64, u64, String, Option<i64>)> {
    let info = state.get("SessionInfo")?;
    let num = |v: Option<&Value>| match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    let meeting = num(info.pointer("/Meeting/Key"))?;
    let session = num(info.get("Key"))?;
    let name = info.get("Name").and_then(Value::as_str).unwrap_or("").to_string();
    let offset = info.get("GmtOffset").and_then(Value::as_str).unwrap_or("00:00:00");
    let start = info.get("StartDate").and_then(Value::as_str).and_then(|d| openf1::local_to_utc_ms(d, offset));
    Some((meeting, session, name, start))
}
