//! The last known state, and updating the windows. A window only gets an event if something
//! has really changed.

use crate::circuits::TrackShape;
use crate::contract::Issue;
use crate::crash::CrashAlert;
use crate::model::{ConnectionState, SectorOverview, Snapshot};
use crate::pits::PitBoard;
use crate::positions::CarPositions;
use crate::profiles::SessionType;
use crate::quali::Quali;
use crate::timing::{Field, Moment};
use crate::tyres::TyreBoard;
use crate::weekend::WeekendBoard;
use serde::Serialize;
use serde_json::Value;
use std::sync::{Arc, Mutex};

/// Where events go (in the app: the windows).
pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: &str, payload: Value);
}

/// Last known state, so that a new window can show something immediately.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    pub connection: Option<ConnectionState>,
    pub snapshot: Option<Snapshot>,
    pub sectors: Option<SectorOverview>,
    pub crashes: Vec<CrashAlert>,
    /// Remaining session time in seconds.
    pub remaining: Option<u32>,
    /// F1 key of the circuit of the last session seen (for the rain radar). Stays when the
    /// session stops: the weather is still there then.
    pub circuit: Option<u32>,
    /// Shape of the circuit of this session (sector window); `None` if it is unknown.
    pub track_shape: Option<TrackShape>,
    /// Where the cars are; only as long as the sector window asks for it (`positions`).
    pub positions: Option<CarPositions>,
    pub field: Option<Field>,
    pub moments: Vec<Moment>,
    /// During qualifying, and in practice for the Potential window (`practice`).
    pub quali: Option<Quali>,
    pub pits: Option<PitBoard>,
    /// Tyre wear per driver (window "Tyre wear" and "My driver").
    pub tyres: Option<TyreBoard>,
    /// Long runs from practice and sets of tyres of the weekend (window "Long runs" and "My
    /// driver").
    pub weekend: Option<WeekendBoard>,
    /// Kind of session (for opening a setup automatically). Stays when the session stops, so
    /// that the setup does not open again for the same session.
    pub session_type: Option<SessionType>,
    /// Parts that MultiViewer does not deliver as expected (any more); see `contract`.
    pub data_issues: Vec<Issue>,
    /// Racing number of the driver you clicked (`clicked`), until the next session.
    pub clicked: Option<String>,
}

pub type SharedState = Arc<Mutex<Shared>>;

fn to_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Keeps `Shared` up to date and tells the windows what changes.
pub struct Publisher<S> {
    sink: S,
    shared: SharedState,
}

impl<S: EventSink> Publisher<S> {
    pub fn new(sink: S, shared: SharedState) -> Self {
        Publisher { sink, shared }
    }

    /// Stores a new value and sends it. If it is equal to the previous one, nothing happens.
    /// Returns true if something changed.
    pub fn set<T, V>(&self, event: &str, part: impl FnOnce(&mut Shared) -> &mut T, value: V) -> bool
    where
        T: PartialEq<V>,
        V: Serialize + Into<T>,
    {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let known = part(&mut shared);
        if *known == value {
            return false;
        }
        self.sink.emit(event, to_json(&value));
        *known = value.into();
        true
    }

    /// A separate message that is not part of the state.
    pub fn send<T: Serialize>(&self, event: &str, value: &T) {
        self.sink.emit(event, to_json(value));
    }

    pub fn connection(&self, connection: ConnectionState) -> bool {
        self.set("connection", |s| &mut s.connection, Some(connection))
    }

    /// Was MultiViewer reached at the last measurement (with or without a session)?
    pub fn was_reached(&self) -> bool {
        matches!(
            self.shared.lock().unwrap_or_else(|e| e.into_inner()).connection,
            Some(ConnectionState::Connected | ConnectionState::WaitingForSession)
        )
    }

    pub fn crashes(&self, crashes: Vec<CrashAlert>) {
        self.set("crashes", |s| &mut s.crashes, crashes);
    }

    pub fn remaining(&self, remaining: Option<u32>) {
        self.set("remaining", |s| &mut s.remaining, remaining);
    }

    /// The kind of session. Another session has other drivers, so nobody is clicked any more.
    pub fn session_type(&self, session: SessionType) {
        if self.set("sessionType", |s| &mut s.session_type, Some(session)) {
            self.set("clicked", |s| &mut s.clicked, None);
        }
    }

    pub fn data_issues(&self, issues: Vec<Issue>) {
        let log = (!issues.is_empty()).then(|| format!("{issues:?}"));
        if self.set("dataIssues", |s| &mut s.data_issues, issues)
            && let Some(log) = log
        {
            eprintln!("[companion] MultiViewer data not as expected: {log}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::SetupKind;

    /// A new window reads these names in `live.svelte.ts` (type `Shared`). A name that
    /// differs there is silently missing: the setup then never opened by itself (14 Dec).
    #[test]
    fn the_shared_state_reaches_new_windows_under_camel_case_names() {
        let shared = Shared {
            session_type: Some(SessionType { kind: SetupKind::Race, id: "1|x|race|Race".into() }),
            ..Shared::default()
        };
        let value = to_json(&shared);
        let mut keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "circuit",
                "clicked",
                "connection",
                "crashes",
                "dataIssues",
                "field",
                "moments",
                "pits",
                "positions",
                "quali",
                "remaining",
                "sectors",
                "sessionType",
                "snapshot",
                "trackShape",
                "tyres",
                "weekend"
            ]
        );
        assert_eq!(value["sessionType"]["kind"], "race");
        let page = include_str!("../../src/lib/live.svelte.ts");
        for key in keys {
            assert!(page.contains(&format!("current.{key}")), "live.svelte.ts never reads current.{key}");
        }
    }

    #[derive(Default)]
    struct Events(Mutex<Vec<(String, Value)>>);

    impl EventSink for Events {
        fn emit(&self, event: &str, payload: Value) {
            self.0.lock().unwrap().push((event.to_string(), payload));
        }
    }

    #[test]
    fn the_clicked_driver_lasts_until_the_next_session() {
        let out = Publisher::new(Events::default(), SharedState::default());
        let clicked = || out.shared.lock().unwrap().clicked.clone();
        let race = |id: &str| SessionType { kind: SetupKind::Race, id: id.into() };
        out.session_type(race("1"));
        out.set("clicked", |s| &mut s.clicked, Some("16".to_string()));
        out.session_type(race("1"));
        assert_eq!(clicked().as_deref(), Some("16"));
        out.session_type(race("2"));
        assert_eq!(clicked(), None);
    }

    #[test]
    fn windows_only_hear_about_changes() {
        let out = Publisher::new(Events::default(), SharedState::default());
        out.remaining(None);
        assert!(out.connection(ConnectionState::Connected));
        assert!(!out.connection(ConnectionState::Connected));
        out.remaining(Some(60));
        out.remaining(Some(60));
        out.remaining(None);
        let seen: Vec<String> = out.sink.0.lock().unwrap().iter().map(|(e, v)| format!("{e} {v}")).collect();
        assert_eq!(seen, ["connection {\"kind\":\"connected\"}", "remaining 60", "remaining null"]);
        assert!(out.was_reached());
        assert_eq!(out.shared.lock().unwrap().remaining, None);
    }
}
