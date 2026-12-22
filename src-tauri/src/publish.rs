//! De laatst bekende toestand, en het bijwerken van de vensters. Een venster krijgt alleen
//! een event als er echt iets veranderd is.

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

/// Waar events naartoe gaan (in de app: de vensters).
pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: &str, payload: Value);
}

/// Laatst bekende toestand, zodat een nieuw venster direct iets kan tonen.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    pub connection: Option<ConnectionState>,
    pub snapshot: Option<Snapshot>,
    pub sectors: Option<SectorOverview>,
    pub crashes: Vec<CrashAlert>,
    /// Resterende sessietijd in seconden.
    pub remaining: Option<u32>,
    /// F1-sleutel van de baan van de laatst geziene sessie (voor de regenradar).
    /// Blijft staan als de sessie stopt: het weer is er dan nog steeds.
    pub circuit: Option<u32>,
    /// Vorm van de baan van deze sessie (sectorvenster); `None` als die onbekend is.
    pub track_shape: Option<TrackShape>,
    /// Waar de auto's zijn; alleen zolang het sectorvenster erom vraagt (`positions`).
    pub positions: Option<CarPositions>,
    pub field: Option<Field>,
    pub moments: Vec<Moment>,
    /// Alleen tijdens de kwalificatie.
    pub quali: Option<Quali>,
    pub pits: Option<PitBoard>,
    /// Bandenslijtage per coureur (venster "Tyre wear" en "My driver").
    pub tyres: Option<TyreBoard>,
    /// Long runs uit de trainingen en bandensets van het weekend (venster "Long runs" en "My driver").
    pub weekend: Option<WeekendBoard>,
    /// Soort sessie (voor het automatisch openen van een vensterprofiel). Blijft staan
    /// als de sessie stopt, zodat het profiel niet opnieuw opent bij dezelfde sessie.
    pub session_type: Option<SessionType>,
    /// Onderdelen die MultiViewer niet (meer) zoals verwacht levert; zie `contract`.
    pub data_issues: Vec<Issue>,
}

pub type SharedState = Arc<Mutex<Shared>>;

fn to_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Houdt `Shared` bij en vertelt de vensters wat er verandert.
pub struct Publisher<S> {
    sink: S,
    shared: SharedState,
}

impl<S: EventSink> Publisher<S> {
    pub fn new(sink: S, shared: SharedState) -> Self {
        Publisher { sink, shared }
    }

    /// Bewaart een nieuwe waarde en verstuurt hem. Is hij gelijk aan de vorige, dan
    /// gebeurt er niets. Geeft true terug als er iets veranderde.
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

    /// Een los bericht, dat niet bij de toestand hoort.
    pub fn send<T: Serialize>(&self, event: &str, value: &T) {
        self.sink.emit(event, to_json(value));
    }

    pub fn connection(&self, connection: ConnectionState) -> bool {
        self.set("connection", |s| &mut s.connection, Some(connection))
    }

    /// Is MultiViewer bij de laatste meting bereikt (met of zonder sessie)?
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

    /// A new window reads these names in `live.svelte.ts` (type `Shared`). A name that
    /// differs there is silently missing: the setup then never opened by itself (14 Dec).
    #[test]
    fn the_shared_state_reaches_new_windows_under_camel_case_names() {
        let shared = Shared {
            session_type: Some(SessionType { kind: "race", id: "1|x|race|Race".into() }),
            ..Shared::default()
        };
        let value = to_json(&shared);
        let mut keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["circuit", "connection", "crashes", "dataIssues", "field", "moments",
                          "pits", "positions", "quali", "remaining", "sectors", "sessionType", "snapshot",
                          "trackShape", "tyres", "weekend"]);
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
