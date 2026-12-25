//! Atomic `csr.ini` storage with one backup of the previous file.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use super::Settings;
use crate::fsutil::with_suffix;

/// Loads settings. A missing file gives the defaults; an unreadable file
/// falls back to its backup (`csr.ini.bak`). Never fails.
pub fn load(path: &Path) -> Settings {
    for candidate in [path.to_path_buf(), with_suffix(path, ".bak")] {
        if let Ok(text) = fs::read_to_string(&candidate) {
            return Settings::from_ini(&text);
        }
    }
    Settings::default()
}

/// Saves settings atomically: the text goes to `csr.ini.tmp` and is
/// flushed to disk, the current file is copied to `csr.ini.bak`, then the
/// temporary file replaces `csr.ini` in one rename.
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = with_suffix(path, ".tmp");
    {
        let mut f = File::create(&tmp)?;
        f.write_all(settings.to_ini().as_bytes())?;
        f.sync_all()?;
    }
    if path.is_file() {
        // Only replace the backup with a file that still reads as settings.
        if let Ok(previous) = fs::read_to_string(path)
            && previous != settings.to_ini()
        {
            fs::write(with_suffix(path, ".bak"), previous)?;
        }
    }
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Console;
    use crate::fsutil::test_dir;

    #[test]
    fn save_is_atomic_and_keeps_a_backup() {
        let dir = test_dir("config-save");
        let path = dir.join("csr.ini");
        assert_eq!(load(&path), Settings::default());

        let first = Settings {
            game_dir: "G:\\first".into(),
            ..Default::default()
        };
        save(&path, &first).unwrap();
        assert!(!with_suffix(&path, ".bak").exists());
        assert!(!with_suffix(&path, ".tmp").exists());

        let mut second = first.clone();
        second.console = Console::SeriesX;
        save(&path, &second).unwrap();
        assert_eq!(load(&path), second);
        let backup = fs::read_to_string(with_suffix(&path, ".bak")).unwrap();
        assert_eq!(Settings::from_ini(&backup), first);
        assert!(!with_suffix(&path, ".tmp").exists());
    }

    #[test]
    fn unreadable_file_falls_back_to_backup() {
        let dir = test_dir("config-fallback");
        let path = dir.join("csr.ini");
        let s = Settings {
            game_dir: "G:\\from-backup".into(),
            ..Default::default()
        };
        fs::write(with_suffix(&path, ".bak"), s.to_ini()).unwrap();
        // A folder where the file should be cannot be read as text.
        fs::create_dir_all(&path).unwrap();
        assert_eq!(load(&path).game_dir, "G:\\from-backup");
    }
}
