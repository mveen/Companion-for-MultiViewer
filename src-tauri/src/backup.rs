//! Saving all settings in one file (exporting) and restoring them (importing).
//!
//! The web page makes and checks the file (`src/lib/backup.ts`); this side
//! only reads and writes the settings files from the list below, and
//! opens the macOS window for choosing a location or file. A name that is not
//! in the list is never written.

use crate::{placement, profile_windows, storage, window_menu, windows, zoom};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

/// The settings files in the Application Support folder that go into a backup.
/// The logs are not included: those are not a setting. Neither are `hue-bridge.json` and
/// `phone.json`: they hold keys. `own-fonts.json` stays out too: many fonts may not be passed on.
pub const FILES: [&str; 5] =
    ["window-positions.json", "window-setups.json", "always-on-top.json", "zoom.json", "config-window.json"];

/// Anything larger is not a Companion backup (a real one is a few kB).
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

pub fn is_known(name: &str) -> bool {
    FILES.contains(&name)
}

/// Checks what is about to be restored, before anything is written:
/// only known names, valid JSON and not too large. All or nothing.
pub fn check(files: &BTreeMap<String, String>) -> Result<(), String> {
    let mut total = 0;
    for (name, text) in files {
        if !is_known(name) {
            return Err(format!("unknown settings file: {name}"));
        }
        total += text.len();
        if total > MAX_BYTES {
            return Err("backup too large".into());
        }
        if serde_json::from_str::<serde_json::Value>(text).is_err() {
            return Err(format!("damaged settings file: {name}"));
        }
    }
    Ok(())
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|e| e.to_string())
}

/// The settings files as they are now; a file that does not exist (yet) is missing.
#[tauri::command]
pub fn read_settings_files(app: AppHandle) -> Result<BTreeMap<String, String>, String> {
    // First save what is still only in memory (windows in placement mode,
    // the size of this window), so that the backup is what you see now.
    placement::save_all_placing(&app);
    Ok(read_all(&folder(&app)?))
}

fn read_all(dir: &Path) -> BTreeMap<String, String> {
    FILES.iter().filter_map(|name| Some((name.to_string(), std::fs::read_to_string(dir.join(name)).ok()?))).collect()
}

/// What the pages show when some old files could not be put back either (`backup.svelte.ts`).
const HALF_RESTORED: &str = "halfRestored";

/// The settings files of a backup, complete and on disk, but still next to the real ones:
/// `zoom.json.new` is what comes, `zoom.json.old` a copy of what is there now.
struct Prepared<'a> {
    dir: &'a Path,
    files: &'a BTreeMap<String, String>,
}

fn beside(dir: &Path, name: &str, kind: &str) -> PathBuf {
    dir.join(format!("{name}.{kind}"))
}

/// Writes everything a restore needs next to the real files, which stay as they are. A full
/// disk or a file that cannot be read is found here.
fn prepare<'a>(dir: &'a Path, files: &'a BTreeMap<String, String>) -> Result<Prepared<'a>, String> {
    let prepared = Prepared { dir, files };
    for name in FILES {
        if let Err(e) = prepared.write(name) {
            prepared.clean_up();
            return Err(format!("{name}: {e}"));
        }
    }
    Ok(prepared)
}

impl Prepared<'_> {
    fn write(&self, name: &str) -> std::io::Result<()> {
        // One left behind by an app that stopped halfway says nothing about today.
        let old = beside(self.dir, name, "old");
        remove_if_there(&old)?;
        match std::fs::copy(self.dir.join(name), &old) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        if let Some(text) = self.files.get(name) {
            storage::write_atomic(&beside(self.dir, name, "new"), text)?;
        }
        Ok(())
    }

    /// Makes the settings files exactly those from the backup, only by renaming. A file that is
    /// not in the backup goes away: then the default applies. If one fails, all the old files
    /// come back. `rename` is `std::fs::rename`; a test lets it fail.
    fn swap(self, rename: impl Fn(&Path, &Path) -> std::io::Result<()>) -> Result<(), String> {
        for (i, name) in FILES.into_iter().enumerate() {
            let real = self.dir.join(name);
            let done = if self.files.contains_key(name) {
                rename(&beside(self.dir, name, "new"), &real)
            } else if real.exists() {
                rename(&real, &beside(self.dir, name, "old"))
            } else {
                Ok(())
            };
            if let Err(e) = done {
                eprintln!("[companion] could not restore {name}, putting the old settings back: {e}");
                if !self.undo(&FILES[..i], rename) {
                    // The old files that are still next to the real ones stay there.
                    return Err(HALF_RESTORED.into());
                }
                self.clean_up();
                return Err(format!("{name}: {e}"));
            }
        }
        self.clean_up();
        Ok(())
    }

    /// Puts the old files back for these names. True if that worked for all of them.
    fn undo(&self, names: &[&str], rename: impl Fn(&Path, &Path) -> std::io::Result<()>) -> bool {
        let mut all = true;
        for name in names {
            let (real, old) = (self.dir.join(name), beside(self.dir, name, "old"));
            let back = if old.exists() { rename(&old, &real) } else { remove_if_there(&real) };
            if let Err(e) = back {
                eprintln!("[companion] could not put back {name}: {e}");
                all = false;
            }
        }
        all
    }

    fn clean_up(&self) {
        for name in FILES {
            for kind in ["new", "old", "tmp"] {
                let _ = remove_if_there(&beside(self.dir, name, kind));
            }
        }
    }
}

fn remove_if_there(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Asks where the backup should go and writes it there. Gives back the file
/// name, or nothing if the user cancelled.
#[tauri::command]
pub async fn save_backup(
    app: AppHandle,
    text: String,
    suggested: String,
    filter: String,
) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file().add_filter(filter, &["json"]).set_file_name(suggested);
    if let Some(window) = app.get_webview_window(windows::CONFIG) {
        dialog = dialog.set_parent(&window);
    }
    let Some(chosen) = dialog.blocking_save_file() else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    storage::write_atomic(&path, &text).map_err(|e| e.to_string())?;
    Ok(Some(file_name(&path)))
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "OpenedBackup"))]
pub struct Opened {
    name: String,
    text: String,
}

/// Asks which backup should be opened and reads it. Does not change anything yet.
#[tauri::command]
pub async fn open_backup(app: AppHandle, filter: String) -> Result<Option<Opened>, String> {
    let mut dialog = app.dialog().file().add_filter(filter, &["json"]);
    if let Some(window) = app.get_webview_window(windows::CONFIG) {
        dialog = dialog.set_parent(&window);
    }
    let Some(chosen) = dialog.blocking_pick_file() else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    read_chosen(&path).map(Some)
}

fn read_chosen(path: &Path) -> Result<Opened, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size as usize > MAX_BYTES {
        return Err("tooLarge".into());
    }
    let text = std::fs::read_to_string(path).map_err(|_| "notBackup".to_string())?;
    Ok(Opened { name: file_name(path), text })
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Restores the settings files from a backup and applies them at once, without a
/// restart. A file that is not in the backup is removed (then the default
/// applies), so that you get back exactly what you exported. The overlay windows
/// then load again; the settings window does that itself. If something fails, the settings
/// stay as they were.
#[tauri::command]
pub async fn apply_backup(app: AppHandle, files: BTreeMap<String, String>) -> Result<(), String> {
    check(&files)?;
    let dir = folder(&app)?;
    // If it goes wrong, windows in placement mode stay where they are now.
    placement::save_all_placing(&app);
    let prepared = prepare(&dir, &files)?;
    // Windows in placement mode would save their current position when locked,
    // over the restored one: turn that mode off without saving.
    placement::cancel_all_placing(&app);
    prepared.swap(|from, to| std::fs::rename(from, to))?;
    // The same steps as at start, now with the restored files.
    placement::restore(&app);
    window_menu::restore(&app);
    for label in windows::OVERLAYS {
        if app.get_webview_window(label).is_some() {
            window_menu::apply_saved(&app, label);
        }
    }
    profile_windows::restore(&app);
    let _ = app.emit("setups-changed", ());
    zoom::reapply(&app);
    placement::show_config(&app);
    for label in windows::OVERLAYS {
        if let Some(window) = app.get_webview_window(label)
            && let Err(e) = window.reload()
        {
            eprintln!("[companion] could not reload {label}: {e}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn accepts_known_files_with_valid_json() {
        assert!(check(&files(&[("zoom.json", r#"{"config":1.1}"#), ("window-setups.json", "[]")])).is_ok());
        assert!(check(&BTreeMap::new()).is_ok());
    }

    #[test]
    fn refuses_names_outside_the_list() {
        for name in ["../evil.json", "crash.log", "/tmp/x.json", "Zoom.json", "zoom.json/"] {
            assert!(check(&files(&[(name, "{}")])).is_err(), "{name}");
        }
    }

    #[test]
    fn refuses_damaged_or_huge_contents() {
        assert!(check(&files(&[("zoom.json", "{not json")])).is_err());
        let big = format!("\"{}\"", "x".repeat(MAX_BYTES));
        assert!(check(&files(&[("zoom.json", &big)])).is_err());
    }

    fn test_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("companion-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn replace_all(dir: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
        prepare(dir, files)?.swap(|from, to| std::fs::rename(from, to))
    }

    /// Everything in the folder, so also what is left behind.
    fn everything(dir: &Path) -> BTreeMap<String, String> {
        let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap());
        entries
            .map(|e| {
                (e.file_name().into_string().unwrap(), std::fs::read_to_string(e.path()).unwrap_or("folder".into()))
            })
            .collect()
    }

    /// Three settings files, and a backup that changes one, removes two and adds two.
    fn before_and_after(dir: &Path) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
        let old =
            files(&[("window-positions.json", r#"{"old":1}"#), ("window-setups.json", "[1]"), ("zoom.json", "{}")]);
        for (name, text) in &old {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let new = files(&[
            ("window-positions.json", r#"{"new":1}"#),
            ("always-on-top.json", "{}"),
            ("config-window.json", "{}"),
        ]);
        (old, new)
    }

    #[test]
    fn restoring_gives_exactly_what_was_exported_and_leaves_the_keys_alone() {
        let dir = test_folder("restore");
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write("zoom.json", r#"{"config":1.1}"#);
        write("window-setups.json", "[]");
        write("phone.json", "the key of the phone");
        write("hue-bridge.json", "the key of the lights");
        let exported = read_all(&dir);
        assert_eq!(exported, files(&[("zoom.json", r#"{"config":1.1}"#), ("window-setups.json", "[]")]));

        // Changed afterwards, and something new that the backup does not have.
        write("zoom.json", r#"{"config":2}"#);
        write("always-on-top.json", "{}");
        replace_all(&dir, &exported).unwrap();
        assert_eq!(read_all(&dir), exported);
        assert_eq!(std::fs::read_to_string(dir.join("phone.json")).unwrap(), "the key of the phone");
        assert_eq!(std::fs::read_to_string(dir.join("hue-bridge.json")).unwrap(), "the key of the lights");
        assert_eq!(everything(&dir).len(), 4, "nothing is left behind");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn whichever_file_fails_all_the_old_ones_come_back() {
        for failing in 1..=5 {
            let dir = test_folder(&format!("fails-{failing}"));
            let (old, new) = before_and_after(&dir);
            let count = std::cell::Cell::new(0);
            let result = prepare(&dir, &new).unwrap().swap(|from, to| {
                count.set(count.get() + 1);
                if count.get() == failing {
                    return Err(std::io::Error::other("disk gone"));
                }
                std::fs::rename(from, to)
            });
            assert!(result.unwrap_err().contains("disk gone"));
            assert_eq!(everything(&dir), old, "step {failing}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn it_says_so_when_the_old_files_cannot_be_put_back_either() {
        let dir = test_folder("stuck");
        let (old, new) = before_and_after(&dir);
        let count = std::cell::Cell::new(0);
        let result = prepare(&dir, &new).unwrap().swap(|from, to| {
            count.set(count.get() + 1);
            if count.get() > 1 {
                return Err(std::io::Error::other("disk gone"));
            }
            std::fs::rename(from, to)
        });
        assert_eq!(result.unwrap_err(), HALF_RESTORED);
        // The old contents are not thrown away.
        assert_eq!(everything(&dir)["window-positions.json.old"], old["window-positions.json"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_problem_while_preparing_changes_nothing() {
        // The last file cannot be written: a folder is in the way.
        let dir = test_folder("prepare");
        let (old, new) = before_and_after(&dir);
        std::fs::create_dir(dir.join("config-window.json.new")).unwrap();
        assert!(prepare(&dir, &new).is_err());
        assert_eq!(read_all(&dir), old);
        std::fs::remove_dir_all(dir).unwrap();

        // A folder in the place of the file: neither writing nor removing works.
        let dir = test_folder("blocked");
        std::fs::create_dir(dir.join("zoom.json")).unwrap();
        assert!(replace_all(&dir, &files(&[("zoom.json", "{}")])).is_err());
        assert!(replace_all(&dir, &BTreeMap::new()).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_an_interrupted_restore_left_behind_is_not_used() {
        let dir = test_folder("leftover");
        std::fs::write(dir.join("zoom.json.old"), "from last month").unwrap();
        std::fs::write(dir.join("zoom.json.new"), "from last month").unwrap();
        let new = files(&[("window-setups.json", "[]")]);
        replace_all(&dir, &new).unwrap();
        assert_eq!(everything(&dir), new);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_chosen_file_that_is_no_backup_is_refused_before_it_is_read() {
        let dir = test_folder("chosen");
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            read_chosen(&dir.join(name))
        };
        let opened = write("My settings.json", b"{}").unwrap();
        assert_eq!((opened.name.as_str(), opened.text.as_str()), ("My settings.json", "{}"));
        assert_eq!(write("film.json", &vec![b' '; MAX_BYTES + 1]).err().unwrap(), "tooLarge");
        assert_eq!(write("photo.json", &[0xff, 0xd8, 0xff]).err().unwrap(), "notBackup");
        assert!(read_chosen(&dir.join("settings.json")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
