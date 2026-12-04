//! Welke vensters er zijn. Zonder Tauri, zodat dit met `cargo test` te controleren is.

/// Labels van de overlay-vensters (zoals in `tauri.conf.json`).
/// Het configuratievenster (`config`) hoort hier bewust niet bij.
pub const OVERLAYS: [&str; 4] = ["racecontrol", "sectors", "crash", "radar"];

/// Label van het configuratievenster.
pub const CONFIG: &str = "config";

pub fn is_overlay(label: &str) -> bool {
    OVERLAYS.contains(&label)
}

/// Vensters met een plaatsmodus: bij het openen zijn ze zichtbaar, sleepbaar en
/// aanpasbaar totdat je ze vastzet (Esc of Klaar). Een klik op een vergrendeld
/// venster ontgrendelt het weer. Alle overlay-vensters werken zo: één bediening voor allemaal.
pub const PLACEABLE: [&str; 4] = ["racecontrol", "sectors", "crash", "radar"];

pub fn is_placeable(label: &str) -> bool {
    PLACEABLE.contains(&label)
}

/// Kleinste grootte per venster in logische punten, gelijk aan de `MIN` van de
/// bijbehorende pagina. Een bewaarde maat wordt nooit kleiner hersteld.
pub fn min_size(label: &str) -> (f64, f64) {
    match label {
        "racecontrol" => (200.0, 28.0),
        "sectors" => (150.0, 260.0),
        "radar" => (280.0, 280.0),
        _ => (200.0, 120.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlays_are_recognised() {
        assert!(is_overlay("racecontrol"));
        assert!(is_overlay("sectors"));
        assert!(is_overlay("crash"));
        assert!(is_overlay("radar"));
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
    fn minimum_sizes_match_the_pages() {
        let pages = [
            ("racecontrol", include_str!("../../src/routes/racecontrol/+page.svelte")),
            ("sectors", include_str!("../../src/routes/sectors/+page.svelte")),
            ("crash", include_str!("../../src/routes/crash/+page.svelte")),
            ("radar", include_str!("../../src/routes/radar/+page.svelte")),
        ];
        for (label, page) in pages {
            let (w, h) = min_size(label);
            let line = format!("const MIN = {{ width: {w}, height: {h} }};");
            assert!(page.contains(&line), "{label}: {line}");
        }
    }

    #[test]
    fn config_and_unknown_labels_are_not_overlays() {
        assert!(!is_overlay(CONFIG));
        assert!(!is_overlay("main"));
        assert!(!is_overlay(""));
        assert!(!is_overlay("Sectors"));
        assert!(!is_overlay("racecontrol "));
    }
}
