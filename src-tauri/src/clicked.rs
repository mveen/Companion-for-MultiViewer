//! The driver you clicked in one of the windows: he lights up in all of them, and "My driver"
//! shows him. The core remembers who it is, so that every window and the phone agree.

use crate::publish::{Publisher, SharedState};
use crate::{TauriSink, overlay_visible, windows};
use tauri::{AppHandle, Manager};

/// Who is lit up after a click on `number`: a second click on the same driver turns it off.
/// `None`: not a racing number.
fn after_click(known: Option<&str>, number: &str) -> Option<Option<String>> {
    let valid = (1..=3).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| (known != Some(number)).then(|| number.to_string()))
}

/// Handles a click. Gives whether a driver is lit up now.
pub fn press(app: &AppHandle, number: &str) -> Result<bool, String> {
    let shared = app.state::<SharedState>().inner().clone();
    let known = shared.lock().unwrap_or_else(|e| e.into_inner()).clicked.clone();
    let next = after_click(known.as_deref(), number).ok_or("not a racing number")?;
    let on = next.is_some();
    Publisher::new(TauriSink(app.clone()), shared).set("clicked", |s| &mut s.clicked, next);
    Ok(on)
}

/// A click on a name in a window. Without an open "My driver" the first one opens, to be placed.
/// Async, because creating a window must not wait on the main thread.
#[tauri::command]
pub async fn click_driver(app: AppHandle, number: String) -> Result<(), String> {
    let visible = |label: &&str| app.get_webview_window(label).and_then(|w| w.is_visible().ok()).unwrap_or(false);
    if press(&app, &number)? && !windows::DRIVERS.iter().any(visible) {
        overlay_visible(app.clone(), windows::DRIVERS[0].to_string(), true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_lights_up_a_driver_and_a_second_click_turns_it_off() {
        assert_eq!(after_click(None, "16"), Some(Some("16".into())));
        assert_eq!(after_click(Some("44"), "16"), Some(Some("16".into())));
        assert_eq!(after_click(Some("16"), "16"), Some(None));
    }

    #[test]
    fn anything_but_a_racing_number_is_refused() {
        for text in ["", "1234", "LEC", "1 ", "-1", "١"] {
            assert_eq!(after_click(Some("16"), text), None, "{text}");
        }
    }
}
