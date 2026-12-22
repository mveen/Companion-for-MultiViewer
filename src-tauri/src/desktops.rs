//! Staat een venster van MultiViewer op een bureaublad dat nu te zien is?
//!
//! MultiViewer opent een nieuw venster altijd op het zichtbare bureaublad, en macOS laat een
//! app de vensters van een andere app niet verplaatsen. De regisseur wacht daarom met
//! wisselen zolang zijn onboard op een ander bureaublad staat.
//!
//! macOS geeft hiervoor alleen de eigenaar, plek en zichtbaarheid van vensters; geen inhoud,
//! en er is geen toestemming voor nodig.

use crate::geometry::Rect;

/// Een venster van MultiViewer, zoals macOS het kent.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemWindow {
    pub rect: Rect,
    /// Op een zichtbaar bureaublad en niet geminimaliseerd. Bedekt telt als zichtbaar.
    pub on_screen: bool,
}

/// Zoveel punten mag de plek afwijken (afronding).
const TOLERANCE: f64 = 2.0;

/// Is het venster op deze plek nu te zien? `None` als macOS daar geen venster van MultiViewer
/// kent. MultiViewer houdt gesloten vensters soms onzichtbaar vast op dezelfde plek, dus één
/// zichtbaar venster is genoeg.
pub fn on_screen(windows: &[SystemWindow], rect: &Rect) -> Option<bool> {
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    let mut here = windows
        .iter()
        .filter(|w| near(w.rect.x, rect.x) && near(w.rect.y, rect.y) && near(w.rect.w, rect.w) && near(w.rect.h, rect.h))
        .peekable();
    here.peek()?;
    Some(here.any(|w| w.on_screen))
}

/// Alle vensters van MultiViewer, op elk bureaublad.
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
            // SAFETY: macOS geeft een lijst van woordenboeken met tekst als sleutel; de lijst
            // blijft bestaan zolang we erdoorheen lopen, en elke waarde wordt op soort gecontroleerd.
            let info: CFDictionary<CFString, CFType> =
                unsafe { CFDictionary::wrap_under_get_rule(*item as CFDictionaryRef) };
            let get = |key: CFStringRef| info.find(unsafe { CFString::wrap_under_get_rule(key) }).map(|v| v.clone());
            let owner = get(unsafe { cg::kCGWindowOwnerName })?.downcast::<CFString>()?.to_string();
            if !owner.starts_with("MultiViewer") {
                return None;
            }
            let bounds = get(unsafe { cg::kCGWindowBounds })?.downcast::<CFDictionary>()?;
            let rect = CGRect::from_dict_representation(&bounds)?;
            let on_screen = get(unsafe { cg::kCGWindowIsOnscreen })
                .and_then(|v| v.downcast::<CFBoolean>())
                .is_some_and(bool::from);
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
        // Zo gemeten op de Mac van de gebruiker (22 dec): één zichtbaar, tien resten.
        let windows = [window(1359.0, false), window(1359.0, true), window(1359.0, false)];
        assert_eq!(on_screen(&windows, &Rect::new(1359.0, -1409.0, 649.0, 365.0)), Some(true));
    }

    #[test]
    fn an_unknown_window_gives_no_answer() {
        assert_eq!(on_screen(&[], &Rect::new(0.0, 0.0, 10.0, 10.0)), None);
        assert_eq!(on_screen(&[window(5.0, true)], &Rect::new(50.0, -1409.0, 649.0, 365.0)), None);
    }

    /// Alleen op een Mac met MultiViewer open: `cargo test --lib desktops -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a Mac with MultiViewer open"]
    fn lists_the_windows_of_multiviewer() {
        let windows = multiviewer_windows();
        println!("{windows:#?}");
        assert!(windows.iter().any(|w| w.on_screen));
    }
}
