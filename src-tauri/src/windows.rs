//! Welke vensters er zijn. Zonder Tauri, zodat dit met `cargo test` te controleren is.

/// Labels van de overlay-vensters (zoals in `tauri.conf.json`).
/// Het configuratievenster (`config`) hoort hier bewust niet bij.
pub const OVERLAYS: [&str; 18] = [
    "racecontrol", "sectors", "crash", "radar", "moments", "missed", "battles", "quali", "potential", "pits", "tyres", "longruns", "crossover",
    "director", "driver1", "driver2", "driver3", "driver4",
];

/// Label van het configuratievenster.
pub const CONFIG: &str = "config";

pub fn is_overlay(label: &str) -> bool {
    OVERLAYS.contains(&label)
}

/// Vensters met een plaatsmodus: bij het openen zijn ze zichtbaar, sleepbaar en
/// aanpasbaar totdat je ze vastzet (Esc of Klaar). Een klik op een vergrendeld
/// venster ontgrendelt het weer. Alle overlay-vensters werken zo: één bediening voor allemaal.
pub const PLACEABLE: [&str; 18] = OVERLAYS;

pub fn is_placeable(label: &str) -> bool {
    PLACEABLE.contains(&label)
}

/// Kleinste grootte per venster in logische punten, gelijk aan de `MIN` van de
/// bijbehorende pagina. Een bewaarde maat wordt nooit kleiner hersteld.
pub fn min_size(label: &str) -> (f64, f64) {
    match label {
        "racecontrol" => (200.0, 28.0),
        "sectors" => (160.0, 60.0),
        "radar" => (280.0, 280.0),
        "moments" => (300.0, 220.0),
        "missed" => (320.0, 60.0),
        "battles" => (420.0, 120.0),
        "quali" => (420.0, 160.0),
        "potential" => (520.0, 180.0),
        "pits" => (360.0, 200.0),
        "tyres" => (420.0, 160.0),
        "longruns" => (480.0, 300.0),
        "crossover" => (440.0, 200.0),
        "director" => (360.0, 300.0),
        "driver1" | "driver2" | "driver3" | "driver4" => (260.0, 280.0),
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
            ("moments", include_str!("../../src/routes/moments/+page.svelte")),
            ("missed", include_str!("../../src/routes/missed/+page.svelte")),
            ("battles", include_str!("../../src/routes/battles/+page.svelte")),
            ("quali", include_str!("../../src/routes/quali/+page.svelte")),
            ("potential", include_str!("../../src/routes/potential/+page.svelte")),
            ("pits", include_str!("../../src/routes/pits/+page.svelte")),
            ("tyres", include_str!("../../src/routes/tyres/+page.svelte")),
            ("longruns", include_str!("../../src/routes/longruns/+page.svelte")),
            ("crossover", include_str!("../../src/routes/crossover/+page.svelte")),
            ("director", include_str!("../../src/routes/director/+page.svelte")),
            ("driver1", include_str!("../../src/routes/driver/+page.svelte")),
            ("driver4", include_str!("../../src/routes/driver/+page.svelte")),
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
