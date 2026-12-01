//! Welke vensters er zijn. Zonder Tauri, zodat dit met `cargo test` te controleren is.

/// Labels van de overlay-vensters (zoals in `tauri.conf.json`).
/// Het configuratievenster (`config`) hoort hier bewust niet bij.
pub const OVERLAYS: [&str; 3] = ["main", "racecontrol", "sectors"];

/// Label van het configuratievenster.
pub const CONFIG: &str = "config";

pub fn is_overlay(label: &str) -> bool {
    OVERLAYS.contains(&label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlays_are_recognised() {
        assert!(is_overlay("main"));
        assert!(is_overlay("racecontrol"));
        assert!(is_overlay("sectors"));
    }

    #[test]
    fn config_and_unknown_labels_are_not_overlays() {
        assert!(!is_overlay(CONFIG));
        assert!(!is_overlay(""));
        assert!(!is_overlay("Main"));
        assert!(!is_overlay("racecontrol "));
    }
}
