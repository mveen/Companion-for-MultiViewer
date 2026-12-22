//! Kleine instellingenbestanden veilig wegschrijven.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Schrijft eerst een tijdelijk bestand en zet dat daarna op zijn plek. Stopt de app
/// halverwege, dan blijft het oude bestand heel. Maakt de map aan als die ontbreekt.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    write(path, text, |temp: &Path| fs::File::create(temp))
}

/// Zoals `write_atomic`, maar alleen leesbaar voor jouw gebruiker: voor een sleutel.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    write(path, text, |temp: &Path| {
        // Een achtergebleven tijdelijk bestand zou zijn oude rechten houden.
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
        // Een map op de plek van het tijdelijke bestand laat het schrijven mislukken.
        fs::create_dir(path.with_extension("tmp")).unwrap();
        assert!(write_atomic(&path, "new").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        fs::remove_dir_all(dir).unwrap();
    }
}
