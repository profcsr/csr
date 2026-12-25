//! The gates' line: every 5 s, how often in that time the renderer did less than the title asked, or out of its order (larp's `gates.rs`, the
//! "gates 0" bar). Its counts are the renderer's own, kept where each thing happens; this only reads them and says what changed.
//!
//! - **G1, draws wait for their pipelines**: draws and dispatches left out (of those, the ones without the engine's pipeline object, those
//!   whose pipeline was not there in time, those whose pipeline failed), and pipelines left out because the driver's compiler crashed. A
//!   dispatch waits for the engine's own pipeline object until it is made, a draw for its pipeline until it is there. (Draws whose pipeline
//!   object is there and has no pipeline yet the title's own draw leaves out, by its test of the object's pipeline for none at +0xBFDDB:
//!   told beside, not counted, as the console does not draw them either.)
//! - **G2, structures for rays built before they are used**: reads of structures named before a build of theirs went out that got the empty one
//!   in their place all the same (`LARP_RT_EARLY_STAND_IN`, memory too small for it), that found no empty one cloned in, or too little kept
//!   beside it; builds of the title's the card did not get as asked (whatever stopped them); structures that could not be made smaller, have
//!   no memory of ours, or no room for their triangles beside them. (Reads that the title's order puts before any build of their structure
//!   trace an empty one cloned in first, as never built: they are told beside, not counted.)
//! - **G3, no waits passed**: frames that did without waiting for lists that were begun and never sent, and textures that work done only once read
//!   before their bytes came, and blocks of the rings (views of draws, tables' words, indirect records) taken again while a list may still read
//!   them. (Blocks passed over as a list may read them are told beside: waits for the card, not counted.)
//! - **G4, all of each dispatch**: dispatches of more than 65,535 groups run as asked (cut by Direct3D), indirect ones of a program without a group
//!   base (of the first, mesh draws of more groups than Direct3D runs: a mesh program has no group base).
//!
//! Beside the gates: persistent records the engine wrote while a list that read them where they are (not as they were when it was recorded)
//! may not have run yet (`LARP_TABLES_BY_REFERENCE`, or a view that could not be copied); and the reverse, records written (or their views
//! moved) while a list that read a copy of them may not have run yet (`snapshot_stale`: such a record is read where it is from then on).
//!
//! The words `runtime gates over` begin the line, and `G1 n, G2 n, G3 n, G4 n` follow, for whoever reads the log (the launcher).
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

use super::recorder::Renderer;

/// What the counts say at one moment, all since the start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sample {
    pub(crate) frames: u64,
    pub(crate) left_out: u64,
    pub(crate) not_made: u64,
    pub(crate) skipped: u64,
    pub(crate) late: u64,
    pub(crate) for_good: u64,
    pub(crate) crashed: u64,
    pub(crate) early: u64,
    pub(crate) named_early: u64,
    pub(crate) ordered: u64,
    pub(crate) unbuilt: u64,
    pub(crate) structures: u64,
    pub(crate) given_up: u64,
    pub(crate) not_brought: u64,
    pub(crate) ring_over: u64,
    pub(crate) ring_waited: u64,
    pub(crate) as_asked: u64,
    pub(crate) no_base: u64,
    pub(crate) mesh: u64,
    pub(crate) read_as_written: u64,
    pub(crate) snapshot_stale: u64,
}

/// The "why"s of [`Renderer::why`] that are a gate's. (Builds that could not be prepared are counted where they fail, whatever the reason:
/// [`super::rays::Counts::not_built`].)
pub(crate) const G2_WHYS: [&str; 7] = [
    "a structure to be made smaller that was never built, or has no memory of ours",
    "a structure to be made smaller that was not built for it",
    "a structure for rays where none has memory",
    "no memory for a structure",
    "no memory behind a structure",
    "a structure of a file without its geometry",
    "no memory for a file's structure",
];

/// A "why" that is counted however many others there are ([`Renderer::why`] keeps a few hundred kinds).
pub(crate) fn always_counted(why: &str) -> bool {
    G2_WHYS.contains(&why)
}
pub(crate) const NO_BASE: &str = "an indirect dispatch that may ask more than 65,535 groups, of a program without a group base";
pub(crate) const MESH: &str = "a mesh draw of more than 65,535 groups";

impl Sample {
    /// What is so now.
    pub(crate) fn of(r: &Renderer) -> Sample {
        let c = &r.counts;
        let p = &r.programs.counts;
        let [ring_over, ring_waited] = r.rings();
        Sample {
            frames: r.ends.all(),
            left_out: c.left_out.load(Relaxed),
            not_made: c.not_made.load(Relaxed),
            skipped: c.skipped.load(Relaxed),
            late: p.late.load(Relaxed),
            for_good: p.without.load(Relaxed),
            crashed: super::guard::count(),
            early: r.rays.g2(),
            named_early: r.rays.early(),
            ordered: r.rays.counts.ordered.load(Relaxed),
            unbuilt: r.rays.counts.unbuilt.load(Relaxed),
            structures: G2_WHYS.iter().map(|w| r.whys_of(w)).sum(),
            given_up: r.ends.given_up(),
            not_brought: r.views.not_brought(),
            ring_over,
            ring_waited,
            as_asked: c.past_the_limit.load(Relaxed),
            no_base: r.whys_of(NO_BASE),
            mesh: r.whys_of(MESH),
            read_as_written: r.views.counts.read_as_written.load(Relaxed),
            snapshot_stale: r.views.snapshot_stale(),
        }
    }

    /// What came of it since `before`.
    pub(crate) fn since(&self, before: &Sample) -> Sample {
        let d = |now: u64, then: u64| now.saturating_sub(then);
        Sample {
            frames: d(self.frames, before.frames),
            left_out: d(self.left_out, before.left_out),
            not_made: d(self.not_made, before.not_made),
            skipped: d(self.skipped, before.skipped),
            late: d(self.late, before.late),
            for_good: d(self.for_good, before.for_good),
            crashed: d(self.crashed, before.crashed),
            early: d(self.early, before.early),
            named_early: d(self.named_early, before.named_early),
            ordered: d(self.ordered, before.ordered),
            unbuilt: d(self.unbuilt, before.unbuilt),
            structures: d(self.structures, before.structures),
            given_up: d(self.given_up, before.given_up),
            not_brought: d(self.not_brought, before.not_brought),
            ring_over: d(self.ring_over, before.ring_over),
            ring_waited: d(self.ring_waited, before.ring_waited),
            as_asked: d(self.as_asked, before.as_asked),
            no_base: d(self.no_base, before.no_base),
            mesh: d(self.mesh, before.mesh),
            read_as_written: d(self.read_as_written, before.read_as_written),
            snapshot_stale: d(self.snapshot_stale, before.snapshot_stale),
        }
    }

    /// G1 to G4. (G1's draws left out hold those the engine had no object for and those whose pipeline was late or failed; the compiler's
    /// crashes are pipelines, beside them. G4's run as asked hold the mesh draws.)
    pub(crate) fn gates(&self) -> [u64; 4] {
        [
            self.left_out + self.crashed,
            self.early + self.structures,
            self.given_up + self.not_brought + self.ring_over,
            self.as_asked + self.no_base,
        ]
    }

    /// The line, for this window and with `total` since the start.
    pub(crate) fn line(&self, total: &Sample) -> String {
        let [g1, g2, g3, g4] = self.gates();
        let [t1, t2, t3, t4] = total.gates();
        format!(
            "runtime gates over {} frames: G1 {g1}, G2 {g2}, G3 {g3}, G4 {g4} (since the start G1 {t1}, G2 {t2}, G3 {t3}, G4 {t4}); G1 draws and \
             dispatches left out {} ({} draws and dispatches without the engine's pipeline object, {} whose pipeline was late, {} whose pipeline failed), pipelines \
             left out for the compiler's crash {}; G2 reads that got the empty one in place of their structure or traced memory nothing went \
             into {}, structures not built, not made smaller or without memory {} (named before a build of theirs went out {}: found it built \
             by the title's order {}, before any build of it {}); G3 frames \
             that did without waiting for lists never sent {}, textures read before their bytes came {}, blocks of the rings taken again while a list may still read them {} (passed over as one might, waiting for the card \
             {}); G4 dispatches over 65,535 groups run as \
             asked {} (of them mesh draws {}), indirect ones without a group base {}; beside them, records written while a list that read them \
             where they are may not have run yet {}, written while a list that read a copy of them may not have run yet {} (snapshot_stale; read \
             where they are from then on), draws the title's own draw leaves out as their pipeline object has none yet {}",
            self.frames,
            self.left_out,
            self.not_made,
            self.late,
            self.for_good,
            self.crashed,
            self.early,
            self.structures,
            self.named_early,
            self.ordered,
            self.unbuilt,
            self.given_up,
            self.not_brought,
            self.ring_over,
            self.ring_waited,
            self.as_asked,
            self.mesh,
            self.no_base,
            self.read_as_written,
            self.snapshot_stale,
            self.skipped,
        )
    }
}

/// What the last line was of.
static LAST: Mutex<Option<Sample>> = Mutex::new(None);

/// G1 to G4 of the last window (csr: the performance alerts' integrity), none before the second line.
static WINDOW: Mutex<Option<[u64; 4]>> = Mutex::new(None);

/// G1 to G4 counted in the last 5 s window.
pub(crate) fn window() -> Option<[u64; 4]> {
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// Says the line, every 5 s ([`super::start`]). The first call only takes the counts as they are.
pub(crate) fn tell(r: &Renderer) {
    let now = Sample::of(r);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(before) = last.replace(now) {
        let window = now.since(&before);
        *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(window.gates());
        let line = window.line(&now);
        if window.gates().iter().any(|&n| n != 0) {
            tracing::warn!("PC renderer: {line}");
        } else {
            tracing::info!("PC renderer: {line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_each_gate_for_the_window_and_since_the_start() {
        let before = Sample { frames: 100, left_out: 24, not_made: 24, early: 39, no_base: 53_717, ..Sample::default() };
        let now = Sample { frames: 400, left_out: 26, not_made: 24, late: 2, early: 39, no_base: 60_000, crashed: 1, snapshot_stale: 3, ..Sample::default() };
        let window = now.since(&before);
        assert_eq!(window.frames, 300);
        assert_eq!(window.gates(), [3, 0, 0, 6_283]);
        assert_eq!(now.gates(), [27, 39, 0, 60_000]);
        *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(window.gates());
        let line = window.line(&now);
        assert!(line.starts_with("runtime gates over 300 frames: G1 3, G2 0, G3 0, G4 6283 (since the start G1 27, G2 39, G3 0, G4 60000)"), "{line}");
        // Beside the gates: copies whose record was written while they may be read.
        assert!(line.contains("may not have run yet 3 (snapshot_stale;"), "{line}");
        // Counts never go back; a renderer begun anew is not taken for less than nothing.
        assert_eq!(before.since(&now).gates(), [0; 4]);
    }

    #[test]
    fn every_way_a_structure_goes_missing_counts_in_g2() {
        let c = super::super::rays::Counts::default();
        assert_eq!(c.g2(), 0);
        for (n, counter) in [&c.stood_in, &c.unfilled, &c.reserved_short, &c.not_built, &c.unkept].into_iter().enumerate() {
            counter.fetch_add(1, Relaxed);
            assert_eq!(c.g2(), n as u64 + 1);
        }
        // Told beside, not counted: the title's own order.
        c.ordered.fetch_add(5, Relaxed);
        c.unbuilt.fetch_add(5, Relaxed);
        assert_eq!(c.g2(), 5);
        // The memory and the file's structures: counted however many other kinds there are.
        for why in ["no memory for a structure", "no memory behind a structure", "a structure of a file without its geometry", "no memory for a file's structure"] {
            assert!(always_counted(why), "{why}");
        }
        assert!(!always_counted("a list of the engine's went before ours was ended"));
        let mut unique = G2_WHYS.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), G2_WHYS.len());
    }

    #[test]
    fn g1_holds_every_draw_and_dispatch_left_out_and_not_those_the_title_leaves_out_itself() {
        // Left out holds those without the engine's pipeline object (`not_made`): G1. Draws the title's own draw leaves out: beside.
        let s = Sample { left_out: 3, not_made: 2, skipped: 40, crashed: 1, ..Sample::default() };
        assert_eq!(s.gates()[0], 4);
        let line = s.line(&s);
        assert!(line.contains("G1 draws and dispatches left out 3 (2 draws and dispatches without the engine's pipeline object,"), "{line}");
        assert!(line.contains("draws the title's own draw leaves out as their pipeline object has none yet 40"), "{line}");
    }
}
