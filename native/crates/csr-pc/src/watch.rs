//! What is looked up and held after each of the title's script updates (`crate::scripthook`), by three of its script functions (build 1.0.2.1
//! only): whether a cutscene plays and whether the screen is faded out, for frame generation and the performance alerts, and the game controls
//! that keys are bound to, held for the next frame.
//!
//! Each function is called by its RVA in 1.0.2.1 once the hash its argument-count guard names matched ([`install`]); one that does not match is
//! never called, and what needs it stays off.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::scripthook::{self, Native};

const IS_SCREEN_FADED_OUT: Native = Native { rva: 0x3cd_4910, hash: 0x20d0_07b8_0ab8_d37f };
const SET_CONTROL_VALUE_NEXT_FRAME: Native = Native { rva: 0x4bd_5e70, hash: 0x045c_4fa1_175d_a798 };
const IS_CUTSCENE_PLAYING: Native = Native { rva: 0x4bf_56c0, hash: 0x5729_0336_25ed_a6f2 };

/// Which of them matched.
static FADES: AtomicBool = AtomicBool::new(false);
static CONTROLS: AtomicBool = AtomicBool::new(false);
static CUTSCENES: AtomicBool = AtomicBool::new(false);

/// Hooks the title's script update and checks the script functions.
///
/// # Safety
/// The program of build [`crate::title::BUILD`] is mapped at `base`, and nothing of it runs yet.
pub(crate) unsafe fn install(base: usize) {
    // SAFETY: by contract.
    unsafe { scripthook::install(crate::title::BUILD, base) };
    if !scripthook::hooked() {
        tracing::info!("script functions: none called (the script update is not hooked; build 1.0.2.1 only)");
        return;
    }
    let mut missing = 0;
    for (native, matched) in [(IS_SCREEN_FADED_OUT, &FADES), (SET_CONTROL_VALUE_NEXT_FRAME, &CONTROLS), (IS_CUTSCENE_PLAYING, &CUTSCENES)] {
        let ok = scripthook::check(std::slice::from_ref(&native));
        matched.store(ok, Ordering::Release);
        missing += usize::from(!ok);
    }
    tracing::info!(functions = 3, missing, "script functions: checked");
}

/// Calls `native` if it matched.
fn call(native: Native, matched: &AtomicBool, args: &[u64]) -> Option<[u64; 4]> {
    // SAFETY: only from `tick`, on the script thread after its update, and the function's hash matched in `install`.
    matched.load(Ordering::Acquire).then(|| unsafe { scripthook::call(native, args) })
}

fn truthy(r: Option<[u64; 4]>) -> bool {
    r.is_some_and(|r| r[0] & 0xff != 0)
}

/// Somebody wants to know when a cutscene plays, and whether one does.
static CUTSCENES_WATCHED: AtomicBool = AtomicBool::new(false);
static CUTSCENE: AtomicBool = AtomicBool::new(false);
static FADED: AtomicBool = AtomicBool::new(false);

/// Whether the screen is faded out (loading, for the performance alerts), looked up with the cutscene from the first time anybody asks.
pub(crate) fn screen_faded() -> bool {
    CUTSCENES_WATCHED.store(true, Ordering::Relaxed);
    FADED.load(Ordering::Relaxed)
}

/// Whether a cutscene plays, looked up four times a second from the first time anybody asks.
pub(crate) fn cutscene_plays() -> bool {
    CUTSCENES_WATCHED.store(true, Ordering::Relaxed);
    CUTSCENE.load(Ordering::Relaxed)
}

/// The look, on the script thread, as `call` needs.
fn cutscene_poll() {
    if !CUTSCENES_WATCHED.load(Ordering::Relaxed) {
        return;
    }
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|at| now.duration_since(at) < Duration::from_millis(250)) {
            return;
        }
        *last = Some(now);
    }
    CUTSCENE.store(truthy(call(IS_CUTSCENE_PLAYING, &CUTSCENES, &[])), Ordering::Relaxed);
    // A screen faded out (loading, a mission's cut) keeps the performance alerts quiet.
    FADED.store(truthy(call(IS_SCREEN_FADED_OUT, &FADES, &[])), Ordering::Relaxed);
}

/// Game controls held by keys (`gameinput::mouse::actions`): the input poll's latest list, and when it wrote it.
static HELD_CONTROLS: Mutex<(Vec<u32>, Option<Instant>)> = Mutex::new((Vec::new(), None));
/// A list older than this is a poll that stopped (capture let go, menu open): dropped.
const HELD_CONTROLS_STALE: Duration = Duration::from_millis(100);

/// Whether keys can work the game's controls (build 1.0.2.1, the script update hooked, its control function found).
pub(crate) fn controls_ready() -> bool {
    CONTROLS.load(Ordering::Acquire)
}

/// From the input poll: the controls keys hold now (empty: none).
pub(crate) fn hold_controls(controls: &[u32]) {
    let mut held = HELD_CONTROLS.lock().unwrap_or_else(|e| e.into_inner());
    if controls.is_empty() && held.0.is_empty() {
        return;
    }
    held.0.clear();
    held.0.extend_from_slice(controls);
    held.1 = Some(Instant::now());
}

/// The controls to hold at `now`: none once the poll's list is stale.
fn controls_to_hold(held: &(Vec<u32>, Option<Instant>), now: Instant) -> &[u32] {
    match held.1 {
        Some(at) if now.duration_since(at) < HELD_CONTROLS_STALE => &held.0,
        _ => &[],
    }
}

/// Holds each control a key holds for the next frame (on the script thread).
fn held_controls_tick() {
    let held = HELD_CONTROLS.lock().unwrap_or_else(|e| e.into_inner());
    for &c in controls_to_hold(&held, Instant::now()) {
        call(SET_CONTROL_VALUE_NEXT_FRAME, &CONTROLS, &[0, u64::from(c), u64::from(1.0f32.to_bits())]);
    }
}

/// After each script update (`crate::scripthook`).
pub(crate) fn tick() {
    cutscene_poll();
    held_controls_tick();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_controls_drop_once_the_poll_stops() {
        let now = Instant::now();
        let held = (vec![0x63a0_d258], Some(now));
        assert_eq!(controls_to_hold(&held, now + Duration::from_millis(20)), &[0x63a0_d258]);
        assert!(controls_to_hold(&held, now + HELD_CONTROLS_STALE).is_empty());
        assert!(controls_to_hold(&(vec![1], None), now).is_empty());
    }

    #[test]
    fn the_script_functions_are_distinct() {
        let all = [IS_SCREEN_FADED_OUT, SET_CONTROL_VALUE_NEXT_FRAME, IS_CUTSCENE_PLAYING];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(a.rva != b.rva && a.hash != b.hash);
            }
        }
    }

    /// Every script function used here is in the game's program where 1.0.2.1 has it.
    #[test]
    #[ignore = "needs the game's program (HUSTLER_TEST_PROGRAM)"]
    fn every_place_is_the_programs() {
        let file = std::fs::read(std::env::var("HUSTLER_TEST_PROGRAM").unwrap()).unwrap();
        let info = csr_pe::ImageInfo::parse(&file).unwrap();
        let mut image = vec![0u8; info.size_of_image as usize];
        image[..0x1000].copy_from_slice(&file[..0x1000]);
        for section in &info.sections {
            let (from, len) = (section.file_offset as usize, section.file_size.min(section.virtual_size) as usize);
            let len = len.min(file.len().saturating_sub(from));
            if len > 0 {
                image[section.rva as usize..][..len].copy_from_slice(&file[from..][..len]);
            }
        }
        assert!(scripthook::begins_as_known(&image));
        scripthook::pretend(image.as_ptr() as usize);
        let all = [IS_SCREEN_FADED_OUT, SET_CONTROL_VALUE_NEXT_FRAME, IS_CUTSCENE_PLAYING];
        let missing: Vec<_> = all.iter().filter(|n| !scripthook::check(std::slice::from_ref(n))).collect();
        assert!(missing.is_empty(), "{missing:x?}");
        assert!(crate::engine::cutscene_bars::is_in(&image));
    }
}
