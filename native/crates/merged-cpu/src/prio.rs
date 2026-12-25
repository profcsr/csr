//! The priorities the engine asks for its threads (`LARP_THREAD_PRIO`, `LARP_AUDIO_PRIO`, `LARP_JOB_PRIO`), csr's on top of upstream's.
//!
//! Upstream (`csr-pc` `system/threads.rs` `priority`) passes every wish on, held at above normal where the PC has twelve processors or
//! fewer (`at_most`), with the threads that draw and record raised with its `record_side` row. That stays the default here: larp's own
//! default was the remap below, but on this engine nothing measured it yet (larp tuned it against its own translating threads).
//!
//! - `LARP_THREAD_PRIO` unset, `0`, `off` or `keep`: upstream's as it is.
//! - `remap` (larp's default): the engine's record and draw threads asking below highest get highest; its job workers asking highest get
//!   `LARP_JOB_PRIO` (normal, 0, unless set); the sound's thread asking time critical gets `LARP_AUDIO_PRIO` (time critical, 15, unless set).
//! - `clamp` (larp build 92, from jaxe's `JAXE_TITLE_PRIO_CLAMP`): every wish held at above normal at most, time critical and the
//!   background mode as asked.
//! - `LARP_AUDIO_PRIO` / `LARP_JOB_PRIO` set count in every mode but `clamp` (larp read them only under its remap; the audio crackle fix
//!   `LARP_AUDIO_PRIO=15` is already what upstream passes on).
//!
//! Upstream's hold at above normal on a few processors is applied after this (in `threads.rs`). The engine begins all of its threads at one
//! place with a block whose first word is what the thread is for: [`Purpose`] is told from that word by the hook.
//!
//! Ported from larp (`crates/larp-hle/src/modules/placement.rs` `SetThreadPriority`, `parse_thread_prio`, `clamped_title_priority`; the
//! latter after MrEikka/jaxe; GPL-3.0-or-later).
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// What an engine thread is for, by the first word of the block it begins with (an offset into the program).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// The threads that record and draw (larp's render and subrender entries).
    Draws,
    /// The job workers; the sound's mixer begins there too, asking time critical.
    Jobs,
    Other,
}

impl Purpose {
    /// The purpose of a thread whose block's first word is `word` (its offset in the program).
    pub fn of(word: usize) -> Purpose {
        match word {
            0x43C_4140 | 0x23C_EFB0 | 0x23C_EFE0 => Purpose::Draws,
            0x221_C1F0 => Purpose::Jobs,
            _ => Purpose::Other,
        }
    }
}

/// What `LARP_THREAD_PRIO` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Upstream's as it is (the default here).
    Keep,
    Remap,
    Clamp,
}

/// `LARP_THREAD_PRIO` as asked.
pub fn parse_mode(value: Option<&str>) -> Mode {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("remap" | "1" | "on") => Mode::Remap,
        Some("clamp") => Mode::Clamp,
        _ => Mode::Keep,
    }
}

fn parse_level(value: Option<&str>) -> Option<i32> {
    value.and_then(|v| v.trim().parse::<i32>().ok()).filter(|v| (-15..=15).contains(v))
}

/// The switches, read once.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    pub mode: Mode,
    pub audio: Option<i32>,
    pub jobs: Option<i32>,
}

fn asked() -> Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let asked = Asked {
            mode: parse_mode(std::env::var("LARP_THREAD_PRIO").ok().as_deref()),
            audio: parse_level(std::env::var("LARP_AUDIO_PRIO").ok().as_deref()),
            jobs: parse_level(std::env::var("LARP_JOB_PRIO").ok().as_deref()),
        };
        if asked.mode != Mode::Keep || asked.audio.is_some() || asked.jobs.is_some() {
            tracing::info!(mode = ?asked.mode, audio = ?asked.audio, jobs = ?asked.jobs, "thread priority: csr's switches (LARP_THREAD_PRIO, LARP_AUDIO_PRIO, LARP_JOB_PRIO)");
        }
        asked
    })
}

const ABOVE_NORMAL: i32 = 1;
const HIGHEST: i32 = 2;
const TIME_CRITICAL: i32 = 15;

/// `wish` held at above normal at most; time critical and the background mode begin/end (`0x10000`, `0x20000`) kept.
pub fn clamped(wish: i32) -> i32 {
    match wish {
        TIME_CRITICAL | 0x10000 | 0x20000 => wish,
        _ => wish.min(ABOVE_NORMAL),
    }
}

/// What a thread of `purpose` gets for `wish` under `asked`.
pub fn priority_with(asked: Asked, purpose: Purpose, wish: i32) -> i32 {
    if asked.mode == Mode::Clamp {
        return clamped(wish);
    }
    let remap = asked.mode == Mode::Remap;
    match purpose {
        Purpose::Draws if remap && wish < HIGHEST => HIGHEST,
        Purpose::Jobs if wish == TIME_CRITICAL => asked.audio.unwrap_or(wish),
        Purpose::Jobs if wish == HIGHEST => asked.jobs.or(remap.then_some(0)).unwrap_or(wish),
        _ => wish,
    }
}

/// What the engine's thread of `purpose` gets for `wish` (the hook in `threads.rs` `priority`; upstream's hold follows).
pub fn priority(purpose: Purpose, wish: i32) -> i32 {
    let got = priority_with(asked(), purpose, wish);
    if got != wish {
        static SAID: AtomicU64 = AtomicU64::new(0);
        if SAID.fetch_add(1, Relaxed) < 64 {
            tracing::info!(purpose = ?purpose, from = wish, to = got, "thread priority adjusted (LARP_THREAD_PRIO / LARP_AUDIO_PRIO / LARP_JOB_PRIO)");
        }
    }
    got
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_parse_and_upstream_stays_the_default() {
        assert_eq!(parse_mode(None), Mode::Keep);
        assert_eq!(parse_mode(Some("off")), Mode::Keep);
        assert_eq!(parse_mode(Some(" Remap ")), Mode::Remap);
        assert_eq!(parse_mode(Some("clamp")), Mode::Clamp);
        assert_eq!(parse_level(Some(" 15 ")), Some(15));
        assert_eq!(parse_level(Some("99")), None);
    }

    #[test]
    fn each_mode_gives_what_larp_gave() {
        let keep = Asked { mode: Mode::Keep, audio: None, jobs: None };
        let remap = Asked { mode: Mode::Remap, ..keep };
        let clamp = Asked { mode: Mode::Clamp, ..keep };
        // Upstream's as asked.
        for (p, w) in [(Purpose::Draws, 0), (Purpose::Jobs, 2), (Purpose::Jobs, 15), (Purpose::Other, 2)] {
            assert_eq!(priority_with(keep, p, w), w);
        }
        // The remap: draws up, jobs down to normal, the sound kept time critical.
        assert_eq!(priority_with(remap, Purpose::Draws, 0), 2);
        assert_eq!(priority_with(remap, Purpose::Draws, 15), 15);
        assert_eq!(priority_with(remap, Purpose::Jobs, 2), 0);
        assert_eq!(priority_with(remap, Purpose::Jobs, 15), 15);
        assert_eq!(priority_with(Asked { jobs: Some(-1), audio: Some(2), ..remap }, Purpose::Jobs, 2), -1);
        assert_eq!(priority_with(Asked { audio: Some(2), ..keep }, Purpose::Jobs, 15), 2);
        // The clamp: above normal at most.
        assert_eq!(priority_with(clamp, Purpose::Draws, 2), 1);
        assert_eq!(priority_with(clamp, Purpose::Jobs, 15), 15);
        assert_eq!(clamped(0x10000), 0x10000);
        assert_eq!(clamped(-2), -2);
        assert_eq!(Purpose::of(0x221_C1F0), Purpose::Jobs);
        assert_eq!(Purpose::of(0x23C_EFE0), Purpose::Draws);
    }
}
