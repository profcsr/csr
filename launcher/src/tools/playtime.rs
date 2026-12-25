//! Time played, per player profile of the native program and in all: kept
//! on this PC only (`csr-playtime.ini` beside `csr.ini`), never in shared
//! profiles, logs or reports.

use std::collections::BTreeMap;
use std::path::Path;

/// The file beside `csr.ini`.
pub const FILE: &str = "csr-playtime.ini";

/// Seconds played by player profile id (`main`, `p2`, ...).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playtime {
    seconds: BTreeMap<String, u64>,
}

impl Playtime {
    /// Reads `key = seconds` lines; anything else is skipped, a missing file
    /// is no time at all.
    pub fn load(path: &Path) -> Self {
        Self::from_text(&std::fs::read_to_string(path).unwrap_or_default())
    }

    pub fn from_text(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            if let (true, Ok(s)) = (crate::config::valid_player(k), v.parse::<u64>()) {
                out.seconds.insert(k.to_string(), s);
            }
        }
        out
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("# csr: seconds played, by player profile.\n");
        for (k, v) in &self.seconds {
            s.push_str(&format!("{k} = {v}\n"));
        }
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::fsutil::write_atomic(path, self.to_text().as_bytes(), None).map(|_| ())
    }

    /// Adds a session's length to a profile (an unknown id is not kept).
    pub fn add(&mut self, player: &str, seconds: u64) {
        if crate::config::valid_player(player) && seconds > 0 {
            let s = self.seconds.entry(player.to_string()).or_insert(0);
            *s = s.saturating_add(seconds);
        }
    }

    pub fn of(&self, player: &str) -> u64 {
        self.seconds.get(player).copied().unwrap_or(0)
    }

    pub fn total(&self) -> u64 {
        self.seconds.values().fold(0, |a, &b| a.saturating_add(b))
    }

    /// Profiles with time, by id.
    pub fn all(&self) -> impl Iterator<Item = (&str, u64)> {
        self.seconds.iter().map(|(k, &v)| (k.as_str(), v))
    }
}

/// `12 h 05 min` or `45 min`, in the current language.
pub fn text(seconds: u64) -> String {
    let (h, m) = (seconds / 3600, seconds % 3600 / 60);
    if h > 0 {
        crate::i18n::trf(
            "time.hm",
            &[("h", &h.to_string()), ("m", &format!("{m:02}"))],
        )
    } else {
        crate::i18n::trf("time.m", &[("m", &m.to_string())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_adds_up_by_profile_and_reads_back() {
        let mut p = Playtime::default();
        p.add("main", 3600);
        p.add("p2", 125);
        p.add("main", 60);
        p.add("../x", 999);
        p.add("p3", 0);
        assert_eq!((p.of("main"), p.of("p2"), p.of("p3")), (3660, 125, 0));
        assert_eq!(p.total(), 3785);
        assert_eq!(Playtime::from_text(&p.to_text()), p);
        // Damaged lines are skipped, the rest kept.
        let t = Playtime::from_text("main = 10\np2 = lots\nnope = 5\n= 3\np4=7");
        assert_eq!(
            (t.of("main"), t.of("p2"), t.of("p4"), t.total()),
            (10, 0, 7, 17)
        );
        assert_eq!(text(3660 + 300), "1 h 06 min");
        assert_eq!(text(59), "0 min");
    }
}
