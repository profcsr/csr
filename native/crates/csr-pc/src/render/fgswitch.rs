//! Frame generation changed while the game runs, from the menu: off, 2x to 6x, and who generates, with no restart.
//!
//! Our pacer's generators (DLSS, MVFG, FSR without AMD's swap chain) follow the menu at the next present ([`super::generate`]). Intel's XeSS and
//! AMD's FSR on its own swap chain are swap chains in the place of ours ([`super::xefg`], [`super::fsrfg`]): who owns the window's buffers
//! ([`Owner`]) changes then. The screen makes them anew for the owner the menu's choice wants once that choice has stood for [`SETTLE`]
//! (scrolling through the rows makes nothing), after the card is through with every present; the frame of the change is shown without generated
//! pictures, and every generator starts with no history. A making that fails is not tried again until the menu asks something else. With
//! frame generation off the buffers are ours, as at a start with it off (gate G3).
//!
//! From larp (`crates/larp-gpu/src/dlssfg.rs`, `swap_chain_owner_change`, `OwnerChoice`, `LARP_FG_LIVE_AFTER_XESS=remake`), GPL-3.0-or-later.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::*};
use std::time::{Duration, Instant};

use super::generate::Generator;

/// Who makes the window's buffers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Owner {
    /// Ours: plain, and our pacer's generators show their pictures there.
    Ours,
    /// Intel's, for XeSS frame generation.
    Intel,
    /// AMD's, for FSR frame generation with `fsr_fg_swapchain` on an AMD RX 6000 to 9000 card.
    Amd,
}

impl Owner {
    pub(super) fn name(self) -> &'static str {
        match self {
            Owner::Ours => "ours",
            Owner::Intel => "Intel's (XeSS frame generation)",
            Owner::Amd => "AMD's (FSR frame generation)",
        }
    }

    fn code(self) -> u8 {
        match self {
            Owner::Ours => 0,
            Owner::Intel => 1,
            Owner::Amd => 2,
        }
    }

    fn of(code: u8) -> Owner {
        match code {
            1 => Owner::Intel,
            2 => Owner::Amd,
            _ => Owner::Ours,
        }
    }
}

/// Which swap chains of others can be made now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Can {
    /// Intel's libraries load (and, while the game runs, have the teardown that lets go of it again).
    pub(super) intel: bool,
    /// `fsr_fg_swapchain` is on, the card an AMD RX 6000 to 9000, AMD's frame generation beside its loader.
    pub(super) amd: bool,
}

/// Who is to own the window's buffers for `count` pictures to a frame (0: off) by `who`.
pub(super) fn owner_for((count, who): (u32, Generator), can: Can) -> Owner {
    match who {
        _ if count == 0 => Owner::Ours,
        Generator::Xess if can.intel => Owner::Intel,
        Generator::Fsr if can.amd => Owner::Amd,
        _ => Owner::Ours,
    }
}

/// How long the menu's choice stays before the window's buffers are made anew for it.
pub(super) const SETTLE: Duration = Duration::from_millis(500);

/// The menu's choice against the owner of the window's buffers: the owner last tried (made, or failed: not tried again while it is what is wanted),
/// and the owner and choice wanted since when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Choice {
    tried: Option<Owner>,
    since: Option<(Owner, (u32, Generator), Instant)>,
}

impl Choice {
    const START: Choice = Choice { tried: None, since: None };

    /// At a present at `now`, with the buffers `current`'s and the menu asking `asked`, which wants `wanted` (none: nothing is to be made anew, the
    /// buffers cannot be let go of): the owner to make them for now, if the same choice has wanted it for [`SETTLE`] and it was not tried since.
    fn step(&mut self, wanted: Option<Owner>, asked: (u32, Generator), current: Owner, now: Instant) -> Option<Owner> {
        let Some(wanted) = wanted else {
            self.since = None;
            return None;
        };
        if wanted == current {
            self.since = None;
            self.tried = None;
            return None;
        }
        match self.since {
            // (Another choice that wants the same owner tries a failed one again.)
            Some((owner, chosen, _)) if self.tried == Some(wanted) && (owner, chosen) == (wanted, asked) => None,
            Some((owner, chosen, at)) if (owner, chosen) == (wanted, asked) => {
                if now.saturating_duration_since(at) < SETTLE {
                    return None;
                }
                self.tried = Some(wanted);
                Some(wanted)
            }
            _ => {
                self.since = Some((wanted, asked, now));
                self.tried = self.tried.filter(|&t| t != wanted);
                None
            }
        }
    }

    /// The buffers were made for `wanted`, the menu asking `asked` at `now`, and `made` owns them now: an owner that could not make them is
    /// not asked again for the same choice.
    fn made(&mut self, wanted: Owner, made: Owner, asked: (u32, Generator), now: Instant) {
        if wanted == made {
            *self = Choice::START;
        } else {
            *self = Choice { tried: Some(wanted), since: Some((wanted, asked, now)) };
        }
    }

    /// Whether the buffers are still to be made anew for `wanted`: not `current`'s, and not tried in vain.
    fn pending(&self, wanted: Owner, current: Owner) -> bool {
        wanted != current && self.tried != Some(wanted)
    }
}

/// The owner of the window's buffers now ([`Owner::code`]).
static NOW: AtomicU8 = AtomicU8::new(0);
static CHOICE: Mutex<Choice> = Mutex::new(Choice::START);

fn choice() -> std::sync::MutexGuard<'static, Choice> {
    CHOICE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who owns the window's buffers now.
pub(super) fn now() -> Owner {
    Owner::of(NOW.load(Acquire))
}

/// What can be made for `who` (each only asked for its own generator: Intel's libraries are loaded only when XeSS is chosen). `starting`: the
/// buffers are made for the first time, and Intel's swap chain needs no teardown to be made then.
fn can(who: Generator, starting: bool) -> Can {
    Can {
        intel: who == Generator::Xess && if starting { super::xefg::loads() } else { super::xefg::can_remake() },
        amd: who == Generator::Fsr && super::fsrfg::can_make().is_ok(),
    }
}

/// The owner the menu's choice wants while the game runs; none where nothing may be made anew (Intel's swap chain without the teardown).
fn wanted() -> Option<Owner> {
    let asked = super::generate::asked();
    if now() == Owner::Intel && !super::xefg::can_remake() {
        return None;
    }
    Some(owner_for(asked, can(asked.1, false)))
}

/// The owner the window's buffers are made for the first time.
pub(super) fn at_start() -> Owner {
    let asked = super::generate::asked();
    owner_for(asked, can(asked.1, true))
}

/// At each of the engine's presents, with the buffers `current`'s: the owner to make them anew for now; none mostly.
pub(super) fn step(current: Owner) -> Option<Owner> {
    let asked = super::generate::asked();
    choice().step(wanted(), asked, current, Instant::now())
}

/// The window's buffers were made for `wanted`, and `made` owns them now.
pub(super) fn made(wanted: Owner, made: Owner) {
    NOW.store(made.code(), Release);
    choice().made(wanted, made, super::generate::asked(), Instant::now());
    super::fgskip::switched();
}

/// The window's buffers are gone (the run ends, or their making failed).
pub(super) fn gone() {
    NOW.store(Owner::Ours.code(), Release);
}

/// The owner of the buffers, the one wanted, and whether they are still to be made anew for it ([`super::generate`]'s allowed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Way {
    pub(super) now: Owner,
    pub(super) wanted: Owner,
    pub(super) pending: bool,
}

impl Way {
    /// Nothing is to be made anew: the buffers are `now`'s.
    #[cfg(test)]
    pub(super) const fn stays(now: Owner) -> Way {
        Way { now, wanted: now, pending: false }
    }
}

pub(super) fn way() -> Way {
    let now = now();
    let wanted = wanted().unwrap_or(now);
    Way { now, wanted, pending: choice().pending(wanted, now) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XESS: (u32, Generator) = (1, Generator::Xess);
    const MVFG: (u32, Generator) = (1, Generator::Mvfg);
    const FSR: (u32, Generator) = (1, Generator::Fsr);

    #[test]
    fn each_generator_wants_its_owner_and_off_wants_ours() {
        let all = Can { intel: true, amd: true };
        assert_eq!(owner_for(XESS, all), Owner::Intel);
        assert_eq!(owner_for((3, Generator::Xess), all), Owner::Intel);
        assert_eq!(owner_for(FSR, all), Owner::Amd);
        assert_eq!(owner_for(MVFG, all), Owner::Ours);
        assert_eq!(owner_for((1, Generator::Ditto), all), Owner::Ours, "DittoSR: our pacer");
        assert_eq!(owner_for((2, Generator::Dlss), all), Owner::Ours);
        // Off: ours, whoever is chosen (as a start with it off).
        assert_eq!(owner_for((0, Generator::Xess), all), Owner::Ours);
        assert_eq!(owner_for((0, Generator::Fsr), all), Owner::Ours);
        // What cannot be made: ours (FSR then by our pacer).
        assert_eq!(owner_for(XESS, Can::default()), Owner::Ours);
        assert_eq!(owner_for(FSR, Can { intel: true, amd: false }), Owner::Ours);
    }

    #[test]
    fn the_buffers_are_made_anew_once_the_choice_has_stood_half_a_second() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut c = Choice::START;
        // What is there is wanted: nothing.
        assert_eq!(c.step(Some(Owner::Ours), MVFG, Owner::Ours, ms(0)), None);
        // XeSS chosen: made for Intel half a second later, not before.
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(10)), None);
        assert!(c.pending(Owner::Intel, Owner::Ours));
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(400)), None);
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(510)), Some(Owner::Intel));
        c.made(Owner::Intel, Owner::Intel, XESS, ms(510));
        assert!(!c.pending(Owner::Intel, Owner::Intel));
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Intel, ms(520)), None);
        // 2x to 3x on XeSS: the same owner, nothing made anew (Intel's follows the multiplier itself).
        assert_eq!(c.step(Some(Owner::Intel), (2, Generator::Xess), Owner::Intel, ms(600)), None);
        // Scrolling through the generators, each for less than half a second: nothing.
        let mut at = 700;
        for (owner, asked) in [(Owner::Ours, MVFG), (Owner::Ours, (1, Generator::Dlss)), (Owner::Amd, FSR), (Owner::Ours, MVFG), (Owner::Intel, XESS)] {
            assert_eq!(c.step(Some(owner), asked, Owner::Intel, ms(at)), None);
            at += 300;
        }
        // Stays on MVFG: made for ours.
        assert_eq!(c.step(Some(Owner::Ours), MVFG, Owner::Intel, ms(at)), None);
        assert_eq!(c.step(Some(Owner::Ours), MVFG, Owner::Intel, ms(at + 600)), Some(Owner::Ours));
    }

    #[test]
    fn a_making_that_failed_waits_for_another_choice() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut c = Choice::START;
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(0)), None);
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(600)), Some(Owner::Intel));
        // Intel's could not be made: ours present.
        c.made(Owner::Intel, Owner::Ours, XESS, ms(600));
        assert!(!c.pending(Owner::Intel, Owner::Ours), "not still to come: the row says why");
        for n in [700, 2000, 9000] {
            assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(n)), None);
        }
        // The player asks something else (3x), and the same owner is tried again after half a second.
        assert_eq!(c.step(Some(Owner::Intel), (2, Generator::Xess), Owner::Ours, ms(9100)), None);
        assert!(c.pending(Owner::Intel, Owner::Ours));
        assert_eq!(c.step(Some(Owner::Intel), (2, Generator::Xess), Owner::Ours, ms(9700)), Some(Owner::Intel));
        // Or goes elsewhere and back.
        c.made(Owner::Intel, Owner::Ours, (2, Generator::Xess), ms(9700));
        assert_eq!(c.step(Some(Owner::Ours), MVFG, Owner::Ours, ms(9800)), None);
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(9900)), None);
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(10500)), Some(Owner::Intel));
    }

    #[test]
    fn off_and_on_again_and_what_cannot_be_let_go_of() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut c = Choice::START;
        // XeSS turned off: ours again after half a second; on again: Intel's.
        let off = (0, Generator::Xess);
        assert_eq!(c.step(Some(Owner::Ours), off, Owner::Intel, ms(0)), None);
        assert_eq!(c.step(Some(Owner::Ours), off, Owner::Intel, ms(500)), Some(Owner::Ours));
        c.made(Owner::Ours, Owner::Ours, off, ms(500));
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(600)), None);
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(1100)), Some(Owner::Intel));
        // Off and on again within half a second: nothing made at all.
        c.made(Owner::Intel, Owner::Intel, XESS, ms(1100));
        assert_eq!(c.step(Some(Owner::Ours), off, Owner::Intel, ms(1200)), None);
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Intel, ms(1400)), None);
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Intel, ms(5000)), None);
        // Intel's library without the teardown: nothing is wanted, nothing made.
        assert_eq!(c.step(None, MVFG, Owner::Intel, ms(6000)), None);
        assert_eq!(c.step(None, MVFG, Owner::Intel, ms(9000)), None);
    }

    #[test]
    fn a_start_whose_owner_could_not_make_the_buffers_is_not_tried_again_for_the_same_choice() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut c = Choice::START;
        // XeSS asked for at the start, and Intel's refused: ours.
        c.made(Owner::Intel, Owner::Ours, XESS, ms(0));
        assert!(!c.pending(Owner::Intel, Owner::Ours));
        assert_eq!(c.step(Some(Owner::Intel), XESS, Owner::Ours, ms(5000)), None);
        // AMD's refused at the start: FSR by our pacer, not made again and again.
        let mut c = Choice::START;
        c.made(Owner::Amd, Owner::Ours, FSR, ms(0));
        assert_eq!(c.step(Some(Owner::Amd), FSR, Owner::Ours, ms(5000)), None);
    }

    #[test]
    fn the_owner_is_kept_as_its_number() {
        for owner in [Owner::Ours, Owner::Intel, Owner::Amd] {
            assert_eq!(Owner::of(owner.code()), owner);
        }
    }
}
