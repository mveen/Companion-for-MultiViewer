//! Which windows there are. Without Tauri, so that this can be checked with `cargo test`.

/// The overlay windows: label (as in `tauri.conf.json`) and smallest width and height in
/// logical points. The settings window (`config`) is deliberately not among them.
/// The windows themselves read `src/lib/windows.ts`; `windows.test.ts` compares the lists.
const WINDOWS: [(&str, f64, f64); 19] = [
    ("racecontrol", 200.0, 28.0),
    ("sectors", 160.0, 60.0),
    ("crash", 200.0, 120.0),
    ("radar", 280.0, 280.0),
    ("moments", 300.0, 220.0),
    ("missed", 320.0, 60.0),
    ("battles", 420.0, 120.0),
    ("quali", 420.0, 160.0),
    ("flying", 560.0, 130.0),
    ("potential", 520.0, 180.0),
    ("pits", 360.0, 200.0),
    ("tyres", 420.0, 160.0),
    ("longruns", 480.0, 300.0),
    ("crossover", 440.0, 200.0),
    ("director", 360.0, 300.0),
    ("driver1", 260.0, 280.0),
    ("driver2", 260.0, 280.0),
    ("driver3", 260.0, 280.0),
    ("driver4", 260.0, 280.0),
];

/// Labels of the overlay windows.
pub const OVERLAYS: [&str; WINDOWS.len()] = {
    let mut labels = [""; WINDOWS.len()];
    let mut i = 0;
    while i < labels.len() {
        labels[i] = WINDOWS[i].0;
        i += 1;
    }
    labels
};

/// The "My driver" windows.
pub const DRIVERS: [&str; 4] = ["driver1", "driver2", "driver3", "driver4"];

/// Label of the settings window.
pub const CONFIG: &str = "config";

pub fn is_overlay(label: &str) -> bool {
    OVERLAYS.contains(&label)
}

/// Windows with a placement mode: when opened they are visible, draggable and
/// resizable until you lock them (Esc or Done). A click on a locked
/// window unlocks it again. All overlay windows work this way: one way of working for all.
pub const PLACEABLE: [&str; OVERLAYS.len()] = OVERLAYS;

pub fn is_placeable(label: &str) -> bool {
    PLACEABLE.contains(&label)
}

/// Smallest size of a window. A saved size is never restored smaller.
pub fn min_size(label: &str) -> (f64, f64) {
    WINDOWS.iter().find(|(name, ..)| *name == label).map_or((200.0, 120.0), |(_, width, height)| (*width, *height))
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
    fn every_overlay_has_its_smallest_size() {
        assert_eq!(min_size("racecontrol"), (200.0, 28.0));
        assert_eq!(min_size("driver4"), (260.0, 280.0));
        assert_eq!(min_size("unknown"), (200.0, 120.0));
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
