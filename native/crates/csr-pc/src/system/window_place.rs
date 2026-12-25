//! csr: the game window's place kept from one start to the next (`LARP_WINDOW_PLACE`, on; `0` neither reads nor writes it).
//!
//! In `window.txt` beside `settings.ini`: the ordinary window's place and size as the player left it (`ordinary left top right bottom`), and
//! the screen it last covered (`screen left top right bottom`). As the game starts, an ordinary window comes back where it was, as large,
//! with the pictures' shape (a size whose shape is another, after a change of resolution, is made to fit them, within what the taskbar
//! leaves of the screen); a covering one covers the screen it covered last, if that screen is still there. A place no screen shows any more
//! is not gone back to. A screen `LARP_MONITOR` names comes before the one kept.
//!
//! Lineage: vodka v0.9.2 (#18, #27 by ge1st: the game display, window size and position kept), GPL-3.0-or-later; written anew for csr's
//! window.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// What is kept: places as `[left, top, right, bottom]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Kept {
    pub(super) ordinary: Option<[i32; 4]>,
    pub(super) screen: Option<[i32; 4]>,
}

static FILE: OnceLock<PathBuf> = OnceLock::new();
static NOW: Mutex<Kept> = Mutex::new(Kept { ordinary: None, screen: None });

/// Whether `LARP_WINDOW_PLACE` (its value) keeps the place: anything but an off word.
fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// A place that can be one: right of its left, below its top, and not absurdly far.
fn sane([left, top, right, bottom]: [i32; 4]) -> bool {
    const FAR: i32 = 1 << 20;
    right > left && bottom > top && [left, top, right, bottom].iter().all(|n| n.abs() < FAR)
}

fn read(text: &str) -> Kept {
    let mut kept = Kept::default();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let what = words.next();
        let numbers: Vec<i32> = words.filter_map(|w| w.parse().ok()).collect();
        let Ok(place) = <[i32; 4]>::try_from(numbers) else { continue };
        if !sane(place) {
            continue;
        }
        match what {
            Some("ordinary") => kept.ordinary = Some(place),
            Some("screen") => kept.screen = Some(place),
            _ => {}
        }
    }
    kept
}

fn written(kept: &Kept) -> String {
    let line = |what: &str, p: Option<[i32; 4]>| p.map_or_else(String::new, |[l, t, r, b]| format!("{what} {l} {t} {r} {b}\n"));
    format!("{}{}", line("ordinary", kept.ordinary), line("screen", kept.screen))
}

/// Where the place is kept, and what was kept there. Before the window is made.
pub(crate) fn keep_in(file: PathBuf) {
    if !wanted(std::env::var("LARP_WINDOW_PLACE").ok().as_deref()) {
        return tracing::info!("window: its place is not kept (LARP_WINDOW_PLACE=0)");
    }
    let kept = std::fs::read_to_string(&file).map(|t| read(&t)).unwrap_or_default();
    *super::tasks::lock(&NOW) = kept;
    let _ = FILE.set(file);
}

/// What was kept from the last start; nothing if it is not kept.
pub(super) fn kept() -> Kept {
    if FILE.get().is_none() {
        return Kept::default();
    }
    *super::tasks::lock(&NOW)
}

/// The screen covered last.
pub(super) fn kept_screen() -> Option<[i32; 4]> {
    kept().screen
}

/// Keeps what changed.
pub(super) fn note(change: impl FnOnce(&mut Kept)) {
    let Some(file) = FILE.get() else { return };
    let text = {
        let mut now = super::tasks::lock(&NOW);
        let before = *now;
        change(&mut now);
        if *now == before {
            return;
        }
        written(&now)
    };
    if let Err(e) = std::fs::write(file, text) {
        tracing::debug!("window: its place is not kept: {}: {e}", file.display());
    }
}

/// An ordinary window's place `kept` (outer, with a frame of `frame`), its inside given the pictures' shape: as wide as it was, or as high
/// where that is more than it was, then no larger than `room` (what the taskbar leaves of its screen, outer). Same shape: as it was.
pub(super) fn refit(kept: [i32; 4], picture: [i32; 2], frame: [i32; 2], room: [i32; 2]) -> [i32; 4] {
    let [left, top, right, bottom] = kept;
    let inside = [(right - left - frame[0]).max(1), (bottom - top - frame[1]).max(1)].map(i64::from);
    let [pw, ph] = picture.map(|n| i64::from(n.max(1)));
    let shaped = if inside[0] * ph == inside[1] * pw {
        inside
    } else if inside[0] * ph > inside[1] * pw {
        [inside[1] * pw / ph, inside[1]]
    } else {
        [inside[0], inside[0] * ph / pw]
    };
    let room = [i64::from(room[0] - frame[0]).max(1), i64::from(room[1] - frame[1]).max(1)];
    let [w, h] = if shaped[0] <= room[0] && shaped[1] <= room[1] {
        shaped
    } else if shaped[0] * room[1] > shaped[1] * room[0] {
        [room[0], shaped[1] * room[0] / shaped[0]]
    } else {
        [shaped[0] * room[1] / shaped[1], room[1]]
    }
    .map(|n| n.max(1) as i32);
    [left, top, left + w + frame[0], top + h + frame[1]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_off_word_keeps_nothing() {
        assert!(wanted(None));
        assert!(wanted(Some("1")));
        assert!(!wanted(Some(" 0")));
        assert!(!wanted(Some("OFF")));
    }

    #[test]
    fn the_file_is_read_as_it_is_written_and_nonsense_is_passed_over() {
        let kept = Kept { ordinary: Some([10, 20, 1306, 760]), screen: Some([-1920, 0, 0, 1080]) };
        assert_eq!(read(&written(&kept)), kept);
        assert_eq!(read("ordinary 1 2 3\nscreen 5 5 1 1\nother 0 0 9 9\nordinary 0 0 x 9\n"), Kept::default());
        assert_eq!(read("screen 0 0 2560 1440\r\n"), Kept { ordinary: None, screen: Some([0, 0, 2560, 1440]) });
        assert_eq!(written(&Kept::default()), "");
    }

    #[test]
    fn a_kept_size_takes_the_pictures_shape_and_stays_within_the_screen() {
        let frame = [16, 40];
        let room = [2560, 1400];
        // The same shape: as it was.
        assert_eq!(refit([100, 50, 1396, 810], [1280, 720], frame, room), [100, 50, 1396, 810]);
        // 16:9 kept, 16:10 pictures now: as high, narrower.
        assert_eq!(refit([100, 50, 1396, 810], [1920, 1200], frame, room), [100, 50, 100 + 1152 + 16, 810]);
        // 16:10 kept, 16:9 pictures now: as wide, lower.
        assert_eq!(refit([0, 0, 1296, 840], [1920, 1080], frame, room), [0, 0, 1296, 720 + 40]);
        // Larger than what the screen has room for: smaller, its shape kept.
        assert_eq!(refit([0, 0, 3856, 2200], [3840, 2160], frame, room), [0, 0, 2417 + 16, 1400]);
    }
}
