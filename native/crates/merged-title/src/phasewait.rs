//! The render producer's full job ring (`LARP_PHASE_QUEUE_WAIT`, on by default; `0` leaves the
//! title as it is). Port of funk-larp v2.2.0 (its render phase queue wait).
//!
//! The title's render producer pushes barriers and jobs into a ring of 128 slots, and when
//! the ring is full it silently drops the entry: a lost barrier can leave the recording
//! threads waiting for ever. Its two check sites hold the ring's lock and read the count
//! again after the branch. Each is replaced by a call that waits, with the lock released,
//! until the ring has room, then returns the count for the title's own compare and branch.
//!
//! Beyond funk-larp: the wait gives up after [`GIVE_UP`] and returns the full count, so the
//! title takes its own skip path (a ring nothing consumes, at shutdown, must not hang the
//! producer); waits are counted, the longest is kept, and the figures are logged on the
//! first wait, on every tenth power of waits, and when the title ends. Only on game build
//! b99f876b... with every byte of both sites compared. Not part of the warm-manifest
//! identity.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The ring's size.
const SLOTS: u32 = 128;
/// How long one wait goes on before the title's own skip is let through.
const GIVE_UP: Duration = Duration::from_secs(2);

struct Ring {
    queued: usize,
    lock: extern "system" fn(usize),
    unlock: extern "system" fn(usize),
}

static RING: OnceLock<Ring> = OnceLock::new();
/// Times the stub was called at all (the ring full or not).
static CALLS: AtomicU64 = AtomicU64::new(0);
/// Times a producer found the ring full and waited.
static WAITS: AtomicU64 = AtomicU64::new(0);
/// Of those, the waits that gave up.
static GAVE_UP: AtomicU64 = AtomicU64::new(0);
/// The longest wait, in microseconds.
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static GAVE_UP_LOGGED: AtomicBool = AtomicBool::new(false);

/// Whether `LARP_PHASE_QUEUE_WAIT` leaves the wait on (the default).
fn wanted() -> bool {
    crate::switch::asked("LARP_PHASE_QUEUE_WAIT") != Some(false)
}

/// The count of the ring, once the producer has found room or the wait has given up.
extern "system" fn wait_for_room(lock: usize) -> u32 {
    CALLS.fetch_add(1, Ordering::Relaxed);
    let Some(ring) = RING.get() else { return 0 };
    // SAFETY: the table's address of the ring's count in the mapped image.
    let count = || unsafe { (ring.queued as *const u32).read_volatile() };
    if count() < SLOTS {
        return count();
    }
    let start = Instant::now();
    let mut turns = 0u32;
    // Both sites hold `lock` on entry and return holding it.
    while count() >= SLOTS {
        if start.elapsed() >= GIVE_UP {
            GAVE_UP.fetch_add(1, Ordering::Relaxed);
            if !GAVE_UP_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "render phases: the job ring stayed full for {} s; the title's own skip taken (later ones counted, not logged)",
                    GIVE_UP.as_secs()
                );
            }
            break;
        }
        (ring.unlock)(lock);
        if turns < 64 {
            std::thread::yield_now();
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
        (ring.lock)(lock);
        turns = turns.saturating_add(1);
    }
    let waited = start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    LONGEST_US.fetch_max(waited, Ordering::Relaxed);
    let n = WAITS.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || (n >= 10 && is_power_of_ten(n)) {
        tracing::info!("render phases: the job ring was full and waited for ({})", figures());
    }
    // A full ring reads exactly 128 for the title's compare, so a given-up wait takes its skip.
    count().min(SLOTS)
}

fn is_power_of_ten(mut n: u64) -> bool {
    while n >= 10 && n.is_multiple_of(10) {
        n /= 10;
    }
    n == 1
}

fn figures() -> String {
    format!(
        "waits {}, gave up {}, longest {:.1} ms",
        WAITS.load(Ordering::Relaxed),
        GAVE_UP.load(Ordering::Relaxed),
        LONGEST_US.load(Ordering::Relaxed) as f64 / 1000.0
    )
}

/// Stub calls and waits so far, for [`crate::stubcounts`].
pub(crate) fn counts() -> (u64, u64) {
    (CALLS.load(Ordering::Relaxed), WAITS.load(Ordering::Relaxed))
}

/// Logs the figures if the ring was ever full. Call when the title ends.
pub fn log_summary() {
    if WAITS.load(Ordering::Relaxed) > 0 {
        tracing::info!("render phases: job ring waits over the session ({})", figures());
    }
}

/// The stub the title's check calls: `rcx = rbx` (the lock), then the wait, with the Win64
/// home space and alignment; the count comes back in `eax`.
fn stub() -> Vec<u8> {
    let mut stub = vec![0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xD9, 0x48, 0xB8];
    stub.extend_from_slice(&(wait_for_room as *const () as usize).to_le_bytes());
    stub.extend_from_slice(&[0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x28, 0xC3]);
    stub
}

/// What follows the call at a site: the title's `cmp eax, 128; je skip` again, its branch
/// aimed at the same place from where it now stands (`old` is the site's 17 bytes).
fn tail(old: &[u8; 17]) -> [u8; 11] {
    let displacement = i32::from_le_bytes([old[13], old[14], old[15], old[16]]);
    // The call is 5 bytes, the compare 5, the 6-byte branch ends at 16 instead of 17.
    let moved = displacement.wrapping_add(1).to_le_bytes();
    [0x3D, 0x80, 0x00, 0x00, 0x00, 0x0F, 0x84, moved[0], moved[1], moved[2], moved[3]]
}

/// Puts the wait at the render producer's two check sites of the image at `base`, if the
/// build has a table and every byte matches. Call before the title runs.
pub fn install(hash: &str, base: usize) {
    if !wanted() {
        tracing::info!("render phases: job ring wait off (LARP_PHASE_QUEUE_WAIT=0)");
        return;
    }
    let Some(spec) = crate::tables::phase_queue(hash) else {
        tracing::warn!("hook: none for this build (render job ring wait); the title keeps its skip");
        return;
    };
    // SAFETY: the table's functions in the mapped image, which has no running code yet.
    let ring = unsafe {
        Ring {
            queued: base + spec.queued,
            lock: std::mem::transmute::<usize, extern "system" fn(usize)>(base + spec.lock),
            unlock: std::mem::transmute::<usize, extern "system" fn(usize)>(base + spec.unlock),
        }
    };
    if RING.set(ring).is_err() {
        return;
    }
    let stub = stub();
    let mut placed = 0;
    for (rva, old) in spec.checks {
        // SAFETY: the loader compares all 17 bytes (three whole instructions, entered at the first) before patching;
        // the stub keeps what the code after the compare needs (it reloads the count itself); no title code runs yet.
        match unsafe { crate::loader::call_stub_then(base + rva, &old, &stub, &tail(&old)) } {
            Ok(()) => placed += 1,
            Err(e) => tracing::warn!("render phases: the job ring wait not placed at title+{rva:#x}: {e}"),
        }
    }
    if placed > 0 {
        crate::stubcounts::start();
        tracing::info!("render phases: job ring wait placed at {placed} of 2 sites (LARP_PHASE_QUEUE_WAIT=0 leaves the title's skip)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_branch_after_the_call_reaches_the_titles_skip() {
        let spec = crate::tables::phase_queue("b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93").unwrap();
        for (rva, old) in spec.checks {
            let was = i32::from_le_bytes([old[13], old[14], old[15], old[16]]);
            let skip = rva as i64 + 17 + i64::from(was);
            let t = tail(&old);
            let now = i32::from_le_bytes([t[7], t[8], t[9], t[10]]);
            // The branch ends 11 bytes after the call's 5.
            assert_eq!(rva as i64 + 5 + 11 + i64::from(now), skip);
            assert!(5 + t.len() <= old.len());
        }
    }

    #[test]
    fn powers_of_ten_only() {
        assert!(is_power_of_ten(10) && is_power_of_ten(1000));
        assert!(!is_power_of_ten(11) && !is_power_of_ten(200));
    }
}
