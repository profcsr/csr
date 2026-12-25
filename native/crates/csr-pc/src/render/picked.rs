//! Structures for rays the engine's views show in the persistent heap, for the programs that pick one there by a number they read from memory
//! (the shadow rays of lights whose record names a slot of the heap, `csr_translator::emit::sites_lmb::heap_views`). The table of a draw binds
//! the others as root views ([`super::structures`]); such a program takes `ResourceDescriptorHeap[slot]`, and traces it only where t253 has
//! [`MARK`] for the slot (the translator's `SHIFT_STRUCTURE`, larp-gpu's `rt::show`). Without the mark the ray goes through nothing.
//!
//! The slot shows the structure's view from the moment its record is written ([`super::views`]). It gets the mark for the lists the title's
//! submission order puts after the first build of the title's (or a copy, or a smaller copy) into that memory, and for no list before: the
//! queue the list with that build goes to writes the mark itself, right behind it ([`super::submit`]: `WriteBufferImmediate` once all before
//! it is through, then the queue's fence for what goes behind the title's lists, [`Behind`]). A list after it on that queue, or on another
//! queue behind a wait for a word that queue writes later, finds the mark; a list before it never does, and one on another queue that does
//! not wait for it finds it only once the build is through. So no ray walks memory nobody built, from which a card may never come back; a ray
//! through a slot without the mark goes through nothing, which is what the title's order gives a structure nothing was built into yet. Once
//! the queue is through, the processor writes what the slot shows ([`Picked::landed`]): the mark, or what a writing of the slot since says
//! (the card's write may have come behind it). A slot shown after the first build went out is marked by the processor: once the queue's
//! write of the marks is through, or (with no such write: a card without `WriteBufferImmediate` for that queue's kind) once the card is through
//! with every list begun until the build went out. Its rays miss until then; those of a slot shown before always come in order.
//!
//! The mark goes in the frame after the memory is given back or taken anew by another structure: memory of structures is nobody else's for
//! [`super::field::FRAMES`] frames after it went.
//!
//! What is kept here is pure bookkeeping; [`super::views::Views`] writes the marks, under the lock of the slot's writes, and only while the
//! slot still shows what it showed when it came here (its turn).
use std::collections::HashMap;
use std::time::Instant;

/// t253's word for a slot that shows a structure a program may trace (`csr_translator::emit::SHIFT_STRUCTURE`; no raw view's shift is that).
pub(crate) const MARK: u32 = 0x80;

/// What the structures' memory says of an address: the number of the memory taken there, and whether a build went out into it. `None`: no
/// structure's memory begins there.
pub(crate) type Memory = Option<(u64, bool)>;

/// Where a queue writes marks behind a list: the queue, and the value of its fence for what goes behind the title's lists once they are
/// written.
pub(crate) type Behind = (usize, u64);

/// A slot that shows a structure: as it was written (its turn), for the memory taken as `serial`; since when a build into it is out, if one is;
/// whether a queue's write of the mark is going for it ([`Picked::landed`] then marks it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    slot: u32,
    turn: u32,
    serial: u64,
    out: Option<Instant>,
    marked: bool,
    going: bool,
}

/// What a slot's mark is to become.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub slot: u32,
    pub turn: u32,
    pub mark: bool,
}

/// A queue's write of the marks that is through ([`Picked::landed`]): the slot, as it was written then (its turn), and whether the card wrote
/// the mark into it (or the slot was shown after, and only the processor does).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Landed {
    pub slot: u32,
    pub turn: u32,
    pub by_card: bool,
}

/// The slots that show structures, by the structure's address; when the first build went out into the memory at an address, and behind which
/// queue's write of the marks; and those writes, until they are through.
#[derive(Debug, Default)]
pub(crate) struct Picked {
    by_address: HashMap<u64, Vec<Shown>>,
    out: HashMap<u64, (u64, Instant, Option<Behind>)>,
    going: Vec<(Landed, Behind)>,
}

impl Picked {
    /// Slots that show structures, written or forgotten later.
    pub(crate) fn len(&self) -> usize {
        self.by_address.values().map(Vec::len).sum()
    }

    /// `slot`, written in `turn`, shows the structure at `address`, whose memory is `now`, at `when`. (An older writing of the slot is left
    /// for [`Self::sweep`]: its turn tells it apart. It has no mark yet: [`Self::landed`] or [`Self::due`] gives it.)
    pub(crate) fn show(&mut self, address: u64, slot: u32, turn: u32, now: Memory, when: Instant) {
        let Some((serial, built)) = now else { return };
        // (A build that went out before anybody showed it: since the first time somebody looks, if not known.)
        let known = built.then(|| *self.out.entry(address).or_insert((serial, when, None))).filter(|o| o.0 == serial);
        let all = self.by_address.entry(address).or_default();
        all.retain(|s| s.slot != slot);
        let behind = known.and_then(|o| o.2);
        all.push(Shown { slot, turn, serial, out: known.map(|o| o.1).or(built.then_some(when)), marked: false, going: behind.is_some() });
        if let Some(behind) = behind {
            self.going.push((Landed { slot, turn, by_card: false }, behind));
        }
    }

    /// The first build went out at `when` into the memory taken as `serial` at `address`; `behind`: where its queue writes the marks behind it.
    /// The slots that show it and that queue marks.
    pub(crate) fn built(&mut self, address: u64, serial: u64, when: Instant, behind: Option<Behind>) -> Vec<u32> {
        if self.out.get(&address).is_some_and(|o| o.0 == serial) {
            return Vec::new();
        }
        self.out.insert(address, (serial, when, behind));
        let mut slots = Vec::new();
        for s in self.by_address.get_mut(&address).into_iter().flatten().filter(|s| s.serial == serial && s.out.is_none()) {
            s.out = Some(when);
            if let Some(behind) = behind {
                s.going = true;
                self.going.push((Landed { slot: s.slot, turn: s.turn, by_card: true }, behind));
                slots.push(s.slot);
            }
        }
        slots
    }

    /// The moments since which builds are out that slots without the mark wait for, each once (those no queue's write is going for).
    pub(crate) fn waiting(&self) -> Vec<Instant> {
        let mut all: Vec<Instant> = self.by_address.values().flatten().filter(|s| !s.marked && !s.going).filter_map(|s| s.out).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The slots that get the mark now: their build is out since a moment the card is `through` with (those no queue's write is going for).
    pub(crate) fn due(&mut self, through: impl Fn(Instant) -> bool) -> Vec<Change> {
        let mut out = Vec::new();
        for s in self.by_address.values_mut().flatten().filter(|s| !s.marked && !s.going && s.out.is_some_and(&through)) {
            s.marked = true;
            out.push(Change { slot: s.slot, turn: s.turn, mark: true });
        }
        out
    }

    /// The queues' writes of the marks that are `reached` by now. A slot still shown as it was then has the mark from now on; for every one
    /// the processor says again what the slot shows ([`Self::marked`]): the card wrote behind the processor where the slot was written anew
    /// meanwhile.
    pub(crate) fn landed(&mut self, reached: impl Fn(Behind) -> bool) -> Vec<Landed> {
        let mut out = Vec::new();
        self.going.retain(|&(l, behind)| {
            if !reached(behind) {
                return true;
            }
            out.push(l);
            false
        });
        for l in &out {
            for s in self.by_address.values_mut().flatten().filter(|s| s.slot == l.slot && s.turn == l.turn && s.going) {
                (s.going, s.marked) = (false, true);
            }
        }
        out
    }

    /// Whether a queue's write of the marks is going.
    pub(crate) fn going(&self) -> bool {
        !self.going.is_empty()
    }

    /// Whether `slot` as written in `turn` has the mark.
    pub(crate) fn marked(&self, slot: u32, turn: u32) -> bool {
        self.by_address.values().flatten().any(|s| s.slot == slot && s.turn == turn && s.marked)
    }

    /// Once a frame: slots whose memory went, or is another structure's by now, lose the mark, and those `current` says show something else
    /// since are forgotten (their slot's own writing changed t253). `memory`: what the structures' memory says of an address now. (A queue's
    /// write still going for one is said again when it is through, [`Self::landed`].)
    pub(crate) fn sweep(&mut self, memory: impl Fn(u64) -> Memory, current: impl Fn(u32, u32) -> bool) -> Vec<Change> {
        let mut out = Vec::new();
        self.out.retain(|&address, o| memory(address).is_some_and(|(serial, _)| serial == o.0));
        self.by_address.retain(|&address, all| {
            let now = memory(address);
            all.retain(|s| {
                if !current(s.slot, s.turn) {
                    return false;
                }
                let same = now.is_some_and(|(serial, _)| serial == s.serial);
                if !same && s.marked {
                    out.push(Change { slot: s.slot, turn: s.turn, mark: false });
                }
                same
            });
            !all.is_empty()
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const AT: u64 = 0x4000_0100;

    #[test]
    fn a_slot_is_marked_once_the_card_is_through_with_the_lists_before_its_build() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut p = Picked::default();
        // Memory without a build out: no mark, however far the card is.
        p.show(AT, 7, 1, Some((3, false)), at(0));
        assert!(p.due(|_| true).is_empty());
        // A build into memory taken before at this address is another structure's.
        p.built(AT, 2, at(5), None);
        assert!(p.due(|_| true).is_empty());
        // Its own: due once the card is through with what was begun until it went out.
        p.built(AT, 3, at(10), None);
        assert!(p.due(|when| when < at(10)).is_empty(), "lists begun before the build are still at work");
        assert_eq!(p.due(|when| when <= at(10)), [Change { slot: 7, turn: 1, mark: true }]);
        assert!(p.due(|_| true).is_empty(), "once");
        assert!(p.waiting().is_empty());
        // Shown after its build went out: since the build, not since it was shown.
        p.show(AT, 8, 1, Some((3, true)), at(20));
        assert_eq!(p.due(|when| when <= at(10)), [Change { slot: 8, turn: 1, mark: true }]);
        // A build out before anybody showed it: since it is seen.
        p.show(AT + 256, 9, 4, Some((5, true)), at(30));
        assert_eq!(p.waiting(), [at(30)]);
        assert!(p.due(|when| when < at(30)).is_empty());
        assert_eq!(p.due(|_| true), [Change { slot: 9, turn: 4, mark: true }]);
        // Nothing of ours there: nothing kept.
        p.show(0x1234, 11, 1, None, at(40));
        assert_eq!(p.len(), 3);
    }

    #[test]
    fn the_mark_goes_with_the_memory_and_not_with_another_writing() {
        let t0 = Instant::now();
        let mut p = Picked::default();
        p.show(AT, 7, 1, Some((3, true)), t0);
        p.show(AT + 256, 8, 1, Some((4, true)), t0);
        p.show(AT + 512, 9, 1, Some((6, false)), t0);
        p.show(AT + 768, 10, 2, Some((8, true)), t0);
        assert_eq!(p.due(|_| true).len(), 3);
        let memory = |a: u64| match a {
            AT => Some((3, true)),
            // Given back, and taken anew by another.
            a if a == AT + 256 => Some((5, false)),
            // Given back.
            _ => None,
        };
        // Slot 10 shows something else since turn 2: forgotten, its own writing changed t253.
        let changes = p.sweep(memory, |slot, turn| !(slot == 10 && turn == 2));
        assert_eq!(changes, [Change { slot: 8, turn: 1, mark: false }], "slot 9 never had the mark");
        assert_eq!(p.len(), 1);
        // The memory taken anew at AT + 256 is no structure that went out: a slot that shows it waits for its build.
        p.show(AT + 256, 8, 3, Some((5, false)), t0);
        assert!(p.due(|_| true).is_empty());
        // The slot written again at the same structure: its turn now, marked again (its writing cleared t253).
        p.show(AT, 7, 3, Some((3, true)), t0);
        assert_eq!(p.due(|_| true), [Change { slot: 7, turn: 3, mark: true }]);
        assert!(p.sweep(|a| if a == AT { Some((3, true)) } else { Some((5, false)) }, |_, _| true).is_empty());
    }

    /// The queue the first build goes to marks the slots shown before it, right behind it: no list waits for the card to be through with
    /// all before (the first build's frame traces it). A slot shown after gets the mark from the processor once that queue is through.
    #[test]
    fn the_queue_of_the_first_build_marks_the_slots_behind_it() {
        let t0 = Instant::now();
        let mut p = Picked::default();
        p.show(AT, 7, 1, Some((3, false)), t0);
        p.show(AT, 9, 2, Some((3, false)), t0);
        p.show(AT + 256, 8, 1, Some((4, false)), t0);
        let mut slots = p.built(AT, 3, t0, Some((1, 10)));
        slots.sort_unstable();
        assert_eq!(slots, [7, 9], "the slots that show the memory built into, for the queue to mark");
        assert!(p.built(AT, 3, t0, Some((2, 4))).is_empty(), "the first build only");
        // Nothing for the processor to wait for: the queue's write is going.
        assert!(p.waiting().is_empty());
        assert!(p.due(|_| true).is_empty());
        assert!(!p.marked(7, 1));
        // Not before the queue is through with the write.
        assert!(p.landed(|(queue, value)| queue == 1 && value < 10).is_empty());
        assert!(p.landed(|(queue, _)| queue != 1).is_empty());
        let mut landed = p.landed(|(queue, value)| queue == 1 && value <= 10);
        landed.sort_unstable_by_key(|l| l.slot);
        assert_eq!(landed, [Landed { slot: 7, turn: 1, by_card: true }, Landed { slot: 9, turn: 2, by_card: true }]);
        assert!(p.marked(7, 1) && p.marked(9, 2) && !p.marked(8, 1));
        assert!(p.landed(|_| true).is_empty(), "once");
        // Shown after the build went out: the processor marks it once the queue's write is through, not before.
        p.show(AT, 11, 5, Some((3, true)), t0);
        assert!(p.due(|_| true).is_empty());
        assert!(p.landed(|(_, value)| value < 10).is_empty());
        assert_eq!(p.landed(|_| true), [Landed { slot: 11, turn: 5, by_card: false }]);
        assert!(p.marked(11, 5));
        // Memory whose first build no queue marks (a card without the write for that queue's kind): as before, once the card is through.
        assert!(p.built(AT + 256, 4, t0 + Duration::from_millis(1), None).is_empty());
        assert!(p.due(|when| when < t0 + Duration::from_millis(1)).is_empty());
        assert_eq!(p.due(|_| true), [Change { slot: 8, turn: 1, mark: true }]);
    }

    /// A slot written anew while the queue's write of its mark is going loses nothing of its new writing: once the queue is through, the
    /// slot is said again as it is now, with no mark (the card's write may have come behind the processor's).
    #[test]
    fn a_slot_written_again_while_its_mark_goes_is_said_again() {
        let t0 = Instant::now();
        let mut p = Picked::default();
        p.show(AT, 7, 1, Some((3, false)), t0);
        assert_eq!(p.built(AT, 3, t0, Some((0, 2))), [7]);
        // Written again (a view of something else): forgotten at the next sweep.
        assert!(p.sweep(|_| Some((3, true)), |slot, turn| !(slot == 7 && turn == 1)).is_empty());
        assert_eq!(p.len(), 0);
        assert_eq!(p.landed(|_| true), [Landed { slot: 7, turn: 1, by_card: true }]);
        assert!(!p.marked(7, 1) && !p.marked(7, 2), "what the slot shows now has no mark");
        // Its memory given back meanwhile: the same, the slot keeps no mark.
        p.show(AT, 8, 1, Some((5, false)), t0);
        assert_eq!(p.built(AT, 5, t0, Some((0, 3))), [8]);
        assert!(p.sweep(|_| None, |_, _| true).is_empty(), "no mark yet to take away");
        assert_eq!(p.landed(|_| true), [Landed { slot: 8, turn: 1, by_card: true }]);
        assert!(!p.marked(8, 1));
    }
}
