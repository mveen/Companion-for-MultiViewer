//! Which place a window gets: when it opens, when it is lost, while it is dragged and at the start.
//! Pure rules without Tauri, so they can be checked with `cargo test`. The arithmetic is in
//! `geometry.rs`; `placement.rs` measures the screens and moves the real windows.

use crate::geometry::{self, MIN_HEIGHT, MIN_WIDTH, Rect};
use crate::windows;
use std::collections::BTreeMap;

/// Absolute lower limit while dragging (logical points); a window chooses a higher one itself.
const FLOOR_WIDTH: f64 = 100.0;
const FLOOR_HEIGHT: f64 = 24.0;

/// The place and size of each window that the user placed, by label.
pub type Saved = BTreeMap<String, Rect>;

/// The screens now, in logical points.
#[derive(Debug, Clone, Default)]
pub struct Screens {
    pub all: Vec<Rect>,
    /// The same screens without the menu bar and Dock.
    pub work_areas: Vec<Rect>,
    /// The one the mouse pointer is on.
    pub active: Option<Rect>,
    pub main: Option<Rect>,
}

impl Screens {
    /// Is this place (mostly) not on any screen? Without known screens we cannot say, and leave it.
    pub fn lost(&self, rect: &Rect) -> bool {
        !self.all.is_empty() && !geometry::visible_enough(rect, &self.all)
    }

    /// Where a window can come into view: the active screen, or otherwise the main one.
    pub fn in_view(&self) -> Option<Rect> {
        let work_area = |active: Rect| self.work_areas.iter().find(|a| a.overlap_area(&active) > 0.0).copied();
        self.active.map(|active| work_area(active).unwrap_or(active)).or(self.main).or(self.all.first().copied())
    }
}

/// A window that opens: the place where the user put it. If that is not on a screen now, a place in
/// view; what was saved stays. Never placed: its `default` place on the active screen. `None`: leave it.
/// `covers`: what lies in the way, such as the settings window.
pub fn opening(saved: Option<Rect>, default: Rect, screens: &Screens, covers: &[Rect]) -> Option<Rect> {
    match saved {
        Some(rect) if screens.lost(&rect) => Some(brought_here(rect, default, screens, covers).unwrap_or(rect)),
        Some(rect) => Some(rect),
        None => on_active(default, screens),
    }
}

/// The `default` place, on the active screen.
pub fn on_active(default: Rect, screens: &Screens) -> Option<Rect> {
    screens.active.map(|screen| geometry::placed_on(screen, default))
}

/// A place in view for a window that is not on any screen. `None`: it is on one, so it stays.
pub fn rescued(now: Rect, default: Rect, screens: &Screens, covers: &[Rect]) -> Option<Rect> {
    if screens.lost(&now) { brought_here(now, default, screens, covers) } else { None }
}

/// A place in view for a window of the size of `now`, as free as possible of `covers`.
pub fn brought_here(now: Rect, default: Rect, screens: &Screens, covers: &[Rect]) -> Option<Rect> {
    let offset = Rect::new(default.x, default.y, now.w, now.h);
    Some(geometry::in_view(screens.in_view()?, offset, covers))
}

/// While dragging an edge. Each window states its own smallest size; never below the fixed limit.
pub fn dragged(rect: Rect, min_w: f64, min_h: f64) -> Option<Rect> {
    let min_w = if min_w.is_finite() { min_w.max(FLOOR_WIDTH) } else { MIN_WIDTH };
    let min_h = if min_h.is_finite() { min_h.max(FLOOR_HEIGHT) } else { MIN_HEIGHT };
    geometry::clamp_rect(rect, min_w, min_h)
}

/// The window `label` made at least `w` x `h`, on the screen where it is.
pub fn grown(label: &str, now: Rect, w: f64, h: f64, screens: &[Rect]) -> Option<Rect> {
    let (min_w, min_h) = windows::min_size(label);
    geometry::clamp_rect(geometry::grown(now, w, h, screens), min_w, min_h)
}

/// The saved file at the start. A place on a screen that is not connected now is kept as well, for
/// when that screen is back. What is not one of our windows goes.
pub fn read(text: &str) -> Saved {
    geometry::parse_saved(text)
        .into_iter()
        .filter(|(label, _)| windows::is_overlay(label))
        .map(|(label, rect)| {
            let (min_w, min_h) = windows::min_size(&label);
            let usable = geometry::clamp_rect(rect, min_w, min_h).unwrap_or(rect);
            (label, usable)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Rect = Rect { x: 0.0, y: 0.0, w: 1512.0, h: 982.0 };
    const LAPTOP_WORK: Rect = Rect { x: 0.0, y: 38.0, w: 1512.0, h: 874.0 };
    const BEAMER: Rect = Rect { x: 1512.0, y: 0.0, w: 1920.0, h: 1080.0 };
    /// The default place of a window: an offset from the corner of the screen.
    const DEFAULT: Rect = Rect { x: 40.0, y: 190.0, w: 400.0, h: 300.0 };
    const ON_BEAMER: Rect = Rect { x: 2000.0, y: 200.0, w: 600.0, h: 400.0 };

    fn laptop() -> Screens {
        Screens { all: vec![LAPTOP], work_areas: vec![LAPTOP_WORK], active: Some(LAPTOP), main: Some(LAPTOP) }
    }

    fn with_beamer() -> Screens {
        Screens { all: vec![LAPTOP, BEAMER], work_areas: vec![LAPTOP_WORK, BEAMER], ..laptop() }
    }

    #[test]
    fn a_window_opens_where_the_user_put_it() {
        assert_eq!(opening(Some(ON_BEAMER), DEFAULT, &with_beamer(), &[]), Some(ON_BEAMER));
    }

    #[test]
    fn a_window_never_placed_opens_on_the_active_screen() {
        assert_eq!(opening(None, DEFAULT, &laptop(), &[]), Some(DEFAULT));
        let on_beamer = Screens { active: Some(BEAMER), ..with_beamer() };
        assert_eq!(opening(None, DEFAULT, &on_beamer, &[]), Some(Rect { x: 1552.0, ..DEFAULT }));
        // The active screen is unknown: it opens where macOS puts it.
        assert_eq!(opening(None, DEFAULT, &Screens { active: None, ..laptop() }, &[]), None);
    }

    #[test]
    fn a_window_of_a_disconnected_screen_opens_in_view_with_its_own_size() {
        let place = opening(Some(ON_BEAMER), DEFAULT, &laptop(), &[]).unwrap();
        assert_eq!((place.w, place.h), (ON_BEAMER.w, ON_BEAMER.h));
        assert!(!laptop().lost(&place));
        // And back where it was as soon as the screen is there.
        assert_eq!(opening(Some(ON_BEAMER), DEFAULT, &with_beamer(), &[]), Some(ON_BEAMER));
    }

    #[test]
    fn a_window_does_not_come_back_behind_the_settings() {
        let settings = Rect::new(0.0, 0.0, 900.0, 900.0);
        let place = opening(Some(ON_BEAMER), DEFAULT, &laptop(), &[settings]).unwrap();
        assert_eq!(place.overlap_area(&settings), 0.0);
    }

    #[test]
    fn only_a_lost_window_is_moved() {
        let here = Rect::new(100.0, 100.0, 400.0, 300.0);
        assert_eq!(rescued(here, DEFAULT, &laptop(), &[]), None);
        assert!(rescued(ON_BEAMER, DEFAULT, &laptop(), &[]).is_some());
        // macOS says nothing about the screens for a moment: then nothing is lost.
        assert_eq!(rescued(ON_BEAMER, DEFAULT, &Screens::default(), &[]), None);
        assert_eq!(opening(Some(ON_BEAMER), DEFAULT, &Screens::default(), &[]), Some(ON_BEAMER));
    }

    #[test]
    fn in_view_is_the_active_screen_without_the_menu_bar_or_else_the_main_one() {
        assert_eq!(with_beamer().in_view(), Some(LAPTOP_WORK));
        assert_eq!(Screens { active: Some(BEAMER), ..with_beamer() }.in_view(), Some(BEAMER));
        assert_eq!(Screens { work_areas: vec![], ..laptop() }.in_view(), Some(LAPTOP));
        assert_eq!(Screens { active: None, main: Some(BEAMER), ..with_beamer() }.in_view(), Some(BEAMER));
        assert_eq!(Screens { active: None, main: None, ..with_beamer() }.in_view(), Some(LAPTOP));
        assert_eq!(Screens::default().in_view(), None);
    }

    #[test]
    fn dragging_stops_at_the_smallest_size() {
        let small = Rect::new(10.0, 10.0, 5.0, 5.0);
        let size = |min_w, min_h| dragged(small, min_w, min_h).map(|r| (r.w, r.h));
        assert_eq!(size(300.0, 90.0), Some((300.0, 90.0)));
        assert_eq!(size(0.0, -8.0), Some((FLOOR_WIDTH, FLOOR_HEIGHT)));
        assert_eq!(size(f64::NAN, f64::INFINITY), Some((MIN_WIDTH, MIN_HEIGHT)));
        assert_eq!(dragged(Rect::new(f64::NAN, 0.0, 300.0, 300.0), 100.0, 100.0), None);
    }

    #[test]
    fn growing_never_makes_a_window_smaller_than_it_may_be() {
        let label = windows::OVERLAYS[0];
        let (min_w, min_h) = windows::min_size(label);
        let place = grown(label, Rect::new(10.0, 10.0, 1.0, 1.0), 2.0, 2.0, &[LAPTOP]).unwrap();
        assert_eq!((place.w, place.h), (min_w, min_h));
    }

    #[test]
    fn at_the_start_every_place_is_kept_also_of_a_screen_that_is_not_there() {
        let label = windows::OVERLAYS[0];
        let (min_w, min_h) = windows::min_size(label);
        let far = Rect::new(9000.0, 100.0, min_w + 50.0, min_h + 50.0);
        let file = geometry::serialize_saved(&Saved::from([
            (label.to_string(), far),
            (windows::OVERLAYS[1].to_string(), Rect::new(5.0, 6.0, 1.0, 1.0)),
            ("config".to_string(), LAPTOP),
            ("gone".to_string(), LAPTOP),
        ]));
        let saved = read(&file);
        assert_eq!(saved.keys().collect::<Vec<_>>().len(), 2, "only our own windows");
        assert_eq!(saved[label], far);
        // Too small to use: it grows to the smallest size.
        let (w, h) = windows::min_size(windows::OVERLAYS[1]);
        assert_eq!(saved[windows::OVERLAYS[1]], Rect::new(5.0, 6.0, w, h));
        // Writing and reading again changes nothing, so no place gets lost.
        assert_eq!(read(&geometry::serialize_saved(&saved)), saved);
        assert!(read("rubbish").is_empty());
    }
}
