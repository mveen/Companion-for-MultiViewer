//! Plaats en grootte van overlay-vensters. Pure logica zonder Tauri, dus met
//! `cargo test` te controleren. Alle waarden zijn logische punten in de
//! coördinaten van alle schermen samen: de enige maat die op macOS hetzelfde
//! blijft op schermen van verschillende scherpte (Retina-laptop naast een
//! gewoon extern scherm). Echte pixels worden per scherm anders geteld.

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
    pub(crate) fn overlap_area(&self, other: &Rect) -> f64 {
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

/// Rekent echte pixels om naar logische punten met de schaal van het scherm (of
/// venster) waar die pixels bij horen.
pub fn to_logical(rect: Rect, scale: f64) -> Rect {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    Rect::new(rect.x / scale, rect.y / scale, rect.w / scale, rect.h / scale)
}

/// Het scherm waar het punt op ligt (bijvoorbeeld de muisaanwijzer).
pub fn monitor_at(x: f64, y: f64, monitors: &[Rect]) -> Option<Rect> {
    monitors
        .iter()
        .find(|m| x >= m.x && x < m.x + m.w && y >= m.y && y < m.y + m.h)
        .copied()
}

/// Een venster van `w` x `h` midden op het scherm. Past het niet, dan blijft de
/// linkerbovenhoek (met de titelbalk) op het scherm.
pub fn centered_on(monitor: Rect, w: f64, h: f64) -> Rect {
    Rect::new(
        monitor.x + ((monitor.w - w) / 2.0).max(0.0),
        monitor.y + ((monitor.h - h) / 2.0).max(0.0),
        w,
        h,
    )
}

/// Een venster met binnenmaat `w` x `h` en een titelbalk van `title` punten hoog,
/// zo nodig kleiner gemaakt zodat het helemaal in `area` past (het deel van het
/// scherm zonder menubalk en Dock), en daar in het midden gezet. Geeft de plek van
/// de buitenkant (met titelbalk) en de binnenmaat.
pub fn fit_window(area: Rect, w: f64, h: f64, title: f64, min_w: f64, min_h: f64) -> Rect {
    let w = w.min(area.w).max(min_w);
    let h = h.min(area.h - title).max(min_h);
    let outer = centered_on(area, w, h + title);
    Rect::new(outer.x, outer.y, w, h)
}

/// Een standaardplek (gemeten vanaf de linkerbovenhoek van een scherm) op dit
/// scherm, zo nodig naar binnen geschoven en verkleind zodat het venster past.
pub fn placed_on(monitor: Rect, offset: Rect) -> Rect {
    let w = offset.w.min(monitor.w);
    let h = offset.h.min(monitor.h);
    Rect::new(
        monitor.x + offset.x.min(monitor.w - w).max(0.0),
        monitor.y + offset.y.min(monitor.h - h).max(0.0),
        w,
        h,
    )
}

/// Het venster minstens `w` x `h` groot gemaakt, zo nodig opgeschoven zodat het op het
/// scherm blijft waar het nu het meest op staat. Het wordt nooit groter dan
/// dat scherm.
pub fn grown(rect: Rect, w: f64, h: f64, monitors: &[Rect]) -> Rect {
    let wanted = Rect::new(rect.x, rect.y, rect.w.max(w), rect.h.max(h));
    let screen = monitors
        .iter()
        .filter(|m| m.overlap_area(&rect) > 0.0)
        .max_by(|a, b| a.overlap_area(&rect).total_cmp(&b.overlap_area(&rect)));
    let Some(m) = screen else { return wanted };
    placed_on(*m, Rect::new(rect.x - m.x, rect.y - m.y, wanted.w, wanted.h))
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

/// Leest de bewaarde grootte van het configuratievenster (`{"w":..,"h":..}`).
/// Rommel of een onmogelijke maat geeft `None`: dan geldt de standaardmaat.
pub fn parse_size(text: &str) -> Option<(f64, f64)> {
    let value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    let w = value.get("w")?.as_f64()?;
    let h = value.get("h")?.as_f64()?;
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && w <= MAX_SIDE && h <= MAX_SIDE).then_some((w, h))
}

pub fn serialize_size(w: f64, h: f64) -> String {
    serde_json::json!({ "w": w.round(), "h": h.round() }).to_string()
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
    fn a_window_grows_and_stays_on_its_screen() {
        let screens = [SCREEN, SECOND];
        // Alleen de hoogte schiet tekort: plek en breedte blijven.
        let low = Rect::new(100.0, 200.0, 830.0, 102.0);
        assert_eq!(grown(low, 360.0, 300.0, &screens), Rect::new(100.0, 200.0, 830.0, 300.0));
        // Onder aan het tweede scherm: het schuift omhoog.
        let bottom = Rect::new(3000.0, 960.0, 300.0, 100.0);
        assert_eq!(grown(bottom, 360.0, 300.0, &screens), Rect::new(3000.0, 780.0, 360.0, 300.0));
        // Al groot genoeg: er verandert niets.
        let big = Rect::new(10.0, 10.0, 800.0, 600.0);
        assert_eq!(grown(big, 360.0, 300.0, &screens), big);
        // Op geen enkel scherm: alleen de maat verandert.
        assert_eq!(grown(low, 360.0, 300.0, &[]).h, 300.0);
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

    // MacBook (Retina, schaal 2) met rechts ernaast een extern scherm (schaal 1),
    // zoals macOS ze in punten neerlegt.
    const LAPTOP: Rect = Rect { x: 0.0, y: 0.0, w: 1512.0, h: 982.0 };
    const EXTERNAL: Rect = Rect { x: 1512.0, y: -200.0, w: 3440.0, h: 1440.0 };

    #[test]
    fn pixels_become_points_with_the_scale_of_their_own_screen() {
        // Zo meldt de vensterbibliotheek de twee schermen: elk keer zijn eigen schaal.
        let laptop = to_logical(Rect::new(0.0, 0.0, 3024.0, 1964.0), 2.0);
        let external = to_logical(Rect::new(1512.0, -200.0, 3440.0, 1440.0), 1.0);
        assert_eq!(laptop, LAPTOP);
        assert_eq!(external, EXTERNAL);
        // Een venster op het externe scherm houdt zijn maat, ook al start de app op de laptop.
        let window = to_logical(Rect::new(1800.0, 300.0, 900.0, 64.0), 1.0);
        assert_eq!(window, Rect::new(1800.0, 300.0, 900.0, 64.0));
        assert!(visible_enough(&window, &[laptop, external]));
    }

    #[test]
    fn a_broken_scale_is_ignored() {
        let r = Rect::new(10.0, 20.0, 30.0, 40.0);
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(to_logical(r, scale), r);
        }
    }

    #[test]
    fn the_screen_under_the_mouse_is_found() {
        let screens = [LAPTOP, EXTERNAL];
        assert_eq!(monitor_at(10.0, 10.0, &screens), Some(LAPTOP));
        assert_eq!(monitor_at(1511.9, 981.0, &screens), Some(LAPTOP));
        assert_eq!(monitor_at(1512.0, 10.0, &screens), Some(EXTERNAL));
        assert_eq!(monitor_at(3000.0, -150.0, &screens), Some(EXTERNAL));
        assert_eq!(monitor_at(100.0, -150.0, &screens), None);
        assert_eq!(monitor_at(f64::NAN, 0.0, &screens), None);
        assert_eq!(monitor_at(0.0, 0.0, &[]), None);
    }

    #[test]
    fn centering_uses_the_given_screen() {
        assert_eq!(centered_on(EXTERNAL, 460.0, 610.0), Rect::new(3002.0, 215.0, 460.0, 610.0));
        // Hoger dan het scherm: bovenkant blijft zichtbaar.
        assert_eq!(centered_on(LAPTOP, 460.0, 1200.0).y, 0.0);
    }

    #[test]
    fn a_default_place_moves_to_the_given_screen_and_stays_on_it() {
        let sectors = Rect::new(40.0, 190.0, 270.0, 700.0);
        assert_eq!(placed_on(EXTERNAL, sectors), Rect::new(1552.0, -10.0, 270.0, 700.0));
        let small = Rect::new(-800.0, 0.0, 800.0, 600.0);
        let r = placed_on(small, Rect::new(360.0, 60.0, 900.0, 700.0));
        assert_eq!(r, Rect::new(-800.0, 0.0, 800.0, 600.0));
    }

    #[test]
    fn a_window_that_fits_keeps_its_size_and_is_centred() {
        let area = Rect::new(0.0, 25.0, 1920.0, 1055.0);
        let r = fit_window(area, 1100.0, 960.0, 28.0, 420.0, 420.0);
        assert_eq!((r.w, r.h), (1100.0, 960.0));
        assert_eq!((r.x, r.y), (410.0, 25.0 + (1055.0 - 988.0) / 2.0));
    }

    #[test]
    fn a_window_too_tall_for_a_laptop_shrinks_to_the_free_area() {
        // MacBook Air 13": 1470 x 956, menubalk 37, geen Dock onderin.
        let area = Rect::new(0.0, 37.0, 1470.0, 919.0);
        let r = fit_window(area, 1100.0, 960.0, 28.0, 420.0, 420.0);
        assert_eq!((r.w, r.h), (1100.0, 891.0));
        assert_eq!(r.y, 37.0);
        let narrow = fit_window(Rect::new(0.0, 0.0, 800.0, 600.0), 1100.0, 960.0, 28.0, 420.0, 420.0);
        assert_eq!((narrow.x, narrow.w, narrow.h), (0.0, 800.0, 572.0));
    }

    #[test]
    fn the_settings_window_size_round_trips_and_rubbish_is_ignored() {
        assert_eq!(parse_size(&serialize_size(1234.4, 876.6)), Some((1234.0, 877.0)));
        for text in ["", "{", "{}", r#"{"w":0,"h":500}"#, r#"{"w":"a","h":500}"#, r#"{"w":1e9,"h":500}"#] {
            assert_eq!(parse_size(text), None, "{text}");
        }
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
