//! "Stepping away": one key (or button) marks the moment you walk away, the same key
//! when you return closes the period. The windows then show what happened between those
//! two moments (overtakes, stops, penalties, places gained and lost).
//!
//! The time is the track time shown, not the Mac's clock: in a replay or with a
//! delay the period then matches what you saw on screen.

use crate::pits::PitStop;
use crate::timing::{Field, Moment};
use serde::Serialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum AwayState {
    /// Never marked yet (or a new session).
    #[default]
    Off,
    /// Walked away, not back yet.
    Away,
    /// Back: the period `since`..`until` is fixed.
    Back,
}

/// A car's place at the moment of leaving or returning.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub number: String,
    pub tla: String,
    pub colour: String,
    pub position: u32,
    pub out: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AwayStatus {
    pub state: AwayState,
    /// Track time (ms since 1970) when leaving.
    pub since: Option<i64>,
    pub since_lap: Option<u32>,
    /// Track time when returning.
    pub until: Option<i64>,
    pub until_lap: Option<u32>,
    /// Clock of the Mac when leaving (ms since 1970), for "away at 21:42".
    pub marked_at: Option<i64>,
    /// Clock of the Mac when returning.
    pub back_at: Option<i64>,
    pub before: Vec<Place>,
    pub after: Vec<Place>,
    /// The moments (messages, stationary cars, overtakes) from the period, recorded
    /// on return: that way they stay in the list when you rewind to one of them.
    pub moments: Vec<Moment>,
    /// All pit stops up to the return; the windows pick those from the period.
    pub stops: Vec<PitStop>,
}

/// What is known on return.
#[derive(Default)]
pub struct Seen<'a> {
    pub field: Option<&'a Field>,
    pub moments: &'a [Moment],
    pub stops: &'a [PitStop],
}

fn places(field: Option<&Field>) -> Vec<Place> {
    field
        .map(|f| {
            f.cars
                .iter()
                .map(|c| Place {
                    number: c.number.clone(),
                    tla: c.tla.clone(),
                    colour: c.colour.clone(),
                    position: c.position,
                    out: c.out,
                })
                .collect()
        })
        .unwrap_or_default()
}

impl AwayStatus {
    /// Away → back, or (off or back) → away. `track`: track time shown; `wall`: clock of the Mac.
    pub fn toggled(&self, track: i64, wall: i64, seen: Seen<'_>) -> AwayStatus {
        let field = seen.field;
        let lap = field.and_then(|f| f.lap);
        match self.state {
            AwayState::Away => {
                // Rewound while you were away: then nothing was missed.
                let since = self.since.unwrap_or(track);
                let until = track.max(since);
                AwayStatus {
                    state: AwayState::Back,
                    until: Some(until),
                    until_lap: lap,
                    back_at: Some(wall),
                    after: places(field),
                    moments: seen.moments.iter().filter(|m| m.at >= since && m.at <= until).cloned().collect(),
                    stops: seen.stops.to_vec(),
                    ..self.clone()
                }
            }
            AwayState::Off | AwayState::Back => AwayStatus {
                state: AwayState::Away,
                since: Some(track),
                since_lap: lap,
                marked_at: Some(wall),
                before: places(field),
                ..AwayStatus::default()
            },
        }
    }
}

/// The last track time shown, kept up to date by the connection to MultiViewer (0 = unknown).
static LAST_TRACK: AtomicI64 = AtomicI64::new(0);

pub fn note_track(track: Option<i64>) {
    if let Some(t) = track {
        LAST_TRACK.store(t, Ordering::Relaxed);
    }
}

pub fn last_track() -> Option<i64> {
    match LAST_TRACK.load(Ordering::Relaxed) {
        0 => None,
        t => Some(t),
    }
}

#[derive(Default)]
pub struct Away(Mutex<Marked>);

#[derive(Default)]
struct Marked {
    status: AwayStatus,
    /// The session MultiViewer shows (`SessionType::id`).
    session: Option<String>,
}

impl Away {
    pub fn status(&self) -> AwayStatus {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).status.clone()
    }

    pub fn toggle(&self, track: i64, wall: i64, seen: Seen<'_>) -> AwayStatus {
        let mut marked = self.0.lock().unwrap_or_else(|e| e.into_inner());
        marked.status = marked.status.toggled(track, wall, seen);
        marked.status.clone()
    }

    /// Which session is on now. Another one than before starts over: gives the new status if
    /// that changed something.
    pub fn follow(&self, session: Option<&str>) -> Option<AwayStatus> {
        let session = session?;
        let mut marked = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let before = marked.session.replace(session.to_string());
        if before.is_none_or(|b| b == session) || marked.status.state == AwayState::Off {
            return None;
        }
        marked.status = AwayStatus::default();
        Some(marked.status.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing::{Car, MomentTag};

    fn moment(id: &str, at: i64) -> Moment {
        Moment {
            id: id.into(),
            at,
            lap: None,
            tag: MomentTag::Flag,
            text: String::new(),
            detected: false,
            drivers: Vec::new(),
            position: None,
        }
    }

    fn field(lap: u32, order: &[&str]) -> Field {
        Field {
            race: true,
            lap: Some(lap),
            total_laps: Some(50),
            cars: order
                .iter()
                .enumerate()
                .map(|(i, n)| Car {
                    number: (*n).into(),
                    tla: format!("T{n}"),
                    name: String::new(),
                    team: String::new(),
                    colour: "#fff".into(),
                    position: i as u32 + 1,
                    gap: None,
                    laps: lap,
                    in_pit: false,
                    out: false,
                    stopped: false,
                    compound: String::new(),
                    tyre_age: None,
                    last_lap: None,
                    sectors: Vec::new(),
                    sector_raw: Default::default(),
                    gap_to_leader: None,
                    history: Vec::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn away_then_back_fixes_the_period_and_both_orders() {
        let away = Away::default();
        let f31 = field(31, &["1", "4"]);
        let s = away.toggle(1_000, 50, Seen { field: Some(&f31), ..Seen::default() });
        assert_eq!(s.state, AwayState::Away);
        assert_eq!((s.since, s.since_lap, s.marked_at), (Some(1_000), Some(31), Some(50)));
        assert_eq!(s.before[1].number, "4");
        let f38 = field(38, &["4", "1"]);
        let moments = [moment("early", 500), moment("in", 4_000), moment("late", 9_500)];
        let s = away.toggle(9_000, 60, Seen { field: Some(&f38), moments: &moments, stops: &[] });
        assert_eq!(s.moments.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["in"]);
        assert_eq!(s.state, AwayState::Back);
        assert_eq!((s.since, s.until, s.until_lap, s.back_at), (Some(1_000), Some(9_000), Some(38), Some(60)));
        assert_eq!(s.before[0].number, "1");
        assert_eq!(s.after[0].number, "4");
        // Once more: a new period, the old one is gone.
        let s = away.toggle(10_000, 70, Seen::default());
        assert_eq!(s.state, AwayState::Away);
        assert_eq!(s.until, None);
        assert!(s.after.is_empty() && s.before.is_empty() && s.moments.is_empty());
    }

    #[test]
    fn rewinding_while_away_gives_an_empty_period() {
        let s = AwayStatus::default().toggled(5_000, 0, Seen::default()).toggled(2_000, 0, Seen::default());
        assert_eq!((s.since, s.until), (Some(5_000), Some(5_000)));
    }

    #[test]
    fn the_status_reaches_the_windows_in_camel_case() {
        let f = field(3, &["1"]);
        let s = AwayStatus::default().toggled(1, 2, Seen { field: Some(&f), ..Seen::default() });
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["state"], "away");
        assert_eq!(v["sinceLap"], 3);
        assert_eq!(v["markedAt"], 2);
        assert_eq!(v["before"][0]["position"], 1);
    }

    #[test]
    fn another_session_starts_over() {
        let away = Away::default();
        // Marked before the first session was on: that one is the one you walk away from.
        away.toggle(1_000, 0, Seen::default());
        assert_eq!(away.follow(Some("quali")), None);
        assert_eq!(away.follow(Some("quali")), None);
        assert_eq!(away.status().state, AwayState::Away);
        assert_eq!(away.follow(Some("race")), Some(AwayStatus::default()));
        assert_eq!(away.status().state, AwayState::Off);
        assert_eq!(away.follow(Some("quali")), None, "nothing to change");
    }
}
