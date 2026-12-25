//! The engine's safe-start note: `logs\safe-start.note`, a small text file
//! of `key=value` lines the engine writes after the GPU was lost or the
//! game made no frames for a long while.
//!
//! ```text
//! reason=device-lost     (or no-frames; anything else counts as other)
//! when=2026-12-24T10:00:00Z
//! ```
//!
//! The launcher only reads it: it offers one start with the risky switches
//! off ("Start safely once") and deletes the note when that start is taken
//! or the offer is dismissed. The picture and the gates stay as they are.

use std::path::{Path, PathBuf};

/// File name inside the logs folder.
pub const FILE: &str = "safe-start.note";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    DeviceLost,
    NoFrames,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub reason: Reason,
    /// As written by the engine (shown as is, never parsed).
    pub when: String,
}

pub fn path(logs: &Path) -> PathBuf {
    logs.join(FILE)
}

/// Reads note text; any text counts, a note without a reason is "other".
pub fn parse(text: &str) -> Note {
    let mut reason = Reason::Other;
    let mut when = String::new();
    for line in text.lines().take(16) {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "reason" => {
                reason = match v {
                    "device-lost" => Reason::DeviceLost,
                    "no-frames" => Reason::NoFrames,
                    _ => Reason::Other,
                }
            }
            "when" => when = v.chars().filter(|c| !c.is_control()).take(32).collect(),
            _ => {}
        }
    }
    Note { reason, when }
}

/// The note, when the engine left one (a huge file is not read).
pub fn read(logs: &Path) -> Option<Note> {
    let p = path(logs);
    if std::fs::metadata(&p).ok()?.len() > 4096 {
        return Some(Note {
            reason: Reason::Other,
            when: String::new(),
        });
    }
    std::fs::read_to_string(p).ok().map(|t| parse(&t))
}

/// Deletes the note (a start with it left would be offered again).
pub fn clear(logs: &Path) {
    let _ = std::fs::remove_file(path(logs));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn reads_the_reason_and_time() {
        let n = parse("reason=no-frames\nwhen=2026-12-24T10:00:00Z\n");
        assert_eq!(n.reason, Reason::NoFrames);
        assert_eq!(n.when, "2026-12-24T10:00:00Z");
        assert_eq!(parse("reason=device-lost").reason, Reason::DeviceLost);
        assert_eq!(parse("reason=whatever\n").reason, Reason::Other);
        assert_eq!(parse("garbage").reason, Reason::Other);
    }

    #[test]
    fn read_and_clear() {
        let dir = test_dir("safenote");
        assert_eq!(read(&dir), None);
        std::fs::write(path(&dir), "reason=device-lost\n").unwrap();
        assert_eq!(read(&dir).unwrap().reason, Reason::DeviceLost);
        clear(&dir);
        assert_eq!(read(&dir), None);
        // A file that is far too big is not read, but still counts.
        std::fs::write(path(&dir), vec![b'x'; 10_000]).unwrap();
        assert_eq!(read(&dir).unwrap().reason, Reason::Other);
    }
}
