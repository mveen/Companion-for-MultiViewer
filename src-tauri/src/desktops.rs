//! Is a MultiViewer window on a desktop that can be seen now?
//!
//! MultiViewer always opens a new window on the visible desktop, and macOS does not let one
//! app move the windows of another app. That is why the Director waits to switch
//! while its onboard is on another desktop.
//!
//! For this macOS only gives the owner, place and visibility of windows; no content,
//! and no permission is needed for it.

use crate::geometry::Rect;

/// A MultiViewer window, as macOS knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemWindow {
    pub rect: Rect,
    /// On a visible desktop and not minimised. Covered counts as visible.
    pub on_screen: bool,
}

/// The place may be off by this many points (rounding).
const TOLERANCE: f64 = 2.0;

/// Can the window in this place be seen now? `None` if macOS knows no MultiViewer window
/// there. MultiViewer sometimes keeps closed windows invisibly in the same place, so one
/// visible window is enough.
pub fn on_screen(windows: &[SystemWindow], rect: &Rect) -> Option<bool> {
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    let mut here = windows
        .iter()
        .filter(|w| {
            near(w.rect.x, rect.x) && near(w.rect.y, rect.y) && near(w.rect.w, rect.w) && near(w.rect.h, rect.h)
        })
        .peekable();
    here.peek()?;
    Some(here.any(|w| w.on_screen))
}

/// All MultiViewer windows, on every desktop.
#[cfg(target_os = "macos")]
pub fn multiviewer_windows() -> Vec<SystemWindow> {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::string::{CFString, CFStringRef};
    use core_graphics::geometry::CGRect;
    use core_graphics::window as cg;

    let Some(list) = cg::copy_window_info(cg::kCGWindowListOptionAll, cg::kCGNullWindowID) else { return Vec::new() };
    list.iter()
        .filter_map(|item| {
            // SAFETY: macOS gives a list of dictionaries with text as keys; the list
            // continues to exist while we go through it, and the type of every value is checked.
            let info: CFDictionary<CFString, CFType> =
                unsafe { CFDictionary::wrap_under_get_rule(*item as CFDictionaryRef) };
            let get = |key: CFStringRef| info.find(unsafe { CFString::wrap_under_get_rule(key) }).map(|v| v.clone());
            let owner = get(unsafe { cg::kCGWindowOwnerName })?.downcast::<CFString>()?.to_string();
            if !owner.starts_with("MultiViewer") {
                return None;
            }
            let bounds = get(unsafe { cg::kCGWindowBounds })?.downcast::<CFDictionary>()?;
            let rect = CGRect::from_dict_representation(&bounds)?;
            let on_screen =
                get(unsafe { cg::kCGWindowIsOnscreen }).and_then(|v| v.downcast::<CFBoolean>()).is_some_and(bool::from);
            Some(SystemWindow {
                rect: Rect::new(rect.origin.x, rect.origin.y, rect.size.width, rect.size.height),
                on_screen,
            })
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
pub fn multiviewer_windows() -> Vec<SystemWindow> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(x: f64, on_screen: bool) -> SystemWindow {
        SystemWindow { rect: Rect::new(x, -1409.0, 649.0, 365.0), on_screen }
    }

    #[test]
    fn a_window_on_another_desktop_is_not_on_screen() {
        let windows = [window(2009.0, false), window(1359.0, true)];
        assert_eq!(on_screen(&windows, &Rect::new(2009.0, -1409.0, 649.0, 365.0)), Some(false));
        assert_eq!(on_screen(&windows, &Rect::new(1359.4, -1409.0, 649.0, 365.0)), Some(true));
    }

    #[test]
    fn closed_windows_left_behind_in_the_same_place_do_not_count() {
        // Measured like this on the user's Mac (22 Dec): one visible, ten leftovers.
        let windows = [window(1359.0, false), window(1359.0, true), window(1359.0, false)];
        assert_eq!(on_screen(&windows, &Rect::new(1359.0, -1409.0, 649.0, 365.0)), Some(true));
    }

    #[test]
    fn an_unknown_window_gives_no_answer() {
        assert_eq!(on_screen(&[], &Rect::new(0.0, 0.0, 10.0, 10.0)), None);
        assert_eq!(on_screen(&[window(5.0, true)], &Rect::new(50.0, -1409.0, 649.0, 365.0)), None);
    }

    /// Only on a Mac with MultiViewer open: `cargo test --lib desktops -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a Mac with MultiViewer open"]
    fn lists_the_windows_of_multiviewer() {
        let windows = multiviewer_windows();
        println!("{windows:#?}");
        assert!(windows.iter().any(|w| w.on_screen));
    }
}
