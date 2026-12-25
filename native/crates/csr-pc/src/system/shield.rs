//! csr: an urgent read on one of the first two reading threads runs at the highest thread priority from its start to its landing
//! (`LARP_DSTORAGE_SHIELD=1`, off by default), within a budget: the two share 60 ms of such time in a rolling 100 ms, so a burst of urgent
//! reads cannot starve the game's own threads. Admission is per read; a read already raised may overrun the allowance, which the next ones
//! pay for. The thread's own priority is put back after each read. Only when reads run, never what they read.
//!
//! Lineage: larp (`crates/larp-hle/src/modules/dstorage/shield.rs`, larp-amd picks155x), from vodka v0.9.1 (68313d9, 16a865d, 96bb2da),
//! GPL-3.0-or-later; with its budget test. csr charges the read's whole time (larp leaves the file's own wait out), which raises less often.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_HIGHEST};

/// What `GetThreadPriority` gives when it fails (`THREAD_PRIORITY_ERROR_RETURN`).
const PRIORITY_ERROR: i32 = 0x7fff_ffff;

const LIMIT: Duration = Duration::from_millis(60);
const WINDOW: Duration = Duration::from_millis(100);

/// Whether the shield is asked for (`LARP_DSTORAGE_SHIELD=1`).
pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_DSTORAGE_SHIELD").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"));
        if on {
            tracing::info!("reads: urgent reads on the first two reading threads run at the highest priority within 60 ms per 100 ms (LARP_DSTORAGE_SHIELD)");
        }
        on
    })
}

/// Whether a read of `lane` on reading thread `reader` is one to raise.
pub(super) fn eligible(reader: usize, lane: usize) -> bool {
    reader < 2 && lane == super::reads::URGENT
}

#[derive(Default)]
struct Budget {
    spent: Duration,
    charges: VecDeque<(Instant, Duration)>,
}

impl Budget {
    fn available(&mut self, now: Instant) -> bool {
        while let Some(&(end, cost)) = self.charges.front() {
            if now - end < WINDOW {
                break;
            }
            self.charges.pop_front();
            self.spent -= cost;
        }
        self.spent < LIMIT
    }

    fn charge(&mut self, now: Instant, cost: Duration) {
        self.available(now);
        self.spent += cost;
        self.charges.push_back((now, cost));
    }
}

static BUDGET: Mutex<Budget> = Mutex::new(Budget { spent: Duration::ZERO, charges: VecDeque::new() });

/// A raised read: its start and the priority to put back; dropped at its landing.
pub(super) struct Raised(Option<(Instant, i32)>);

/// Raises this thread for one read if the budget has room.
pub(super) fn raise() -> Raised {
    let available = BUDGET.lock().unwrap_or_else(PoisonError::into_inner).available(Instant::now());
    if !available {
        return Raised(None);
    }
    // SAFETY: this thread's pseudo-handle; plain queries and a change of its own priority.
    unsafe {
        let before = GetThreadPriority(GetCurrentThread());
        if before == PRIORITY_ERROR || SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) == 0 {
            return Raised(None);
        }
        Raised(Some((Instant::now(), before)))
    }
}

impl Drop for Raised {
    fn drop(&mut self) {
        if let Some((start, before)) = self.0.take() {
            let took = start.elapsed();
            // SAFETY: as in `raise`, on the same thread.
            if unsafe { SetThreadPriority(GetCurrentThread(), before) } == 0 {
                tracing::error!("reads: a reading thread's priority could not be put back");
            }
            BUDGET.lock().unwrap_or_else(PoisonError::into_inner).charge(Instant::now(), took);
        }
    }
}

// ---- csr: the reading threads' memory priority (`LARP_DSTORAGE_MEMPRIO`, unset) ----------------------------------------------------------
//
// A page a thread reads, through the file cache too, enters the standby list at the thread's memory priority when it leaves a working set,
// and standby pages of a lower priority are reused first. The reading threads stream the game's archives through the cache, so at normal
// priority (5) those pages push the game's own trimmed pages off standby, which then come back from the page file. `low` (2) or `verylow`
// (1) makes the streamed pages the first to go. Not the threads' CPU priority. Lineage: larp (`larp-hle` `dstorage.rs`
// `worker_memory_priority`, larp-amd picks155x), GPL-3.0-or-later.

/// What `LARP_DSTORAGE_MEMPRIO` holds, as Windows numbers it (`MEMORY_PRIORITY_*`); none: unchanged.
fn memory_priority_for(asked: Option<&str>) -> Option<u32> {
    const VERY_LOW: u32 = 1;
    const LOW: u32 = 2;
    let asked = asked?.trim().to_ascii_lowercase().replace(['_', '-', ' '], "");
    match asked.as_str() {
        "low" | "2" => Some(LOW),
        "verylow" | "1" => Some(VERY_LOW),
        _ => None,
    }
}

/// On a reading thread as it starts: its memory priority as `LARP_DSTORAGE_MEMPRIO` asks, if it does.
pub(super) fn memory_priority() {
    static PRIORITY: OnceLock<Option<u32>> = OnceLock::new();
    let priority = *PRIORITY.get_or_init(|| {
        let raw = std::env::var("LARP_DSTORAGE_MEMPRIO").ok();
        let p = memory_priority_for(raw.as_deref());
        match (p, raw.as_deref()) {
            (Some(p), _) => tracing::info!("reads: the reading threads' memory priority is {p}: the file pages they read go first from standby (LARP_DSTORAGE_MEMPRIO)"),
            (None, Some(raw)) if !raw.trim().is_empty() => tracing::warn!("reads: LARP_DSTORAGE_MEMPRIO={raw} not understood (low or verylow); unchanged"),
            (None, _) => {}
        }
        p
    });
    let Some(priority) = priority else { return };
    use windows_sys::Win32::System::Threading::{MEMORY_PRIORITY_INFORMATION, SetThreadInformation, ThreadMemoryPriority};
    let info = MEMORY_PRIORITY_INFORMATION { MemoryPriority: priority };
    // SAFETY: this thread's pseudo-handle and a structure of the size given.
    let _ = unsafe { SetThreadInformation(GetCurrentThread(), ThreadMemoryPriority, (&raw const info).cast(), size_of::<MEMORY_PRIORITY_INFORMATION>() as u32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_priority_is_unchanged_unless_low_is_asked() {
        assert_eq!(memory_priority_for(None), None);
        assert_eq!(memory_priority_for(Some("")), None);
        assert_eq!(memory_priority_for(Some("normal")), None);
        assert_eq!(memory_priority_for(Some(" Low ")), Some(2));
        assert_eq!(memory_priority_for(Some("very-low")), Some(1));
        assert_eq!(memory_priority_for(Some("1")), Some(1));
    }

    #[test]
    fn two_readers_share_a_rolling_allowance_and_charge_the_last_overrun() {
        let mut b = Budget::default();
        let at = Instant::now();
        let ms = Duration::from_millis;
        b.charge(at, ms(40));
        assert!(b.available(at + ms(20)));
        b.charge(at + ms(30), ms(21));
        assert!(!b.available(at + ms(99)));
        assert!(b.available(at + ms(100)));
        assert_eq!(b.spent, ms(21));
        assert!(b.available(at + ms(130)));
        assert_eq!(b.spent, Duration::ZERO);
    }

    #[test]
    fn only_urgent_reads_of_the_first_two_threads_are_raised_and_the_priority_comes_back() {
        assert!(eligible(0, super::super::reads::URGENT) && eligible(1, super::super::reads::URGENT));
        assert!(!eligible(2, super::super::reads::URGENT));
        assert!(!eligible(0, super::super::reads::SOON));
        std::thread::spawn(|| {
            // SAFETY: this thread's own.
            let before = unsafe { GetThreadPriority(GetCurrentThread()) };
            drop(raise());
            // SAFETY: as above.
            assert_eq!(unsafe { GetThreadPriority(GetCurrentThread()) }, before);
        })
        .join()
        .unwrap();
    }
}
