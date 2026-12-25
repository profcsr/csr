//! The engine's own settings files (`data\<title>\settings.ini` and the
//! menu's `menu_style.ini`): read and changed line by line, so every
//! comment, unknown key and blank line the engine or the player wrote stays
//! exactly where it was. The F10 menu writes the same file, so the launcher
//! and the menu always show the same values.

use std::io;
use std::path::{Path, PathBuf};

use crate::fsutil::{with_suffix, write_atomic};

/// A settings file as lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IniDoc {
    lines: Vec<String>,
    crlf: bool,
}

/// A `key = value` line's parts, when the line is one.
fn split(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start();
    if t.is_empty() || t.starts_with(';') || t.starts_with('#') || t.starts_with('[') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    let k = k.trim();
    (!k.is_empty()).then_some((k, v.trim()))
}

fn section_of(line: &str) -> Option<&str> {
    let t = line.trim();
    t.strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

/// Text from bytes the way the engine reads its files: UTF-16 by its byte
/// order mark, else UTF-8 with bad bytes replaced; no leading mark.
pub fn decode(bytes: &[u8]) -> String {
    let text = if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

impl IniDoc {
    pub fn parse(text: &str) -> Self {
        Self {
            lines: text.lines().map(str::to_string).collect(),
            crlf: text.contains("\r\n"),
        }
    }

    /// Reads a file; a missing file is an empty document.
    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read(path) {
            Ok(b) => Ok(Self::parse(&decode(&b))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// The value of the first `key = ...` line in any section.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines
            .iter()
            .filter_map(|l| split(l))
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    /// The value, with a missing key read as the engine reads it:
    /// `default`.
    pub fn value(&self, key: &str) -> String {
        self.get(key)
            .filter(|v| !v.is_empty())
            .unwrap_or("default")
            .to_string()
    }

    /// Sets `key` to `value`: the existing line keeps its place (and its
    /// key's spelling); a new key goes at the end of `section`, which is
    /// added at the end of the file when missing. Returns whether anything
    /// changed.
    pub fn set(&mut self, section: &str, key: &str, value: &str) -> bool {
        if let Some(i) = self
            .lines
            .iter()
            .position(|l| split(l).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)))
        {
            let (k, v) = split(&self.lines[i]).unwrap_or((key, ""));
            if v == value {
                return false;
            }
            self.lines[i] = format!("{k} = {value}");
            return true;
        }
        let new = format!("{key} = {value}");
        if section.is_empty() {
            // A file without sections (the menu's own file).
            self.lines.push(new);
            return true;
        }
        let start = self
            .lines
            .iter()
            .position(|l| section_of(l).is_some_and(|s| s.eq_ignore_ascii_case(section)));
        match start {
            Some(s) => {
                // After the section's last key line (comments of the next
                // option stay with it).
                let end = self.lines[s + 1..]
                    .iter()
                    .position(|l| section_of(l).is_some())
                    .map(|j| s + 1 + j)
                    .unwrap_or(self.lines.len());
                let last_key = (s + 1..end)
                    .rev()
                    .find(|&j| split(&self.lines[j]).is_some())
                    .map(|j| j + 1)
                    .unwrap_or(s + 1);
                self.lines.insert(last_key, new);
            }
            None => {
                if self.lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    self.lines.push(String::new());
                }
                self.lines.push(format!("[{section}]"));
                self.lines.push(new);
            }
        }
        true
    }

    /// Removes every `key = ...` line. Returns whether one was there.
    pub fn remove(&mut self, key: &str) -> bool {
        let before = self.lines.len();
        self.lines
            .retain(|l| !split(l).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)));
        before != self.lines.len()
    }

    pub fn text(&self) -> String {
        let nl = if self.crlf { "\r\n" } else { "\n" };
        let mut s = self.lines.join(nl);
        s.push_str(nl);
        s
    }

    /// The values the comment above `key`'s line lists (`; Values: a, b, c.
    /// Takes effect ...`), as the native program writes its file; `None`
    /// without such a list, or for a range (`70 to 120`).
    pub fn listed_values(&self, key: &str) -> Option<Vec<String>> {
        let at = self
            .lines
            .iter()
            .position(|l| split(l).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)))?;
        let list = self.lines[..at]
            .iter()
            .rev()
            .take_while(|l| {
                let t = l.trim_start();
                t.starts_with(';') || t.starts_with('#')
            })
            .find_map(|l| {
                let t = l.trim_start().trim_start_matches([';', '#']).trim_start();
                t.strip_prefix("Values:")
            })?;
        // The list ends at the first ". " (a value's own dots have no space
        // after them) or the line's last dot.
        let end = list.find(". ").unwrap_or(list.len());
        let body = list[..end].trim().trim_end_matches('.');
        let values: Vec<String> = body
            .split(',')
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        (!values.is_empty() && !values.iter().any(|v| v.contains(" to "))).then_some(values)
    }

    /// Every `(key, value)` pair, in file order.
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.lines
            .iter()
            .filter_map(|l| split(l))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
}

/// The backup the launcher keeps of a settings file before it changes it:
/// `<name>.csr-backup`, always the version before the launcher's last change.
pub fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".csr-backup")
}

/// Changes `(section, key, value)` entries of a settings file: backup
/// first, then one atomic write. A file that does not exist yet is created
/// with only these keys (every other one stays at the engine's default).
/// Returns whether the file changed.
pub fn apply(path: &Path, changes: &[(&str, &str, &str)]) -> io::Result<bool> {
    let mut doc = IniDoc::load(path)?;
    // `default` for a key the file does not have changes nothing (missing
    // is default): no line is added for it.
    let changes: Vec<(&str, &str, &str)> = changes
        .iter()
        .copied()
        .filter(|(_, k, v)| !(*v == "default" && doc.get(k).is_none()))
        .collect();
    let changes = changes.as_slice();
    let mut changed = false;
    let mut logged = Vec::new();
    for (section, key, value) in changes {
        let old = doc.get(key).map(str::to_string);
        if doc.set(section, key, value) {
            changed = true;
            logged.push((section.to_string(), key.to_string(), old, value.to_string()));
        }
    }
    if !changed && path.is_file() {
        return Ok(false);
    }
    if !path.is_file() {
        let header = if changes.iter().any(|(s, _, _)| !s.is_empty()) {
            "; The compatibility layer's settings. csr wrote the keys below; every key not\n\
             ; listed stays at its default. The F10 menu writes this file too.\n"
        } else {
            ""
        };
        let mut fresh = IniDoc::parse(header);
        for (section, key, value) in changes {
            fresh.set(section, key, value);
        }
        doc = fresh;
    }
    let written = write_atomic(path, doc.text().as_bytes(), Some(&backup_path(path)))?;
    crate::tools::launchlog::ini_changed(path, &logged);
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    const SAMPLE: &str = "; header comment\r\n\r\n[picture]\r\n\r\n; Upscaler. What upscales.\r\nupscaler = fsr\r\n; mode\r\nupscaler_mode = quality\r\n\r\n[untested]\r\n; rt\r\nrt_dynamic_shadows = on\r\n";

    #[test]
    fn values_change_in_place_and_comments_stay() {
        let mut d = IniDoc::parse(SAMPLE);
        assert_eq!(d.get("upscaler"), Some("fsr"));
        assert_eq!(d.value("frame_generation"), "default");
        assert!(d.set("picture", "upscaler", "off"));
        assert!(!d.set("picture", "upscaler", "off"));
        assert!(d.set("picture", "frame_generation", "off"));
        assert!(d.set("untested", "rt_local_shadows", "low"));
        assert!(d.set("layer", "pipeline_cache_dir", "default"));
        let t = d.text();
        assert!(
            t.contains("; Upscaler. What upscales.\r\nupscaler = off\r\n"),
            "{t}"
        );
        // A new key lands after the section's last key, before the next section.
        let fg = t.find("frame_generation = off").unwrap();
        assert!(fg > t.find("upscaler_mode").unwrap() && fg < t.find("[untested]").unwrap());
        assert!(t.find("rt_local_shadows").unwrap() > t.find("rt_dynamic_shadows").unwrap());
        assert!(
            t.ends_with("[layer]\r\npipeline_cache_dir = default\r\n"),
            "{t}"
        );
        assert!(t.starts_with("; header comment\r\n"));
        assert!(d.remove("upscaler_mode"));
        assert_eq!(d.get("upscaler_mode"), None);
    }

    #[test]
    fn the_listed_values_of_a_key_are_read_from_its_comment() {
        let d = IniDoc::parse(
            "[picture]\n; Sharpening. Text.\n; Values: default, off, 0.1, 0.5, 1. Takes effect at once. X wins over it.\nupscaler_sharpening = default\n\n; FOV.\n; Values: default, 70 to 120. Takes effect at once.\nfirst_person_fov = default\n; Values: default, 1.0°, +0.25.\nexposure = 0\nplain = 1\n",
        );
        assert_eq!(
            d.listed_values("upscaler_sharpening").unwrap(),
            ["default", "off", "0.1", "0.5", "1"]
        );
        assert_eq!(d.listed_values("first_person_fov"), None, "a range");
        assert_eq!(
            d.listed_values("exposure").unwrap(),
            ["default", "1.0°", "+0.25"]
        );
        assert_eq!(d.listed_values("plain"), None);
        assert_eq!(d.listed_values("missing"), None);
    }

    #[test]
    fn utf16_and_byte_order_marks_are_read() {
        let mut b = vec![0xFF, 0xFE];
        for u in "upscaler = dlss\n".encode_utf16() {
            b.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(IniDoc::parse(&decode(&b)).get("upscaler"), Some("dlss"));
        let bom = "\u{feff}x = 1\n".as_bytes();
        assert_eq!(IniDoc::parse(&decode(bom)).get("x"), Some("1"));
    }

    #[test]
    fn apply_backs_up_and_creates() {
        let dir = test_dir("ini-apply");
        let f = dir.join("settings.ini");
        // A new file holds only what was asked.
        assert!(apply(&f, &[("picture", "upscaler", "off")]).unwrap());
        let d = IniDoc::load(&f).unwrap();
        assert_eq!(d.get("upscaler"), Some("off"));
        assert_eq!(d.pairs().len(), 1);
        assert!(!backup_path(&f).exists());
        // Changing it keeps the previous file as the backup.
        std::fs::write(&f, SAMPLE).unwrap();
        assert!(apply(&f, &[("picture", "upscaler", "off")]).unwrap());
        assert_eq!(std::fs::read_to_string(backup_path(&f)).unwrap(), SAMPLE);
        assert!(!apply(&f, &[("picture", "upscaler", "off")]).unwrap());
        let after = std::fs::read_to_string(&f).unwrap();
        assert_eq!(after.replace("upscaler = off", "upscaler = fsr"), SAMPLE);
    }
}
