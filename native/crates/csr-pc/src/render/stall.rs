//! csr: what our threads wait for when the game stops beginning frames, and a card that went away while nothing else noticed.
//!
//! A thread about to block at one of our waits (the title's wait for a fence of ours, a draw's wait for its pipeline) notes what it waits
//! for in a slot of its own ([`doing`]: a word, an argument, since when) and puts back what was there when the wait ends: a few atomic
//! stores, made only where a thread is about to block.
//!
//! A thread of ours ([`start`]) looks at the frame count ten times a second, once the first frame has begun. When none has begun for
//! `LARP_STALL_S` seconds (20; 0 turns this off) it says every slot that is not empty (the thread, its name, what it waits for and for how
//! long), into `stalls.log` beside the log first and then into the log, and every thread's stack once per run; again at three times that.
//! The title's own watchdog sees nothing while the heartbeat is fed (pipelines being made), so such a stop was said by nothing at all.
//!
//! `LARP_STALL_REMOVED_CHECK` (on): from 3 s without a frame the same thread asks the device once a second whether it was removed. A
//! thread stuck inside a D3D12 call asks nothing, and the title's watchdog would end the game after 30 s with the removal's reason and
//! the runtime's record (DRED) never said. Found removed, the other threads get 3 s to say it themselves; then the game ends here, as
//! any lost card ends it, with the reason and the record. A device that is not removed is never acted on: this only reports.
//!
//! Lineage: larp (`crates/larp-gpu/src/stall.rs` and `host.rs` `stall_removed_check`, larp-amd picks155x; the removal check after vodka
//! #3966), GPL-3.0-or-later. Written anew for csr's renderer, with larp's tests.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::core::Interface;

/// What a thread is doing, as noted in its slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub(crate) enum Doing {
    /// Nothing noted (running, or never waited).
    Nothing = 0,
    /// The title waits for a fence of ours (argument: the value).
    FenceWait,
    /// A draw or dispatch waits for its pipeline (argument: how long it may wait, in ms).
    PipelineWait,
}

impl Doing {
    fn from(n: u32) -> Doing {
        match n {
            1 => Doing::FenceWait,
            2 => Doing::PipelineWait,
            _ => Doing::Nothing,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Doing::Nothing => "nothing",
            Doing::FenceWait => "waits for a fence of the card, at value",
            Doing::PipelineWait => "waits for its pipeline, at most ms",
        }
    }
}

/// Threads with a slot at most; later ones note nothing.
const SLOTS: usize = 256;

/// A cache line of its own: only its thread writes it.
#[repr(align(64))]
struct Slot {
    /// The thread's id (0: free).
    thread: AtomicU32,
    what: AtomicU32,
    arg: AtomicU64,
    /// Milliseconds since [`now_ms`] began.
    since: AtomicU64,
}

static SLOT: [Slot; SLOTS] =
    [const { Slot { thread: AtomicU32::new(0), what: AtomicU32::new(0), arg: AtomicU64::new(0), since: AtomicU64::new(0) } }; SLOTS];
static TAKEN: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// This thread's slot (`u32::MAX`: none yet; `SLOTS`: none left).
    static MINE: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
}

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn slot() -> Option<&'static Slot> {
    let i = MINE.try_with(|m| {
        if m.get() == u32::MAX {
            let i = TAKEN.fetch_add(1, Relaxed).min(SLOTS as u32);
            if (i as usize) < SLOTS {
                SLOT[i as usize].thread.store(thread_id(), Relaxed);
            }
            m.set(i);
        }
        m.get()
    });
    i.ok().and_then(|i| SLOT.get(i as usize))
}

/// What [`doing`] returns: puts the slot back as it was when dropped.
pub(crate) struct Noted(Option<(u32, u64, u64)>);

impl Drop for Noted {
    fn drop(&mut self) {
        if let (Some((what, arg, since)), Some(s)) = (self.0, slot()) {
            s.what.store(what, Relaxed);
            s.arg.store(arg, Relaxed);
            s.since.store(since, Relaxed);
        }
    }
}

/// Notes in this thread's slot that it is doing `what` (at `arg`) until what this returns is dropped. Nothing while the watch is off.
pub(crate) fn doing(what: Doing, arg: u64) -> Noted {
    if after_s() == 0 {
        return Noted(None);
    }
    let Some(s) = slot() else {
        return Noted(None);
    };
    let before = (s.what.load(Relaxed), s.arg.load(Relaxed), s.since.load(Relaxed));
    s.arg.store(arg, Relaxed);
    s.since.store(now_ms(), Relaxed);
    s.what.store(what as u32, Relaxed);
    Noted(Some(before))
}

/// The seconds without a new frame after which the stall is said (`LARP_STALL_S`, 20; 0: never).
fn after_s() -> u64 {
    static S: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *S.get_or_init(|| parse_stall_s(std::env::var("LARP_STALL_S").ok().as_deref()))
}

/// `LARP_STALL_S`'s value in seconds, 20 when unset or not a number; trimmed (cmd's `set X=0 && ...` keeps the space).
fn parse_stall_s(value: Option<&str>) -> u64 {
    value.and_then(|v| v.trim().parse().ok()).unwrap_or(20)
}

/// Whether the device is asked while no frame begins (`LARP_STALL_REMOVED_CHECK`, on; an off word leaves it out).
fn removed_check() -> bool {
    !std::env::var("LARP_STALL_REMOVED_CHECK")
        .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// The stacks' reason at the `said`-th report of one stall: the first and the second (one that ends before three times `LARP_STALL_S`
/// still names the waiter behind the lock); the dump itself is once per run.
fn stack_reason(said: u32) -> Option<&'static str> {
    match said {
        1 => Some("no frame for a while"),
        2 => Some("still no frame"),
        _ => None,
    }
}

/// No frame for this long, and the device is asked whether it was removed.
const ASK_AFTER: Duration = Duration::from_secs(3);
/// The time from one asking to the next.
const ASK_EVERY: Duration = Duration::from_secs(1);
/// What the other threads have, from the asking that found the device removed, to say it themselves (the queues' thread, a present).
const LEFT_TO_OTHERS: Duration = Duration::from_secs(3);

/// Whether to ask the device now: no frame has begun for `still`, and it was last asked `asked` into that time (`None`: not yet).
fn asks_device(still: Duration, asked: Option<Duration>) -> bool {
    still >= ASK_AFTER && asked.is_none_or(|at| still.saturating_sub(at) >= ASK_EVERY)
}

/// Whether to end the game here: no frame has begun for `still`, and the device was found removed `removed` into that time (`None`: it
/// was not), long enough ago that another thread would have ended it by now if it had seen it.
fn ends_run(still: Duration, removed: Option<Duration>) -> bool {
    removed.is_some_and(|at| still.saturating_sub(at) >= LEFT_TO_OTHERS)
}

/// The device, kept by its pointer (one reference of its own, for good).
static DEVICE: AtomicUsize = AtomicUsize::new(0);

/// Whether the game's window is down to the task bar: frames may stop then, and nothing is wrong.
fn window_small() -> bool {
    crate::system::window::handle().is_some_and(|w| {
        // SAFETY: a plain question about a window (one that is gone answers no).
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(w as _) != 0 }
    })
}

/// Starts the thread that watches for stalls, once, for `device`.
pub(crate) fn start(device: &ID3D12Device) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if after_s() == 0 {
        tracing::info!("stall watch: off (LARP_STALL_S=0)");
        return;
    }
    ONCE.call_once(|| {
        DEVICE.store(device.clone().into_raw() as usize, Relaxed);
        let check = removed_check();
        let spawned = std::thread::Builder::new().name("csr-stall".into()).spawn(move || watch(check));
        match spawned {
            Ok(_) => tracing::info!(
                "stall watch: what our threads wait for is said after {} s without a frame; a removed card is looked for from 3 s: {} \
                 (LARP_STALL_S, LARP_STALL_REMOVED_CHECK)",
                after_s(),
                if check { "yes" } else { "no" }
            ),
            Err(e) => tracing::warn!("stall watch: not started: {e}"),
        }
    });
}

fn device() -> Option<ID3D12Device> {
    let raw = DEVICE.load(Relaxed) as *mut std::ffi::c_void;
    // SAFETY: the pointer of a device of which [`start`] keeps a reference for good.
    unsafe { ID3D12Device::from_raw_borrowed(&raw) }.cloned()
}

fn watch(check: bool) {
    let mut frame = super::frames::now();
    let mut since = Instant::now();
    let mut said = 0u32;
    let (mut asked, mut removed) = (None, None);
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let now = super::frames::now();
        // (Before the first frame the game makes its pipelines and loads; a window on the task bar may stop its frames.)
        if now != frame || now == 0 || window_small() {
            if said > 0 && now != frame {
                tracing::warn!("stall: frames begin again (frame {now})");
            }
            (frame, since, said) = (now, Instant::now(), 0);
            (asked, removed) = (None, None);
            continue;
        }
        let still = since.elapsed();
        let s = still.as_secs();
        if (said == 0 && s >= after_s()) || (said == 1 && s >= 3 * after_s()) {
            said += 1;
            say(&format!("no frame begun for {s} s (frame {frame})"));
            if let Some(reason) = stack_reason(said) {
                stacks(reason);
            }
        }
        if check && removed.is_none() && asks_device(still, asked) {
            asked = Some(still);
            // SAFETY: a plain query.
            if device().is_some_and(|d| unsafe { d.GetDeviceRemovedReason() }.is_err()) {
                removed = Some(still);
                tracing::error!("stall: no frame begun for {s} s (frame {frame}), and the card's device is removed");
            }
        }
        if ends_run(still, removed) {
            let told = device().map(|d| super::crash::told(&d)).unwrap_or_default();
            crate::system::lost(&format!("the card's device is gone while no frame began for {s} s (frame {frame}){told}"));
        }
    }
}

/// Every thread's stack, once per run.
fn stacks(why: &str) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if DONE.swap(true, Relaxed) {
        return;
    }
    tracing::warn!("stall: {why}; every thread's stack follows (said once)");
    csr_loader::dump_stacks();
}

/// The name a thread was given, if any.
fn name_of(thread: u32) -> String {
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
    use windows_sys::Win32::System::Threading::{GetThreadDescription, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    // SAFETY: a handle opened and closed here; the description is the system's string, freed with `LocalFree`.
    unsafe {
        let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, thread);
        if handle.is_null() {
            return String::new();
        }
        let mut text: *mut u16 = std::ptr::null_mut();
        let mut name = String::new();
        if GetThreadDescription(handle, &mut text) >= 0 && !text.is_null() {
            let mut n = 0;
            while *text.add(n) != 0 && n < 256 {
                n += 1;
            }
            name = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text.cast());
        }
        CloseHandle(handle);
        name
    }
}

/// The lines of every slot that is not empty: `(thread, what, arg, since)` each, at `now`.
fn lines_of(slots: impl Iterator<Item = (u32, Doing, u64, u64)>, now: u64, name: impl Fn(u32) -> String) -> Vec<String> {
    slots
        .filter(|s| s.1 != Doing::Nothing)
        .map(|(thread, what, arg, since)| format!("thread {thread} \"{}\" {} {arg} for {} ms", name(thread), what.words(), now.saturating_sub(since)))
        .collect()
}

/// Says what every thread with a slot is waiting for, under `why`.
fn say(why: &str) {
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    let slots = SLOT[..taken].iter().map(|s| (s.thread.load(Relaxed), Doing::from(s.what.load(Relaxed)), s.arg.load(Relaxed), s.since.load(Relaxed)));
    let lines = lines_of(slots, now_ms(), name_of);
    let head = format!("stall: {why}; {} of our threads noted a wait", lines.len());
    // Into a file of its own first: if what stopped the game is the log itself, the lines below never come out.
    if let Some(dir) = csr_loader::crashes_folder() {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("stalls.log")) {
            let _ = writeln!(file, "{head}");
            for line in &lines {
                let _ = writeln!(file, "  {line}");
            }
        }
    }
    tracing::warn!("{head}");
    for line in &lines {
        tracing::warn!("  stall: {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ticks of 100 ms with no frame, as the watching thread makes them: the device is left alone for 3 s, then asked once a second.
    #[test]
    fn the_device_is_asked_once_a_second_after_three_without_a_frame() {
        let mut asked = None;
        let mut at = Vec::new();
        for tick in 0..=60u64 {
            let still = Duration::from_millis(100 * tick);
            if asks_device(still, asked) {
                asked = Some(still);
                at.push(still.as_millis());
            }
        }
        assert_eq!(at, [3000, 4000, 5000, 6000]);
    }

    /// A removal found here ends the game only once the other threads had their time, and well inside the watchdog's 30 s.
    #[test]
    fn a_removal_is_left_to_the_other_threads_first() {
        let s = Duration::from_secs;
        assert!(!ends_run(s(25), None), "a healthy device never ends the game");
        assert!(!ends_run(s(3), Some(s(3))));
        assert!(!ends_run(s(5), Some(s(3))));
        assert!(ends_run(s(6), Some(s(3))));
    }

    #[test]
    fn parse_stall_s_reads_a_padded_number_and_defaults_to_20() {
        assert_eq!(parse_stall_s(None), 20);
        assert_eq!(parse_stall_s(Some("30")), 30);
        assert_eq!(parse_stall_s(Some(" 30 ")), 30);
        assert_eq!(parse_stall_s(Some("0 ")), 0);
        assert_eq!(parse_stall_s(Some("soon")), 20);
        assert_eq!(parse_stall_s(Some("-1")), 20);
    }

    #[test]
    fn both_stall_reports_dump_the_stacks_and_later_ones_do_not() {
        assert_eq!(stack_reason(1), Some("no frame for a while"));
        assert_eq!(stack_reason(2), Some("still no frame"));
        assert_eq!(stack_reason(3), None);
        assert_eq!(stack_reason(0), None);
    }

    #[test]
    fn a_note_is_seen_while_it_lasts_and_put_back_after() {
        let mine = || slot().map(|s| Doing::from(s.what.load(Relaxed)));
        {
            let _outer = doing(Doing::PipelineWait, 5);
            assert_eq!(mine(), Some(Doing::PipelineWait));
            {
                let _inner = doing(Doing::FenceWait, 9);
                assert_eq!(mine(), Some(Doing::FenceWait));
                assert_eq!(slot().map(|s| s.arg.load(Relaxed)), Some(9));
            }
            assert_eq!(mine(), Some(Doing::PipelineWait));
            assert_eq!(slot().map(|s| s.arg.load(Relaxed)), Some(5));
        }
        assert_eq!(mine(), Some(Doing::Nothing));
    }

    #[test]
    fn only_noted_waits_are_said() {
        let slots = [(7, Doing::FenceWait, 42, 1_000), (8, Doing::Nothing, 0, 0), (9, Doing::PipelineWait, 60_000, 4_000)];
        let lines = lines_of(slots.into_iter(), 5_000, |t| format!("t{t}"));
        assert_eq!(lines, ["thread 7 \"t7\" waits for a fence of the card, at value 42 for 4000 ms", "thread 9 \"t9\" waits for its pipeline, at most ms 60000 for 1000 ms"]);
    }
}
