//! Which kind of message from Race Control it is, and whether the window shows it.

use super::RaceControlMessage;
use serde::Serialize;

/// Kind of Race Control message; determines which icon the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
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
    let effective = message.sub_category.as_deref().filter(|s| !s.is_empty()).unwrap_or(&message.category);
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
    if !effective.starts_with("Incident")
        && !effective.ends_with("Penalty")
        && let Some(kind) = start_kind(&text)
    {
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

#[cfg(test)]
mod tests {
    use super::super::parse_message_item;
    use super::*;
    use serde_json::{Value, json};

    fn msg(category: &str, sub: Option<&str>, flag: Option<&str>, text: &str) -> RaceControlMessage {
        RaceControlMessage {
            utc: "2026-08-23T12:20:20".into(),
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
            for (category, sub) in
                [("Other", None), ("Flag", None), ("SafetyCar", None), ("Other", Some("SomethingNew"))]
            {
                assert_eq!(classify(&msg(category, sub, None, text)), Some(kind), "{text} {category} {sub:?}");
            }
        }
    }

    #[test]
    fn steward_messages_about_a_start_keep_their_own_kind() {
        use MessageKind::*;
        let noted = msg(
            "Other",
            Some("IncidentNoted"),
            None,
            "INCIDENT INVOLVING CAR 5 (BOR) NOTED - STANDING START INFRINGEMENT",
        );
        assert_eq!(classify(&noted), Some(IncidentNoted));
        let penalty = msg(
            "Other",
            Some("TimePenalty"),
            None,
            "5 SECOND TIME PENALTY FOR CAR 5 (BOR) - ROLLING START INFRINGEMENT",
        );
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
            "FIA STEWARDS: PENALTY SERVED - 5 SECOND TIME PENALTY FOR CAR 23 (ALB) (14:40:00)",
            "FIA STEWARDS: PENALTY SERVED - DRIVE THROUGH PENALTY FOR CAR 23 (ALB)",
        ] {
            for sub in
                [None, Some("PenaltyServed"), Some("TimePenalty"), Some("DriveThroughPenalty"), Some("SomethingNew")]
            {
                assert_eq!(
                    classify(&msg("Other", sub, None, text)),
                    Some(MessageKind::PenaltyServed),
                    "{text} {sub:?}"
                );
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
        assert_eq!(classify(&msg("SafetyCar", None, None, "SAFETY CAR THROUGH THE PIT LANE")), Some(SafetyCarPitLane));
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
                "FIA STEWARDS: DRIVE THROUGH PENALTY FOR CAR 43 (COL) - YELLOW FLAG INFRINGEMENT (15:10:00)"
            )),
            Some(MessageKind::DriveThroughPenalty)
        );
        assert_eq!(classify(&msg("Other", Some("SomethingNew"), None, "SOMETHING ELSE")), None);
    }

    #[test]
    fn overtake_and_pit_lane_messages() {
        use MessageKind::*;
        let kind = |v: Value| classify(&parse_message_item(&v).unwrap());
        for (item, expected) in [
            (
                json!({"Category": "Other", "SubCategory": "OvertakeMode", "Flag": "ENABLED", "Message": "OVERTAKE ENABLED"}),
                OvertakeEnabled,
            ),
            (
                json!({"Category": "Other", "SubCategory": "OvertakeMode", "Flag": "DISABLED", "Message": "OVERTAKE DISABLED"}),
                OvertakeDisabled,
            ),
            (
                json!({"Category": "Flag", "SubCategory": "PitExit", "Flag": "OPEN", "Scope": "Track", "Message": "GREEN LIGHT - PIT EXIT OPEN"}),
                PitExitOpen,
            ),
            (
                json!({"Category": "Other", "SubCategory": "PitExit", "Flag": "CLOSED", "Message": "PIT EXIT CLOSED"}),
                PitExitClosed,
            ),
            (json!({"Category": "Other", "Message": "PIT EXIT OPEN"}), PitExitOpen),
            (json!({"Category": "Other", "Message": "PIT ENTRY CLOSED"}), PitEntryClosed),
            (json!({"Category": "Other", "Message": "MARSHALS ON TRACK AT TURN 15"}), MarshalsOnTrack),
            (
                json!({"Category": "Other", "SubCategory": "SomethingNew", "Message": "MARSHALS ON TRACK AT TURN 15"}),
                MarshalsOnTrack,
            ),
            (json!({"Category": "Flag", "Flag": "", "Message": "MARSHALS ON TRACK AT TURN 15"}), MarshalsOnTrack),
        ] {
            assert_eq!(kind(item.clone()), Some(expected), "{item}");
        }
    }
}
