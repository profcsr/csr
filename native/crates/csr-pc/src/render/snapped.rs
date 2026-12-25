//! Of each persistent slot, whether a draw's table may copy its view into the ring as it is when the draw is recorded
//! ([`super::views::Views::snapshot`]), or reads it where it is.
//!
//! A buffer view of the title's own memory where a buffer of the card's may soon lie ([`super::space::Space::may_go`]) is written again when
//! that buffer comes ([`super::views::Views::moved`]): the same record, other memory. A copy made before would go on showing the old memory
//! to every list recorded with it, while what the title writes is in the new; read where it is, a list reads what the slot shows when it
//! runs. Such a view is never copied ([`Snapped::loose`]).
//!
//! A record the engine writes again (or whose view moves, or whose texture comes) while a list that read a copy of it may not have run on
//! the card yet is counted ([`Snapped::rewritten`], the gates' line). The list reads the view as it was when it was recorded; read where it
//! is, it would read the new one. The engine writes such a record while the card may still be at the lists that read it, so from then on
//! the record is read where it is, as by every list on (`LARP_SNAPSHOT_STALE_LIVE`, on): a draw's table reads it as the card finds it, in
//! every frame alike, crowded ring or not. A record never written while a list that read it may run reads the same either way.
//!
//! The same for a record read where it is (the ring crowded, or a view still to come) and written while that list may run
//! (`read_as_written`): the frames after copy it no more, so a quiet frame never reads it otherwise than a busy one did.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

pub(crate) struct Snapped {
    /// Of each slot: the turn and one of its view when that view was one of memory that may be another soon (0: none).
    loose_in: Box<[AtomicU32]>,
    /// The frame and one in which a list last read a copy of the slot's view (0: never), and when the last of those lists began
    /// ([`super::views::began_now`]).
    read_in: Box<[AtomicU32]>,
    began_of: Box<[AtomicU64]>,
    /// Read where it is from now on ([`Self::rewritten`]).
    live: Box<[AtomicBool]>,
    /// Whether a record written while a list that read it may run is read where it is from then on ([`goes_live`]).
    goes_live: bool,
    /// Frames in which a list may still be on the card.
    frames: u32,
    /// Records written again (or their views moved) while a list that read a copy of them may not have run yet.
    pub(crate) stale: AtomicU64,
    /// Records read where they are from then on.
    pub(crate) gone_live: AtomicU64,
}

/// `LARP_SNAPSHOT_STALE_LIVE`: `1`/`on` (a test): records written while a list that read a copy of them may run are read where they are
/// from then on ([`Snapped`]). Default: copied still, as the title does at record time, and counted. Read once.
pub(crate) fn goes_live() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = goes_live_asked(std::env::var("LARP_SNAPSHOT_STALE_LIVE").ok().as_deref());
        if on {
            tracing::info!("PC renderer: records written while a list read a copy of them are read where they are from then on (LARP_SNAPSHOT_STALE_LIVE=1)");
        }
        on
    })
}

/// Off unless asked: the title copies a table's records when it records the draw (as the recorder does), so a
/// record rewritten later must not change a draw already recorded. Only counted (`snapshot_stale`) by default.
fn goes_live_asked(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("on"))
}

impl Snapped {
    /// `frames`: in how many frames a list may still be on the card.
    pub(crate) fn new(count: u32, frames: u32, goes_live: bool) -> Snapped {
        Snapped {
            loose_in: (0..count).map(|_| AtomicU32::new(0)).collect(),
            read_in: (0..count).map(|_| AtomicU32::new(0)).collect(),
            began_of: (0..count).map(|_| AtomicU64::new(0)).collect(),
            live: (0..count).map(|_| AtomicBool::new(false)).collect(),
            goes_live,
            frames,
            stale: AtomicU64::new(0),
            gone_live: AtomicU64::new(0),
        }
    }

    /// The view of `slot` in its turn `turn` shows memory that may be another soon.
    pub(crate) fn loose(&self, slot: u32, turn: u32) {
        if let Some(l) = self.loose_in.get(slot as usize) {
            l.store(turn.wrapping_add(1), Relaxed);
        }
    }

    /// Whether a draw's table may copy the view of `slot`, now in its turn `turn`: not one that may move, nor a record read where it is from
    /// now on. (A view written since is another turn: what it shows is asked again.)
    #[inline]
    pub(crate) fn may_copy(&self, slot: u32, turn: u32) -> bool {
        self.loose_in.get(slot as usize).is_none_or(|l| l.load(Relaxed) != turn.wrapping_add(1)) && !self.is_live(slot)
    }

    /// Whether `slot` is read where it is from now on.
    #[inline]
    pub(crate) fn is_live(&self, slot: u32) -> bool {
        self.live.get(slot as usize).is_some_and(|l| l.load(Relaxed))
    }

    /// A list that began at `began`, recorded in frame `frame` ([`super::views::Views::frame`]), reads a copy of the view of `slot`.
    #[inline]
    pub(crate) fn took(&self, slot: u32, frame: u64, began: u64) {
        let (Some(r), Some(b)) = (self.read_in.get(slot as usize), self.began_of.get(slot as usize)) else { return };
        let f = (frame as u32).wrapping_add(1);
        if r.load(Relaxed) != f {
            r.store(f, Relaxed);
        }
        if b.load(Relaxed) < began {
            b.fetch_max(began, Relaxed);
        }
    }

    /// Whether a list that read a copy of `slot` may not have run yet, in frame `frame`: it was recorded in one of the last frames, and it
    /// began after every list the card is known to be through with (`clear`, [`super::views::Blocks::clear`]).
    fn in_flight(&self, slot: u32, frame: u64, clear: u64) -> bool {
        let (Some(r), Some(b)) = (self.read_in.get(slot as usize), self.began_of.get(slot as usize)) else { return false };
        let read = r.load(Relaxed);
        read != 0 && (frame as u32).wrapping_add(1).wrapping_sub(read) < self.frames && b.load(Relaxed) > clear
    }

    /// The record of `slot` is written again, or its view moves (in frame `frame`; `clear` as [`Self::in_flight`]): counted if a list that read a
    /// copy of it may not have run yet, and the record is read where it is from then on. Whether it was.
    pub(crate) fn rewritten(&self, slot: u32, frame: u64, clear: u64) -> bool {
        if !self.in_flight(slot, frame, clear) {
            return false;
        }
        self.stale.fetch_add(1, Relaxed);
        self.go_live(slot);
        true
    }

    /// `slot` is read where it is from now on ([`goes_live`]): the engine wrote its record while a list may still read it.
    pub(crate) fn go_live(&self, slot: u32) {
        if self.goes_live
            && let Some(l) = self.live.get(slot as usize)
            && !l.swap(true, Relaxed)
        {
            self.gone_live.fetch_add(1, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view that may move is read where it is in its turn; the next view written there is copied again, unless it may move too.
    #[test]
    fn a_view_that_may_move_is_never_copied() {
        let s = Snapped::new(4, 4, true);
        assert!(s.may_copy(1, 7));
        s.loose(1, 7);
        assert!(!s.may_copy(1, 7));
        // (Others are not.)
        assert!(s.may_copy(0, 7) && s.may_copy(2, 7));
        // Written again (moved to the card's memory, or a new record): another turn.
        assert!(s.may_copy(1, 8));
        s.loose(1, 9);
        assert!(!s.may_copy(1, 9) && s.may_copy(1, 10));
        // Turns that go round, and slots past the title's.
        s.loose(3, u32::MAX);
        assert!(!s.may_copy(3, u32::MAX) && s.may_copy(3, 0));
        s.loose(99, 1);
        assert!(s.may_copy(99, 1));
    }

    /// A record written while a list that read a copy may run is counted once and read where it is from then on; one written after the card
    /// is through with that list, or frames later, is neither.
    #[test]
    fn a_record_written_while_its_copy_may_be_read_is_read_where_it_is_from_then_on() {
        let s = Snapped::new(4, 4, true);
        // Never copied: nothing.
        assert!(!s.rewritten(0, 10, 0));
        // Copied by a list of frame 10 that began at 500; the card is through with lists that began before 400.
        s.took(0, 10, 500);
        assert!(s.may_copy(0, 1));
        assert!(s.rewritten(0, 10, 400));
        assert_eq!((s.stale.load(Relaxed), s.gone_live.load(Relaxed)), (1, 1));
        assert!(!s.may_copy(0, 1) && !s.may_copy(0, 2) && s.is_live(0));
        // Again: counted, not gone live twice.
        assert!(s.rewritten(0, 11, 400));
        assert_eq!((s.stale.load(Relaxed), s.gone_live.load(Relaxed)), (2, 1));
        // The card through with the list: not in flight.
        s.took(1, 10, 500);
        assert!(!s.rewritten(1, 10, 500) && !s.rewritten(1, 12, 900));
        // Frames on (the card is two behind at most): not in flight, whatever the card is known to be through with.
        s.took(2, 10, 500);
        assert!(!s.rewritten(2, 14, 0));
        assert!(s.rewritten(2, 13, 0));
        assert_eq!((s.stale.load(Relaxed), s.gone_live.load(Relaxed)), (3, 2));
        // The latest list counts: an older one later does not hide it.
        s.took(3, 20, 900);
        s.took(3, 20, 600);
        assert!(s.rewritten(3, 20, 800));
        // Past the title's slots: nothing.
        s.took(99, 1, 1);
        assert!(!s.rewritten(99, 1, 0) && !s.is_live(99));
    }

    /// A record read where it is in a crowded frame and written while that list may run is read where it is from then on too (a quiet frame
    /// after would copy it otherwise, and read it otherwise than the busy one did); one never written in flight reads the same either way.
    #[test]
    fn a_record_read_where_it_is_and_written_in_flight_is_never_copied_after() {
        let s = Snapped::new(2, 4, true);
        // Frame 1, the ring crowded: slot 0 read where it is (no copy), then written while that list may run (`read_as_written`).
        assert!(!s.rewritten(0, 1, 0), "no copy was read");
        s.go_live(0);
        assert!(!s.may_copy(0, 5) && s.is_live(0));
        assert_eq!((s.stale.load(Relaxed), s.gone_live.load(Relaxed)), (0, 1));
        // Slot 1, never written in flight: copied in a quiet frame, read where it is in a crowded one: the same view.
        s.took(1, 2, 10);
        assert!(s.may_copy(1, 5) && !s.rewritten(1, 2, 10) && !s.is_live(1));
        // Off: copied still.
        let off = Snapped::new(1, 4, false);
        off.go_live(0);
        assert!(off.may_copy(0, 1) && !off.is_live(0));
    }

    /// By default (`LARP_SNAPSHOT_STALE_LIVE` unset) such records are counted and copied still.
    #[test]
    fn a_record_written_in_flight_is_copied_still_when_asked() {
        let s = Snapped::new(2, 4, false);
        s.took(0, 1, 5);
        assert!(s.rewritten(0, 1, 0));
        assert_eq!((s.stale.load(Relaxed), s.gone_live.load(Relaxed)), (1, 0));
        assert!(s.may_copy(0, 3));
        assert!(!goes_live_asked(None) && goes_live_asked(Some("1")) && goes_live_asked(Some("ON")));
        assert!(!goes_live_asked(Some(" 0 ")) && !goes_live_asked(Some("x")));
    }
}
