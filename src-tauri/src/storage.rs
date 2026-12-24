//! Writing small settings files to disk safely.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// First writes a temporary file and then puts it in its place. If the app stops
/// halfway, the old file stays intact. Creates the folder if it is missing.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    write(path, text, |temp: &Path| fs::File::create(temp))
}

/// Reads a file that the user cannot make again in a moment. If it is damaged, it moves to
/// `<name>.damaged.json`, so that the next time we save does not wipe it.
pub fn read_or_set_aside(path: &Path, usable: impl Fn(&str) -> bool) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if let Some(text) = String::from_utf8(bytes).ok().filter(|text| usable(text)) {
        return Some(text);
    }
    let aside = path.with_extension("damaged.json");
    match fs::rename(path, &aside) {
        Ok(()) => eprintln!("[companion] {} is damaged; kept as {}", path.display(), aside.display()),
        Err(e) => eprintln!("[companion] {} is damaged and could not be set aside: {e}", path.display()),
    }
    None
}

/// Like `write_atomic`, but only readable by your user: for a key.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    write(path, text, |temp: &Path| {
        // A temporary file left behind would keep its old permissions.
        let _ = fs::remove_file(temp);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(temp)
    })
}

fn write(path: &Path, text: &str, create: impl Fn(&Path) -> io::Result<fs::File>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("tmp");
    let mut file = create(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("companion-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn writes_and_replaces_without_leaving_a_temporary_file() {
        let dir = folder("write");
        let path = dir.join("deeper").join("settings.json");
        write_atomic(&path, "first").unwrap();
        write_atomic(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_key_is_only_readable_by_its_owner() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder("private");
        let path = dir.join("settings.json");
        write_atomic(&path, "old").unwrap();
        fs::write(path.with_extension("tmp"), "left behind").unwrap();
        write_private(&path, "secret").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "secret");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let dir = folder("keep");
        let path = dir.join("settings.json");
        write_atomic(&path, "old").unwrap();
        // A folder in the place of the temporary file makes the writing fail.
        fs::create_dir(path.with_extension("tmp")).unwrap();
        assert!(write_atomic(&path, "new").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_is_kept_apart_and_a_good_one_stays() {
        let dir = folder("damaged");
        let path = dir.join("list.txt");
        let usable = |text: &str| text.starts_with('[');
        assert_eq!(read_or_set_aside(&path, usable), None);
        write_atomic(&path, "[1]").unwrap();
        assert_eq!(read_or_set_aside(&path, usable).as_deref(), Some("[1]"));
        for damaged in [&b"{ half"[..], &[b'[', 0xff]] {
            fs::write(&path, damaged).unwrap();
            assert_eq!(read_or_set_aside(&path, usable), None);
            assert!(!path.exists());
            assert_eq!(fs::read(path.with_extension("damaged.json")).unwrap(), damaged);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
