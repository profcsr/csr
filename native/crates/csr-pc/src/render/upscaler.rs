//! Who makes the engine's picture as large as the screen, and how large the engine draws for it: what the player chose, changed while the game runs.
//!
//! The engine asks which upscaler it has and how large to draw at its start and whenever it makes its targets anew (its frame reset). So what is
//! wished ([`ask`], [`ask_part`]) counts from the moment the reset sets its sizes ([`resetting`]): every size it reads is a new one, and none before.
//! A reset is asked for the way the engine's own settings do it, by a byte, and on the thread that begins the engine's frames ([`frame_begins`]): the
//! engine looks at that byte twice at a frame's end, and a reset it only finds the second time runs beside the making of the next frame, which then
//! holds what the reset let go of. The upscaler itself is told anew by every reset, so a change of it is only a context of another kind
//! ([`super::dlss`]). All from an earlier fork's `dlss.rs` (GPL-3.0-or-later; see NOTICE.md).
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use csr_game::hooks::Hooks;

/// Who does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    /// The engine's own; [`crate::scale`] has it draw as large as is wished.
    Own,
    Dlss,
    Fsr,
    /// Intel's XeSS ([`super::xess`]), only when chosen.
    Xess,
    /// DittoSR, by FidelityFX's calls in its own library ([`super::fsr`]), only when chosen.
    Ditto,
}

impl Who {
    /// Whether it is to be had.
    fn there(self) -> bool {
        match self {
            Who::Own => true,
            Who::Dlss => super::dlss::there(),
            Who::Fsr => super::fsr::there(),
            Who::Xess => super::xess::there(),
            Who::Ditto => super::fsr::ditto_there(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Who::Own => "the engine's own",
            Who::Dlss => "DLSS",
            Who::Fsr => "FSR",
            Who::Xess => "XeSS",
            Who::Ditto => "DittoSR",
        }
    }
}

/// Those of ours, the best first.
const OURS: [Who; 2] = [Who::Dlss, Who::Fsr];

/// Why each of ours that can be asked for is not to be had, as its loading said: DLSS, FSR, XeSS, DittoSR.
static MISSING: [OnceLock<String>; 4] = [const { OnceLock::new() }; 4];

fn missing_of(who: Who) -> Option<&'static OnceLock<String>> {
    match who {
        Who::Own => None,
        Who::Dlss => Some(&MISSING[0]),
        Who::Fsr => Some(&MISSING[1]),
        Who::Xess => Some(&MISSING[2]),
        Who::Ditto => Some(&MISSING[3]),
    }
}

/// `who` is not to be had, for this reason (the first one said is kept).
pub(super) fn missing(who: Who, why: &str) {
    if let Some(slot) = missing_of(who) {
        let _ = slot.set(why.to_owned());
    }
}

/// An upscaler asked for that cannot run in this run, and why, as the performance alerts say it (larp's `dlss::problem`); none when
/// the engine's own is asked for or what is asked for is there. Auto with none of ours there names FSR's reason, the last it tries.
pub(crate) fn problem() -> Option<String> {
    let which = ASKED.load(Relaxed);
    problem_of(which, Who::there, |who| missing_of(who).and_then(OnceLock::get).map(String::as_str))
}

fn problem_of<'a>(which: u32, there: impl Fn(Who) -> bool, why: impl Fn(Who) -> Option<&'a str>) -> Option<String> {
    let one = match which {
        BEST => Who::Fsr,
        1 => Who::Dlss,
        2 => Who::Fsr,
        3 => Who::Xess,
        5 => Who::Ditto,
        _ => return None,
    };
    if meant(which, &there) != Who::Own {
        return None;
    }
    let name = if which == BEST { "DLSS / FSR" } else { one.name() };
    let why = why(one).unwrap_or_else(|| csr_core::i18n::text("status.not_readied"));
    Some(csr_core::i18n::format("status.upscaler_missing", &[&name, &why]))
}

/// Whether there is one of ours at all.
pub(super) fn any() -> bool {
    OURS.into_iter().any(Who::there)
}

/// An upscaler and how much of the output's width and height is drawn for it (bits of a float).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Choice {
    who: Who,
    part: u32,
}

/// How much is drawn if nothing is said.
const PART: f32 = 2.0 / 3.0;
const NOTHING: u32 = u32::MAX;
/// The number of the choice in the settings.
static ASKED: AtomicU32 = AtomicU32::new(NOTHING);
static ASKED_PART: AtomicU32 = AtomicU32::new(PART.to_bits());
/// What the engine was told; nothing before it asks.
static TAKEN: Mutex<Option<Choice>> = Mutex::new(None);

/// The number of the choice that takes the best there is (the native renderer's own default; here only when asked).
const BEST: u32 = 4;

/// An upscaler by its number in the settings (none: the engine's own, larp's default: another upscaler changes the picture).
pub(crate) fn ask(which: Option<u32>) {
    ASKED.store(which.unwrap_or(NOTHING), Relaxed);
}

pub(crate) fn ask_part(part: Option<f64>) {
    ASKED_PART.store((part.unwrap_or(f64::from(PART)).clamp(0.2, 1.0) as f32).to_bits(), Relaxed);
}

/// Who that number means: one that is not to be had leaves the engine's own.
fn meant(which: u32, there: impl Fn(Who) -> bool) -> Who {
    let one = match which {
        BEST => OURS.into_iter().find(|&w| there(w)),
        1 => Some(Who::Dlss),
        2 => Some(Who::Fsr),
        3 => Some(Who::Xess),
        5 => Some(Who::Ditto),
        _ => None,
    };
    one.filter(|&w| there(w)).unwrap_or(Who::Own)
}

fn asked() -> Choice {
    let who = meant(ASKED.load(Relaxed), Who::there);
    Choice { who, part: if who == Who::Own { crate::scale::wished() } else { ASKED_PART.load(Relaxed) } }
}

/// Whether one of ours (DLSS, FSR, XeSS, DittoSR) is to make the picture large, which takes the engine's jitter.
pub(crate) fn ours_wished() -> bool {
    asked().who != Who::Own
}

/// Whether AMD's FSR is to make the picture large, as the player wishes ([`super::rayregen`]).
pub(super) fn fsr_wished() -> bool {
    asked().who == Who::Fsr
}

/// How much of the output's width is drawn if it goes as the player wishes; none: the engine's own upscaler has the say.
pub(super) fn part() -> Option<f32> {
    let wish = asked();
    (wish.who != Who::Own).then(|| f32::from_bits(wish.part))
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}, the engine draws {:.3} of the output's width and height", self.who.name(), f32::from_bits(self.part))
    }
}

fn held<T>(lock: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

fn taken() -> Choice {
    *held(&TAKEN).get_or_insert_with(asked)
}

/// How much of the output's width and height the engine draws for its own upscaler, as the bits of a number.
pub(crate) fn own_part() -> u32 {
    let taken = taken();
    if taken.who == Who::Own { taken.part } else { crate::scale::wished() }
}

/// Who does it now.
pub(crate) fn who() -> Who {
    taken().who
}

/// Which one in the place of the engine's own it has, and the size it draws in for a picture so large (none: its own, or nobody has asked yet).
pub(super) fn draws_for([width, height]: [u32; 2]) -> Option<(&'static str, [u32; 2])> {
    let Choice { who, part } = (*held(&TAKEN)).filter(|taken| taken.who != Who::Own)?;
    Some((who.name(), [width, height].map(|n| drawn(n as i32, f32::from_bits(part)) as u32)))
}

/// How long a wish stands before a reset is asked for: the card holds all the old targets until it is through with them, and somebody who goes
/// through the menu's list means the last one.
const SETTLES: Duration = Duration::from_millis(1200);
/// With so much given up for want of room the engine does not make everything anew.
const GIVEN_UP: u64 = 512 << 20;

/// Whether `wish` has stood long enough; `since`: what stood, and from when.
fn settled(since: &mut Option<(Choice, Instant)>, wish: Choice, now: Instant) -> bool {
    match *since {
        Some((was, at)) if was == wish => now.saturating_duration_since(at) >= SETTLES,
        _ => {
            *since = Some((wish, now));
            false
        }
    }
}

/// The byte that asks for a reset, as an address.
static REQUEST: AtomicUsize = AtomicUsize::new(0);
/// A reset was asked for here for the engine's filters of mirrored light ([`super::rr::filters_at_reset`]).
static FOR_FILTERS: AtomicBool = AtomicBool::new(false);

/// The engine's thread for drawing begins a frame. (Called by [`super::reflex`], which takes the place of the function for that.)
pub(crate) fn frame_begins() {
    static SINCE: Mutex<Option<(Choice, Instant)>> = Mutex::new(None);
    let request = REQUEST.load(Relaxed);
    let Some(taken) = *held(&TAKEN) else { return };
    super::rr::filters_seen();
    let (wish, mut since) = (asked(), held(&SINCE));
    let filters = super::rr::filters_differ(wish.who == Who::Dlss);
    if (wish == taken && !filters) || request == 0 {
        *since = None;
        return;
    }
    // (Before the world is there the engine has not made all that a reset calls.)
    if settled(&mut since, wish, Instant::now()) && super::frames::world_drawn() && super::pictures_given_up() < GIVEN_UP {
        FOR_FILTERS.store(filters, Relaxed);
        // SAFETY: a byte of the engine's, which its own code sets to 1 for this.
        unsafe { (request as *mut u8).write_volatile(1) };
    }
}

// The engine's functions this takes the place of.
static PICK: AtomicUsize = AtomicUsize::new(0);
static SIZE: AtomicUsize = AtomicUsize::new(0);
static RESET: AtomicUsize = AtomicUsize::new(0);
/// What the device can do, as an address of the engine's.
static ABLE: AtomicUsize = AtomicUsize::new(0);

/// Which upscaler the engine is told: 7, whose calls come to us, or its own (6). Its program for 7 is only the console's.
fn told(picked: u32, able: u8, ours: bool) -> u32 {
    match picked {
        6 if ours && able & 0x40 != 0 => 7,
        7 if !ours => 6,
        other => other,
    }
}

extern "system" fn pick() -> u32 {
    // SAFETY: the function whose place this took.
    let engine: extern "system" fn() -> u32 = unsafe { std::mem::transmute(PICK.load(Acquire)) };
    let picked = engine();
    // SAFETY: a byte of the engine's, which its function has just filled.
    let able = unsafe { (ABLE.load(Relaxed) as *const u8).read_volatile() };
    told(picked, able, who() != Who::Own)
}

/// The engine draws in multiples of 8 this way.
const GRID: i32 = 8;

fn drawn(output: i32, part: f32) -> i32 {
    let steps = (f64::from(output) * f64::from(part) / f64::from(GRID) + 0.5).floor() as i32;
    steps.min(output / GRID).max(1) * GRID
}

extern "system" fn size(fsr: usize, width: *mut i32, height: *mut i32, of_width: i32, of_height: i32) -> i32 {
    // SAFETY: the function whose place this took, called as it was.
    let engine: extern "system" fn(usize, *mut i32, *mut i32, i32, i32) -> i32 = unsafe { std::mem::transmute(SIZE.load(Acquire)) };
    let said = engine(fsr, width, height, of_width, of_height);
    let Choice { who, part } = taken();
    if who == Who::Own {
        return said;
    }
    let part = f32::from_bits(part);
    let (w, h) = (drawn(of_width, part), drawn(of_height, part));
    // SAFETY: the two answers the engine's function has just written.
    unsafe {
        width.write(w);
        height.write(h);
    }
    h
}

/// The engine's reset is about to set its sizes: what is wished counts from here on.
extern "system" fn resetting() {
    let wish = asked();
    // (Ahead of the settings the reset applies, which the filters' places are among.)
    super::rr::filters_at_reset(wish.who == Who::Dlss, FOR_FILTERS.swap(false, Relaxed));
    let was = held(&TAKEN).replace(wish);
    if was != Some(wish) {
        tracing::info!("upscaler: from now on {wish}");
    }
    // SAFETY: the function whose place this took; it takes nothing and answers nothing.
    let engine: extern "system" fn() = unsafe { std::mem::transmute(RESET.load(Acquire)) };
    engine();
}

/// Gets those of ours ready that are to be had, and has the engine ask us. `kept`: its own stays whatever is chosen, and nothing of others' is loaded.
///
/// # Safety
/// The program of this build is mapped at `base` and nothing of it runs yet.
pub unsafe fn install(base: usize, hooks: &'static Hooks, kept: bool) -> Result<(), String> {
    let mode = hooks.upscaler_mode.as_ref().ok_or("the engine: the choice of the upscaler is not in the table for this build")?;
    if !kept && let Some(card) = super::card::get() {
        super::dlss::install(&card.device);
        super::fsr::install(&card.device);
    }
    super::generate::camera_is(base, hooks);
    static MASKS: std::sync::Once = std::sync::Once::new();
    if masks_asked() {
        // SAFETY: by contract; the bytes are compared. (Once: the engine's code stays so.)
        MASKS.call_once(|| unsafe { masks(base, mode.masks) });
    }
    ABLE.store(base + mode.caps, Relaxed);
    for (f, ours, original, what) in [
        (&mode.render_size, size as *const () as usize, &SIZE, "the size drawn for an upscaler"),
        (&mode.pick, pick as *const () as usize, &PICK, "the choice of the upscaler"),
    ] {
        // SAFETY: by contract; the bytes are compared.
        unsafe { csr_loader::detour(base + f.rva, f.entry, f.rip_relative, ours, original) }.map_err(|e| format!("the engine: {what} at +{:#x}: {e}", f.rva))?;
    }
    tracing::info!("upscaler: {}", asked());
    // (Without this a choice counts at the next start.)
    // SAFETY: by contract; the bytes are compared.
    match unsafe { csr_loader::detour(base + mode.reset_sizes.rva, mode.reset_sizes.entry, mode.reset_sizes.rip_relative, resetting as *const () as usize, &RESET) } {
        Ok(_) => REQUEST.store(base + mode.reset_request, Relaxed),
        Err(e) => tracing::warn!("upscaler: a change counts at the next start only: the engine's reset at +{:#x}: {e}", mode.reset_sizes.rva),
    }
    if (asked().who == Who::Dlss && super::rr::on()) || super::rayregen::filters_wanted_off() {
        // SAFETY: by contract.
        unsafe { super::rr::filters_off(base, REQUEST.load(Relaxed) != 0) };
    }
    Ok(())
}

/// `LARP_UPSCALER_MASKS=1` (off by default): the engine makes its reactive and transparency masks for the upscaler (on the console's other
/// device class it does), and DLSS is given them as FSR is ([`super::dlss`]). A picture change, so asked for. Read once.
pub(super) fn masks_asked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| super::screen::on("LARP_UPSCALER_MASKS"))
}

/// The engine's three compares that keep its masks to the other device class, made to hold here: all of them or none.
///
/// # Safety
/// The engine's code at `base`, before it runs.
unsafe fn masks(base: usize, at: &[csr_game::hooks::Load]) {
    if at.is_empty() {
        tracing::warn!("upscaler: the engine's masks are not in the table for this build (LARP_UPSCALER_MASKS)");
        return;
    }
    for (i, m) in at.iter().enumerate() {
        // SAFETY: by contract; the compare's immediate alone changes, the instruction's length does not.
        if let Err(e) = unsafe { csr_loader::patch(base + m.rva, m.old, m.new) } {
            for done in &at[..i] {
                // SAFETY: as above; the bytes written just now, put back.
                let _ = unsafe { csr_loader::patch(base + done.rva, done.new, done.old) };
            }
            tracing::warn!("upscaler: the engine's masks left off (LARP_UPSCALER_MASKS): +{:#x}: {e}", m.rva);
            return;
        }
    }
    tracing::info!("upscaler: the engine makes its reactive and transparency masks (LARP_UPSCALER_MASKS); DLSS and FSR are given them");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upscaler_asked_for_and_not_there_is_a_problem_with_its_reason() {
        let none = |_: Who| -> Option<&'static str> { None };
        let only_own = |w: Who| w == Who::Own;
        // Nothing asked, or the engine's own: no problem.
        assert_eq!(problem_of(NOTHING, only_own, none), None);
        assert_eq!(problem_of(0, only_own, none), None);
        // Asked for and there: none either.
        assert_eq!(problem_of(2, |_| true, none), None);
        assert_eq!(problem_of(BEST, |w| w == Who::Fsr, none), None);
        // Asked for and not there: its name and the reason its loading gave, else that it was not readied.
        let why = |w: Who| (w == Who::Fsr).then_some("no library");
        let fsr = problem_of(2, only_own, why).expect("FSR's problem");
        assert!(fsr.contains("FSR") && fsr.contains("no library"), "{fsr}");
        let dlss = problem_of(1, only_own, why).expect("DLSS's problem");
        assert!(dlss.contains("DLSS") && dlss.contains(csr_core::i18n::text("status.not_readied")), "{dlss}");
        let auto = problem_of(BEST, only_own, why).expect("auto's problem");
        assert!(auto.contains("DLSS / FSR") && auto.contains("no library"), "{auto}");
    }

    #[test]
    fn sizes_are_in_steps_of_eight_and_never_more_than_the_output() {
        assert_eq!((drawn(2560, 1.0), drawn(1440, 1.0)), (2560, 1440));
        assert_eq!((drawn(2560, 2.0 / 3.0), drawn(1440, 2.0 / 3.0)), (1704, 960));
        assert_eq!((drawn(1080, 1.0), drawn(4, 0.5)), (1080, 8));
    }

    #[test]
    fn a_program_of_the_consoles_is_never_chosen() {
        assert_eq!([7, 6, 2].map(|picked| told(picked, 0x40, false)), [6, 6, 2]);
        assert_eq!([7, 6, 2].map(|picked| told(picked, 0x40, true)), [7, 7, 2]);
        assert_eq!(told(6, 0, true), 6);
    }

    #[test]
    fn one_that_is_not_to_be_had_leaves_the_engine_s_own() {
        let all = [NOTHING, 0, 1, 2, 3, BEST, 5];
        // (3 is XeSS and 5 DittoSR, only when chosen: auto never takes them.)
        assert_eq!(all.map(|n| meant(n, |_| true)), [Who::Own, Who::Own, Who::Dlss, Who::Fsr, Who::Xess, Who::Dlss, Who::Ditto]);
        assert_eq!(all.map(|n| meant(n, |w| w == Who::Fsr)), [Who::Own, Who::Own, Who::Own, Who::Fsr, Who::Own, Who::Fsr, Who::Own]);
        assert_eq!(all.map(|n| meant(n, |_| false)), [Who::Own; 7]);
    }

    #[test]
    fn a_wish_has_to_stand_for_a_while() {
        let [one, other] = [1.0f32, 0.5].map(|part| Choice { who: Who::Dlss, part: part.to_bits() });
        let (mut since, start) = (None, Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        let steps = [(one, 0), (one, 1199), (other, 1200), (other, 2300), (other, 2400), (one, 2500)];
        assert_eq!(steps.map(|(wish, ms)| settled(&mut since, wish, at(ms))), [false, false, false, false, true, false]);
    }
}
