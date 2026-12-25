//! How often two of the title's patched sites are reached (log only, always with those hooks):
//! the child guard's skips (`crate::childguard`, counted by the stubs themselves) and the
//! render job ring's stub (`crate::phasewait`: calls, of which waits). One line every 30 s from
//! the first hook placed, and one when the title ends.

use std::sync::Once;
use std::sync::atomic::Ordering;
use std::time::Duration;

static STARTED: Once = Once::new();

/// Starts the 30 s line (once, from whichever hook is placed first).
pub fn start() {
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("larp-stubcounts".into()).spawn(|| {
            const EVERY: Duration = Duration::from_secs(30);
            let mut last = totals();
            loop {
                std::thread::sleep(EVERY);
                let now = totals();
                tracing::info!("stub counts: {}", line(now, last, EVERY));
                last = now;
            }
        });
    });
}

/// The line once more, over the whole run, when the title ends.
pub fn log_exit() {
    if STARTED.is_completed() {
        tracing::info!("stub counts at exit: {}", line(totals(), [0; 4], Duration::ZERO));
    }
}

/// Child guard skips (pass-on, ask), phase stub calls, waits.
fn totals() -> [u64; 4] {
    let (calls, waits) = crate::phasewait::counts();
    [
        crate::childguard::SKIPS[0].load(Ordering::Relaxed),
        crate::childguard::SKIPS[1].load(Ordering::Relaxed),
        calls,
        waits,
    ]
}

fn line(now: [u64; 4], last: [u64; 4], window: Duration) -> String {
    let d = |i: usize| now[i].saturating_sub(last[i]);
    let span = if window.is_zero() { String::new() } else { format!(" in {} s", window.as_secs()) };
    format!(
        "child guard skips {} (pass-on) + {} (ask){span}, {} + {} since the start; phase queue stub called {} times{span} \
         ({} waits), {} calls ({} waits) since the start",
        d(0),
        d(1),
        now[0],
        now[1],
        d(2),
        d(3),
        now[2],
        now[3]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_has_the_window_and_the_totals() {
        let t = line([3, 1, 100, 2], [1, 1, 40, 2], Duration::from_secs(30));
        assert!(t.contains("skips 2 (pass-on) + 0 (ask) in 30 s, 3 + 1 since"), "{t}");
        assert!(t.contains("called 60 times in 30 s (0 waits)"), "{t}");
    }
}
