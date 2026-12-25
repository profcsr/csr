//! csr: every pad press reaches the game, however its reads fall (`LARP_PAD_TAPS`, on; an off word leaves the pads read once a frame).
//!
//! The game reads one state of each pad a frame and walks no history, so a button pressed and let go inside one long frame (a busy
//! scene's 150-800 ms) was never seen, and two quick presses reached it as one hold: the keyboard kept its taps (`keys.rs`), the pads
//! dropped the shots and taps. A thread of ours samples the pads every [`POLL`] (the Xbox places and the PlayStation pads); a press and
//! release between two of the game's reads still reaches one read with the button down, two presses reach three reads as down, up,
//! down. A press waits [`KEEP`] for a read, at most [`MOST_PAD`] per button; nothing is kept for a pad that went away, while the game
//! does not have the input (a panel of ours, no focus), or past a long stall. A held button passes as it is; a trigger is only ever shown
//! at a level it had (the furthest of the press, or the least between two). Sticks are left as they are.
//!
//! Lineage: larp (`crates/larp-hle/src/modules/gameinput/taps.rs`, `PadTaps`, larp-amd picks155x), GPL-3.0-or-later, with its tests.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::pad::{PADS, PadState};

/// How often the pads are sampled between the game's reads.
const POLL: Duration = Duration::from_millis(8);
/// How long an unread press waits for the game: longer than the hitches of a busy scene, not a load's (µs).
const KEEP: u64 = 1_000_000;
/// The most unread presses kept per pad button: the one the game is about to read and the next. More would still be coming after a
/// mashed button was let go.
const MOST_PAD: u8 = 2;
/// A trigger under this was let go.
const LET_GO: f32 = 0.25;

/// The presses of the 14 buttons and the two triggers (bits 14, 15) the game has not read.
#[derive(Default)]
struct Taps {
    /// Held at the last poll.
    previous: u16,
    /// Down in the reading the game read last.
    shown: u16,
    /// Lifted at the last poll, for an unread press.
    lifted: u16,
    /// Presses per button the game has not read yet.
    unread: [u8; 16],
    /// When they go stale: [`KEEP`] after the newest.
    expires: [u64; 16],
}

fn bits(p: PadState) -> u16 {
    (p.buttons & 0x3fff) as u16 | (u16::from(p.left_trigger > 0.5) << 14) | (u16::from(p.right_trigger > 0.5) << 15)
}

impl Taps {
    /// What the game is to see instead of `down`, held at this poll: the bits shown down for a press it has not read, and those shown up
    /// first because it last saw them down. At most `most` presses wait per bit.
    fn edges(&mut self, down: u16, most: u8, now: u64) -> (u16, u16) {
        let rising = down & !std::mem::replace(&mut self.previous, down);
        let (mut press, mut lift) = (0u16, 0u16);
        for (i, (unread, expires)) in self.unread.iter_mut().zip(&mut self.expires).enumerate() {
            let bit = 1u16 << i;
            if rising & bit != 0 {
                *unread = (*unread + 1).min(most);
                *expires = now.saturating_add(KEEP);
            } else if *unread != 0 && now >= *expires {
                *unread = 0;
            }
            if *unread != 0 {
                // The game last saw it down: the next press needs an up first.
                if self.shown & bit != 0 { lift |= bit } else { press |= bit }
            }
        }
        self.lifted = lift;
        (press, lift)
    }

    /// The game read `pad`: a button it now sees down, and did not before, was a press read. One seen down while it was lifted for a press
    /// is held on: the press went into that hold.
    fn read(&mut self, pad: PadState) {
        let seen = bits(pad);
        let mut held = seen & self.lifted;
        while held != 0 {
            self.unread[held.trailing_zeros() as usize] = 0;
            held &= held - 1;
        }
        let mut read = seen & !self.shown;
        while read != 0 {
            let i = read.trailing_zeros() as usize;
            read &= read - 1;
            self.unread[i] = self.unread[i].saturating_sub(1);
        }
        self.shown = seen;
    }
}

/// [`Taps`] for one pad, with its triggers' levels.
#[derive(Default)]
struct PadTaps {
    taps: Taps,
    /// Held at the last poll. A trigger is from past half way until it is back under [`LET_GO`]: a finger resting around half way is
    /// one press.
    down: u16,
    /// Per trigger: the furthest since it was pressed last.
    peaks: [f32; 2],
    /// Per trigger: the least since it was let go last.
    valleys: [f32; 2],
}

impl PadTaps {
    fn poll(&mut self, mut pad: PadState, active: bool, now: u64) -> PadState {
        if !active {
            *self = Self::default();
            return pad;
        }
        let mut down = (pad.buttons & 0x3fff) as u16;
        for (i, level) in [pad.left_trigger, pad.right_trigger].into_iter().enumerate() {
            let bit = 1u16 << (14 + i);
            let (peak, valley) = (&mut self.peaks[i], &mut self.valleys[i]);
            match (self.down & bit != 0, level) {
                (false, l) if l > 0.5 => (down, *peak) = (down | bit, l),
                (false, l) => *valley = valley.min(l),
                (true, l) if l < LET_GO => *valley = l,
                (true, l) => (down, *peak) = (down | bit, peak.max(l)),
            }
        }
        self.down = down;
        let (press, lift) = self.taps.edges(down, MOST_PAD, now);
        pad.buttons = (pad.buttons | u32::from(press & 0x3fff)) & !u32::from(lift & 0x3fff);
        for (i, level) in [&mut pad.left_trigger, &mut pad.right_trigger].into_iter().enumerate() {
            let bit = 1u16 << (14 + i);
            if press & bit != 0 && *level <= 0.5 {
                *level = self.peaks[i];
            }
            if lift & bit != 0 && *level > 0.5 {
                *level = self.valleys[i];
            }
        }
        pad
    }

    fn read(&mut self, pad: PadState) {
        self.taps.read(pad);
    }
}

/// One pad's taps and what the sampling thread read of it last (for a frame whose own read of the Xbox pads did not come through).
#[derive(Default)]
struct Slot {
    taps: PadTaps,
    last: Option<PadState>,
}

impl Slot {
    /// The game's frame reads `pad` (`None`: no pad there): what it is to see.
    fn frame(&mut self, pad: Option<PadState>, active: bool, now: u64) -> Option<PadState> {
        let Some(pad) = pad else {
            *self = Self::default();
            return None;
        };
        let seen = self.taps.poll(pad, active, now);
        self.taps.read(seen);
        Some(seen)
    }

    /// The thread's sample of `pad` between two frames.
    fn sample(&mut self, pad: Option<PadState>, active: bool, now: u64) {
        match pad {
            Some(pad) => {
                self.last = Some(pad);
                self.taps.poll(pad, active, now);
            }
            None => *self = Self::default(),
        }
    }
}

#[derive(Default)]
struct All {
    places: [Slot; PADS],
    /// The PlayStation pads, by their connection ids.
    hid: HashMap<u64, Slot>,
}

static ALL: Mutex<Option<All>> = Mutex::new(None);
/// The game has the pads' input (the window in front, nothing of ours open).
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The frame reads the PlayStation pads: the thread samples them too (it never starts their reader itself).
static HID: AtomicBool = AtomicBool::new(false);

fn all() -> MutexGuard<'static, Option<All>> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn clock() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// Whether `LARP_PAD_TAPS` (its value) leaves the pads read once a frame: an off word.
fn off(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !off(std::env::var("LARP_PAD_TAPS").ok().as_deref()))
}

/// Starts the thread that samples the pads between frames, once.
fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let spawned = std::thread::Builder::new().name("input: pad taps".into()).spawn(|| {
            let mut xbox = [None; PADS];
            let mut hid = Vec::new();
            loop {
                std::thread::sleep(POLL);
                let active = ACTIVE.load(Relaxed);
                let (places, fresh) = crate::pads::read_fresh(&mut xbox);
                if HID.load(Relaxed) {
                    crate::playstation::pads_into(&mut hid);
                } else {
                    hid.clear();
                }
                let now = clock();
                let mut guard = all();
                let all = guard.get_or_insert_with(All::default);
                if fresh {
                    for (slot, pad) in all.places.iter_mut().zip(places) {
                        slot.sample(pad, active, now);
                    }
                }
                all.hid.retain(|id, _| hid.iter().any(|(there, _)| there == id));
                for &(id, pad) in &hid {
                    all.hid.entry(id).or_default().sample(Some(pad), active, now);
                }
            }
        });
        match spawned {
            Ok(_) => tracing::info!("pads: sampled every 8 ms, a press between two frames reaches the game (LARP_PAD_TAPS=0 leaves it)"),
            Err(why) => tracing::warn!(%why, "pads: not sampled between frames"),
        }
    });
}

/// The frame's read of the pads in their places (`fresh`: the Xbox pads were read now; else they read as a frame ago, and the thread's
/// last sample stands for them), with the presses since the last frame. `active`: the game has the input.
pub(crate) fn places(places: &mut [Option<PadState>; PADS], fresh: bool, active: bool) {
    if !on() {
        return;
    }
    start();
    ACTIVE.store(active, Relaxed);
    let now = clock();
    let mut guard = all();
    let all = guard.get_or_insert_with(All::default);
    for (slot, pad) in all.places.iter_mut().zip(places.iter_mut()) {
        let read = if fresh || pad.is_none() { *pad } else { slot.last.or(*pad) };
        *pad = slot.frame(read, active, now);
    }
}

/// The same for the PlayStation pads' reports, by their connection ids.
pub(crate) fn reports(reports: &mut [(u64, PadState)], active: bool) {
    if !on() {
        return;
    }
    HID.store(true, Relaxed);
    let now = clock();
    let mut guard = all();
    let all = guard.get_or_insert_with(All::default);
    all.hid.retain(|id, _| reports.iter().any(|(there, _)| there == id));
    for (id, pad) in reports.iter_mut() {
        if let Some(seen) = all.hid.entry(*id).or_default().frame(Some(*pad), active, now) {
            *pad = seen;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad::A;

    fn pad(buttons: u32) -> PadState {
        PadState { buttons, ..PadState::default() }
    }

    fn trigger(right_trigger: f32) -> PadState {
        PadState { right_trigger, ..PadState::default() }
    }

    /// Polls every 4 ms from `from` to before `to` ms with what `at` holds.
    fn hold(t: &mut PadTaps, from: u64, to: u64, at: impl Fn(u64) -> PadState) -> PadState {
        (from..to).step_by(4).fold(PadState::default(), |_, ms| t.poll(at(ms), true, ms * 1000))
    }

    #[test]
    fn a_pad_press_inside_a_long_frame_reaches_the_game() {
        for (tap, rest) in [(pad(A), pad(0)), (trigger(0.8), trigger(0.0))] {
            let mut t = PadTaps::default();
            // Read, then a frame of 150 ms with a 60 ms press in it.
            let before = hold(&mut t, 0, 20, |_| rest);
            t.read(before);
            let after = hold(&mut t, 20, 170, |ms| if (40..100).contains(&ms) { tap } else { rest });
            assert_eq!(after, tap);
            t.read(after);
            assert_eq!(hold(&mut t, 170, 200, |_| rest), rest, "one press, one read");
        }
    }

    #[test]
    fn a_pad_hold_and_its_release_pass_at_once() {
        let mut t = PadTaps::default();
        assert_eq!(t.poll(pad(A), true, 0), pad(A));
        t.read(pad(A));
        assert_eq!(hold(&mut t, 4, 400, |_| pad(A)), pad(A));
        assert_eq!(t.poll(pad(0), true, 400_000), pad(0));
        // A held trigger tracks the finger, above and below half way.
        assert_eq!(t.poll(trigger(0.7), true, 404_000), trigger(0.7));
        t.read(trigger(0.7));
        for (n, level) in [0.9, 0.55, 0.45, 0.3, 0.52, 0.48, 0.6, 0.1, 0.0].into_iter().enumerate() {
            let now = 408_000 + 4_000 * n as u64;
            assert_eq!(t.poll(trigger(level), true, now), trigger(level));
            if n % 2 == 0 {
                t.read(trigger(level));
            }
        }
    }

    fn t_poll(t: &mut PadTaps, level: f32, ms: u64) -> PadState {
        t.poll(trigger(level), true, ms * 1000)
    }

    #[test]
    fn two_pad_presses_inside_a_frame_stay_two() {
        let mut t = PadTaps::default();
        // Down at the read, let go to 0.1 and pulled again before the next.
        let first = t_poll(&mut t, 0.9, 0);
        t.read(first);
        t_poll(&mut t, 0.1, 4);
        assert_eq!(t_poll(&mut t, 0.7, 8), trigger(0.1));
        t.read(trigger(0.1));
        assert_eq!(t_poll(&mut t, 0.8, 12), trigger(0.8));
        t.read(trigger(0.8));
        assert_eq!(t_poll(&mut t, 0.0, 16), trigger(0.0));
    }

    #[test]
    fn a_mashed_pad_button_stops_with_the_finger() {
        let mut t = PadTaps::default();
        // Ten presses in 800 ms while the game reads every 160 ms.
        let mash = |ms: u64| pad(if ms < 800 && ms % 80 < 40 { A } else { 0 });
        let mut late = 0;
        for n in 1..=12 {
            let seen = hold(&mut t, 160 * (n - 1), 160 * n, mash);
            t.read(seen);
            late += u32::from(160 * n > 800 && seen.buttons & A != 0);
        }
        assert!(late <= 2, "{late} presses after the last one");
    }

    #[test]
    fn without_the_input_unread_pad_presses_are_dropped() {
        let mut t = PadTaps::default();
        t.poll(pad(A), true, 0);
        assert_eq!(t.poll(pad(0), false, 4_000), pad(0));
        assert_eq!(t.poll(pad(0), true, 8_000), pad(0));
    }

    #[test]
    fn a_tap_waits_out_a_hitch_and_a_long_stall_drops_it() {
        let mut t = PadTaps::default();
        t.poll(pad(A), true, 8_000);
        // Released 8 ms later; the game's next read comes after an 800 ms frame.
        for now in (16..800).step_by(8) {
            t.poll(pad(0), true, now * 1000);
        }
        let seen = t.poll(pad(0), true, 808_000);
        assert_eq!(seen, pad(A));
        t.read(seen);
        // One the game does not read for longer than KEEP is gone.
        t.poll(pad(A), true, 900_000);
        t.poll(pad(0), true, 960_000);
        assert_eq!(t.poll(pad(0), true, 1_970_000), pad(0));
    }

    #[test]
    fn a_frame_sees_the_threads_press_once_and_a_pad_that_goes_is_forgotten() {
        let mut slot = Slot::default();
        assert_eq!(slot.frame(Some(pad(0)), true, 0), Some(pad(0)));
        // The thread saw a tap between two frames.
        slot.sample(Some(pad(A)), true, 8_000);
        slot.sample(Some(pad(0)), true, 16_000);
        assert_eq!(slot.frame(Some(pad(0)), true, 33_000), Some(pad(A)));
        assert_eq!(slot.frame(Some(pad(0)), true, 66_000), Some(pad(0)));
        // A press, then the pad is gone: nothing of it comes back with the next pad there.
        slot.sample(Some(pad(A)), true, 70_000);
        slot.sample(Some(pad(0)), true, 78_000);
        assert_eq!(slot.frame(None, true, 99_000), None);
        assert_eq!(slot.frame(Some(pad(0)), true, 132_000), Some(pad(0)));
    }

    #[test]
    fn on_unless_an_off_word() {
        assert!(!off(None));
        assert!(!off(Some("1")));
        assert!(off(Some(" 0")));
        assert!(off(Some("OFF")));
    }
}
