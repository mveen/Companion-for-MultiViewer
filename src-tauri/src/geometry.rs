//! Plaats en grootte van overlay-vensters. Pure logica zonder Tauri, dus met
//! `cargo test` te controleren. Alle waarden zijn echte schermpixels (fysiek),
//! in de coördinaten van alle schermen samen; dat klopt ook met meerdere
//! schermen van verschillende scherpte.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Minimale grootte (in logische punten) van een venster dat de gebruiker intekent.
pub const MIN_WIDTH: f64 = 200.0;
pub const MIN_HEIGHT: f64 = 120.0;
/// Grens tegen onzin (een venster van miljoenen pixels).
const MAX_SIDE: f64 = 20_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.w.is_finite() && self.h.is_finite()
    }

    fn area(&self) -> f64 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    /// Oppervlakte van het gedeelte dat beide rechthoeken delen.
    fn overlap_area(&self, other: &Rect) -> f64 {
        let w = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let h = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h }
    }
}

/// Maakt van een getrokken rechthoek een bruikbare: eindig, met het begin links
/// boven (ook als er van rechtsonder naar linksboven is getrokken), niet kleiner
/// dan `min_w` x `min_h` en niet absurd groot. Geeft `None` bij rommel.
pub fn clamp_rect(rect: Rect, min_w: f64, min_h: f64) -> Option<Rect> {
    if !rect.is_finite() {
        return None;
    }
    let (mut x, mut w) = (rect.x, rect.w);
    let (mut y, mut h) = (rect.y, rect.h);
    if w < 0.0 {
        x += w;
        w = -w;
    }
    if h < 0.0 {
        y += h;
        h = -h;
    }
    Some(Rect {
        x,
        y,
        w: w.max(min_w).min(MAX_SIDE),
        h: h.max(min_h).min(MAX_SIDE),
    })
}

/// Is het grootste deel van het venster op een van de schermen te zien?
/// Zo niet (scherm losgekoppeld, andere indeling), dan vragen we de gebruiker
/// opnieuw om een plek te kiezen in plaats van een onvindbaar venster te tonen.
pub fn visible_enough(rect: &Rect, monitors: &[Rect]) -> bool {
    if !rect.is_finite() || rect.area() <= 0.0 {
        return false;
    }
    let visible: f64 = monitors.iter().map(|m| rect.overlap_area(m)).sum();
    visible >= rect.area() * 0.5
}

/// Leest het bewaarde bestand. Rommel of een kapot bestand geeft een lege lijst;
/// kapotte of onzichtbare regels worden overgeslagen.
pub fn parse_saved(text: &str) -> BTreeMap<String, Rect> {
    let Ok(map) = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(text) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(label, value)| {
            let rect: Rect = serde_json::from_value(value).ok()?;
            (rect.is_finite() && rect.w > 0.0 && rect.h > 0.0).then_some((label, rect))
        })
        .collect()
}

pub fn serialize_saved(saved: &BTreeMap<String, Rect>) -> String {
    serde_json::to_string_pretty(saved).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x: 0.0, y: 0.0, w: 2880.0, h: 1800.0 };
    const SECOND: Rect = Rect { x: 2880.0, y: 0.0, w: 1920.0, h: 1080.0 };

    #[test]
    fn a_normal_selection_is_kept() {
        let r = Rect::new(100.0, 200.0, 800.0, 400.0);
        assert_eq!(clamp_rect(r, 200.0, 120.0), Some(r));
    }

    #[test]
    fn dragging_backwards_gives_the_same_rectangle() {
        // Van rechtsonder (900, 600) naar linksboven (100, 200).
        let r = clamp_rect(Rect::new(900.0, 600.0, -800.0, -400.0), 200.0, 120.0).unwrap();
        assert_eq!(r, Rect::new(100.0, 200.0, 800.0, 400.0));
    }

    #[test]
    fn small_selections_grow_to_the_minimum() {
        let r = clamp_rect(Rect::new(10.0, 10.0, 50.0, 20.0), 200.0, 120.0).unwrap();
        assert_eq!((r.w, r.h), (200.0, 120.0));
        assert_eq!((r.x, r.y), (10.0, 10.0));
    }

    #[test]
    fn huge_or_broken_values_are_handled() {
        let r = clamp_rect(Rect::new(0.0, 0.0, 1.0e12, 1.0e12), 200.0, 120.0).unwrap();
        assert_eq!((r.w, r.h), (20_000.0, 20_000.0));
        assert_eq!(clamp_rect(Rect::new(f64::NAN, 0.0, 300.0, 300.0), 200.0, 120.0), None);
        assert_eq!(clamp_rect(Rect::new(0.0, 0.0, f64::INFINITY, 300.0), 200.0, 120.0), None);
    }

    #[test]
    fn a_window_on_a_screen_is_visible() {
        let r = Rect::new(100.0, 100.0, 760.0, 600.0);
        assert!(visible_enough(&r, &[SCREEN]));
        assert!(visible_enough(&r, &[SCREEN, SECOND]));
    }

    #[test]
    fn a_window_on_a_disconnected_screen_is_not_visible() {
        let on_second = Rect::new(3000.0, 100.0, 760.0, 600.0);
        assert!(visible_enough(&on_second, &[SCREEN, SECOND]));
        assert!(!visible_enough(&on_second, &[SCREEN]));
    }

    #[test]
    fn mostly_off_screen_is_not_visible_but_half_is() {
        assert!(!visible_enough(&Rect::new(2700.0, 100.0, 760.0, 600.0), &[SCREEN]));
        assert!(visible_enough(&Rect::new(2500.0, 100.0, 760.0, 600.0), &[SCREEN]));
        assert!(!visible_enough(&Rect::new(-5000.0, -5000.0, 760.0, 600.0), &[SCREEN]));
    }

    #[test]
    fn a_window_across_two_screens_counts_both_parts() {
        let across = Rect::new(2600.0, 100.0, 600.0, 400.0);
        assert!(!visible_enough(&across, &[SCREEN]));
        assert!(visible_enough(&across, &[SCREEN, SECOND]));
    }

    #[test]
    fn nothing_is_visible_without_screens_or_with_broken_values() {
        let r = Rect::new(0.0, 0.0, 300.0, 300.0);
        assert!(!visible_enough(&r, &[]));
        assert!(!visible_enough(&Rect::new(f64::NAN, 0.0, 300.0, 300.0), &[SCREEN]));
        assert!(!visible_enough(&Rect::new(0.0, 0.0, 0.0, 300.0), &[SCREEN]));
    }

    #[test]
    fn saved_geometry_round_trips() {
        let mut saved = BTreeMap::new();
        saved.insert("crash".to_string(), Rect::new(10.0, 20.0, 700.0, 300.0));
        saved.insert("sectors".to_string(), Rect::new(-30.5, 5.0, 270.0, 700.0));
        assert_eq!(parse_saved(&serialize_saved(&saved)), saved);
    }

    #[test]
    fn broken_saved_files_never_fail() {
        for text in ["", "kapot", "[]", "null", "5", "{\"crash\": 5}", "{\"crash\": {\"x\": 1}}"] {
            assert!(parse_saved(text).is_empty(), "{text}");
        }
        let mixed = r#"{"crash":{"x":1,"y":2,"w":300,"h":200},"bad":{"x":1,"y":2,"w":-5,"h":200},"worse":"x"}"#;
        let parsed = parse_saved(mixed);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed["crash"], Rect::new(1.0, 2.0, 300.0, 200.0));
    }
}
