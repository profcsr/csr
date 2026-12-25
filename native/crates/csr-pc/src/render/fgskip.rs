//! Why a present that frame generation looks at has nothing to make pictures of: the counters of larp's `fgskip.rs` (`FGASSOC`), on
//! [`super::generate`]'s way of a frame's inputs (recorded with the upscaler's call, ran with its list, taken at a present). Ported from larp
//! (`crates/larp-gpu/src/fgskip.rs`, GPL-3.0-or-later) in the summary's words, so the same lines can be compared between the two.
//!
//! A present that takes nothing is (i) one with no upscaler call recorded since the last take (`no_pass`: a menu, a film, a load), or (ii) one
//! whose call was recorded and its list not yet sent to the card (`submitted_after_present`). Also counted: inputs replaced by newer ones before any
//! present took them (`overwritten`: a lost frame), and the engine's queue each list with inputs went on (`main` is graphics, where the present is;
//! `other_queue` any other). Each present with inputs says whether a generated picture came of it (`generated`).
//!
//! Beside them, the receipts of what was shown (the gates' "exact observed frames"): every present the window took (its call came back well),
//! split into the engine's own pictures (`real`) and generated ones (`shown_generated`; with XeSS, what Intel's swap chain says it presented
//! beside the engine's), and generated pictures that were made or due and never shown (`dropped_generated`: overtaken by the next frame in our
//! pacer, or fewer than the multiplier from Intel's). A present whose call failed, or of which Intel says nothing, is `no_receipt`: it is not
//! counted as shown. Nothing is held back or smoothed over a window of time. One line each time the renderer says what it did, while frame
//! generation is asked for; `LARP_FG_SKIP_REASONS=1` says each of the first presents too.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

const PRESENTS: usize = 0;
const WITH_INPUTS: usize = 1;
const NO_PASS: usize = 2;
const NOT_SUBMITTED: usize = 3;
const RECORDED: usize = 4;
const RAN: usize = 5;
const OVERWRITTEN: usize = 6;
const MAIN: usize = 7;
const OTHER_QUEUE: usize = 8;
const GENERATED: usize = 9;
const NOT_GENERATED: usize = 10;
const REAL: usize = 11;
const SHOWN_GENERATED: usize = 12;
const DROPPED_GENERATED: usize = 13;
const NO_RECEIPT: usize = 14;
const NO_SLOT: usize = 15;
const HELD: usize = 16;
const COUNTS: usize = 17;

static NOW: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
/// The same since the start, never taken back ([`figures`]).
static TOTAL: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
/// [`TOTAL`] when frame generation was last switched ([`switched`]): the figures count from there.
static BASE: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
/// When a generated picture was last shown, in milliseconds since [`epoch`] (0: none since the last switch).
static LAST_GENERATED: AtomicU64 = AtomicU64::new(0);
/// Presents said one by one so far (`LARP_FG_SKIP_REASONS`).
static SAID: AtomicU64 = AtomicU64::new(0);
const SAID_AT_MOST: u64 = 40;

fn add(what: usize) {
    add_n(what, 1);
}

fn add_n(what: usize, n: u64) {
    NOW[what].fetch_add(n, Relaxed);
    TOTAL[what].fetch_add(n, Relaxed);
}

/// `LARP_FG_SKIP_REASONS=1`: each of the first presents is said too.
fn each() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_FG_SKIP_REASONS").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"));
        if on {
            tracing::info!("frame generation: presents without inputs said one by one (LARP_FG_SKIP_REASONS)");
        }
        on
    })
}

/// An upscaler's call gathered a frame's inputs.
pub(super) fn recorded() {
    add(RECORDED);
}

/// Their list went to the card; `overwrote`: inputs no present took were there before.
pub(super) fn ran(overwrote: bool) {
    add(RAN);
    if overwrote {
        add(OVERWRITTEN);
    }
}

/// The list with them went on the engine's queue `queue` (0: graphics).
pub(super) fn queue(queue: usize) {
    add(if queue == 0 { MAIN } else { OTHER_QUEUE });
}

/// A present took what there was: `inputs`, or none, while lists with inputs were still `pending`.
pub(super) fn taken(inputs: bool, pending: bool) {
    add(PRESENTS);
    let class = match (inputs, pending) {
        (true, _) => WITH_INPUTS,
        (false, true) => NOT_SUBMITTED,
        (false, false) => NO_PASS,
    };
    add(class);
    if each() && !inputs && SAID.fetch_add(1, Relaxed) < SAID_AT_MOST {
        tracing::info!("FGASSOC present={} inputs=false class={}", NOW[PRESENTS].load(Relaxed), if pending { "submitted_after_present" } else { "no_pass" });
    }
}

/// The present that took inputs made a generated picture of them, or not.
pub(super) fn outcome(generated: bool) {
    add(if generated { GENERATED } else { NOT_GENERATED });
}

/// A present came back well: so many of the engine's own pictures and of generated ones were shown by it.
pub(super) fn shown(real: u64, generated: u64) {
    add_n(REAL, real);
    add_n(SHOWN_GENERATED, generated);
    if generated > 0 {
        LAST_GENERATED.store(since_epoch(), Relaxed);
    }
}

fn epoch() -> Instant {
    static AT: OnceLock<Instant> = OnceLock::new();
    *AT.get_or_init(Instant::now)
}

/// Milliseconds since [`epoch`], from 1.
fn since_epoch() -> u64 {
    u64::try_from(epoch().elapsed().as_millis()).unwrap_or(u64::MAX).saturating_add(1)
}

/// A generated picture was shown within `within`, since frame generation was last switched (for the menu's "running").
pub(crate) fn generating(within: Duration) -> bool {
    let last = LAST_GENERATED.load(Relaxed);
    last != 0 && since_epoch().saturating_sub(last) <= u64::try_from(within.as_millis()).unwrap_or(u64::MAX)
}

/// Frame generation was switched (on, off, another multiplier or generator, the window's buffers made anew): the receipts begin anew, and the
/// line of what came before is said.
pub(super) fn switched() {
    if let Some(before) = line() {
        tracing::info!("frame generation is switched; before it: {before}");
    }
    for (base, total) in BASE.iter().zip(&TOTAL) {
        base.store(total.load(Relaxed), Relaxed);
    }
    LAST_GENERATED.store(0, Relaxed);
}

/// What was counted since `base`.
fn since(total: [u64; COUNTS], base: [u64; COUNTS]) -> [u64; COUNTS] {
    std::array::from_fn(|i| total[i].saturating_sub(base[i]))
}

/// So many generated pictures were made or due and never shown.
pub(super) fn dropped(generated: u64) {
    add_n(DROPPED_GENERATED, generated);
}

/// What frame generation looked at and showed since it was last switched ([`switched`]), as the receipts have it (for the panels, F9): presents that looked for a
/// frame's inputs, with them and without (no call of the upscaler, or its list not sent yet), and what was shown: the engine's own pictures,
/// generated ones, generated ones made or due and never shown, and presents with no receipt. Exact counts, no window of time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "read by the panels (F9)")]
pub(crate) struct Figures {
    pub(crate) presents: u64,
    pub(crate) with_inputs: u64,
    pub(crate) without_inputs: u64,
    pub(crate) real: u64,
    pub(crate) shown_generated: u64,
    pub(crate) dropped_generated: u64,
    pub(crate) no_receipt: u64,
}

impl Figures {
    fn of(n: [u64; COUNTS]) -> Figures {
        Figures {
            presents: n[PRESENTS],
            with_inputs: n[WITH_INPUTS],
            without_inputs: n[NO_PASS] + n[NOT_SUBMITTED],
            real: n[REAL],
            shown_generated: n[SHOWN_GENERATED],
            dropped_generated: n[DROPPED_GENERATED],
            no_receipt: n[NO_RECEIPT],
        }
    }

    /// Pictures shown to each of the engine's own, as the receipts say (none before one is shown).
    #[allow(dead_code, reason = "for the panels (F9)")]
    pub(crate) fn shown_per_real(&self) -> Option<f64> {
        (self.real > 0).then(|| (self.real + self.shown_generated) as f64 / self.real as f64)
    }
}

/// [`Figures`] since frame generation was last switched.
pub(crate) fn figures() -> Figures {
    let load = |all: &[AtomicU64; COUNTS]| all.each_ref().map(|c| c.load(Relaxed));
    Figures::of(since(load(&TOTAL), load(&BASE)))
}

/// A frame's inputs were not copied: every pair of copies was still held by a reader of an earlier frame.
pub(super) fn no_slot() {
    add(NO_SLOT);
}

/// A present's inputs were not used: frame generation is held back while the world begins to draw.
pub(super) fn held() {
    add(HELD);
}

/// A present whose call failed, or of which nothing is known to be shown.
pub(super) fn no_receipt() {
    add(NO_RECEIPT);
}

/// What Intel's swap chain said of one present: `presented` pictures (0: nothing said), where `due` were to be (the multiplier, or 1 while it
/// does not generate). The real one, the generated ones, and those that did not come.
pub(super) fn receipt_of(presented: u32, due: u32) -> Option<(u64, u64, u64)> {
    (presented > 0).then(|| (1, u64::from(presented - 1), u64::from(due.saturating_sub(presented))))
}

/// The summary since the last one; none if nothing was presented or looked for.
pub(crate) fn line() -> Option<String> {
    let n = NOW.each_ref().map(|c| c.swap(0, Relaxed));
    summary(n)
}

fn summary(n: [u64; COUNTS]) -> Option<String> {
    (n[PRESENTS] > 0 || n[SHOWN_GENERATED] > 0 || n[DROPPED_GENERATED] > 0).then(|| {
        format!(
            "FGASSOC_SUMMARY presents={} with_inputs={} generated={} not_generated={} no_pass={} submitted_after_present={} overwritten={} recorded={} submitted={} main={} other_queue={} no_copy_slot={} held_at_start={}; \
             shown: real={} shown_generated={} dropped_generated={} no_receipt={}",
            n[PRESENTS], n[WITH_INPUTS], n[GENERATED], n[NOT_GENERATED], n[NO_PASS], n[NOT_SUBMITTED], n[OVERWRITTEN], n[RECORDED], n[RAN], n[MAIN], n[OTHER_QUEUE], n[NO_SLOT], n[HELD],
            n[REAL], n[SHOWN_GENERATED], n[DROPPED_GENERATED], n[NO_RECEIPT]
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_names_each_count_and_says_nothing_without_presents() {
        assert_eq!(summary([0; COUNTS]), None);
        let mut n = [0; COUNTS];
        (n[PRESENTS], n[WITH_INPUTS], n[GENERATED], n[NO_PASS], n[NOT_SUBMITTED], n[OTHER_QUEUE]) = (10, 7, 6, 2, 1, 3);
        let line = summary(n).unwrap();
        for part in ["FGASSOC_SUMMARY presents=10", "with_inputs=7", "generated=6", "no_pass=2", "submitted_after_present=1", "other_queue=3", "real=0", "dropped_generated=0"] {
            assert!(line.contains(part), "{line}");
        }
    }

    #[test]
    fn intels_receipt_splits_the_real_picture_from_the_generated_and_the_missing() {
        // 2x as asked: the engine's own and one generated.
        assert_eq!(receipt_of(2, 2), Some((1, 1, 0)));
        // 4x asked, three shown: one generated picture did not come.
        assert_eq!(receipt_of(3, 4), Some((1, 2, 1)));
        // Not generating: the engine's own alone, nothing missing.
        assert_eq!(receipt_of(1, 1), Some((1, 0, 0)));
        // Nothing said: no receipt, nothing counted as shown.
        assert_eq!(receipt_of(0, 2), None);
        let mut n = [0; COUNTS];
        n[DROPPED_GENERATED] = 1;
        assert!(summary(n).unwrap().contains("dropped_generated=1"), "drops are said even without a present that looked for inputs");
    }

    #[test]
    fn the_figures_split_real_from_generated_and_count_what_had_no_inputs() {
        let mut n = [0; COUNTS];
        (n[PRESENTS], n[WITH_INPUTS], n[NO_PASS], n[NOT_SUBMITTED]) = (10, 7, 2, 1);
        (n[REAL], n[SHOWN_GENERATED], n[DROPPED_GENERATED], n[NO_RECEIPT]) = (10, 9, 1, 0);
        let f = Figures::of(n);
        assert_eq!((f.presents, f.with_inputs, f.without_inputs), (10, 7, 3));
        assert_eq!((f.real, f.shown_generated, f.dropped_generated), (10, 9, 1));
        assert_eq!(f.shown_per_real(), Some(1.9));
        assert_eq!(Figures::default().shown_per_real(), None);
    }

    #[test]
    fn the_receipts_count_from_the_last_switch() {
        let mut before = [0; COUNTS];
        (before[REAL], before[SHOWN_GENERATED], before[DROPPED_GENERATED]) = (100, 100, 4);
        let mut now = before;
        // 2x by one generator, then 3x by another after the switch: only the second is counted.
        (now[REAL], now[SHOWN_GENERATED], now[DROPPED_GENERATED]) = (110, 120, 5);
        let f = Figures::of(since(now, before));
        assert_eq!((f.real, f.shown_generated, f.dropped_generated), (10, 20, 1));
        assert_eq!(f.shown_per_real(), Some(3.0));
        // Nothing since the switch: nothing shown, no ratio.
        assert_eq!(Figures::of(since(before, before)).shown_per_real(), None);
    }
}
