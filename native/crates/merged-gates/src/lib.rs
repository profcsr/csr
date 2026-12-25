//! csr's gates (CARRY-MERGED.md): what the renderer counts so a run can show it took no shortcut.
//!
//! * G1: every draw waits for its pipeline (none dropped, no time limit).
//! * G2: every ray-tracing structure is built before it is used (no empty stand-in).
//! * G3: no present forced and no wait bypassed.
//! * G4: every dispatch whole (split, never cut).
//!
//! The renderer's hooks come with the renderer port (phase 2b, after MR2); until then this crate only names the counters, so the overlay and
//! the logs have one place to read them from.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// One gate's counter of the times it held (the renderer waited, built, split) and of the times it would have been broken.
#[derive(Debug, Default)]
pub struct Gate {
    held: AtomicU64,
    broken: AtomicU64,
}

impl Gate {
    pub const fn new() -> Self {
        Self { held: AtomicU64::new(0), broken: AtomicU64::new(0) }
    }

    /// Once each time the gate made the renderer do the exact thing (wait, build first, split).
    pub fn held(&self) {
        self.held.fetch_add(1, Relaxed);
    }

    /// Once each time something went past the gate (should stay 0).
    pub fn broken(&self) {
        self.broken.fetch_add(1, Relaxed);
    }

    /// (held, broken) so far.
    pub fn counts(&self) -> (u64, u64) {
        (self.held.load(Relaxed), self.broken.load(Relaxed))
    }
}

/// G1 to G4, in order.
pub static GATES: [Gate; 4] = [Gate::new(), Gate::new(), Gate::new(), Gate::new()];

/// A line for the log and the F9 overlay: `G1 held/broken G2 ...`.
pub fn line() -> String {
    GATES.iter().enumerate().map(|(i, g)| { let (h, b) = g.counts(); format!("G{} {h}/{b}", i + 1) }).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_and_line() {
        super::GATES[1].held();
        super::GATES[1].held();
        super::GATES[3].broken();
        let line = super::line();
        assert!(line.contains("G2 2/0") && line.contains("G4 0/1"), "{line}");
    }
}
