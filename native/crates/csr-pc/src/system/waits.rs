//! csr: the title's `Sleep`, ours only when one of three opt-in switches asks for it (off by default; then the title's slot holds
//! Windows' `Sleep` as before, untouched). The call's place in the title (its return address) tells its loading polls and its audio
//! pacers from every other sleep, and only those change:
//!
//! - `LARP_LOAD_POLL_US=<us>`: the title's 1 ms loading polls wait on a high-resolution timer for so long (at most 1000; 800 takes
//!   about 1.0 ms where `Sleep(1)` takes 1.6).
//! - `LARP_LOAD_HAND_OVER=1`: the two sleeps of a loading screen's tick (the main thread waiting for its render thread, the render
//!   thread before its next picture) end when the other side comes to its own (0.8 to 1.6 s of a load in tequila's logs).
//! - `LARP_AUDIO_PACER_HIRES=1`: the title's two audio pacers' 1 to 10 ms sleeps wait on a high-resolution timer for the time asked.
//!
//! Timing only: what the title computes is the same. Experimental: csr already runs the process on a 1 ms timer (`threads.rs`), so the
//! gains are to be measured again before any is offered as more than an opt-in.
//!
//! Lineage: larp (`crates/larp-hle/src/modules/waits.rs`, larp-amd picks155x), from tequila v0.6.0 and larp-more-better v0.7.0 (PR
//! #219), GPL-3.0-or-later; with their tests.
#![allow(non_snake_case)]

use std::sync::OnceLock;
#[cfg(test)]
use std::time::{Duration, Instant};

use csr_pe::ImageInfo;

/// Whether `name` is set to an on word.
fn switched_on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// Whether any of the three asks for our `Sleep`.
fn wanted() -> bool {
    load_poll_us().is_some() || switched_on("LARP_LOAD_HAND_OVER") || switched_on("LARP_AUDIO_PACER_HIRES")
}

/// Our `Sleep` in the slot the title has for it, when one of the switches asks; none otherwise.
pub(super) fn places(info: &ImageInfo) -> Vec<(u32, usize)> {
    if !wanted() {
        return Vec::new();
    }
    let slot = ["api-ms-win-core-synch-l1-2-0.dll", "api-ms-win-core-synch-l1-1-0.dll", "kernel32.dll"]
        .into_iter()
        .find_map(|library| super::imports::of_library(info, library).find(|(_, symbol)| symbol.to_string() == "Sleep").map(|(slot, _)| slot));
    match slot {
        Some(slot) => vec![(slot, Sleep as *const () as usize)],
        None => {
            tracing::warn!("waits: the program asks nobody for Sleep; LARP_LOAD_POLL_US, LARP_LOAD_HAND_OVER and LARP_AUDIO_PACER_HIRES do nothing");
            Vec::new()
        }
    }
}

/// `Sleep(ms)`: the return address is the place, and it is on the stack only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from)
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from(ms: u32, caller: usize) {
    // An offset past the image's end is a caller outside the title, and reads as one.
    let place = caller.checked_sub(super::base()).unwrap_or(0);
    let slept = if audio_pacer_wait(place, ms) {
        audio_pacer_hires() && sleep_precise(ms)
    } else {
        let us = if load_poll(place, ms) { load_poll_us() } else { None };
        match hand_over_side(place, ms).zip(hand_over_events()) {
            Some((side, events)) => hand_over_sleep(events, side, us.unwrap_or(ms * 1000)),
            None => us.is_some_and(sleep_precise_us),
        }
    };
    if !slept {
        // SAFETY: plain wait.
        unsafe { windows_sys::Win32::System::Threading::Sleep(ms) }
    }
}

/// The title's two audio pacing loops sleep 1 to 10 ms between mixes
/// through its `Sleep` thunk (`0x92eca0`, a `jmp` through the import), the
/// call returning to `0x1e951bb` and `0x43ae2ad`. Nothing else is matched:
/// render polls, `Sleep(0)` and longer waits stay the host's `Sleep`.
fn audio_pacer_wait(place: usize, ms: u32) -> bool {
    matches!(place, 0x1e9_51bb | 0x43a_e2ad) && (1..=10).contains(&ms)
}

/// The places where the title's main thread looks, sleeps and looks again while it loads: until
/// all that it asked its streaming for is there (0x1e1_0090 and its caller 0x1c8_2b20; three of
/// the sleeps come even when nothing is left to wait for), and until its render thread is
/// through, at every tick of a loading screen (0x23c_f6a0).
fn load_poll(place: usize, ms: u32) -> bool {
    ms == 1
        && matches!(
            place,
            0x1e1_011f | 0x1e1_018f | 0x1e1_01d7 | 0x1e1_0287 | 0x1c8_2ba3 | 0x1c8_2c00 | 0x23c_f729
        )
}

/// `LARP_LOAD_POLL_US` (off by default): what the timer is set to for a [`load_poll`], at
/// most 1000. The timer ends on the clock's half milliseconds: set to 1000 us in such a loop it
/// takes 1.57 ms, to 800 us 1.02 ms (tequila's measure). Unset or 0: the title's own `Sleep`.
fn load_poll_us() -> Option<u32> {
    static US: OnceLock<Option<u32>> = OnceLock::new();
    *US.get_or_init(|| {
        let us = parse_load_poll_us(std::env::var("LARP_LOAD_POLL_US").ok().as_deref());
        if let Some(us) = us {
            tracing::info!(us, "waits: the title's loading polls wait on a high-resolution timer (LARP_LOAD_POLL_US)");
        }
        us
    })
}

fn parse_load_poll_us(raw: Option<&str>) -> Option<u32> {
    match raw.and_then(|s| s.trim().parse::<u32>().ok()) {
        None | Some(0) => None,
        Some(us) => Some(us.min(1000)),
    }
}

/// The two sides of the hand-over that every tick goes through while a loading screen is up. The
/// title's main thread posts the tick to its render thread and looks each millisecond whether
/// that has answered (0x23c_f729). The render thread draws the screen, and looks for a post only
/// after each Sleep(2) towards the next picture (0x12_073e). Left to the timers, the main thread
/// slept 2.2 to 3.7 ms of each such tick there, 0.8 to 1.6 s of a load (tequila's logs).
fn hand_over_side(place: usize, ms: u32) -> Option<usize> {
    match (place, ms) {
        (0x23c_f729, 1) => Some(0),
        (0x12_073e, 2) => Some(1),
        _ => None,
    }
}

/// `LARP_LOAD_HAND_OVER=1` (off by default): an event for each side's sleep, set by the other
/// side when it comes to its own: the render thread has been posted to by then, and the main
/// thread been answered. One wake too many is harmless, both look again.
fn hand_over_events() -> Option<&'static [std::os::windows::io::OwnedHandle; 2]> {
    static EVENTS: OnceLock<Option<[std::os::windows::io::OwnedHandle; 2]>> = OnceLock::new();
    EVENTS
        .get_or_init(|| {
            let on = switched_on("LARP_LOAD_HAND_OVER");
            if on {
                tracing::info!("waits: the title's loading ticks hand over by events (LARP_LOAD_HAND_OVER=1)");
            }
            if on { event_pair() } else { None }
        })
        .as_ref()
}

fn event_pair() -> Option<[std::os::windows::io::OwnedHandle; 2]> {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::System::Threading::CreateEventW;
    let event = || {
        // SAFETY: default security attributes, auto-reset, not signaled and no name.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        // SAFETY: a successful CreateEventW transfers one handle.
        (!event.is_null()).then(|| unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(event) })
    };
    Some([event()?, event()?])
}

/// Sleeps at most `us`, until the other side comes to its sleep; false (the caller sleeps as
/// before) without a high-resolution timer.
fn hand_over_sleep(events: &[std::os::windows::io::OwnedHandle; 2], side: usize, us: u32) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{GetLastError, SetLastError, WAIT_FAILED};
    use windows_sys::Win32::System::Threading::{CancelWaitableTimer, INFINITE, SetEvent, SetWaitableTimer, WaitForMultipleObjects};
    // SAFETY: plain calls on this thread's error value.
    let saved = unsafe { GetLastError() };
    // SAFETY: an event of ours, open as long as `events` is.
    unsafe { SetEvent(events[1 - side].as_raw_handle()) };
    let waited = PACER_TIMER
        .try_with(|t| {
            t.as_ref().is_some_and(|t| {
                let timer = t.0.as_raw_handle();
                let due = -i64::from(us) * 10;
                let handles = [events[side].as_raw_handle(), timer];
                // SAFETY: this thread's own timer and our events, open for the call.
                unsafe {
                    if SetWaitableTimer(timer, &due, 0, None, std::ptr::null(), 0) == 0 {
                        return false;
                    }
                    let status = WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE);
                    CancelWaitableTimer(timer);
                    status != WAIT_FAILED
                }
            })
        })
        .unwrap_or(false);
    // SAFETY: as above.
    unsafe { SetLastError(saved) };
    waited
}

/// `LARP_AUDIO_PACER_HIRES=1` (off by default): the audio pacers' sleeps
/// ([`audio_pacer_wait`]) wait on a high-resolution waitable timer of the
/// thread's own for the asked time, where `Sleep` ends on the next tick of
/// the process's 1 ms timer (up to a tick late). Only when they wake
/// changes, never what they mix. From larp-more-better v0.7.0 (PR #219)
/// by way of tequila 9074d56398; off here until an A/B (audio crackle, the
/// audio threads' CPU) shows it helps.
fn audio_pacer_hires() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switched_on("LARP_AUDIO_PACER_HIRES");
        if on {
            tracing::info!("waits: the audio pacers' sleeps use a high-resolution timer (LARP_AUDIO_PACER_HIRES=1)");
        }
        on
    })
}

/// A thread's own high-resolution waitable timer, closed when the thread
/// ends.
struct PacerTimer(std::os::windows::io::OwnedHandle);

impl PacerTimer {
    fn open() -> Option<Self> {
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::System::Threading::{CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW};
        // SYNCHRONIZE | TIMER_MODIFY_STATE; unnamed, so it resets on its own.
        // SAFETY: default security attributes and no name.
        let timer = unsafe {
            CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, 0x0010_0002)
        };
        // A host without high-resolution timers gives none: `Sleep` then.
        // SAFETY: a handle CreateWaitableTimerExW just made, ours alone.
        (!timer.is_null()).then(|| Self(unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(timer) }))
    }

    /// Waits `us` microseconds on the timer; false if it could not.
    fn wait(&self, us: u32) -> bool {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Threading::{INFINITE, SetWaitableTimer};
        // Relative, in 100 ns units.
        let due = -i64::from(us) * 10;
        let timer = self.0.as_raw_handle();
        // SAFETY: this thread's own timer handle.
        unsafe {
            SetWaitableTimer(timer, &due, 0, None, std::ptr::null(), 0) != 0
                && windows_sys::Win32::System::Threading::WaitForSingleObject(timer, INFINITE) == 0
        }
    }
}

thread_local! {
    static PACER_TIMER: Option<PacerTimer> = PacerTimer::open();
}

/// [`PacerTimer::wait`] on this thread's timer, the thread's last error as
/// the title left it; false (the caller sleeps as before) without one.
fn sleep_precise(ms: u32) -> bool {
    sleep_precise_us(ms.saturating_mul(1000))
}

/// [`sleep_precise`] in microseconds.
fn sleep_precise_us(us: u32) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
    // SAFETY: plain calls on this thread's error value.
    let saved = unsafe { GetLastError() };
    let waited = PACER_TIMER.try_with(|t| t.as_ref().is_some_and(|t| t.wait(us))).unwrap_or(false);
    // SAFETY: as above.
    unsafe { SetLastError(saved) };
    waited
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Only the two audio pacers' short sleeps take the precise wait.
    #[test]
    fn only_short_audio_pacer_sleeps_are_matched() {
        for place in [0x1e9_51bb, 0x43a_e2ad] {
            assert!(audio_pacer_wait(place, 1));
            assert!(audio_pacer_wait(place, 10));
            assert!(!audio_pacer_wait(place, 0));
            assert!(!audio_pacer_wait(place, 11));
            assert!(!audio_pacer_wait(place, u32::MAX));
            assert!(!audio_pacer_wait(place + 1, 1));
        }
        assert!(!audio_pacer_wait(0x43c_4140, 4));
        assert!(!audio_pacer_wait(0, 1));
    }

    /// The precise wait waits at least the time asked and leaves the
    /// thread's last error as it was.
    #[test]
    fn the_precise_wait_waits_and_keeps_the_last_error() {
        use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
        // SAFETY: this thread's error value.
        unsafe { SetLastError(0x1234_5678) };
        let began = std::time::Instant::now();
        let waited = sleep_precise(2);
        let took = began.elapsed();
        // SAFETY: as above.
        assert_eq!(unsafe { GetLastError() }, 0x1234_5678);
        if waited {
            assert!(took >= Duration::from_micros(1900), "{took:?}");
        }
    }

    #[test]
    fn only_the_loading_polls_take_the_wait_of_their_own() {
        for place in [0x1e1_011f, 0x1e1_018f, 0x1e1_01d7, 0x1e1_0287, 0x1c8_2ba3, 0x1c8_2c00, 0x23c_f729] {
            assert!(load_poll(place, 1), "{place:#x}");
            assert!(!load_poll(place + 1, 1), "{place:#x}");
            for ms in [0, 2, 33, u32::MAX] {
                assert!(!load_poll(place, ms), "{place:#x} {ms}");
            }
            assert!(!audio_pacer_wait(place, 1), "{place:#x}");
        }
        assert!(!load_poll(0, 1));
    }

    #[test]
    fn load_poll_setting_is_off_by_default_and_never_waits_longer_than_the_title_asks() {
        assert_eq!(parse_load_poll_us(None), None);
        assert_eq!(parse_load_poll_us(Some("typo")), None);
        assert_eq!(parse_load_poll_us(Some("0")), None);
        assert_eq!(parse_load_poll_us(Some(" 400 ")), Some(400));
        assert_eq!(parse_load_poll_us(Some("800")), Some(800));
        assert_eq!(parse_load_poll_us(Some("5000")), Some(1000));
    }

    #[test]
    fn only_the_two_sleeps_of_a_loading_tick_hand_over() {
        assert_eq!(hand_over_side(0x23c_f729, 1), Some(0));
        assert_eq!(hand_over_side(0x12_073e, 2), Some(1));
        for (place, ms) in [(0x23c_f729, 2), (0x12_073e, 1), (0x23c_f72a, 1), (0x12_073f, 2), (0, 1), (0, 2)] {
            assert_eq!(hand_over_side(place, ms), None, "{place:#x} {ms}");
        }
    }

    #[test]
    fn each_side_of_a_hand_over_ends_the_others_sleep() {
        let events = event_pair().unwrap();
        // Nobody on the other side: the sleep runs its time.
        let begun = Instant::now();
        if !hand_over_sleep(&events, 0, 20_000) {
            return; // No high-resolution timer here: the title's own Sleep is used.
        }
        assert!(begun.elapsed() >= Duration::from_millis(15));
        // Both there: each ends long before its ten seconds, whoever comes first.
        for _ in 0..20 {
            let begun = Instant::now();
            std::thread::scope(|s| {
                for side in [0, 1] {
                    s.spawn({
                        let events = &events;
                        move || assert!(hand_over_sleep(events, side, 10_000_000))
                    });
                }
            });
            assert!(begun.elapsed() < Duration::from_secs(5));
        }
    }

}
