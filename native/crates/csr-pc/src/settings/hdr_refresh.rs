//! `LARP_HDR_REFRESH=1` (off by default): once the world has been drawn for two seconds in HDR, the title's HDR black level goes one step off
//! for one settings apply and back at the next, so that the title takes its HDR settings again. vodka has it on by default for a dim HDR picture
//! at the start, which comes now and then: by its own words the title sometimes misses its first HDR settings apply, and why is not known.
//!
//! Whether the native title starts dim too is not known: it asks whether the picture is HDR once, as it starts, and is answered there and then
//! (`system/title.rs` `high_range`, [`crate::render::hdr::asked`]), as vodka answers it too; the miss is inside the title, or of vodka's own
//! start. So it is a switch to try where the picture starts dim, and nothing happens without it. Nothing but the one field changes, for one
//! apply; a black level the title or the player changed meanwhile is left as it is.
//!
//! From vodka v0.9.2 (`crates/larp-hle/src/settings.rs`: `hdr_step`, `HDR_STEP`, `pending_hdr_step`, `keep_hdr_step`, `hdr_title_level`,
//! `stepped`), from #1287 by somacoder, GPL-3.0-or-later.
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::*};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// For the world to be drawn for so long.
const STEP_WAITING: u8 = 0;
/// Given with the level one step off; the apply keeps the step.
const STEP_GIVEN: u8 = 1;
/// Applied; the level goes back with the next frame.
const STEP_BACK: u8 = 2;
const STEP_DONE: u8 = 3;

static STEP: AtomicU8 = AtomicU8::new(STEP_WAITING);
/// The black level the step went from.
static FROM: AtomicU32 = AtomicU32::new(0);

/// How long the world is drawn before the step.
const AFTER: Duration = Duration::from_secs(2);

/// `LARP_HDR_REFRESH=1`. Read once.
fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = csr_core::switch::on("LARP_HDR_REFRESH");
        if on {
            tracing::info!("settings: LARP_HDR_REFRESH: the title's HDR black level goes a step off for one apply once the world is drawn");
        }
        on
    })
}

/// The black level one step off, within 0 to 100.
fn stepped(level: u32) -> u32 {
    if level < 100 { level + 1 } else { level - 1 }
}

/// What the title's current block says of a step on its way.
#[derive(Debug, PartialEq, Eq)]
enum Pending {
    /// The title has the step, and our apply did not see it: back with the next.
    Applied,
    /// Back to this.
    Restore(u32),
    /// The title or the player changed it meanwhile: it stays.
    Changed(u32),
    NotApplied(u32),
}

fn pending(step: u8, level: u32, from: u32) -> Pending {
    let to = stepped(from);
    match (step, level) {
        (STEP_GIVEN, level) if level == to => Pending::Applied,
        (STEP_GIVEN, level) if level == from => Pending::NotApplied(level),
        (STEP_GIVEN, level) => Pending::Changed(level),
        (STEP_BACK, level) if level == to => Pending::Restore(from),
        (STEP_BACK, level) => Pending::Changed(level),
        _ => Pending::NotApplied(level),
    }
}

/// In the apply of the step: the level it is to have, where it is still the one stepped from or the step (a player's own black level would
/// undo it); none: it was changed, and stays.
fn kept(level: u32, from: u32) -> Option<u32> {
    let to = stepped(from);
    (level == from || level == to).then_some(to)
}

/// What the engine's settings apply is to do of the step: the level it then has (`level`), given back with the one to write; none: nothing.
pub(super) fn in_apply(level: u32) -> Option<u32> {
    if STEP.load(Acquire) != STEP_GIVEN {
        return None;
    }
    match kept(level, FROM.load(Relaxed)) {
        Some(to) => {
            STEP.store(STEP_BACK, Release);
            Some(to)
        }
        None => {
            STEP.store(STEP_DONE, Release);
            tracing::info!("settings: HDR refresh: the title's black level was changed meanwhile ({level}), and stays");
            None
        }
    }
}

/// Whether there is anything left to do.
pub(super) fn waits() -> bool {
    STEP.load(Acquire) != STEP_DONE
}

/// Since when the world is drawn, in HDR.
static SINCE: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether it is time for the step (`world`: the world is drawn; `hdr`: the window shows HDR; `now`); none: never in this run.
fn time(world: bool, hdr: bool, since: &mut Option<Instant>, now: Instant) -> Option<bool> {
    if !world {
        return Some(false);
    }
    if !hdr {
        return None;
    }
    Some(now.duration_since(*since.get_or_insert(now)) >= AFTER)
}

/// The engine asks whether its settings want something done, once a frame (`level`: the black level of its current block, read only when asked
/// for): the black level to give it in a copy of that block; none: nothing this frame. Its answer is told with [`given`].
pub(super) fn at_frame(level: impl FnOnce() -> u32) -> Option<u32> {
    let step = STEP.load(Acquire);
    if step == STEP_DONE {
        return None;
    }
    if step == STEP_WAITING {
        if !asked() {
            STEP.store(STEP_DONE, Release);
            return None;
        }
        let world = crate::render::frames::world_drawn();
        let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
        match time(world, crate::render::hdr::on(), &mut since, Instant::now()) {
            None => {
                STEP.store(STEP_DONE, Release);
                tracing::info!("settings: LARP_HDR_REFRESH: the picture is not in HDR, nothing to refresh");
                return None;
            }
            Some(false) => return None,
            Some(true) => {}
        }
        let level = level();
        FROM.store(level, Relaxed);
        STEP.store(STEP_GIVEN, Release);
        tracing::info!("settings: HDR refresh: the title's black level {level} -> {} for one apply", stepped(level));
        return Some(stepped(level));
    }
    let level = level();
    match pending(step, level, FROM.load(Relaxed)) {
        Pending::Applied => {
            STEP.store(STEP_BACK, Release);
            None
        }
        Pending::Restore(back) => {
            STEP.store(STEP_DONE, Release);
            tracing::info!("settings: HDR refresh: the title's black level back to {back}");
            Some(back)
        }
        Pending::Changed(level) => {
            STEP.store(STEP_DONE, Release);
            tracing::info!("settings: HDR refresh: the title's black level was changed meanwhile ({level}), and stays");
            None
        }
        Pending::NotApplied(level) => {
            STEP.store(STEP_DONE, Release);
            tracing::info!("settings: HDR refresh: the title did not apply it; its black level stays {level}");
            None
        }
    }
}

/// Whether the title took the block given at [`at_frame`]: one it does not take brings no apply.
pub(super) fn given(took: bool) {
    if !took {
        STEP.store(STEP_DONE, Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_step_is_one_off_within_the_range() {
        assert_eq!([stepped(0), stepped(50), stepped(99), stepped(100)], [1, 51, 100, 99]);
    }

    #[test]
    fn a_step_on_its_way_goes_back_or_leaves_a_change_alone() {
        assert_eq!(pending(STEP_GIVEN, 51, 50), Pending::Applied);
        assert_eq!(pending(STEP_GIVEN, 50, 50), Pending::NotApplied(50));
        assert_eq!(pending(STEP_GIVEN, 70, 50), Pending::Changed(70));
        assert_eq!(pending(STEP_BACK, 51, 50), Pending::Restore(50));
        assert_eq!(pending(STEP_BACK, 30, 50), Pending::Changed(30));
        assert_eq!(pending(STEP_BACK, 99, 100), Pending::Restore(100));
        // In the apply: the player's own level (the one stepped from) would undo it; another stays.
        assert_eq!([kept(50, 50), kept(51, 50), kept(40, 50)], [Some(51), Some(51), None]);
    }

    #[test]
    fn it_waits_for_two_seconds_of_the_world_in_hdr() {
        let start = Instant::now();
        let mut since = None;
        assert_eq!(time(false, true, &mut since, start), Some(false), "menus and films");
        assert_eq!(since, None);
        assert_eq!(time(true, true, &mut since, start), Some(false));
        assert_eq!(time(true, true, &mut since, start + Duration::from_millis(1999)), Some(false));
        assert_eq!(time(true, true, &mut since, start + AFTER), Some(true));
        assert_eq!(time(true, false, &mut None, start), None, "an ordinary picture: never");
    }

    #[test]
    fn without_the_switch_nothing_is_done() {
        // (Nothing in the tests sets it.)
        if csr_core::switch::on("LARP_HDR_REFRESH") {
            return;
        }
        assert_eq!(at_frame(|| unreachable!("the block is not read")), None);
        assert!(!waits());
        assert_eq!(in_apply(50), None);
    }
}
