//! A live tail of the engine's log for the Console page: new text is read
//! from where the last read stopped, split into lines, coloured codes
//! removed, and kept in a ring buffer of a fixed number of lines, so a
//! long session never grows the launcher's memory.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Other,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub level: Level,
}

/// The engine's log lines read so far (the newest `cap` of them).
#[derive(Debug)]
pub struct LogTail {
    lines: VecDeque<Line>,
    cap: usize,
    /// Lines dropped from the front since the start.
    dropped: u64,
    offset: u64,
    partial: Vec<u8>,
}

/// Most bytes read in one poll (the rest comes at the next).
const READ_STEP: u64 = 1 << 20;

pub fn level_of(line: &str) -> Level {
    let l = line.to_ascii_lowercase();
    if line.contains(" ERROR ") || l.contains("panicked at") || l.contains("device removed") {
        Level::Error
    } else if line.contains(" WARN ") {
        Level::Warn
    } else if line.contains(" INFO ") {
        Level::Info
    } else {
        Level::Other
    }
}

impl LogTail {
    pub fn new(cap: usize) -> Self {
        Self {
            lines: VecDeque::with_capacity(cap.min(4096)),
            cap: cap.max(1),
            dropped: 0,
            offset: 0,
            partial: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn get(&self, i: usize) -> Option<&Line> {
        self.lines.get(i)
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.partial.clear();
        self.dropped = 0;
        self.offset = 0;
    }

    /// Adds raw log bytes; a line without its end waits for the next call.
    pub fn push_bytes(&mut self, bytes: &[u8]) {
        self.partial.extend_from_slice(bytes);
        let Some(end) = self.partial.iter().rposition(|&b| b == b'\n') else {
            return;
        };
        let rest = self.partial.split_off(end + 1);
        let done = std::mem::replace(&mut self.partial, rest);
        for raw in String::from_utf8_lossy(&done).lines() {
            let text = super::logparse::strip_ansi(raw);
            let level = level_of(&text);
            if self.lines.len() == self.cap {
                self.lines.pop_front();
                self.dropped += 1;
            }
            self.lines.push_back(Line { text, level });
        }
    }

    /// Reads what the file gained since the last call (at most a step).
    /// A file that got shorter (a new session) starts the tail over.
    /// Returns the number of bytes read.
    pub fn read_more(&mut self, path: &Path) -> io::Result<usize> {
        let mut f = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let len = f.metadata()?.len();
        if len < self.offset {
            self.clear();
        }
        if len == self.offset {
            return Ok(0);
        }
        f.seek(SeekFrom::Start(self.offset))?;
        let mut buf = Vec::new();
        f.take(READ_STEP).read_to_end(&mut buf)?;
        self.offset += buf.len() as u64;
        self.push_bytes(&buf);
        Ok(buf.len())
    }

    /// Indexes of the lines that pass the filter: at least `min` level and
    /// containing `needle` (ignoring case; empty = all).
    pub fn matching(&self, needle: &str, min: Level) -> Vec<usize> {
        let needle = needle.trim().to_ascii_lowercase();
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.level >= min)
            .filter(|(_, l)| needle.is_empty() || l.text.to_ascii_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect()
    }

    /// The text of the given lines, one per line (for "Copy").
    pub fn text_of(&self, idx: &[usize]) -> String {
        let mut s = String::new();
        for &i in idx {
            if let Some(l) = self.lines.get(i) {
                s.push_str(&l.text);
                s.push('\n');
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn ring_buffer_keeps_the_newest_lines() {
        let mut t = LogTail::new(3);
        t.push_bytes(b"a INFO one\nb WARN two\nc ERROR three\nd four\npart");
        assert_eq!(t.len(), 3);
        assert_eq!(t.dropped(), 1);
        assert_eq!(t.get(0).unwrap().text, "b WARN two");
        assert_eq!(t.get(2).unwrap().level, Level::Other);
        t.push_bytes(b"ial line\n");
        assert_eq!(t.get(2).unwrap().text, "partial line");
        assert_eq!(t.matching("", Level::Warn), vec![0]);
        t.push_bytes(b"x \x1b[31m ERROR \x1b[0m boom\n");
        assert_eq!(t.get(2).unwrap().text, "x  ERROR  boom");
        assert_eq!(t.get(2).unwrap().level, Level::Error);
        assert_eq!(t.matching("BOOM", Level::Other), vec![2]);
        assert_eq!(t.text_of(&[1, 2]), "partial line\nx  ERROR  boom\n");
    }

    #[test]
    fn reads_a_growing_file_and_restarts_on_a_new_one() {
        let dir = test_dir("tail");
        let f = dir.join("play.log");
        let mut t = LogTail::new(100);
        assert_eq!(t.read_more(&f).unwrap(), 0);
        std::fs::write(&f, "one\ntwo\n").unwrap();
        t.read_more(&f).unwrap();
        assert_eq!(t.len(), 2);
        std::fs::write(&f, "one\ntwo\nthree\n").unwrap();
        t.read_more(&f).unwrap();
        assert_eq!(t.len(), 3);
        assert_eq!(t.read_more(&f).unwrap(), 0);
        std::fs::write(&f, "new\n").unwrap();
        t.read_more(&f).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t.get(0).unwrap().text, "new");
    }
}
