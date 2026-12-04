//! Welke vensters er zijn. Zonder Tauri, zodat dit met `cargo test` te controleren is.

/// Labels van de overlay-vensters (zoals in `tauri.conf.json`).
/// Het configuratievenster (`config`) hoort hier bewust niet bij.
pub const OVERLAYS: [&str; 4] = ["main", "racecontrol", "sectors", "crash"];

/// Label van het configuratievenster.
pub const CONFIG: &str = "config";

pub fn is_overlay(label: &str) -> bool {
    OVERLAYS.contains(&label)
}

/// Vensters met een plaatsmodus: bij het openen zijn ze zichtbaar, sleepbaar en
/// aanpasbaar totdat je ze vastzet (Esc of Klaar). Een klik op een vergrendeld
/// venster ontgrendelt het weer. Alle overlay-vensters werken zo: één bediening voor allemaal.
pub const PLACEABLE: [&str; 4] = ["main", "racecontrol", "sectors", "crash"];

pub fn is_placeable(label: &str) -> bool {
    PLACEABLE.contains(&label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlays_are_recognised() {
        assert!(is_overlay("main"));
        assert!(is_overlay("racecontrol"));
        assert!(is_overlay("sectors"));
        assert!(is_overlay("crash"));
    }


    #[test]
    fn every_overlay_but_not_the_config_window_is_placeable() {
        for label in OVERLAYS {
            assert!(is_placeable(label), "{label}");
        }
        assert!(!is_placeable(CONFIG));
        assert!(!is_placeable(""));
        assert!(PLACEABLE.iter().all(|l| is_overlay(l)));
    }

    #[test]
    fn config_and_unknown_labels_are_not_overlays() {
        assert!(!is_overlay(CONFIG));
        assert!(!is_overlay(""));
        assert!(!is_overlay("Main"));
        assert!(!is_overlay("racecontrol "));
    }
}
