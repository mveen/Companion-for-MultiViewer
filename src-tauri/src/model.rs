//! Pure logica zonder Tauri of netwerk: leest MultiViewer-gegevens en bepaalt
//! de status. Hierdoor is alles hier met `cargo test` te controleren.

use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// Baanstatus zoals F1 die doorgeeft (codes 1, 2, 4, 5, 6, 7).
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

/// Wat het venster nodig heeft om de baaninfo te tonen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub track: TrackState,
    pub track_message: String,
    pub session: String,
    /// Safety Car en de wedstrijdleiding meldde "SAFETY CAR IN THIS LAP": hij komt
    /// deze ronde binnen. F1's baanstatus blijft dan nog "4", alleen het bericht zegt het.
    pub safety_car_ending: bool,
}

impl Snapshot {
    /// Of er geracet kan worden. F1 zet de sessiestatus bij een race pas op "Started"
    /// als de lichten uitgaan: op de grid en in de formatieronde is het "Inactive", bij
    /// een onderbreking "Aborted". Een onbekende status telt als onderweg. Zelfde regel
    /// als `isUnderway` in src/lib/race.ts.
    pub fn underway(&self) -> bool {
        !matches!(self.session.as_str(), "Inactive" | "Aborted")
    }
}

/// Een bericht van de wedstrijdleiding.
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

/// Vlagstatus van één baansector (marshalsector).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SectorFlag {
    Yellow,
    DoubleYellow,
    /// Gladde baan ("TrackSurfaceSlippery").
    Slippery,
}

/// Een sector waar nu een vlag wappert. Sectoren die niet in de lijst staan zijn vrij.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlaggedSector {
    pub sector: u32,
    pub flag: SectorFlag,
}

/// Overzicht van alle sectoren, afgeleid van de berichten van de wedstrijdleiding.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectorOverview {
    /// Hoogste sectornummer dat in een bericht voorkwam (ook als het weer vrij is).
    pub highest: u32,
    /// Sectoren met een vlag, oplopend gesorteerd op nummer.
    pub flagged: Vec<FlaggedSector>,
    /// Aantal marshalsectoren van de baan, uit de baandata van MultiViewer.
    /// `None` zolang die nog niet binnen is.
    pub total: Option<u32>,
}

/// Welke baan en welk jaar de sessie heeft (sleutel voor de baandata).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CircuitRef {
    pub key: u32,
    pub year: u32,
}

/// Leest baansleutel en jaar uit `SessionInfo`. `None` als een van beide ontbreekt.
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

/// Aantal marshalsectoren in de baandata: het hoogste sectornummer.
/// `None` bij een onbruikbaar antwoord (geen lijst, geen geldige nummers).
pub fn marshal_sector_count(circuit: &Value) -> Option<u32> {
    let highest = circuit
        .get("marshalSectors")?
        .as_array()?
        .iter()
        .filter_map(|item| as_u32(item.get("number")))
        .max()?;
    (1..=200).contains(&highest).then_some(highest)
}

/// Toestand van de verbinding met MultiViewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConnectionState {
    /// MultiViewer bereikbaar, maar er loopt nog geen live timing of replay.
    WaitingForSession,
    /// Gegevens worden ontvangen.
    Connected,
    /// MultiViewer niet bereikbaar of foutmelding ontvangen.
    Disconnected { reason: String },
}

fn code_of(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Leest het object `f1LiveTimingState`. Geeft `None` als er geen sessiegegevens zijn.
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

/// Is het laatste bericht over de (echte) Safety Car "SAFETY CAR IN THIS LAP"?
/// Berichten over de VSC tellen niet mee ("VIRTUAL SAFETY CAR …", sinds 2026 "VSC …").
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

/// Leest één bericht. Zonder tekst is het geen bruikbaar bericht.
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

/// Alle bruikbare berichten van de wedstrijdleiding, oudste eerst.
/// `Messages` is een lijst, maar de ruwe F1-feed gebruikt een object met
/// cijfers als sleutels; beide worden gelezen.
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

/// Het meest recente bericht van de wedstijdleiding.
pub fn latest_message(state: &Value) -> Option<RaceControlMessage> {
    messages(state).pop()
}

/// Leidt per sector af of er een vlag wappert door de berichten van oud naar
/// nieuw af te spelen. Bij het terugspoelen van een replay klopt het dus
/// vanzelf: het overzicht wordt elke keer opnieuw opgebouwd.
///
/// - `YELLOW` / `DOUBLE YELLOW` met bereik `Sector`: sector krijgt die vlag.
/// - `CLEAR` / `GREEN` met bereik `Sector`: sector is weer vrij.
/// - `CLEAR` / `GREEN` met bereik `Track`: alle sectoren zijn weer vrij.
pub fn sector_overview(state: &Value) -> SectorOverview {
    let mut flags: std::collections::BTreeMap<u32, SectorFlag> = std::collections::BTreeMap::new();
    let mut highest = 0u32;

    for message in messages(state) {
        let scope = message.scope.as_deref().unwrap_or("").to_uppercase();
        let flag = message.flag.as_deref().unwrap_or("").to_uppercase();
        let clears = flag == "CLEAR" || flag == "GREEN";

        // Een gladde baan heeft geen bereik en vaak geen sectorveld: het nummer
        // staat dan in de tekst. Een latere vlag of "clear" voor die sector vervangt het.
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

/// Het sectornummer na het woord "SECTOR" ("... IN TRACK SECTOR 7").
/// Andere getallen in de tekst (bochten, tijden) tellen niet.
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

/// "01:58:00" (eventueel met fractie) als milliseconden.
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

/// Resterende sessietijd in hele seconden (naar boven afgerond).
///
/// `ExtrapolatedClock` zegt hoeveel tijd er op moment `Utc` over was. Loopt de klok
/// (`Extrapolating`), dan trekken we af wat er sindsdien in de sessie verstreken is.
/// Dat moment komt uit `liveTimingClock` van MultiViewer, zodat pauzeren en spoelen
/// in een replay kloppen. `now_ms` is de klok van deze computer (sinds 1970).
/// `None` als het niet betrouwbaar te bepalen is: dan tonen we niets.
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

/// Soort bericht van de wedstrijdleiding; bepaalt welk icoon het venster toont.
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

/// Bepaalt of een bericht in het race control-venster hoort en van welk soort het is.
/// `None` betekent: niet tonen.
///
/// Dit volgt de keuze van het venster "Single Race Control Message" van UF1:
/// een vaste lijst categorieën (de subcategorie gaat voor de categorie), van de
/// vlaggen alleen zwart-wit en zwart-oranje, en van de Safety Car alleen
/// twee berichten. Gele/rode/blauwe vlaggen, sectorvlaggen en "TRACK CLEAR" horen
/// er dus niet bij. Toegevoegd: een drive-through penalty wordt altijd getoond, net
/// als standing/rolling start en een extra formatieronde. Bewust niet getoond:
/// "RACE START" en de geblokte vlag.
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
    // "PENALTY SERVED - 5 SECOND TIME PENALTY FOR ...": aan de tekst herkend, vóór
    // de categorie, zodat het niet als nieuwe straf verschijnt.
    if text.contains("PENALTY SERVED") {
        return Some(PenaltyServed);
    }
    // "MARSHALS ON TRACK AT TURN 15": aan de tekst herkend, ongeacht categorie en
    // subcategorie (de feed geeft er geen vaste categorie voor).
    if text.contains("MARSHALS ON TRACK") {
        return Some(MarshalsOnTrack);
    }
    // Startberichten worden aan de tekst herkend, ongeacht categorie en vlag.
    // Berichten van de stewards over een coureur houden hun eigen soort.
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
        // "PIT EXIT OPEN" komt na de start zonder subcategorie en vlag.
        "Other" => pit_lane_kind(&text).unwrap_or(Other),
        _ if text.contains("DRIVE THROUGH PENALTY") => DriveThroughPenalty,
        _ => return None,
    };
    Some(kind)
}

/// Herkent een aankondiging over de (her)start. Teksten over een coureur of een
/// overtreding horen daar niet bij.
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

/// Herkent een pitstraatbericht aan het einde van de tekst.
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

/// Een coureur die in een bericht genoemd wordt, met de teamkleur uit MultiViewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverTag {
    pub number: String,
    pub tla: String,
    /// Teamkleur als "#RRGGBB".
    pub colour: String,
}

fn valid_colour(raw: &str) -> Option<String> {
    let hex = raw.trim().trim_start_matches('#');
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex.to_uppercase()))
}

/// Zoekt "43 (COL)" in de tekst en geeft de teamkleur uit `DriverList` (sleutel: startnummer).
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

/// Een bericht zoals het race control-venster het toont.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayMessage {
    pub utc: String,
    pub lap: Option<u32>,
    pub message: String,
    pub kind: MessageKind,
    pub drivers: Vec<DriverTag>,
}

/// Alle berichten die het venster mag tonen, oudste eerst.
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

/// Blauwe vlaggen voor een coureur ("WAVED BLUE FLAG FOR CAR 23 (ALB) ..."): alleen voor
/// de regisseur, niet voor het race control-venster. Oudste eerst.
pub fn blue_flags(state: &Value) -> Vec<DisplayMessage> {
    let driver_list = state.get("DriverList").filter(|v| !v.is_null());
    messages(state)
        .into_iter()
        .filter(|m| m.flag.as_deref().is_some_and(|f| f.eq_ignore_ascii_case("BLUE")))
        .filter_map(|m| {
            let drivers = drivers_in(&m.message, driver_list);
            (!drivers.is_empty()).then_some(DisplayMessage { drivers, utc: m.utc, lap: m.lap, message: m.message, kind: MessageKind::Other })
        })
        .collect()
}

/// Hoeveel nieuwe berichten er hooguit tegelijk worden doorgegeven (bij een grote
/// sprong in een replay zou je anders tientallen berichten na elkaar zien).
pub const MAX_NEW_AT_ONCE: usize = 3;

/// Houdt bij welke berichten al gezien zijn en geeft alleen de nieuwe door.
///
/// - De eerste keer (na het starten, of nadat er geen sessie was) wordt alles als
///   "al gezien" beschouwd: oude berichten verschijnen niet opnieuw.
/// - Spoel je terug in een replay, dan worden de verdwenen berichten vergeten; ze
///   zijn weer nieuw zodra de replay er opnieuw langskomt.
#[derive(Debug, Default)]
pub struct MessageTracker {
    seen: Option<std::collections::HashSet<String>>,
}

fn key(message: &DisplayMessage) -> String {
    format!("{}|{}", message.utc, message.message)
}

impl MessageTracker {
    /// Geen sessie: de volgende gegevens zijn weer een nieuw beginpunt.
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

/// Wachttijd na een mislukte poging: 1, 2, 4, 8 en daarna maximaal 10 seconden.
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
        // Echte F1-data levert berichten soms als genummerd object.
        assert!(with("4", json!({ "0": deployed, "1": in_lap })));
        // Een nieuwe Safety Car later in de race begint opnieuw.
        let again = json!({ "Utc": "2026-08-30T15:50:00", "Category": "SafetyCar", "Message": "SAFETY CAR DEPLOYED" });
        assert!(!with("4", json!([deployed, in_lap, again])));
        // Alleen onder de Safety Car zelf; een VSC-bericht telt niet.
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

    // Echte berichten, zoals MultiViewer ze teruggaf.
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
    // --- baandata ---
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

    // --- sectoroverzicht ---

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
        // Volgorde 2, 3, 10: dubbelgeel in 3, geel in 8, daarna sector 3 vrij.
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

    // --- welke berichten het venster toont ---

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
            // Ook zonder subcategorie, als de categorie zelf zo heet.
            assert_eq!(classify(&msg(name, None, None, "x")), Some(kind), "{name}");
        }
    }

    #[test]
    fn subcategory_wins_over_category() {
        // "Other" met een onbekende subcategorie (bijv. luifels) wordt niet getoond.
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

    // --- coureurs en teamkleur ---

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
        assert!(drivers_in("CAR 87 (BEA) NOTED", Some(&list)).is_empty()); // lege kleur
        assert!(drivers_in("CAR 99 (XXX) NOTED", Some(&list)).is_empty()); // onbekend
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

    // --- bericht voor het venster ---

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

    #[test]
    fn blue_flags_are_only_for_the_director() {
        let mut state = feed();
        state["RaceControlMessages"]["Messages"].as_array_mut().unwrap().push(json!({
            "Utc": "t4", "Lap": 2, "Category": "Flag", "Flag": "BLUE", "Scope": "Driver", "RacingNumber": "43",
            "Message": "WAVED BLUE FLAG FOR CAR 43 (COL) TIMED AT 15:42:01" }));
        let blue = blue_flags(&state);
        assert_eq!(blue.len(), 1);
        assert_eq!(blue[0].drivers[0].tla, "COL");
        assert!(displayable_messages(&state).iter().all(|m| !m.message.contains("BLUE")));
        assert!(blue_flags(&feed()).is_empty());
    }

    // --- nieuwe berichten bijhouden ---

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
        // Terugspoelen: b bestaat nog niet.
        assert!(t.update(&[dm("a")]).is_empty());
        // Opnieuw voorbij b: weer nieuw.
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

    /// Waarden zoals MultiViewer ze gaf bij de replay van Zandvoort 2026.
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
        // Nooit onder nul.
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
