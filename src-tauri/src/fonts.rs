//! The user's own fonts for the overlay windows, instead of the ones that come with the app.
//!
//! A chosen file is copied into one settings file, so that it keeps working when the original moves.
//! Whether the browser part can really use a font is checked by the settings window, before it saves.
//! They stay out of an exported backup: many fonts may not be passed on.

use crate::{common, storage, windows};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

/// What a font is used for (`src/lib/ownFonts.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum FontRole {
    /// Drivers, positions and the big answers.
    Names,
    /// All other text.
    Text,
    /// 0 to 9 in that other text: times, gaps, laps.
    Digits,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OwnFont {
    /// Name of the file it came from, without the extension.
    pub name: String,
    /// The file itself, in base64.
    pub data: String,
}

type Fonts = BTreeMap<FontRole, OwnFont>;

/// Larger fonts exist, mostly for Chinese or Japanese, but every window has to load it.
const MAX_BYTES: usize = 5 * 1024 * 1024;
/// How a TrueType, OpenType, WOFF or WOFF2 file starts. No collections (.ttc): browsers cannot read those.
const STARTS: [&[u8]; 5] = [&[0, 1, 0, 0], b"true", b"OTTO", b"wOFF", b"wOF2"];
const EXTENSIONS: [&str; 4] = ["ttf", "otf", "woff", "woff2"];

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("own-fonts.json"))
}

/// Without the file, or with a damaged one, the fonts of the app itself apply.
fn read(path: &Path) -> Fonts {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Remembers a font for this role, or forgets it.
fn change(path: &Path, role: FontRole, font: Option<OwnFont>) -> Result<(), String> {
    let mut fonts = read(path);
    match font {
        Some(font) => {
            // Base64 is a third larger than the file.
            if font.data.len() > MAX_BYTES.div_ceil(3) * 4 {
                return Err("tooLarge".into());
            }
            fonts.insert(role, font);
        }
        None => {
            fonts.remove(&role);
        }
    }
    let text = serde_json::to_string(&fonts).map_err(|e| e.to_string())?;
    storage::write_atomic(path, &text).map_err(|e| e.to_string())
}

fn read_chosen(path: &Path) -> Result<OwnFont, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES as u64 {
        return Err("tooLarge".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if !STARTS.iter().any(|start| bytes.starts_with(start)) {
        return Err("notFont".into());
    }
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(OwnFont { name, data: common::base64(&bytes) })
}

/// The fonts the user chose; a role that is missing has the font of the app itself.
#[tauri::command]
pub async fn own_fonts(app: AppHandle) -> Result<BTreeMap<FontRole, OwnFont>, String> {
    Ok(read(&path(&app)?))
}

/// Asks for a font file and reads it. Does not change anything yet.
#[tauri::command]
pub async fn open_font(app: AppHandle, filter: String) -> Result<Option<OwnFont>, String> {
    let mut dialog = app.dialog().file().add_filter(filter, &EXTENSIONS);
    if let Some(window) = app.get_webview_window(windows::CONFIG) {
        dialog = dialog.set_parent(&window);
    }
    let Some(chosen) = dialog.blocking_pick_file() else { return Ok(None) };
    read_chosen(&chosen.into_path().map_err(|e| e.to_string())?).map(Some)
}

/// Saves the font for this role, or goes back to the default without one, and tells every window.
#[tauri::command]
pub async fn save_font(app: AppHandle, role: FontRole, font: Option<OwnFont>) -> Result<(), String> {
    change(&path(&app)?, role, font)?;
    let _ = app.emit("fonts-changed", ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("companion-fonts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn font(name: &str) -> OwnFont {
        OwnFont { name: name.into(), data: "AAEAAA==".into() }
    }

    #[test]
    fn a_font_is_remembered_until_you_go_back_to_the_default() {
        let dir = test_folder("remember");
        let file = dir.join("fonts.txt");
        assert!(read(&file).is_empty());
        change(&file, FontRole::Names, Some(font("Wide"))).unwrap();
        change(&file, FontRole::Digits, Some(font("Mono"))).unwrap();
        change(&file, FontRole::Names, Some(font("Narrow"))).unwrap();
        assert_eq!(read(&file)[&FontRole::Names], font("Narrow"));
        change(&file, FontRole::Names, None).unwrap();
        assert_eq!(read(&file), Fonts::from([(FontRole::Digits, font("Mono"))]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_means_the_default_fonts() {
        let dir = test_folder("damaged");
        let file = dir.join("fonts.txt");
        std::fs::write(&file, "{ half").unwrap();
        assert!(read(&file).is_empty());
        change(&file, FontRole::Text, Some(font("Plain"))).unwrap();
        assert_eq!(read(&file).len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_a_font_file_of_a_normal_size_is_read() {
        let dir = test_folder("chosen");
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            read_chosen(&dir.join(name))
        };
        assert_eq!(
            write("My Font-Bold.ttf", &[0, 1, 0, 0]).unwrap(),
            OwnFont { name: "My Font-Bold".into(), ..font("") }
        );
        assert!(write("a.woff2", b"wOF2...").is_ok());
        assert_eq!(write("collection.ttf", b"ttcf...").unwrap_err(), "notFont");
        assert_eq!(write("empty.otf", b"").unwrap_err(), "notFont");
        assert_eq!(write("huge.ttf", &vec![0; MAX_BYTES + 1]).unwrap_err(), "tooLarge");
        assert!(read_chosen(&dir.join("gone.ttf")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
