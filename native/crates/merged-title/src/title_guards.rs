//! Two places in the title's own code where a race or a missing check stops it (`LARP_TITLE_GUARDS=1`, off by default as in larp;
//! build 1.0.2.1 only, each checked against the image's bytes first and placed or not on its own):
//!
//! - The load workers' pool phase (`fn(index: u32)` at +0x5247960), which the eight load workers run at once: its bitset updates, table
//!   reads and zeroes are not atomic, and a worker can free what another still reads (a crash while loading). Run by one worker at a
//!   time; a worker that calls it again from inside goes straight on.
//! - The pool scan's call of the entity bounds getter (+0x50E7329, the getter `lea rax, [rcx+0x70]; ret` at +0x50E7610), with the
//!   object's pointer read from the slot unchecked: a slot whose pointer is null while streaming out read address 0x70, and the lock the
//!   scan held ended at the 30 s watchdog. A slot with no object gets bounds no test passes (each minimum above its maximum): it is
//!   passed over as one out of view.
//!
//! larp's third guard of the set, the early constants upload waiting for its ring pool (+0x4E310F0), is not here: it sits beside
//! upstream's hooked constants functions (+0x4E31BB0) on rings the native renderer may own, and it was not verified against them.
//!
//! Experimental and off: the pool phase's lock serialises loading work (slower loads are possible); neither changes the picture.
//!
//! Lineage: larp (`apps/larp/src/hooks.rs` `title_guards` and `crates/larp-game/src/hooks.rs` `TitleGuards`, larp-amd picks155x), from
//! clancy-larp 1d7c05df3, GPL-3.0-or-later.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The load workers' pool phase: `push r15, r14, r13, r12, rsi, rdi, rbp, rbx; sub rsp, 48h`.
const POOL_PHASE: usize = 0x524_7960;
const POOL_PHASE_ENTRY: [u8; 16] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x48];
/// The scan's call of the bounds getter, and the getter.
const BOUNDS_CALL: usize = 0x50E_7329;
const BOUNDS_CALL_BYTES: [u8; 5] = [0xE8, 0xE2, 0x02, 0x00, 0x00];
const BOUNDS_GETTER: usize = 0x50E_7610;
const BOUNDS_GETTER_BYTES: [u8; 5] = [0x48, 0x8D, 0x41, 0x70, 0xC3];

/// The original of the pool phase.
static ORIGINAL_POOL_PHASE: AtomicUsize = AtomicUsize::new(0);
/// One load worker at a time in the pool phase.
static POOL_PHASE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
thread_local! {
    /// This thread is inside the pool phase already (it called itself): no second lock.
    static IN_POOL_PHASE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

extern "system" fn pool_phase(index: u32) {
    // SAFETY: the phase as it was, with its one argument.
    let original: extern "system" fn(u32) = unsafe { std::mem::transmute(ORIGINAL_POOL_PHASE.load(Ordering::Acquire)) };
    if IN_POOL_PHASE.with(std::cell::Cell::get) {
        return original(index);
    }
    let _one = POOL_PHASE_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    IN_POOL_PHASE.with(|c| c.set(true));
    original(index);
    IN_POOL_PHASE.with(|c| c.set(false));
}

/// Bounds no test passes (each minimum above its maximum), 16-byte aligned as the scan reads them.
#[repr(C, align(16))]
struct Bounds([f32; 8]);
static NO_BOUNDS: Bounds = Bounds([1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0]);
static NULL_BOUNDS_SAID: std::sync::Once = std::sync::Once::new();

/// In place of the scan's call of the bounds getter (`object + 0x70`).
extern "system" fn bounds_of(object: usize) -> usize {
    if object == 0 {
        NULL_BOUNDS_SAID.call_once(|| tracing::warn!("title guards: an entity slot with no object passed over in the pool scan (the title would read address 0x70)"));
        return std::ptr::addr_of!(NO_BOUNDS) as usize;
    }
    object + 0x70
}

/// Places the guards `LARP_TITLE_GUARDS=1` asks for in the title at `base` (build `hash`). Before the title runs.
///
/// # Safety
/// The title of build `hash` is mapped at `base`, nothing of it runs yet, and every patch of upstream's is in place.
pub unsafe fn install(hash: &str, base: usize) {
    if crate::switch::asked("LARP_TITLE_GUARDS") != Some(true) {
        return;
    }
    if !hash.to_ascii_lowercase().starts_with(crate::KNOWN_BUILD) {
        tracing::warn!("title guards: none for this build");
        return;
    }
    let mut placed = Vec::new();
    // SAFETY: this exact image's function, mapped at `base`, no title code running; `detour` compares the entry bytes first.
    match unsafe { csr_loader::detour(base + POOL_PHASE, &POOL_PHASE_ENTRY, &[], pool_phase as *const () as usize, &ORIGINAL_POOL_PHASE) } {
        Ok(()) => placed.push("load pool phase one worker at a time"),
        Err(e) => tracing::warn!("title guards: the load pool phase at title+{POOL_PHASE:#x} not placed: {e}"),
    }
    // SAFETY: five bytes of this exact image's code, read only.
    let getter = unsafe { std::slice::from_raw_parts((base + BOUNDS_GETTER) as *const u8, 5) };
    if getter == BOUNDS_GETTER_BYTES {
        // SAFETY: a direct call of this image (compared by `call_site`) to a getter whose bytes were compared above; the hook has its
        // signature.
        match unsafe { csr_loader::call_site(base + BOUNDS_CALL, &BOUNDS_CALL_BYTES, bounds_of as *const () as usize) } {
            Ok(()) => placed.push("entity scan's empty slot"),
            Err(e) => tracing::warn!("title guards: the entity scan's bounds call at title+{BOUNDS_CALL:#x} not changed: {e}"),
        }
    } else {
        tracing::warn!("title guards: the entity bounds getter at title+{BOUNDS_GETTER:#x} is not the code expected");
    }
    tracing::info!("title guards: {} (LARP_TITLE_GUARDS)", if placed.is_empty() { "none placed".to_owned() } else { placed.join(", ") });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_names_the_getter() {
        let to = i32::from_le_bytes(BOUNDS_CALL_BYTES[1..].try_into().unwrap());
        assert_eq!((BOUNDS_CALL + 5).wrapping_add_signed(to as isize), BOUNDS_GETTER);
    }

    #[test]
    fn an_empty_slot_gets_bounds_no_test_passes() {
        assert_eq!(bounds_of(0x1000), 0x1070);
        let none = bounds_of(0) as *const [f32; 8];
        // SAFETY: the static's address.
        let b = unsafe { *none };
        assert!((0..4).all(|i| b[i] > b[i + 4]));
        assert_eq!(bounds_of(0) % 16, 0);
    }

    #[test]
    fn the_pool_phase_is_one_worker_at_a_time_and_lets_itself_in() {
        use std::sync::atomic::AtomicU32;
        static INSIDE: AtomicU32 = AtomicU32::new(0);
        static MOST: AtomicU32 = AtomicU32::new(0);
        extern "system" fn phase(index: u32) {
            let now = INSIDE.fetch_add(1, Ordering::SeqCst) + 1;
            MOST.fetch_max(now, Ordering::SeqCst);
            if index == 1 {
                pool_phase(2);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            INSIDE.fetch_sub(1, Ordering::SeqCst);
        }
        ORIGINAL_POOL_PHASE.store(phase as *const () as usize, Ordering::Release);
        let workers: Vec<_> = (0..4).map(|_| std::thread::spawn(|| pool_phase(1))).collect();
        workers.into_iter().for_each(|w| w.join().unwrap());
        // One worker, and its own call from inside.
        assert_eq!(MOST.load(Ordering::SeqCst), 2);
    }
}
