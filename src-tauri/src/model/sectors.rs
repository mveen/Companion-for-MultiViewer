//! In which sectors a flag is waving, worked out from the messages from Race Control.

use super::messages;
use serde::Serialize;
use serde_json::Value;

/// Flag state of one track sector (marshal sector).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SectorFlag {
    Yellow,
    DoubleYellow,
    /// Slippery track ("TrackSurfaceSlippery").
    Slippery,
}

/// A sector where a flag is waving now. Sectors that are not in the list are clear.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FlaggedSector {
    pub sector: u32,
    pub flag: SectorFlag,
}

/// Overview of all sectors, derived from the Race Control messages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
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
            if let Some(sector) =
                message.sector.or_else(|| sector_in_text(&message.message)).filter(|n| (1..=200).contains(n))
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
        flagged: flags.into_iter().map(|(sector, flag)| FlaggedSector { sector, flag }).collect(),
        total: None,
    }
}

/// The sector number after the word "SECTOR" ("... IN TRACK SECTOR 7"). Other numbers in the
/// text (corners, times) do not count.
fn sector_in_text(text: &str) -> Option<u32> {
    let upper = text.to_uppercase();
    let (_, after) = upper.split_once("SECTOR")?;
    let digits: String = after.trim_start().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::super::sample_messages;
    use super::*;
    use serde_json::json;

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
        assert_eq!(flagged(&o), vec![(7, SectorFlag::DoubleYellow), (14, SectorFlag::Yellow)]);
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
    fn overview_matches_the_sample_messages() {
        let o = sector_overview(&sample_messages());
        assert_eq!(flagged(&o), vec![(7, SectorFlag::DoubleYellow), (14, SectorFlag::Yellow)]);
        assert_eq!(o.highest, 14);
    }

    #[test]
    fn overview_serializes_for_the_frontend() {
        let o = sector_overview(&sample_messages());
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
        let sector =
            |flag: &str| json!({"Category": "Flag", "Flag": flag, "Scope": "Sector", "Sector": 7, "Message": "x"});
        let track = json!({"Category": "Flag", "Flag": "CLEAR", "Scope": "Track", "Message": "TRACK CLEAR"});
        assert_eq!(overview_of(vec![wet(), sector("YELLOW")]).flagged[0].flag, SectorFlag::Yellow);
        assert!(overview_of(vec![wet(), sector("CLEAR")]).flagged.is_empty());
        assert!(overview_of(vec![wet(), track]).flagged.is_empty());
        assert_eq!(overview_of(vec![sector("CLEAR"), wet()]).flagged[0].flag, SectorFlag::Slippery);
    }
}
