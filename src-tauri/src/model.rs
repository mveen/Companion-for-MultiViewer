//! Pure logic without Tauri or the network: reads MultiViewer data and works out the state.
//! This means everything here can be checked with `cargo test`.

use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// Track status as F1 sends it (codes 1, 2, 4, 5, 6, 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackState {
    AllClear,
    Yellow,
    SafetyCar,
    Red,
    VirtualSafetyCar,
    VirtualSafetyCarEnding,
    Unknown,
}

impl TrackState {
    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "1" => TrackState::AllClear,
            "2" => TrackState::Yellow,
            "4" => TrackState::SafetyCar,
            "5" => TrackState::Red,
            "6" => TrackState::VirtualSafetyCar,
            "7" => TrackState::VirtualSafetyCarEnding,
            _ => TrackState::Unknown,
        }
    }
}

/// What the window needs to show the track information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub track: TrackState,
    pub track_message: String,
    pub session: String,
    /// Safety Car, and Race Control reported "SAFETY CAR IN THIS LAP": it comes in this lap.
    /// F1's track status then still stays "4"; only the message says so.
    pub safety_car_ending: bool,
}

impl Snapshot {
    /// Whether racing is possible. In a race, F1 only sets the session status to "Started"
    /// when the lights go out: on the grid and on the formation lap it is "Inactive", during
    /// an interruption "Aborted". An unknown status counts as underway. Same rule as
    /// `isUnderway` in src/lib/race.ts.
    pub fn underway(&self) -> bool {
        !matches!(self.session.as_str(), "Inactive" | "Aborted")
    }
}

/// A message from Race Control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaceControlMessage {
    pub utc: String,
    pub lap: Option<u32>,
    pub category: String,
    pub sub_category: Option<String>,
    pub message: String,
    pub flag: Option<String>,
    pub scope: Option<String>,
    pub sector: Option<u32>,
}

/// Flag state of one track sector (marshal sector).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SectorFlag {
    Yellow,
    DoubleYellow,
    /// Slippery track ("TrackSurfaceSlippery").
    Slippery,
}

/// A sector where a flag is waving now. Sectors that are not in the list are clear.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlaggedSector {
    pub sector: u32,
    pub flag: SectorFlag,
}

/// Overview of all sectors, derived from the Race Control messages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectorOverview {
    /// Highest sector number that appeared in a message (even if it is clear again).
    pub highest: u32,
    /// Sectors with a flag, sorted by number in ascending order.
    pub flagged: Vec<FlaggedSector>,
    /// Number of marshal sectors of the circuit, from MultiViewer's circuit data. `None` as
    /// long as that has not arrived yet.
    pub total: Option<u32>,
}

/// Which circuit and which year the session has (key for the circuit data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CircuitRef {
    pub key: u32,
    pub year: u32,
}

/// Reads the circuit key and year from `SessionInfo`. `None` if either is missing.
pub fn circuit_ref(state: &Value) -> Option<CircuitRef> {
    let info = state.get("SessionInfo")?;
    let key = as_u32(info.pointer("/Meeting/Circuit/Key"))?;
    let date = info.get("StartDate").and_then(Value::as_str)?;
    let year: u32 = date.get(..4)?.parse().ok()?;
    if key == 0 || !(1950..=2100).contains(&year) {
        return None;
    }
    Some(CircuitRef { key, year })
}

/// Number of marshal sectors in the circuit data: the highest sector number. `None` for an
/// unusable answer (no list, no valid numbers).
pub fn marshal_sector_count(circuit: &Value) -> Option<u32> {
    let highest = circuit
        .get("marshalSectors")?
        .as_array()?
        .iter()
        .filter_map(|item| as_u32(item.get("number")))
        .max()?;
    (1..=200).contains(&highest).then_some(highest)
}

/// State of the connection to MultiViewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConnectionState {
    /// MultiViewer can be reached, but no live timing or replay is running yet.
    WaitingForSession,
    /// Data is being received.
    Connected,
    /// MultiViewer cannot be reached, or an error was received.
    Disconnected { reason: String },
}

fn code_of(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Reads the object `f1LiveTimingState`. Returns `None` if there is no session data.
pub fn parse_snapshot(state: &Value) -> Option<Snapshot> {
    let track = state.get("TrackStatus").filter(|v| !v.is_null());
    let session = state.get("SessionStatus").filter(|v| !v.is_null());
    if track.is_none() && session.is_none() {
        return None;
    }

    let track_state = track
        .and_then(|t| t.get("Status"))
        .and_then(code_of)
        .map(|code| TrackState::from_code(&code))
        .unwrap_or(TrackState::Unknown);
    let track_message = track
        .and_then(|t| t.get("Message"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let session_status = session
        .and_then(|s| s.get("Status"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let safety_car_ending = track_state == TrackState::SafetyCar && safety_car_in_this_lap(state);
    Some(Snapshot {
        track: track_state,
        track_message,
        session: session_status,
        safety_car_ending,
    })
}

/// Is the latest message about the (real) Safety Car "SAFETY CAR IN THIS LAP"? Messages about
/// the VSC do not count ("VIRTUAL SAFETY CAR …", since 2026 "VSC …").
pub fn safety_car_in_this_lap(state: &Value) -> bool {
    messages(state)
        .iter()
        .rev()
        .map(|m| m.message.to_uppercase())
        .find(|m| m.contains("SAFETY CAR") && !m.contains("VIRTUAL"))
        .is_some_and(|m| m.contains("IN THIS LAP"))
}

fn as_u32(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

fn as_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_string)
}

/// Reads one message. Without text it is not a usable message.
pub fn parse_message_item(item: &Value) -> Option<RaceControlMessage> {
    let message = item.get("Message").and_then(Value::as_str)?.trim();
    if message.is_empty() {
        return None;
    }
    Some(RaceControlMessage {
        utc: as_text(item.get("Utc")).unwrap_or_default(),
        lap: as_u32(item.get("Lap")),
        category: as_text(item.get("Category")).unwrap_or_default(),
        sub_category: as_text(item.get("SubCategory")),
        message: message.to_string(),
        flag: as_text(item.get("Flag")),
        scope: as_text(item.get("Scope")),
        sector: as_u32(item.get("Sector")),
    })
}

/// All usable messages from Race Control, oldest first. `Messages` is a list, but the raw F1
/// feed uses an object with digits as keys; both are read.
pub fn messages(state: &Value) -> Vec<RaceControlMessage> {
    let Some(messages) = state
        .get("RaceControlMessages")
        .and_then(|m| m.get("Messages"))
    else {
        return Vec::new();
    };
    match messages {
        Value::Array(items) => items.iter().filter_map(parse_message_item).collect(),
        Value::Object(map) => {
            let mut numbered: Vec<(u64, &Value)> = map
                .iter()
                .filter_map(|(key, value)| key.parse::<u64>().ok().map(|index| (index, value)))
                .collect();
            numbered.sort_by_key(|(index, _)| *index);
            numbered
                .into_iter()
                .filter_map(|(_, value)| parse_message_item(value))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The most recent message from Race Control.
pub fn latest_message(state: &Value) -> Option<RaceControlMessage> {
    messages(state).pop()
}

/// Works out for each sector whether a flag is waving, by playing the messages from old to
/// new. So it is automatically right when scrubbing back in a replay: the overview is rebuilt
/// every time.
///
/// - `YELLOW` / `DOUBLE YELLOW` with scope `Sector`: the sector gets that flag.
/// - `CLEAR` / `GREEN` with scope `Sector`: the sector is clear again.
/// - `CLEAR` / `GREEN` with scope `Track`: all sectors are clear again.
pub fn sector_overview(state: &Value) -> SectorOverview {
    let mut flags: std::collections::BTreeMap<u32, SectorFlag> = std::collections::BTreeMap::new();
    let mut highest = 0u32;

    for message in messages(state) {
        let scope = message.scope.as_deref().unwrap_or("").to_uppercase();
        let flag = message.flag.as_deref().unwrap_or("").to_uppercase();
        let clears = flag == "CLEAR" || flag == "GREEN";

        // A slippery track has no scope and often no sector field: the number is then in the
        // text. A later flag or "clear" for that sector replaces it.
        if message.sub_category.as_deref() == Some("TrackSurfaceSlippery") {
            if let Some(sector) = message
                .sector
                .or_else(|| sector_in_text(&message.message))
                .filter(|n| (1..=200).contains(n))
            {
                highest = highest.max(sector);
                flags.insert(sector, SectorFlag::Slippery);
            }
            continue;
        }

        match (scope.as_str(), message.sector) {
            ("SECTOR", Some(sector)) if sector > 0 => {
                highest = highest.max(sector);
                if flag.contains("DOUBLE YELLOW") {
                    flags.insert(sector, SectorFlag::DoubleYellow);
                } else if flag.contains("YELLOW") {
                    flags.insert(sector, SectorFlag::Yellow);
                } else if clears {
                    flags.remove(&sector);
                }
            }
            ("TRACK", _) if clears => flags.clear(),
            _ => {}
        }
    }

    SectorOverview {
        highest,
        flagged: flags
            .into_iter()
            .map(|(sector, flag)| FlaggedSector { sector, flag })
            .collect(),
        total: None,
    }
}

/// The sector number after the word "SECTOR" ("... IN TRACK SECTOR 7"). Other numbers in the
/// text (corners, times) do not count.
fn sector_in_text(text: &str) -> Option<u32> {
    let upper = text.to_uppercase();
    let (_, after) = upper.split_once("SECTOR")?;
    let digits: String = after
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// "01:58:00" (possibly with a fraction) as milliseconds.
fn duration_ms(text: &str) -> Option<i64> {
    let mut parts = text.trim().split(':');
    let hours: u32 = parts.next()?.parse().ok()?;
    let minutes: u32 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || hours > 99 || minutes > 59 || !(0.0..60.0).contains(&seconds) {
        return None;
    }
    Some(i64::from(hours * 3600 + minutes * 60) * 1000 + (seconds * 1000.0).round() as i64)
}

pub(crate) fn as_millis(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// Remaining session time in whole seconds (rounded up).
///
/// `ExtrapolatedClock` says how much time was left at moment `Utc`. If the clock is running
/// (`Extrapolating`), we subtract what has elapsed in the session since then. That moment
/// comes from MultiViewer's `liveTimingClock`, so that pausing and scrubbing in a replay are
/// right. `now_ms` is the clock of this computer (since 1970). `None` if it cannot be
/// determined reliably: then we show nothing.
pub fn session_remaining(state: &Value, now_ms: u64) -> Option<u32> {
    let clock = state.get("ExtrapolatedClock")?;
    let remaining = duration_ms(clock.get("Remaining")?.as_str()?)?;
    let left = if clock.get("Extrapolating").and_then(Value::as_bool)? {
        let since = crate::crash::utc_seconds(clock.get("Utc")?.as_str()?)? * 1000.0;
        let player = state.get("liveTimingClock")?;
        let track = as_millis(player.get("trackTime"))?;
        let track_now = if player.get("paused").and_then(Value::as_bool)? {
            track
        } else {
            track + (now_ms as f64 - as_millis(player.get("systemTime"))?).max(0.0)
        };
        remaining - (track_now - since).max(0.0) as i64
    } else {
        remaining
    };
    u32::try_from((left.max(0) + 999) / 1000).ok()
}

/// Kind of Race Control message; determines which icon the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MessageKind {
    FlagBlackOrange,
    FlagBlackWhite,
    StandingStart,
    RollingStart,
    ExtraFormationLap,
    IncidentNoted,
    IncidentUnderInvestigation,
    IncidentNoFurtherInvestigation,
    IncidentNoFurtherAction,
    IncidentInvestigationAfterSession,
    LapTimeDeleted,
    OffTrack,
    Spun,
    MissedApex,
    CarStopped,
    GripLow,
    GripSlippery,
    GripNormal,
    TimePenalty,
    PenaltyServed,
    StopGoPenalty,
    DriveThroughPenalty,
    TrackTestCompleted,
    SessionResume,
    SessionStartDelayed,
    SessionDurationChanged,
    Correction,
    Weather,
    PitEntryOpen,
    PitEntryClosed,
    PitExitOpen,
    PitExitClosed,
    SafetyCarPitLane,
    SafetyCarStartFinish,
    DrsEnabled,
    DrsDisabled,
    OvertakeEnabled,
    OvertakeDisabled,
    LappedCarsMayOvertake,
    LappedCarsMayNotOvertake,
    MarshalsOnTrack,
    Other,
}

/// Determines whether a message belongs in the race control window and which kind it is.
/// `None` means: do not show.
///
/// This follows the choice of the window "Single Race Control Message" of UF1: a fixed list
/// of categories (the subcategory takes precedence over the category), of the flags only
/// black-and-white and black-and-orange, and of the Safety Car only two messages. So
/// yellow/red/blue flags, sector flags and "TRACK CLEAR" are not included. Added: a
/// drive-through penalty is always shown, as are a standing/rolling start and an extra
/// formation lap. Deliberately not shown: "RACE START" and the chequered flag.
pub fn classify(message: &RaceControlMessage) -> Option<MessageKind> {
    use MessageKind::*;
    let effective = message
        .sub_category
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&message.category);
    let flag = message.flag.as_deref().unwrap_or("").to_uppercase();
    let text = message.message.to_uppercase();

    if text.trim() == "RACE START" || text.trim() == "CHEQUERED FLAG" || flag == "CHEQUERED" {
        return None;
    }
    // "PENALTY SERVED - 5 SECOND TIME PENALTY FOR ...": recognised by the text, before the
    // category, so that it does not appear as a new penalty.
    if text.contains("PENALTY SERVED") {
        return Some(PenaltyServed);
    }
    // "MARSHALS ON TRACK AT TURN 15": recognised by the text, regardless of category and
    // subcategory (the feed gives no fixed category for it).
    if text.contains("MARSHALS ON TRACK") {
        return Some(MarshalsOnTrack);
    }
    // Start messages are recognised by the text, regardless of category and flag. Messages
    // from the stewards about a driver keep their own kind.
    if !effective.starts_with("Incident") && !effective.ends_with("Penalty")
        && let Some(kind) = start_kind(&text) {
            return Some(kind);
        }

    let kind = match effective {
        "Flag" => match flag.as_str() {
            "BLACK AND ORANGE" => FlagBlackOrange,
            "BLACK AND WHITE" => FlagBlackWhite,
            _ => return None,
        },
        "IncidentNoted" => IncidentNoted,
        "IncidentUnderInvestigation" => IncidentUnderInvestigation,
        "IncidentNoFurtherInvestigation" => IncidentNoFurtherInvestigation,
        "IncidentNoFurtherAction" => IncidentNoFurtherAction,
        "IncidentInvestigationAfterSession" => IncidentInvestigationAfterSession,
        "LapTimeDeleted" => LapTimeDeleted,
        "OffTrackAndContinued" => OffTrack,
        "SpunAndContinued" => Spun,
        "MissedApex" => MissedApex,
        "CarStopped" => CarStopped,
        "LowGripConditions" => GripLow,
        "TrackSurfaceSlippery" => GripSlippery,
        "NormalGripConditions" => GripNormal,
        "TimePenalty" => TimePenalty,
        "StopGoPenalty" => StopGoPenalty,
        "DriveThroughPenalty" => DriveThroughPenalty,
        "TrackTestCompleted" => TrackTestCompleted,
        "SessionResume" => SessionResume,
        "SessionStartDelayed" => SessionStartDelayed,
        "SessionDurationChanged" => SessionDurationChanged,
        "Correction" => Correction,
        "Weather" => Weather,
        "PitEntry" => match flag.as_str() {
            "OPEN" => PitEntryOpen,
            "CLOSED" => PitEntryClosed,
            _ => Other,
        },
        "PitExit" => match flag.as_str() {
            "OPEN" => PitExitOpen,
            "CLOSED" => PitExitClosed,
            _ => Other,
        },
        "SafetyCar" => match text.as_str() {
            "SAFETY CAR THROUGH THE PIT LANE" => SafetyCarPitLane,
            "SAFETY CAR WILL USE START/FINISH STRAIGHT" => SafetyCarStartFinish,
            _ => return None,
        },
        "Drs" => match flag.as_str() {
            "ENABLED" => DrsEnabled,
            "DISABLED" => DrsDisabled,
            _ => Other,
        },
        "OvertakeMode" => match flag.as_str() {
            "ENABLED" => OvertakeEnabled,
            "DISABLED" => OvertakeDisabled,
            _ => Other,
        },
        "LappedCarsMayOvertake" => LappedCarsMayOvertake,
        "LappedCarsMayNotOvertake" => LappedCarsMayNotOvertake,
        // "PIT EXIT OPEN" comes after the start without a subcategory and flag.
        "Other" => pit_lane_kind(&text).unwrap_or(Other),
        _ if text.contains("DRIVE THROUGH PENALTY") => DriveThroughPenalty,
        _ => return None,
    };
    Some(kind)
}

/// Recognises an announcement about the (re)start. Texts about a driver or an infringement do
/// not belong there.
fn start_kind(text: &str) -> Option<MessageKind> {
    use MessageKind::*;
    if ["INCIDENT", "INFRINGEMENT", "PENALTY", "("].iter().any(|w| text.contains(w)) {
        return None;
    }
    if text.contains("EXTRA FORMATION LAP") || text.contains("ADDITIONAL FORMATION LAP") {
        Some(ExtraFormationLap)
    } else if text.contains("STANDING START") {
        Some(StandingStart)
    } else if text.contains("ROLLING START") {
        Some(RollingStart)
    } else {
        None
    }
}

/// Recognises a pit lane message by the end of the text.
fn pit_lane_kind(text: &str) -> Option<MessageKind> {
    use MessageKind::*;
    [
        ("PIT EXIT OPEN", PitExitOpen),
        ("PIT EXIT CLOSED", PitExitClosed),
        ("PIT ENTRY OPEN", PitEntryOpen),
        ("PIT ENTRY CLOSED", PitEntryClosed),
    ]
    .into_iter()
    .find_map(|(end, kind)| text.trim_end().ends_with(end).then_some(kind))
}

/// A driver mentioned in a message, with the team colour from MultiViewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverTag {
    pub number: String,
    pub tla: String,
    /// Team colour as "#RRGGBB".
    pub colour: String,
}

fn valid_colour(raw: &str) -> Option<String> {
    let hex = raw.trim().trim_start_matches('#');
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex.to_uppercase()))
}

/// Looks for "43 (COL)" in the text and gives the team colour from `DriverList` (key: racing
/// number).
pub fn drivers_in(text: &str, driver_list: Option<&Value>) -> Vec<DriverTag> {
    let Some(Value::Object(list)) = driver_list else {
        return Vec::new();
    };
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut found: Vec<DriverTag> = Vec::new();
    for pair in tokens.windows(2) {
        let number = pair[0];
        let Some(tla) = pair[1]
            .trim_end_matches([',', '.', ';', ':'])
            .strip_prefix('(')
            .and_then(|t| t.strip_suffix(')'))
        else {
            continue;
        };
        if number.is_empty()
            || !number.chars().all(|c| c.is_ascii_digit())
            || tla.is_empty()
            || found.iter().any(|d| d.number == number)
        {
            continue;
        }
        let colour = list
            .get(number)
            .and_then(|d| d.get("TeamColour"))
            .and_then(Value::as_str)
            .and_then(valid_colour)
            .or_else(|| {
                list.values()
                    .find(|d| d.get("Tla").and_then(Value::as_str) == Some(tla))
                    .and_then(|d| d.get("TeamColour"))
                    .and_then(Value::as_str)
                    .and_then(valid_colour)
            });
        if let Some(colour) = colour {
            found.push(DriverTag {
                number: number.to_string(),
                tla: tla.to_string(),
                colour,
            });
        }
    }
    found
}

/// A message as the race control window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayMessage {
    pub utc: String,
    pub lap: Option<u32>,
    pub message: String,
    pub kind: MessageKind,
    pub drivers: Vec<DriverTag>,
}

/// All messages the window may show, oldest first.
pub fn displayable_messages(state: &Value) -> Vec<DisplayMessage> {
    let driver_list = state.get("DriverList").filter(|v| !v.is_null());
    messages(state)
        .into_iter()
        .filter_map(|m| {
            let kind = classify(&m)?;
            Some(DisplayMessage {
                drivers: drivers_in(&m.message, driver_list),
                utc: m.utc,
                lap: m.lap,
                message: m.message,
                kind,
            })
        })
        .collect()
}

/// How many new messages are passed on at once at most (after a large jump in a replay you
/// would otherwise see dozens of messages one after another).
pub const MAX_NEW_AT_ONCE: usize = 3;

/// Keeps track of which messages have already been seen and passes on only the new ones.
///
/// - The first time (after starting, or after there was no session) everything counts as
///   "already seen": old messages do not appear again.
/// - If you scrub back in a replay, the messages that disappeared are forgotten; they are new
///   again as soon as the replay passes them again.
#[derive(Debug, Default)]
pub struct MessageTracker {
    seen: Option<std::collections::HashSet<String>>,
}

fn key(message: &DisplayMessage) -> String {
    format!("{}|{}", message.utc, message.message)
}

impl MessageTracker {
    /// No session: the next data is a new starting point again.
    pub fn reset(&mut self) {
        self.seen = None;
    }

    pub fn update(&mut self, current: &[DisplayMessage]) -> Vec<DisplayMessage> {
        let keys: std::collections::HashSet<String> = current.iter().map(key).collect();
        let new: Vec<DisplayMessage> = match &self.seen {
            None => Vec::new(),
            Some(seen) => current
                .iter()
                .filter(|m| !seen.contains(&key(m)))
                .cloned()
                .collect(),
        };
        self.seen = Some(keys);
        let skip = new.len().saturating_sub(MAX_NEW_AT_ONCE);
        new.into_iter().skip(skip).collect()
    }
}

/// Waiting time after a failed attempt: 1, 2, 4, 8 and then at most 10 seconds.
pub fn backoff(attempt: u32) -> Duration {
    let secs = 1u64 << attempt.min(4);
    Duration::from_secs(secs.min(10))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn known_codes_map_to_states() {
        assert_eq!(TrackState::from_code("1"), TrackState::AllClear);
        assert_eq!(TrackState::from_code("2"), TrackState::Yellow);
        assert_eq!(TrackState::from_code("4"), TrackState::SafetyCar);
        assert_eq!(TrackState::from_code("5"), TrackState::Red);
        assert_eq!(TrackState::from_code("6"), TrackState::VirtualSafetyCar);
        assert_eq!(TrackState::from_code("7"), TrackState::VirtualSafetyCarEnding);
    }

    #[test]
    fn unknown_or_empty_codes_are_unknown() {
        assert_eq!(TrackState::from_code("3"), TrackState::Unknown);
        assert_eq!(TrackState::from_code(""), TrackState::Unknown);
        assert_eq!(TrackState::from_code("abc"), TrackState::Unknown);
        assert_eq!(TrackState::from_code(" 2 "), TrackState::Yellow);
    }

    #[test]
    fn parses_full_state() {
        let state = json!({
            "TrackStatus": { "Status": "4", "Message": "SCDeployed" },
            "SessionStatus": { "Status": "Started" }
        });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::SafetyCar);
        assert_eq!(snap.track_message, "SCDeployed");
        assert_eq!(snap.session, "Started");
        assert!(snap.underway());
    }

    #[test]
    fn accepts_numeric_status() {
        let state = json!({ "TrackStatus": { "Status": 5 } });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::Red);
        assert_eq!(snap.track_message, "");
        assert_eq!(snap.session, "");
    }

    #[test]
    fn only_session_gives_unknown_track() {
        let state = json!({ "SessionStatus": { "Status": "Inactive" } });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::Unknown);
        assert_eq!(snap.session, "Inactive");
        assert!(!snap.underway());
    }

    #[test]
    fn no_data_gives_none() {
        assert_eq!(parse_snapshot(&json!({})), None);
        assert_eq!(parse_snapshot(&Value::Null), None);
        assert_eq!(
            parse_snapshot(&json!({ "TrackStatus": null, "SessionStatus": null })),
            None
        );
    }

    #[test]
    fn malformed_fields_do_not_panic() {
        let state = json!({ "TrackStatus": "kapot", "SessionStatus": 12 });
        let snap = parse_snapshot(&state).expect("snapshot");
        assert_eq!(snap.track, TrackState::Unknown);
        assert_eq!(snap.session, "");
    }

    #[test]
    fn backoff_grows_and_is_capped() {
        let secs: Vec<u64> = (0..8).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 10, 10, 10, 10]);
        assert_eq!(backoff(u32::MAX).as_secs(), 10);
    }

    #[test]
    fn safety_car_ending_comes_from_the_race_control_message() {
        let with = |status: &str, messages: Value| {
            parse_snapshot(&json!({
                "TrackStatus": { "Status": status },
                "SessionStatus": { "Status": "Started" },
                "RaceControlMessages": { "Messages": messages },
            }))
            .unwrap()
            .safety_car_ending
        };
        let deployed = json!({ "Utc": "2026-08-30T15:20:00", "Category": "SafetyCar", "Message": "SAFETY CAR DEPLOYED" });
        let in_lap = json!({ "Utc": "2026-08-30T15:24:00", "Category": "SafetyCar", "Message": "SAFETY CAR IN THIS LAP" });
        let overtake = json!({ "Utc": "2026-08-30T15:23:00", "Category": "Other", "Message": "LAPPED CARS MAY NOW OVERTAKE" });
        assert!(!with("4", json!([deployed])));
        assert!(with("4", json!([deployed, overtake, in_lap])));
        // Real F1 data sometimes delivers messages as a numbered object.
        assert!(with("4", json!({ "0": deployed, "1": in_lap })));
        // A new Safety Car later in the race starts afresh.
        let again = json!({ "Utc": "2026-08-30T15:50:00", "Category": "SafetyCar", "Message": "SAFETY CAR DEPLOYED" });
        assert!(!with("4", json!([deployed, in_lap, again])));
        // Only under the Safety Car itself; a VSC message does not count.
        assert!(!with("1", json!([deployed, in_lap])));
        let vsc = json!({ "Utc": "2026-08-30T15:30:00", "Category": "SafetyCar", "Message": "VIRTUAL SAFETY CAR ENDING" });
        assert!(with("4", json!([deployed, in_lap, vsc])));
    }

    #[test]
    fn serializes_for_the_frontend() {
        let snap = Snapshot {
            track: TrackState::VirtualSafetyCar,
            track_message: "VSCDeployed".into(),
            session: "Started".into(),
            safety_car_ending: false,
        };
        assert_eq!(
            serde_json::to_value(&snap).unwrap(),
            json!({ "track": "virtualSafetyCar", "trackMessage": "VSCDeployed", "session": "Started", "safetyCarEnding": false })
        );
        assert_eq!(
            serde_json::to_value(ConnectionState::Connected).unwrap(),
            json!({ "kind": "connected" })
        );
        assert_eq!(
            serde_json::to_value(ConnectionState::Disconnected { reason: "x".into() }).unwrap(),
            json!({ "kind": "disconnected", "reason": "x" })
        );
    }

    // Real messages, as MultiViewer returned them.
    fn real_messages() -> Value {
        json!({ "RaceControlMessages": { "Messages": [
            { "Utc": "2026-08-23T12:12:06", "Lap": 1, "Category": "Other",
              "Message": "AWNINGS MAY BE USED", "SubCategory": "AwningsAllowed" },
            { "Utc": "2026-08-23T12:30:20", "Lap": 1, "Category": "Flag", "Flag": "YELLOW",
              "Scope": "Sector", "Sector": 14, "Message": "YELLOW IN TRACK SECTOR 14" },
            { "Utc": "2026-08-23T12:30:39", "Lap": 1, "Category": "Flag", "Flag": "DOUBLE YELLOW",
              "Scope": "Sector", "Sector": 7, "Message": "DOUBLE YELLOW IN TRACK SECTOR 7" }
        ] } })
    }

    #[test]
    fn latest_message_is_the_last_of_the_list() {
        let m = latest_message(&real_messages()).expect("message");
        assert_eq!(m.message, "DOUBLE YELLOW IN TRACK SECTOR 7");
        assert_eq!(m.utc, "2026-08-23T12:30:39");
        assert_eq!(m.lap, Some(1));
        assert_eq!(m.category, "Flag");
        assert_eq!(m.flag.as_deref(), Some("DOUBLE YELLOW"));
        assert_eq!(m.scope.as_deref(), Some("Sector"));
        assert_eq!(m.sector, Some(7));
    }

    #[test]
    fn message_without_optional_fields() {
        let state = json!({ "RaceControlMessages": { "Messages": [
            { "Message": "AWNINGS MAY BE USED" }
        ] } });
        let m = latest_message(&state).expect("message");
        assert_eq!(m.message, "AWNINGS MAY BE USED");
        assert_eq!(m.utc, "");
        assert_eq!(m.lap, None);
        assert_eq!(m.flag, None);
        assert_eq!(m.sector, None);
    }

    #[test]
    fn trailing_unusable_items_are_skipped() {
        let state = json!({ "RaceControlMessages": { "Messages": [
            { "Message": "FIRST" },
            { "Message": "   " },
            { "Lap": 3 },
            "kapot",
            null
        ] } });
        assert_eq!(latest_message(&state).expect("message").message, "FIRST");
    }

    #[test]
    fn object_with_numeric_keys_uses_the_highest_number() {
        let state = json!({ "RaceControlMessages": { "Messages": {
            "9": { "Message": "NINE" },
            "10": { "Message": "TEN" },
            "2": { "Message": "TWO" }
        } } });
        assert_eq!(latest_message(&state).expect("message").message, "TEN");
    }

    #[test]
    fn no_messages_gives_none() {
        assert_eq!(latest_message(&json!({})), None);
        assert_eq!(latest_message(&Value::Null), None);
        assert_eq!(latest_message(&json!({ "RaceControlMessages": null })), None);
        assert_eq!(
            latest_message(&json!({ "RaceControlMessages": { "Messages": [] } })),
            None
        );
        assert_eq!(
            latest_message(&json!({ "RaceControlMessages": { "Messages": 5 } })),
            None
        );
    }

    #[test]
    fn huge_or_negative_numbers_do_not_panic() {
        let state = json!({ "RaceControlMessages": { "Messages": [
            { "Message": "X", "Lap": -1, "Sector": 99999999999u64 }
        ] } });
        let m = latest_message(&state).expect("message");
        assert_eq!(m.lap, None);
        assert_eq!(m.sector, None);
    }

    #[test]
    fn message_serializes_for_the_frontend() {
        let m = latest_message(&real_messages()).expect("message");
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            json!({
                "utc": "2026-08-23T12:30:39", "lap": 1, "category": "Flag", "subCategory": null,
                "message": "DOUBLE YELLOW IN TRACK SECTOR 7",
                "flag": "DOUBLE YELLOW", "scope": "Sector", "sector": 7
            })
        );
    }
    // --- circuit data ---
    #[test]
    fn circuit_ref_reads_key_and_year() {
        let state = json!({ "SessionInfo": {
            "StartDate": "2025-08-29T12:30:00",
            "Meeting": { "Circuit": { "Key": 55, "ShortName": "Zandvoort" } } } });
        assert_eq!(circuit_ref(&state), Some(CircuitRef { key: 55, year: 2025 }));
    }

    #[test]
    fn circuit_ref_is_none_for_missing_or_bad_data() {
        assert_eq!(circuit_ref(&json!({})), None);
        assert_eq!(circuit_ref(&Value::Null), None);
        assert_eq!(circuit_ref(&json!({ "SessionInfo": { "StartDate": "2025-08-29" } })), None);
        assert_eq!(
            circuit_ref(&json!({ "SessionInfo": { "Meeting": { "Circuit": { "Key": 55 } } } })),
            None
        );
        let bad_year = json!({ "SessionInfo": { "StartDate": "abcd-01-01",
            "Meeting": { "Circuit": { "Key": 55 } } } });
        assert_eq!(circuit_ref(&bad_year), None);
        let zero = json!({ "SessionInfo": { "StartDate": "2025-01-01",
            "Meeting": { "Circuit": { "Key": 0 } } } });
        assert_eq!(circuit_ref(&zero), None);
    }

    #[test]
    fn marshal_sector_count_is_the_highest_number() {
        let body = json!({ "marshalSectors": [{ "number": 1 }, { "number": 19 }, { "number": 7 }] });
        assert_eq!(marshal_sector_count(&body), Some(19));
    }

    #[test]
    fn marshal_sector_count_rejects_unusable_answers() {
        assert_eq!(marshal_sector_count(&json!({})), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": [] })), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": "x" })), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": [{ "number": 0 }] })), None);
        assert_eq!(marshal_sector_count(&json!({ "marshalSectors": [{ "number": 5000 }] })), None);
    }

    // --- sector overview ---

    fn sector_state(items: Vec<Value>) -> Value {
        json!({ "RaceControlMessages": { "Messages": items } })
    }
    fn flag_msg(flag: &str, scope: &str, sector: Option<u32>) -> Value {
        let mut v = json!({ "Category": "Flag", "Flag": flag, "Scope": scope,
            "Message": format!("{flag} {scope}") });
        if let Some(n) = sector {
            v["Sector"] = json!(n);
        }
        v
    }
    fn flagged(overview: &SectorOverview) -> Vec<(u32, SectorFlag)> {
        overview.flagged.iter().map(|f| (f.sector, f.flag)).collect()
    }

    #[test]
    fn no_messages_gives_empty_overview() {
        assert_eq!(sector_overview(&json!({})), SectorOverview::default());
        assert_eq!(sector_overview(&Value::Null), SectorOverview::default());
        assert_eq!(sector_overview(&sector_state(vec![])), SectorOverview::default());
    }

    #[test]
    fn yellow_and_double_yellow_are_tracked_per_sector() {
        let o = sector_overview(&sector_state(vec![
            flag_msg("YELLOW", "Sector", Some(14)),
            flag_msg("DOUBLE YELLOW", "Sector", Some(7)),
        ]));
        assert_eq!(
            flagged(&o),
            vec![(7, SectorFlag::DoubleYellow), (14, SectorFlag::Yellow)]
        );
        assert_eq!(o.highest, 14);
    }

    #[test]
    fn clear_removes_the_flag_but_keeps_highest() {
        let o = sector_overview(&sector_state(vec![
            flag_msg("YELLOW", "Sector", Some(14)),
            flag_msg("YELLOW", "Sector", Some(3)),
            flag_msg("CLEAR", "Sector", Some(14)),
        ]));
        assert_eq!(flagged(&o), vec![(3, SectorFlag::Yellow)]);
        assert_eq!(o.highest, 14);
    }

    #[test]
    fn double_yellow_can_go_back_to_single_yellow() {
        let o = sector_overview(&sector_state(vec![
            flag_msg("DOUBLE YELLOW", "Sector", Some(7)),
            flag_msg("YELLOW", "Sector", Some(7)),
        ]));
        assert_eq!(flagged(&o), vec![(7, SectorFlag::Yellow)]);
    }

    #[test]
    fn track_clear_clears_every_sector() {
        let o = sector_overview(&sector_state(vec![
            flag_msg("YELLOW", "Sector", Some(2)),
            flag_msg("DOUBLE YELLOW", "Sector", Some(9)),
            flag_msg("CLEAR", "Track", None),
            flag_msg("YELLOW", "Sector", Some(5)),
        ]));
        assert_eq!(flagged(&o), vec![(5, SectorFlag::Yellow)]);
        assert_eq!(o.highest, 9);
    }

    #[test]
    fn other_flags_and_scopes_are_ignored() {
        let o = sector_overview(&sector_state(vec![
            flag_msg("BLUE", "Driver", None),
            flag_msg("RED", "Track", None),
            flag_msg("BLUE", "Sector", Some(4)),
            flag_msg("YELLOW", "Driver", Some(6)),
            json!({ "Message": "AWNINGS MAY BE USED" }),
        ]));
        assert_eq!(o, SectorOverview { highest: 4, flagged: vec![], total: None });
    }

    #[test]
    fn sector_zero_or_missing_number_is_ignored() {
        let o = sector_overview(&sector_state(vec![
            flag_msg("YELLOW", "Sector", Some(0)),
            flag_msg("YELLOW", "Sector", None),
        ]));
        assert_eq!(o, SectorOverview::default());
    }

    #[test]
    fn overview_reads_lower_and_upper_case_and_object_feed() {
        let state = json!({ "RaceControlMessages": { "Messages": {
            "10": { "Message": "x", "Flag": "clear", "Scope": "sector", "Sector": 3 },
            "2": { "Message": "x", "Flag": "double yellow", "Scope": "SECTOR", "Sector": 3 },
            "3": { "Message": "x", "Flag": "Yellow", "Scope": "Sector", "Sector": 8 }
        } } });
        // Order 2, 3, 10: double yellow in 3, yellow in 8, then sector 3 clear.
        assert_eq!(flagged(&sector_overview(&state)), vec![(8, SectorFlag::Yellow)]);
    }

    #[test]
    fn overview_matches_the_real_messages_sample() {
        let o = sector_overview(&real_messages());
        assert_eq!(
            flagged(&o),
            vec![(7, SectorFlag::DoubleYellow), (14, SectorFlag::Yellow)]
        );
        assert_eq!(o.highest, 14);
    }

    #[test]
    fn overview_serializes_for_the_frontend() {
        let o = sector_overview(&real_messages());
        assert_eq!(
            serde_json::to_value(&o).unwrap(),
            json!({ "highest": 14, "total": null, "flagged": [
                { "sector": 7, "flag": "doubleYellow" },
                { "sector": 14, "flag": "yellow" }
            ] })
        );
        let mut with_total = o;
        with_total.total = Some(19);
        assert_eq!(serde_json::to_value(&with_total).unwrap()["total"], json!(19));
    }

    #[test]
    fn messages_are_returned_oldest_first() {
        let all = messages(&real_messages());
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].message, "AWNINGS MAY BE USED");
        assert_eq!(all[2].message, "DOUBLE YELLOW IN TRACK SECTOR 7");
    }

    // --- which messages the window shows ---

    fn msg(category: &str, sub: Option<&str>, flag: Option<&str>, text: &str) -> RaceControlMessage {
        RaceControlMessage {
            utc: "2026-08-23T12:30:39".into(),
            lap: Some(1),
            category: category.into(),
            sub_category: sub.map(str::to_string),
            message: text.into(),
            flag: flag.map(str::to_string),
            scope: None,
            sector: None,
        }
    }

    #[test]
    fn only_two_flags_are_shown() {
        use MessageKind::*;
        assert_eq!(classify(&msg("Flag", None, Some("BLACK AND WHITE"), "x")), Some(FlagBlackWhite));
        assert_eq!(classify(&msg("Flag", None, Some("BLACK AND ORANGE"), "x")), Some(FlagBlackOrange));
        for flag in ["CHEQUERED", "YELLOW", "DOUBLE YELLOW", "CLEAR", "RED", "GREEN", "BLUE"] {
            assert_eq!(classify(&msg("Flag", None, Some(flag), "x")), None, "{flag}");
        }
        assert_eq!(classify(&msg("Flag", None, None, "TRACK CLEAR")), None);
    }

    #[test]
    fn start_announcements_are_shown_whatever_their_category() {
        use MessageKind::*;
        let cases = [
            ("STANDING START", StandingStart),
            ("RACE WILL RESUME WITH A STANDING START", StandingStart),
            ("ROLLING START", RollingStart),
            ("EXTRA FORMATION LAP", ExtraFormationLap),
            ("ADDITIONAL FORMATION LAP", ExtraFormationLap),
        ];
        for (text, kind) in cases {
            for (category, sub) in [("Other", None), ("Flag", None), ("SafetyCar", None), ("Other", Some("SomethingNew"))] {
                assert_eq!(classify(&msg(category, sub, None, text)), Some(kind), "{text} {category} {sub:?}");
            }
        }
    }

    #[test]
    fn steward_messages_about_a_start_keep_their_own_kind() {
        use MessageKind::*;
        let noted = msg("Other", Some("IncidentNoted"), None, "INCIDENT INVOLVING CAR 5 (BOR) NOTED - STANDING START INFRINGEMENT");
        assert_eq!(classify(&noted), Some(IncidentNoted));
        let penalty = msg("Other", Some("TimePenalty"), None, "5 SECOND TIME PENALTY FOR CAR 5 (BOR) - ROLLING START INFRINGEMENT");
        assert_eq!(classify(&penalty), Some(TimePenalty));
        let plain = msg("Other", None, None, "CAR 5 (BOR) STANDING START PROCEDURE INFRINGEMENT");
        assert_eq!(classify(&plain), Some(Other));
    }

    #[test]
    fn race_start_and_chequered_flag_are_not_shown() {
        assert_eq!(classify(&msg("Other", None, None, "RACE START")), None);
        assert_eq!(classify(&msg("Flag", None, Some("CHEQUERED"), "CHEQUERED FLAG")), None);
        assert_eq!(classify(&msg("Other", None, None, "CHEQUERED FLAG")), None);
    }

    #[test]
    fn a_served_penalty_is_shown_as_served_whatever_its_category() {
        for text in [
            "FIA STEWARDS: PENALTY SERVED - 5 SECOND TIME PENALTY FOR CAR 23 (ALB) (14:50:05)",
            "FIA STEWARDS: PENALTY SERVED - DRIVE THROUGH PENALTY FOR CAR 23 (ALB)",
        ] {
            for sub in [None, Some("PenaltyServed"), Some("TimePenalty"), Some("DriveThroughPenalty"), Some("SomethingNew")] {
                assert_eq!(classify(&msg("Other", sub, None, text)), Some(MessageKind::PenaltyServed), "{text} {sub:?}");
            }
        }
    }

    #[test]
    fn sector_messages_are_never_shown() {
        let mut m = msg("Flag", None, Some("YELLOW"), "YELLOW IN TRACK SECTOR 14");
        m.scope = Some("Sector".into());
        m.sector = Some(14);
        assert_eq!(classify(&m), None);
        m.flag = Some("CLEAR".into());
        assert_eq!(classify(&m), None);
    }

    #[test]
    fn steward_messages_get_their_kind() {
        use MessageKind::*;
        let cases = [
            ("IncidentNoted", IncidentNoted),
            ("IncidentUnderInvestigation", IncidentUnderInvestigation),
            ("IncidentNoFurtherInvestigation", IncidentNoFurtherInvestigation),
            ("IncidentNoFurtherAction", IncidentNoFurtherAction),
            ("IncidentInvestigationAfterSession", IncidentInvestigationAfterSession),
            ("LapTimeDeleted", LapTimeDeleted),
            ("TimePenalty", TimePenalty),
            ("StopGoPenalty", StopGoPenalty),
            ("DriveThroughPenalty", DriveThroughPenalty),
            ("OffTrackAndContinued", OffTrack),
            ("SpunAndContinued", Spun),
            ("MissedApex", MissedApex),
            ("CarStopped", CarStopped),
            ("LowGripConditions", GripLow),
            ("TrackSurfaceSlippery", GripSlippery),
            ("NormalGripConditions", GripNormal),
            ("Weather", Weather),
            ("Correction", Correction),
        ];
        for (name, kind) in cases {
            assert_eq!(classify(&msg("Other", Some(name), None, "x")), Some(kind), "{name}");
            // Also without a subcategory, if the category itself has that name.
            assert_eq!(classify(&msg(name, None, None, "x")), Some(kind), "{name}");
        }
    }

    #[test]
    fn subcategory_wins_over_category() {
        // "Other" with an unknown subcategory (e.g. awnings) is not shown.
        assert_eq!(classify(&msg("Other", Some("AwningsAllowed"), None, "AWNINGS MAY BE USED")), None);
        assert_eq!(classify(&msg("Other", None, None, "ANY OTHER NOTICE")), Some(MessageKind::Other));
        assert_eq!(classify(&msg("Other", Some(""), None, "ANY OTHER NOTICE")), Some(MessageKind::Other));
    }

    #[test]
    fn pit_drs_and_safety_car_depend_on_flag_or_text() {
        use MessageKind::*;
        assert_eq!(classify(&msg("PitExit", None, Some("OPEN"), "PIT EXIT OPEN")), Some(PitExitOpen));
        assert_eq!(classify(&msg("PitExit", None, Some("CLOSED"), "PIT EXIT CLOSED")), Some(PitExitClosed));
        assert_eq!(classify(&msg("PitEntry", None, Some("OPEN"), "x")), Some(PitEntryOpen));
        assert_eq!(classify(&msg("PitEntry", None, Some("CLOSED"), "x")), Some(PitEntryClosed));
        assert_eq!(classify(&msg("PitEntry", None, None, "x")), Some(Other));
        assert_eq!(classify(&msg("Drs", None, Some("ENABLED"), "DRS ENABLED")), Some(DrsEnabled));
        assert_eq!(classify(&msg("Drs", None, Some("DISABLED"), "DRS DISABLED")), Some(DrsDisabled));
        assert_eq!(
            classify(&msg("SafetyCar", None, None, "SAFETY CAR THROUGH THE PIT LANE")),
            Some(SafetyCarPitLane)
        );
        assert_eq!(
            classify(&msg("SafetyCar", None, None, "SAFETY CAR WILL USE START/FINISH STRAIGHT")),
            Some(SafetyCarStartFinish)
        );
        assert_eq!(classify(&msg("SafetyCar", None, None, "SAFETY CAR DEPLOYED")), None);
    }

    #[test]
    fn drive_through_is_found_by_text_even_with_unknown_category() {
        assert_eq!(
            classify(&msg(
                "Other",
                Some("SomethingNew"),
                None,
                "FIA STEWARDS: DRIVE THROUGH PENALTY FOR CAR 43 (COL) - YELLOW FLAG INFRINGEMENT (15:04:50)"
            )),
            Some(MessageKind::DriveThroughPenalty)
        );
        assert_eq!(classify(&msg("Other", Some("SomethingNew"), None, "SOMETHING ELSE")), None);
    }

    // --- drivers and team colour ---

    fn driver_list() -> Value {
        json!({
            "43": { "Tla": "COL", "TeamColour": "2293D1" },
            "5": { "Tla": "BOR", "TeamColour": "#52e252" },
            "87": { "Tla": "BEA", "TeamColour": "" },
            "1": "kapot"
        })
    }

    #[test]
    fn finds_drivers_with_team_colour() {
        let list = driver_list();
        let tags = drivers_in("TURN 14 INCIDENT INVOLVING CAR 43 (COL) UNDER INVESTIGATION", Some(&list));
        assert_eq!(
            tags,
            vec![DriverTag { number: "43".into(), tla: "COL".into(), colour: "#2293D1".into() }]
        );
        let tags = drivers_in("CARS 5 (BOR), 43 (COL).", Some(&list));
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].colour, "#52E252");
    }

    #[test]
    fn drivers_without_usable_colour_are_skipped() {
        let list = driver_list();
        assert!(drivers_in("CAR 87 (BEA) NOTED", Some(&list)).is_empty()); // empty colour
        assert!(drivers_in("CAR 99 (XXX) NOTED", Some(&list)).is_empty()); // unknown
        assert!(drivers_in("CAR 43 (COL)", None).is_empty());
        assert!(drivers_in("CAR 43 (COL)", Some(&json!(null))).is_empty());
        assert!(drivers_in("CAR 43 (COL)", Some(&json!([1, 2]))).is_empty());
        assert!(drivers_in("TIME 1:29.772 (LAP)", Some(&list)).is_empty());
    }

    #[test]
    fn driver_is_found_by_tla_when_number_differs() {
        let list = json!({ "43": { "Tla": "COL", "TeamColour": "2293D1" } });
        let tags = drivers_in("CAR 12 (COL) NOTED", Some(&list));
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].number, "12");
        assert_eq!(tags[0].colour, "#2293D1");
    }

    #[test]
    fn same_driver_is_listed_once() {
        let list = driver_list();
        assert_eq!(drivers_in("CAR 43 (COL) AND CAR 43 (COL)", Some(&list)).len(), 1);
    }

    // --- message for the window ---

    fn feed() -> Value {
        json!({
            "DriverList": driver_list(),
            "RaceControlMessages": { "Messages": [
                { "Utc": "t1", "Lap": 1, "Category": "Flag", "Flag": "YELLOW", "Scope": "Sector", "Sector": 7,
                  "Message": "YELLOW IN TRACK SECTOR 7" },
                { "Utc": "t2", "Lap": 2, "Category": "Other", "SubCategory": "LapTimeDeleted",
                  "Message": "CAR 43 (COL) TIME 1:29.772 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:41:36" },
                { "Utc": "t3", "Lap": 2, "Category": "Flag", "Flag": "CLEAR", "Scope": "Sector", "Sector": 7,
                  "Message": "CLEAR IN TRACK SECTOR 7" }
            ] }
        })
    }

    #[test]
    fn displayable_skips_sector_and_flag_messages() {
        let all = displayable_messages(&feed());
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].kind, MessageKind::LapTimeDeleted);
        assert_eq!(all[0].lap, Some(2));
        assert_eq!(all[0].drivers.len(), 1);
        assert_eq!(all[0].drivers[0].colour, "#2293D1");
    }

    #[test]
    fn displayable_serializes_for_the_frontend() {
        let all = displayable_messages(&feed());
        assert_eq!(
            serde_json::to_value(&all[0]).unwrap(),
            json!({
                "utc": "t2", "lap": 2,
                "message": "CAR 43 (COL) TIME 1:29.772 DELETED - TRACK LIMITS AT TURN 3 LAP 6 15:41:36",
                "kind": "lapTimeDeleted",
                "drivers": [{ "number": "43", "tla": "COL", "colour": "#2293D1" }]
            })
        );
    }

    #[test]
    fn displayable_handles_missing_or_empty_data() {
        assert!(displayable_messages(&json!({})).is_empty());
        assert!(displayable_messages(&Value::Null).is_empty());
        assert!(displayable_messages(&json!({ "RaceControlMessages": { "Messages": [] } })).is_empty());
    }

    // --- keeping track of new messages ---

    fn dm(id: &str) -> DisplayMessage {
        DisplayMessage {
            utc: id.into(),
            lap: None,
            message: format!("MESSAGE {id}"),
            kind: MessageKind::Other,
            drivers: vec![],
        }
    }
    fn ids(list: &[DisplayMessage]) -> Vec<String> {
        list.iter().map(|m| m.utc.clone()).collect()
    }

    #[test]
    fn tracker_ignores_what_was_there_at_the_start() {
        let mut t = MessageTracker::default();
        assert!(t.update(&[dm("a"), dm("b")]).is_empty());
        assert!(t.update(&[dm("a"), dm("b")]).is_empty());
    }

    #[test]
    fn tracker_reports_new_messages_in_order() {
        let mut t = MessageTracker::default();
        t.update(&[dm("a")]);
        assert_eq!(ids(&t.update(&[dm("a"), dm("b"), dm("c")])), vec!["b", "c"]);
        assert!(t.update(&[dm("a"), dm("b"), dm("c")]).is_empty());
    }

    #[test]
    fn tracker_limits_a_burst_to_the_most_recent() {
        let mut t = MessageTracker::default();
        t.update(&[]);
        let burst: Vec<DisplayMessage> = ["1", "2", "3", "4", "5"].iter().map(|i| dm(i)).collect();
        assert_eq!(ids(&t.update(&burst)), vec!["3", "4", "5"]);
    }

    #[test]
    fn tracker_forgets_messages_after_seeking_back() {
        let mut t = MessageTracker::default();
        t.update(&[dm("a")]);
        assert_eq!(ids(&t.update(&[dm("a"), dm("b")])), vec!["b"]);
        // Scrubbing back: b does not exist yet.
        assert!(t.update(&[dm("a")]).is_empty());
        // Past b again: new again.
        assert_eq!(ids(&t.update(&[dm("a"), dm("b")])), vec!["b"]);
    }

    #[test]
    fn tracker_starts_over_after_reset() {
        let mut t = MessageTracker::default();
        t.update(&[dm("a")]);
        t.reset();
        assert!(t.update(&[dm("x"), dm("y")]).is_empty());
        assert_eq!(ids(&t.update(&[dm("x"), dm("y"), dm("z")])), vec!["z"]);
    }

    fn slippery(sector: Option<u32>, text: &str) -> Value {
        let mut m = json!({"Category": "Other", "SubCategory": "TrackSurfaceSlippery", "Message": text});
        if let Some(n) = sector {
            m["Sector"] = json!(n);
        }
        m
    }

    fn overview_of(messages: Vec<Value>) -> SectorOverview {
        sector_overview(&json!({"RaceControlMessages": {"Messages": messages}}))
    }

    #[test]
    fn slippery_track_marks_the_sector_from_field_or_text() {
        let o = overview_of(vec![
            slippery(None, "TRACK SURFACE SLIPPERY IN TRACK SECTOR 7"),
            slippery(Some(3), "SLIPPERY SURFACE"),
        ]);
        let got: Vec<_> = o.flagged.iter().map(|f| (f.sector, f.flag)).collect();
        assert_eq!(got, vec![(3, SectorFlag::Slippery), (7, SectorFlag::Slippery)]);
        assert_eq!(o.highest, 7);
    }

    #[test]
    fn slippery_track_without_a_sector_number_marks_nothing() {
        for text in ["TRACK SURFACE SLIPPERY AT TURN 7", "SLIPPERY IN SECTOR", "SLIPPERY SECTOR 9999"] {
            assert!(overview_of(vec![slippery(None, text)]).flagged.is_empty(), "{text}");
        }
    }

    #[test]
    fn later_messages_replace_or_clear_a_slippery_sector() {
        let wet = || slippery(None, "TRACK SURFACE SLIPPERY IN TRACK SECTOR 7");
        let sector = |flag: &str| json!({"Category": "Flag", "Flag": flag, "Scope": "Sector", "Sector": 7, "Message": "x"});
        let track = json!({"Category": "Flag", "Flag": "CLEAR", "Scope": "Track", "Message": "TRACK CLEAR"});
        assert_eq!(overview_of(vec![wet(), sector("YELLOW")]).flagged[0].flag, SectorFlag::Yellow);
        assert!(overview_of(vec![wet(), sector("CLEAR")]).flagged.is_empty());
        assert!(overview_of(vec![wet(), track]).flagged.is_empty());
        assert_eq!(overview_of(vec![sector("CLEAR"), wet()]).flagged[0].flag, SectorFlag::Slippery);
    }

    #[test]
    fn overtake_and_pit_lane_messages_from_a_real_replay() {
        use MessageKind::*;
        let kind = |v: Value| classify(&parse_message_item(&v).unwrap());
        for (item, expected) in [
            (json!({"Category": "Other", "SubCategory": "OvertakeMode", "Flag": "ENABLED", "Message": "OVERTAKE ENABLED"}), OvertakeEnabled),
            (json!({"Category": "Other", "SubCategory": "OvertakeMode", "Flag": "DISABLED", "Message": "OVERTAKE DISABLED"}), OvertakeDisabled),
            (json!({"Category": "Flag", "SubCategory": "PitExit", "Flag": "OPEN", "Scope": "Track", "Message": "GREEN LIGHT - PIT EXIT OPEN"}), PitExitOpen),
            (json!({"Category": "Other", "SubCategory": "PitExit", "Flag": "CLOSED", "Message": "PIT EXIT CLOSED"}), PitExitClosed),
            (json!({"Category": "Other", "Message": "PIT EXIT OPEN"}), PitExitOpen),
            (json!({"Category": "Other", "Message": "PIT ENTRY CLOSED"}), PitEntryClosed),
            (json!({"Category": "Other", "Message": "MARSHALS ON TRACK AT TURN 15"}), MarshalsOnTrack),
            (json!({"Category": "Other", "SubCategory": "SomethingNew", "Message": "MARSHALS ON TRACK AT TURN 15"}), MarshalsOnTrack),
            (json!({"Category": "Flag", "Flag": "", "Message": "MARSHALS ON TRACK AT TURN 15"}), MarshalsOnTrack),
        ] {
            assert_eq!(kind(item.clone()), Some(expected), "{item}");
        }
    }

    /// Values as MultiViewer gave them in the replay of Zandvoort 2026.
    fn clock_state(extrapolating: bool, paused: bool) -> Value {
        json!({
            "ExtrapolatedClock": {"Utc": "2026-08-23T13:33:00.994Z", "Remaining": "01:58:00", "Extrapolating": extrapolating},
            "liveTimingClock": {"paused": paused, "systemTime": "1796301945615", "trackTime": "1787492411190"}
        })
    }

    #[test]
    fn session_time_while_paused_does_not_move() {
        let state = clock_state(true, true);
        assert_eq!(session_remaining(&state, 1_796_301_945_615), Some(6650)); // 1:50:50
        assert_eq!(session_remaining(&state, 1_796_309_999_999), Some(6650));
    }

    #[test]
    fn session_time_counts_down_while_playing() {
        let state = clock_state(true, false);
        assert_eq!(session_remaining(&state, 1_796_301_945_615), Some(6650));
        assert_eq!(session_remaining(&state, 1_796_301_955_615), Some(6640));
        // Never below zero.
        assert_eq!(session_remaining(&state, 1_796_401_955_615), Some(0));
    }

    #[test]
    fn a_stopped_session_clock_is_shown_as_it_is() {
        assert_eq!(session_remaining(&clock_state(false, false), 1_796_309_999_999), Some(7080));
    }

    #[test]
    fn unusable_clock_data_shows_nothing() {
        let mut no_player = clock_state(true, false);
        no_player["liveTimingClock"] = Value::Null;
        let mut bad = clock_state(false, false);
        bad["ExtrapolatedClock"]["Remaining"] = json!("soon");
        for state in [json!({}), json!({"ExtrapolatedClock": null}), no_player, bad] {
            assert_eq!(session_remaining(&state, 0), None, "{state}");
        }
    }
}
