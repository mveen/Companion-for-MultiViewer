//! Position and size of overlay windows. Pure logic without Tauri, so it can be checked
//! with `cargo test`. All values are logical points in the
//! coordinates of all screens together: the only measure that stays the same on macOS
//! on screens of different sharpness (a Retina laptop next to an
//! ordinary external screen). Real pixels are counted differently per screen.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Minimum size (in logical points) of a window that the user resizes.
pub const MIN_WIDTH: f64 = 200.0;
pub const MIN_HEIGHT: f64 = 120.0;
/// Limit against nonsense (a window of millions of pixels).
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

    /// Area of the part that both rectangles share.
    pub(crate) fn overlap_area(&self, other: &Rect) -> f64 {
        let w = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let h = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h }
    }
}

/// Turns a drawn rectangle into a usable one: finite, starting at the top
/// left (also when it was drawn from bottom right to top left), not smaller
/// than `min_w` x `min_h` and not absurdly large. Gives `None` for rubbish.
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
    Some(Rect { x, y, w: w.max(min_w).min(MAX_SIDE), h: h.max(min_h).min(MAX_SIDE) })
}

/// Converts real pixels to logical points with the scale of the screen (or
/// window) those pixels belong to.
pub fn to_logical(rect: Rect, scale: f64) -> Rect {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    Rect::new(rect.x / scale, rect.y / scale, rect.w / scale, rect.h / scale)
}

/// The screen the point is on (for example the mouse pointer).
pub fn monitor_at(x: f64, y: f64, monitors: &[Rect]) -> Option<Rect> {
    monitors.iter().find(|m| x >= m.x && x < m.x + m.w && y >= m.y && y < m.y + m.h).copied()
}

/// A window of `w` x `h` in the middle of the screen. If it does not fit, the
/// top left corner (with the title bar) stays on the screen.
pub fn centered_on(monitor: Rect, w: f64, h: f64) -> Rect {
    Rect::new(monitor.x + ((monitor.w - w) / 2.0).max(0.0), monitor.y + ((monitor.h - h) / 2.0).max(0.0), w, h)
}

/// A window with inner size `w` x `h` and a title bar `title` points high,
/// made smaller if necessary so that it fits entirely in `area` (the part of the
/// screen without the menu bar and Dock), and centred there. Gives the position of
/// the outside (with title bar) and the inner size.
pub fn fit_window(area: Rect, w: f64, h: f64, title: f64, min_w: f64, min_h: f64) -> Rect {
    let w = w.min(area.w).max(min_w);
    let h = h.min(area.h - title).max(min_h);
    let outer = centered_on(area, w, h + title);
    Rect::new(outer.x, outer.y, w, h)
}

/// A default position (measured from the top left corner of a screen) on this
/// screen, moved inwards and made smaller if necessary so that the window fits.
pub fn placed_on(monitor: Rect, offset: Rect) -> Rect {
    let w = offset.w.min(monitor.w);
    let h = offset.h.min(monitor.h);
    Rect::new(monitor.x + offset.x.min(monitor.w - w).max(0.0), monitor.y + offset.y.min(monitor.h - h).max(0.0), w, h)
}

/// Where a window that has to come back into view goes: at its default position on this screen, or
/// in the corner where the least of it disappears behind `covers` (the settings window, which lies
/// on top of the others, and windows that were just put down). It always fits on the screen.
pub fn in_view(area: Rect, offset: Rect, covers: &[Rect]) -> Rect {
    let hidden = |spot: &Rect| covers.iter().map(|c| spot.overlap_area(c)).sum::<f64>();
    let mut best = placed_on(area, offset);
    for (x, y) in [(0.0, 0.0), (area.w, 0.0), (0.0, area.h), (area.w, area.h)] {
        let corner = placed_on(area, Rect::new(x, y, offset.w, offset.h));
        if hidden(&corner) < hidden(&best) {
            best = corner;
        }
    }
    best
}

/// The window made at least `w` x `h` in size, moved if necessary so that it stays on
/// the screen it is mostly on now. It never becomes larger than
/// that screen.
pub fn grown(rect: Rect, w: f64, h: f64, monitors: &[Rect]) -> Rect {
    let wanted = Rect::new(rect.x, rect.y, rect.w.max(w), rect.h.max(h));
    let screen = monitors
        .iter()
        .filter(|m| m.overlap_area(&rect) > 0.0)
        .max_by(|a, b| a.overlap_area(&rect).total_cmp(&b.overlap_area(&rect)));
    let Some(m) = screen else { return wanted };
    placed_on(*m, Rect::new(rect.x - m.x, rect.y - m.y, wanted.w, wanted.h))
}

/// Is the largest part of the window visible on one of the screens?
/// If not (screen disconnected, different arrangement), we ask the user
/// to choose a position again instead of showing a window that cannot be found.
pub fn visible_enough(rect: &Rect, monitors: &[Rect]) -> bool {
    if !rect.is_finite() || rect.area() <= 0.0 {
        return false;
    }
    let visible: f64 = monitors.iter().map(|m| rect.overlap_area(m)).sum();
    visible >= rect.area() * 0.5
}

/// Reads the saved file. Rubbish or a broken file gives an empty list;
/// broken or invisible entries are skipped.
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

/// Reads the saved size of the settings window (`{"w":..,"h":..}`).
/// Rubbish or an impossible size gives `None`: then the default size applies.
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
        // From bottom right (900, 600) to top left (100, 200).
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
        // Only the height falls short: position and width stay.
        let low = Rect::new(100.0, 200.0, 830.0, 102.0);
        assert_eq!(grown(low, 360.0, 300.0, &screens), Rect::new(100.0, 200.0, 830.0, 300.0));
        // At the bottom of the second screen: it moves up.
        let bottom = Rect::new(3000.0, 960.0, 300.0, 100.0);
        assert_eq!(grown(bottom, 360.0, 300.0, &screens), Rect::new(3000.0, 780.0, 360.0, 300.0));
        // Already large enough: nothing changes.
        let big = Rect::new(10.0, 10.0, 800.0, 600.0);
        assert_eq!(grown(big, 360.0, 300.0, &screens), big);
        // Not on any screen: only the size changes.
        assert_eq!(grown(low, 360.0, 300.0, &[]).h, 300.0);
    }

    #[test]
    fn a_window_that_comes_back_is_not_hidden_behind_the_settings() {
        let offset = Rect::new(40.0, 190.0, 300.0, 200.0);
        // Nothing in the way: the default position.
        assert_eq!(in_view(LAPTOP, offset, &[]), offset);
        let settings = Rect::new(206.0, 0.0, 1100.0, 982.0);
        let first = in_view(LAPTOP, offset, &[settings]);
        assert!(visible_enough(&first, &[LAPTOP]));
        assert!(first.overlap_area(&settings) < offset.overlap_area(&settings));
        // The next one does not land on top of the first.
        let second = in_view(LAPTOP, offset, &[settings, first]);
        assert_eq!(second.overlap_area(&first), 0.0);
        // Larger than the screen, as on a disconnected large one: it is made to fit.
        assert_eq!(in_view(LAPTOP, Rect::new(40.0, 40.0, 3000.0, 1400.0), &[settings]), LAPTOP);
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

    // MacBook (Retina, scale 2) with an external screen (scale 1) to its right,
    // as macOS lays them out in points.
    const LAPTOP: Rect = Rect { x: 0.0, y: 0.0, w: 1512.0, h: 982.0 };
    const EXTERNAL: Rect = Rect { x: 1512.0, y: -200.0, w: 3440.0, h: 1440.0 };

    #[test]
    fn pixels_become_points_with_the_scale_of_their_own_screen() {
        // This is how the window library reports the two screens: each time with its own scale.
        let laptop = to_logical(Rect::new(0.0, 0.0, 3024.0, 1964.0), 2.0);
        let external = to_logical(Rect::new(1512.0, -200.0, 3440.0, 1440.0), 1.0);
        assert_eq!(laptop, LAPTOP);
        assert_eq!(external, EXTERNAL);
        // A window on the external screen keeps its size, even if the app starts on the laptop.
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
        // Taller than the screen: the top stays visible.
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
        // MacBook Air 13": 1470 x 956, menu bar 37, no Dock at the bottom.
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
