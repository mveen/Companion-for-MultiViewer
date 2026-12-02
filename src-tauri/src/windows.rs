//! Welke vensters er zijn. Zonder Tauri, zodat dit met `cargo test` te controleren is.

/// Labels van de overlay-vensters (zoals in `tauri.conf.json`).
/// Het configuratievenster (`config`) hoort hier bewust niet bij.
pub const OVERLAYS: [&str; 4] = ["main", "racecontrol", "sectors", "crash"];

/// Label van het configuratievenster.
pub const CONFIG: &str = "config";

/// Voorvoegsel van de doorzichtige lagen waarop een rechthoek wordt getrokken
/// (één per scherm: `picker-0`, `picker-1`, ...).
pub const PICKER_PREFIX: &str = "picker-";

pub fn is_overlay(label: &str) -> bool {
    OVERLAYS.contains(&label)
}

pub fn is_picker(label: &str) -> bool {
    label.starts_with(PICKER_PREFIX)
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
    fn pickers_are_recognised_and_are_not_overlays() {
        assert!(is_picker("picker-0"));
        assert!(is_picker("picker-12"));
        assert!(!is_picker("crash"));
        assert!(!is_picker("config"));
        assert!(!is_picker(""));
        assert!(!is_overlay("picker-0"));
    }

    #[test]
    fn config_and_unknown_labels_are_not_overlays() {
        assert!(!is_overlay(CONFIG));
        assert!(!is_overlay(""));
        assert!(!is_overlay("Main"));
        assert!(!is_overlay("racecontrol "));
    }
}
