//! Pure logic without Tauri or the network: reads MultiViewer data and works out the state.
//! This means everything here can be checked with `cargo test`.
//!
//! One file per subject; the rest of the app uses the names from here:
//! - `state`: the track, the session and the connection.
//! - `messages`: reading the messages from Race Control.
//! - `kinds`: which kind of message it is, and whether the window shows it.
//! - `display`: the messages for the window, with drivers, and which ones are new.
//! - `sectors`: in which sectors a flag is waving, according to those messages.
//! - `clock`: how much session time is left.
//! - `circuit`: which circuit it is, and how many sectors it has.

mod circuit;
mod clock;
mod display;
mod kinds;
mod messages;
mod sectors;
mod state;

pub use circuit::{CircuitRef, circuit_ref, marshal_sector_count};
pub(crate) use clock::as_millis;
pub use clock::session_remaining;
pub use display::{DisplayMessage, DriverTag, MAX_NEW_AT_ONCE, MessageTracker, displayable_messages, drivers_in};
pub use kinds::{MessageKind, classify};
pub use messages::{RaceControlMessage, latest_message, messages, parse_message_item};
pub use sectors::{FlaggedSector, SectorFlag, SectorOverview, sector_overview};
pub use state::{ConnectionState, Snapshot, TrackState, backoff, parse_snapshot, safety_car_in_this_lap};

use serde_json::Value;
#[cfg(test)]
use serde_json::json;

fn as_u32(value: Option<&Value>) -> Option<u32> {
    value.and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

fn as_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_string)
}

// Messages in the form in which MultiViewer gives them; the moments are made up.
#[cfg(test)]
fn sample_messages() -> Value {
    json!({ "RaceControlMessages": { "Messages": [
        { "Utc": "2026-08-23T12:10:00", "Lap": 1, "Category": "Other",
          "Message": "AWNINGS MAY BE USED", "SubCategory": "AwningsAllowed" },
        { "Utc": "2026-08-23T12:20:00", "Lap": 1, "Category": "Flag", "Flag": "YELLOW",
          "Scope": "Sector", "Sector": 14, "Message": "YELLOW IN TRACK SECTOR 14" },
        { "Utc": "2026-08-23T12:20:20", "Lap": 1, "Category": "Flag", "Flag": "DOUBLE YELLOW",
          "Scope": "Sector", "Sector": 7, "Message": "DOUBLE YELLOW IN TRACK SECTOR 7" }
    ] } })
}
