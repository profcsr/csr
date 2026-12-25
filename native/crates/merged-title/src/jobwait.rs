//! The title's job workers (`SysDependency`) sleeping on their wake word with
//! `WaitOnAddress` instead of an event, behind `LARP_JOB_WAIT_ON_ADDRESS=1`
//! (off by default: nothing is placed and the title wakes and waits as it
//! does). Port of larp-more-better v0.6.0 (source 58cf4da, GPL-3.0)
//! `apps/larp/src/hooks.rs` (`install_sysdep_futex`, `sysdep_wake_workers`,
//! `sysdep_worker_wait`, its `LARP_JOB_FUTEX`) and `apps/larp/src/thread_policy.rs`
//! (the 16-spin budget), from REA.
//!
//! What the title does (build 1.0.2.1). `Job_PoolWakeWorkers(pool, count)`
//! (title+0x4da4240) takes `min(count, workers)`, minus the workers whose wake
//! word (`[slot + 0x10]`, slots of 0x40 bytes at `[pool]`, their count at
//! `[pool + 0x14]`) is set, and for each sleeping one sets the word and calls
//! `SetEvent([slot + 0x18])`. A worker (thread entry title+0x221c1f0) clears its
//! word with `xchg`, tries its pool and the linked one, and when both are
//! empty waits on the event at title+0x221c3b9 (`mov rcx, [rsi+18h] ; call
//! +0x1784d0`, `WaitForSingleObject(event, INFINITE)`), then loops back.
//!
//! With the switch: the wake sets the same word (0 -> 1, compare-exchange) and
//! calls `WakeByAddressSingle` on it; the worker spins 16 times on the word,
//! then `WaitOnAddress(word, 0, 50 ms)`. A wake between the worker's `xchg` and
//! its wait finds the word set, so the wait returns at once (no lost wake);
//! the 50 ms bound is a safety net only, as the loop looks again after any
//! return. Fewer kernel event round-trips for the 14 job threads.
//!
//! Placed after `joinwake` (which compares the wake function's 150 bytes and
//! then calls it: its calls then take this wake). Written only on build
//! 1.0.2.1 and only if the 16 entry bytes of the wake and the 9 bytes of the
//! wait call are as that build has them; if the wait cannot be placed the
//! wake passes to the title's own.
//!
//! **No fence is missing before the wake's reads** (checked for build 125
//! against our copy of the title's executable 1.0.2.1, a reviewer having asked).
//! The wake and the worker are a store-then-load pair on each side: the
//! pusher publishes a job, then reads the workers' words; the worker clears
//! its word, then looks at its pool. x86 may let a load pass an earlier
//! store unless a locked instruction stands between. On the worker's side
//! the clear is `xchg` (title+0x221c39a), locked. On the pusher's side every
//! call of the wake goes through `title+0x4da4200`, and each of its four
//! callers does `lock xadd [pool+0x1c]` after its pushes and before the call
//! (title+0x4da4172, +0x5271949, +0x50f6beb, and the worker's own at
//! +0x221c353); the push itself (title+0x4da41c0) publishes with a plain
//! store after a `lock cmpxchg`. So the words are read after the job is
//! visible, as in the title's own wake, and a fence here would add nothing.
//!
//! **A lost compare-exchange counts as a wake**, as in the title, which
//! stores 1 into a word it found 0 and counts it whether or not another
//! thread stored there too: the word is set either way, by another waker or
//! by the worker itself (title+0x221c3ad, it found a job after clearing
//! it), so that worker is awake. Before build 125 a lost race went on to
//! wake one more sleeper than the title would, a system call
//! (`NtAlertThreadByThreadId`) on the title's thread for nothing. Same
//! count as lmb's `wake_exact` (larp-more-better v0.6.3, `thread_policy.rs`,
//! GPL-3.0).
//!
//! **`LARP_SYSDEP_LINKED_RECHECK=1`** (off by default), port of
//! larp-more-better (lmb/main 2f3d9c9ab3, GPL-3.0) `thread_policy.rs`
//! `linked_job_waiting` / `pool_has_published_job` and `hooks.rs`
//! `sysdep_worker_wait`: before it sleeps, the worker looks once at the head
//! of each queue of its pool's linked pool, and on a published job sets its
//! own word and returns to the title's loop instead of sleeping. The title's
//! worker, after clearing its word, looks again only at its own pool
//! (title+0x221c39d), not at the linked one it looked at before (+0x221c381),
//! so a job pushed there in between waits for another wake or our 50 ms
//! bound. Returning to the loop is what any wake does (the loop tries both
//! pools, then clears the word and comes back here), so nothing the title
//! runs changes, only which worker runs it and when. The offsets it reads
//! were checked against our image: the slot's pool at `[slot+0x08]`
//! (title+0x221c21c), the linked pool at `[pool+0x30]` (+0x221c381), the
//! pool's queues at `[pool+0x08]` and highest priority at `[pool+0x18]`
//! (the pop, title+0x4d9d9f7 and +0x4d9da0d), queues 0x6008 bytes apart
//! (+0x4d9da00), a queue's dequeue count at +0x04 and sequences at +0x08,
//! 2048 slots (the pop, title+0x4d9da60..+0x4d9da96), a slot published
//! when its sequence is its position + 1 (the push, title+0x4da41f3).
//!
//! **`LARP_JOB_WAIT_ON_ADDRESS=event`** (needs `LARP_SYSDEP_LINKED_RECHECK=1`;
//! without it the address waits above, with a warning), port of
//! larp-more-better v0.7.0 (GPL-3.0) `apps/larp/src/hooks.rs` `mod
//! worker_events` (its `LARP_SYSDEP_WAIT_MODE=event`, default there): each
//! worker slot gets an auto-reset event of ours (256 made at start, a slot
//! finds its own by its address), and a worker about to sleep arms a ticket
//! on it, looks at its word and the linked pool again, and waits on the event
//! for what is left of the same 50 ms. The wake, after it has claimed a word,
//! calls `SetEvent` only when that worker has armed its ticket (and takes the
//! ticket, so one wake makes one call): a worker still spinning or not yet
//! parked costs the waker no system call. The worker's ticket store and its
//! look at the word, and the waker's claim and its look at the ticket, are
//! each a sequentially consistent store-then-load pair on two words, so one
//! of the two sees the other: the worker does not sleep or the waker signals.
//! A signal that comes late (the worker timed out meanwhile) leaves a token
//! the next sleep takes for a wake with the word still clear, and waits
//! again. Every return goes back to the title's loop, which looks at both
//! pools, so the 50 ms bound stays the safety net for anything missed.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

const RETAIL: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

const WAKE: usize = 0x4da_4240;
/// `push r14 ; push rsi ; push rdi ; push rbp ; push rbx ; sub rsp, 20h ;
/// mov esi, [rcx+14h] ; test rsi, rsi`.
const WAKE_ENTRY: [u8; 16] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x8B, 0x71, 0x14, 0x48, 0x85, 0xF6];
const WAIT: usize = 0x221_c3b9;
/// `mov rcx, [rsi+18h] ; call title+0x1784d0` (rsi = the worker's slot).
const WAIT_OLD: [u8; 9] = [0x48, 0x8B, 0x4E, 0x18, 0xE8, 0x0E, 0xC1, 0xF5, 0xFD];
/// The title's wait on an event (`mov edx, -1 ; jmp [WaitForSingleObject]`).
#[cfg(test)]
const WAIT_EVENT: usize = 0x17_84d0;
const SPIN: u32 = 16;
const TIMEOUT_MS: u32 = 50;

static ORIG_WAKE: AtomicUsize = AtomicUsize::new(0);
/// Set once the wait is placed too; until then the wake is the title's.
static READY: AtomicBool = AtomicBool::new(false);

#[link(name = "api-ms-win-core-synch-l1-2-0", kind = "raw-dylib")]
unsafe extern "system" {
    fn WaitOnAddress(address: *const std::ffi::c_void, compare: *const std::ffi::c_void, size: usize, ms: u32) -> i32;
    fn WakeByAddressSingle(address: *const std::ffi::c_void);
}

/// How the workers sleep: `LARP_JOB_WAIT_ON_ADDRESS` off, on (`1`), or
/// `event` (module comment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Off,
    Address,
    Event,
}

/// `event` (any case, surrounding spaces) is the event mode, anything else
/// the usual switch words (an unknown word is on, with a warning).
fn mode_of(value: Option<&std::ffi::OsStr>) -> Mode {
    if value.and_then(|v| v.to_str()).is_some_and(|v| v.trim().eq_ignore_ascii_case("event")) {
        Mode::Event
    } else if crate::switch::value_on("LARP_JOB_WAIT_ON_ADDRESS", value) {
        Mode::Address
    } else {
        Mode::Off
    }
}

/// In place of `Job_PoolWakeWorkers(pool, count)`.
extern "system" fn wake_workers(pool: usize, count: i32) {
    if !READY.load(Ordering::Acquire) || pool == 0 {
        // SAFETY: the trampoline to the title's own function, set before the detour.
        let orig: extern "system" fn(usize, i32) = unsafe { std::mem::transmute(ORIG_WAKE.load(Ordering::Acquire)) };
        orig(pool, count);
        return;
    }
    // SAFETY: `pool` is the title's worker pool (`[pool]` its slots, `[pool+0x14]` their count).
    unsafe {
        let n = ((pool + 0x14) as *const u32).read() as usize;
        let slots = (pool as *const usize).read();
        if n == 0 || slots == 0 {
            return;
        }
        let word = |i: usize| &*((slots + i * 0x40 + 0x10) as *const AtomicU32);
        let mut count = count.min(n as i32);
        for i in 0..n {
            count -= word(i).load(Ordering::Acquire) as i32;
        }
        let mut i = 0;
        while count > 0 && i < n {
            let awake = word(i);
            match claim(awake) {
                Claim::Won => {
                    events::notify_claim(slots + i * 0x40, awake);
                    count -= 1;
                    note(WAKES);
                }
                // Set by another between the look and the claim: awake,
                // counted as the title counts it (module comment).
                Claim::Lost => {
                    count -= 1;
                    note(LOST);
                }
                Claim::Awake => {}
            }
            i += 1;
        }
    }
    maybe_report();
}

/// What the wake found at a worker's word ([`claim`]).
#[derive(Debug, PartialEq, Eq)]
enum Claim {
    /// It was 0 and this wake set it: wake the worker.
    Won,
    /// It was 0 and another set it first: the worker is awake.
    Lost,
    /// It was set already (counted awake before the loop).
    Awake,
}

/// Sets a worker's wake word 0 -> 1 once (never two wakes for one sleep).
fn claim(word: &AtomicU32) -> Claim {
    if word.load(Ordering::Relaxed) != 0 {
        return Claim::Awake;
    }
    match word.compare_exchange(0, 1, Ordering::SeqCst, Ordering::Relaxed) {
        Ok(_) => Claim::Won,
        Err(_) => Claim::Lost,
    }
}

/// Since the last line: workers woken (`WakeByAddressSingle`, or in the
/// event mode a claim), claims lost to another (counted as woken, not woken
/// again), sleeps the linked recheck saved, and in the event mode the
/// `SetEvent` calls the wakes made.
const WAKES: usize = 0;
const LOST: usize = 1;
const RECHECKED: usize = 2;
const SIGNALS: usize = 3;
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn note(i: usize) {
    COUNTS[i].fetch_add(1, Ordering::Relaxed);
}

static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static REPORTED_MS: AtomicU64 = AtomicU64::new(0);
const REPORT_EVERY_MS: u64 = 5_000;

/// Every five seconds, when not all zero: the counts of [`COUNTS`], by the
/// one waking thread that wins the line's turn.
fn maybe_report() {
    let Some(started) = STARTED.get() else { return };
    let now = started.elapsed().as_millis() as u64;
    let last = REPORTED_MS.load(Ordering::Relaxed);
    if now < last + REPORT_EVERY_MS || REPORTED_MS.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let [wakes, lost, rechecked, signals] = COUNTS.each_ref().map(|c| c.swap(0, Ordering::Relaxed));
    if wakes + lost + rechecked == 0 {
        return;
    }
    let secs = (now - last) as f64 / 1000.0;
    let events = match events::active() {
        true => format!(", {:.0} of the wakes by SetEvent (event mode)", signals as f64 / secs),
        false => String::new(),
    };
    tracing::info!(
        "job workers, per second: {:.0} woken, {:.1} claims lost to another and counted awake, {:.1} sleeps skipped for a linked-pool job (LARP_SYSDEP_LINKED_RECHECK){events}",
        wakes as f64 / secs,
        lost as f64 / secs,
        rechecked as f64 / secs,
    );
}

/// `LARP_SYSDEP_LINKED_RECHECK=1` (off by default): see the module comment.
fn linked_recheck() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("LARP_SYSDEP_LINKED_RECHECK"))
}

/// The title's pool and queue layout (module comment has where each is read).
const SLOT_POOL: usize = 0x08;
const POOL_QUEUES: usize = 0x08;
const POOL_TOP_PRIORITY: usize = 0x18;
const POOL_LINKED: usize = 0x30;
const QUEUE_STRIDE: usize = 0x6008;
const QUEUE_DEQUEUE: usize = 0x04;
const QUEUE_SEQS: usize = 0x08;
const QUEUE_MASK: u32 = 0x7FF;

/// Whether the queue at `queue` has a published job at its head.
///
/// # Safety
/// `queue` is one of the title's job queues.
unsafe fn queue_head_published(queue: usize) -> bool {
    // SAFETY: the queue's dequeue count and its sequence words, as the pop reads them.
    unsafe {
        let dequeue = (*((queue + QUEUE_DEQUEUE) as *const AtomicU32)).load(Ordering::Acquire);
        let seq = &*((queue + QUEUE_SEQS + 4 * (dequeue & QUEUE_MASK) as usize) as *const AtomicU32);
        seq.load(Ordering::Acquire) == dequeue.wrapping_add(1)
    }
}

/// Whether any queue of the pool at `pool` (0: none) has a published job at
/// its head, highest priority first, as the pop looks.
///
/// # Safety
/// `pool` is 0 or one of the title's job pools.
unsafe fn pool_has_published_job(pool: usize) -> bool {
    if pool == 0 {
        return false;
    }
    // SAFETY: the pool's fields, as the pop reads them.
    let (top, queues) = unsafe {
        (((pool + POOL_TOP_PRIORITY) as *const i32).read_volatile(), ((pool + POOL_QUEUES) as *const usize).read_volatile())
    };
    if top < 0 || queues == 0 {
        return false;
    }
    // SAFETY: queues `0..=top` of the pool.
    (0..=top as usize).rev().any(|priority| unsafe { queue_head_published(queues + priority * QUEUE_STRIDE) })
}

/// Whether the linked pool of the worker at `slot` has a published job.
///
/// # Safety
/// `slot` is one of the title's worker slots.
unsafe fn linked_job_waiting(slot: usize) -> bool {
    // The worker cleared its word with `xchg` (a full barrier) before it
    // came here; this keeps our loads after it whatever the caller.
    std::sync::atomic::fence(Ordering::SeqCst);
    // SAFETY: the slot's pool and the pool's linked pool, as the worker reads them.
    unsafe {
        let pool = ((slot + SLOT_POOL) as *const usize).read_volatile();
        if pool == 0 {
            return false;
        }
        let linked = (*((pool + POOL_LINKED) as *const AtomicUsize)).load(Ordering::Acquire);
        pool_has_published_job(linked)
    }
}

/// In place of the worker's `WaitForSingleObject([slot+0x18], INFINITE)`.
extern "system" fn worker_wait(slot: usize) {
    // SAFETY: `slot` is the worker's own slot (rsi at the call).
    unsafe {
        let awake = &*((slot + 0x10) as *const AtomicU32);
        for _ in 0..SPIN {
            if awake.load(Ordering::Acquire) != 0 {
                return;
            }
            std::hint::spin_loop();
        }
        // SAFETY: the worker's own slot.
        if events::park_if_registered(slot, awake) {
            return;
        }
        // SAFETY: the worker's own slot.
        if linked_recheck() && linked_job_waiting(slot) {
            // As a wake: the loop tries both pools, then clears the word.
            awake.store(1, Ordering::SeqCst);
            note(RECHECKED);
            return;
        }
        let zero: u32 = 0;
        WaitOnAddress((awake as *const AtomicU32).cast(), (&zero as *const u32).cast(), 4, TIMEOUT_MS);
    }
}

/// Places the wake and the wait when `LARP_JOB_WAIT_ON_ADDRESS=1` (or
/// `event`).
///
/// # Safety
/// `base` is the mapped title image; no title code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    let mode = mode_of(std::env::var_os("LARP_JOB_WAIT_ON_ADDRESS").as_deref());
    if mode == Mode::Off {
        return;
    }
    if hash != RETAIL {
        tracing::warn!("job workers' WaitOnAddress (LARP_JOB_WAIT_ON_ADDRESS=1): only for build 1.0.2.1; not placed");
        return;
    }
    // SAFETY: the function's entry, compared by `detour`; whole instructions, none relative.
    if let Err(e) = unsafe { crate::loader::detour(base + WAKE, &WAKE_ENTRY, &[], wake_workers as *const () as usize, &ORIG_WAKE) } {
        tracing::warn!("job workers' WaitOnAddress: wake not placed ({e}); the title's events as they are");
        return;
    }
    // `mov rcx, rsi ; jmp [rip+0] ; <worker_wait>`: called in place of the two instructions.
    let mut stub = vec![0x48, 0x89, 0xF1, 0xFF, 0x25, 0, 0, 0, 0];
    stub.extend((worker_wait as *const () as usize as u64).to_le_bytes());
    // SAFETY: the 9 bytes compared by `call_stub`: two whole instructions, no branch into the second.
    if let Err(e) = unsafe { crate::loader::call_stub(base + WAIT, &WAIT_OLD, &stub) } {
        tracing::warn!("job workers' WaitOnAddress: wait not placed ({e}); the wake stays the title's");
        return;
    }
    let _ = STARTED.set(std::time::Instant::now());
    let mut how = "WakeByAddressSingle";
    if mode == Mode::Event {
        if !linked_recheck() {
            tracing::warn!(
                "job workers: LARP_JOB_WAIT_ON_ADDRESS=event needs LARP_SYSDEP_LINKED_RECHECK=1; address waits instead"
            );
        } else if events::start() {
            how = "SetEvent of an armed worker's event";
            tracing::info!(
                "job workers: event waits (LARP_JOB_WAIT_ON_ADDRESS=event; from larp-more-better v0.7.0): a sleeping worker waits on its own event, a wake signals it only once it is parked"
            );
        }
    }
    if linked_recheck() {
        tracing::info!(
            "job workers: a worker about to sleep looks once at its linked pool's queues and stays awake for a published job (LARP_SYSDEP_LINKED_RECHECK=1; from larp-more-better 2f3d9c9ab3)"
        );
    }
    READY.store(true, Ordering::Release);
    tracing::info!(
        "job workers' WaitOnAddress: on (wake title+{WAKE:#x} -> {how}, wait title+{WAIT:#x} -> {SPIN} spins + a wait of {TIMEOUT_MS} ms; LARP_JOB_WAIT_ON_ADDRESS)"
    );
}

/// The event mode's records (module comment), after larp-more-better v0.7.0
/// `worker_events`.
mod events {
    use super::{RECHECKED, SIGNALS, TIMEOUT_MS, linked_job_waiting, note};
    use std::sync::atomic::Ordering::{Relaxed, SeqCst};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static RECORDS: [Record; 256] = [const { Record::new() }; 256];
    static WAIT_ERRORS: AtomicU64 = AtomicU64::new(0);
    static SIGNAL_ERRORS: AtomicU64 = AtomicU64::new(0);

    /// One worker slot's event: `key` the slot's address (0: free), the
    /// event, the armed ticket (0: not parked) and the last ticket used.
    #[repr(align(64))]
    pub(super) struct Record {
        key: AtomicUsize,
        handle: AtomicUsize,
        ticket: AtomicU64,
        generation: AtomicU64,
    }

    impl Record {
        pub(super) const fn new() -> Self {
            Self {
                key: AtomicUsize::new(0),
                handle: AtomicUsize::new(0),
                ticket: AtomicU64::new(0),
                generation: AtomicU64::new(0),
            }
        }

        fn handle(&self) -> HANDLE {
            self.handle.load(Relaxed) as HANDLE
        }

        /// The next ticket, never 0; only the slot's own worker calls it.
        fn next_nonzero(&self) -> u64 {
            let t = self.generation.load(Relaxed).wrapping_add(1).max(1);
            self.generation.store(t, Relaxed);
            t
        }
    }

    /// Makes an event for every record; on a failure closes those made and
    /// says no.
    fn prepare(records: &[Record], mut create: impl FnMut() -> HANDLE, close: impl Fn(HANDLE)) -> bool {
        for (i, record) in records.iter().enumerate() {
            let handle = create();
            if handle.is_null() {
                let error = std::io::Error::last_os_error();
                for prior in &records[..i] {
                    close(prior.handle.swap(0, Relaxed) as HANDLE);
                }
                tracing::warn!("job workers: CreateEventW failed ({error}); address waits instead");
                return false;
            }
            record.handle.store(handle as usize, Relaxed);
        }
        true
    }

    fn create_event() -> HANDLE {
        // SAFETY: an unnamed auto-reset event, not set.
        unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) }
    }

    /// Makes the events and turns the mode on; whether it is on. Once.
    pub(super) fn start() -> bool {
        static STARTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *STARTED.get_or_init(|| {
            // SAFETY: handles made by `create_event` and not yet published.
            let made = prepare(&RECORDS, create_event, |handle| unsafe {
                CloseHandle(handle);
            });
            // The handles stay valid for good, also for a late signal.
            ACTIVE.store(made, Ordering::Release);
            made
        })
    }

    pub(super) fn active() -> bool {
        ACTIVE.load(Ordering::Acquire)
    }

    /// The record of `slot` (by its address, open addressing), made for it
    /// with `insert`; `None` when absent (or the table full).
    pub(super) fn lookup(records: &[Record], slot: usize, insert: bool) -> Option<&Record> {
        if slot == 0 {
            return None;
        }
        let mask = records.len() - 1;
        let start = (slot >> 6) & mask;
        for i in 0..records.len() {
            let r = &records[(start + i) & mask];
            match r.key.load(SeqCst) {
                0 if !insert => return None,
                0 => match r.key.compare_exchange(0, slot, SeqCst, Relaxed) {
                    Ok(_) => return Some(r),
                    Err(key) if key == slot => return Some(r),
                    _ => {}
                },
                key if key == slot => return Some(r),
                _ => {}
            }
        }
        None
    }

    /// Takes the worker's armed ticket and signals its event, if it has
    /// armed one and its word is set; whether it signalled.
    fn signal(r: &Record, a: &AtomicU32, set: impl FnOnce(HANDLE) -> i32) -> bool {
        let t = r.ticket.load(SeqCst);
        if t != 0 && a.load(SeqCst) == 1 && r.ticket.compare_exchange(t, 0, SeqCst, Relaxed).is_ok() {
            if set(r.handle()) == 0 {
                let errors = SIGNAL_ERRORS.fetch_add(1, Relaxed) + 1;
                tracing::error!("job workers: SetEvent failed ({errors} so far)");
                return false;
            }
            return true;
        }
        false
    }

    /// After the wake claimed the word `a` of the worker at `slot`: in the
    /// event mode the worker's event if it is parked on it, else
    /// `WakeByAddressSingle`, as without the mode.
    pub(super) fn notify_claim(slot: usize, a: &AtomicU32) {
        if active()
            && let Some(r) = lookup(&RECORDS, slot, false)
        {
            // SAFETY: a handle of ours, kept for good.
            if signal(r, a, |handle| unsafe { SetEvent(handle) }) {
                note(SIGNALS);
            }
            return;
        }
        // SAFETY: the worker's word, in the title's slot.
        unsafe { super::WakeByAddressSingle(a.as_ptr().cast()) };
    }

    /// In the event mode, sleeps the worker at `slot` on its event and says
    /// yes; otherwise no (the caller waits on the address).
    ///
    /// # Safety
    /// `slot` is the calling worker's own slot.
    pub(super) unsafe fn park_if_registered(slot: usize, a: &AtomicU32) -> bool {
        if !active() {
            return false;
        }
        let Some(r) = lookup(&RECORDS, slot, true) else {
            return false;
        };
        // SAFETY: the caller's slot; a handle of ours.
        unsafe { park(slot, a, r, |handle, ms| WaitForSingleObject(handle, ms), |slot| linked_job_waiting(slot)) };
        true
    }

    /// Arms a ticket, looks at the word and the linked pool, and waits for
    /// what is left of the 50 ms; a token left by a late signal (the word
    /// still clear) only arms again.
    ///
    /// # Safety
    /// `linked` may be called with `slot`.
    pub(super) unsafe fn park(
        slot: usize,
        a: &AtomicU32,
        r: &Record,
        mut wait: impl FnMut(HANDLE, u32) -> u32,
        linked: impl Fn(usize) -> bool,
    ) {
        let end = Instant::now() + Duration::from_millis(TIMEOUT_MS.into());
        loop {
            // The ticket store and the word's load against the waker's claim
            // and its ticket load: two words, so both sequentially consistent.
            r.ticket.store(r.next_nonzero(), SeqCst);
            if a.load(SeqCst) != 0 {
                r.ticket.store(0, SeqCst);
                return;
            }
            if linked(slot) {
                // As a wake: the loop tries both pools, then clears the word.
                a.store(1, SeqCst);
                r.ticket.store(0, SeqCst);
                note(RECHECKED);
                return;
            }
            if a.load(SeqCst) != 0 {
                r.ticket.store(0, SeqCst);
                return;
            }
            let left = end.saturating_duration_since(Instant::now()).as_nanos().div_ceil(1_000_000) as u32;
            let rc = if left == 0 { WAIT_TIMEOUT } else { wait(r.handle(), left) };
            r.ticket.store(0, SeqCst);
            if a.load(SeqCst) != 0 {
                return;
            }
            if rc == WAIT_OBJECT_0 {
                // A late signal's token from an earlier sleep.
                continue;
            }
            if rc != WAIT_TIMEOUT {
                let errors = WAIT_ERRORS.fetch_add(1, Relaxed) + 1;
                tracing::error!("job workers: event wait failed ({rc:#x}, {errors} so far)");
            }
            return;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn no_job(_: usize) -> bool {
            false
        }

        #[test]
        fn collision_wrap_reuse_and_capacity() {
            let table = [const { Record::new() }; 2];
            assert!(lookup(&table, 0, true).is_none());
            assert!(lookup(&table, 64, false).is_none());
            for (slot, index) in [(64, 1), (192, 0), (64, 1)] {
                assert!(std::ptr::eq(lookup(&table, slot, true).unwrap(), &table[index]));
                assert!(std::ptr::eq(lookup(&table, slot, false).unwrap(), &table[index]));
            }
            assert!(lookup(&table, 320, true).is_none());
            assert!(lookup(&table, 320, false).is_none());
            table[1].generation.store(u64::MAX, Relaxed);
            assert_eq!(table[1].next_nonzero(), 1);
        }

        #[test]
        fn failed_creation_only_closes_unpublished_handles() {
            let table = [const { Record::new() }; 4];
            let mut n = 0;
            let closed = std::cell::RefCell::new(vec![]);
            let made = prepare(
                &table,
                || {
                    n += 1;
                    if n == 3 { std::ptr::null_mut() } else { n as HANDLE }
                },
                |h| closed.borrow_mut().push(h as usize),
            );
            assert!(!made);
            assert_eq!(*closed.borrow(), [1, 2]);
            assert!(table.iter().all(|r| r.handle().is_null()));
        }

        #[test]
        fn stale_token_rearms_and_timeout_preserves_concurrent_claim() {
            let r = Record::new();
            let a = AtomicU32::new(0);
            let mut first = 0;
            let mut calls = 0;
            // SAFETY: `no_job` reads nothing.
            unsafe {
                park(
                    0x1000,
                    &a,
                    &r,
                    |_, ms| {
                        calls += 1;
                        assert!((1..=TIMEOUT_MS).contains(&ms));
                        let t = r.ticket.load(SeqCst);
                        assert_ne!(t, 0);
                        if calls == 1 {
                            first = t;
                            return WAIT_OBJECT_0;
                        }
                        assert_ne!(first, t);
                        a.compare_exchange(0, 1, SeqCst, Relaxed).unwrap();
                        WAIT_TIMEOUT
                    },
                    no_job,
                );
            }
            assert_eq!(calls, 2);
            assert_eq!(a.load(SeqCst), 1);
            assert_eq!(r.ticket.load(SeqCst), 0);
            // SAFETY: as above.
            unsafe { park(0x1000, &a, &r, |_, _| unreachable!(), no_job) };
            assert!(!signal(&r, &a, |_| unreachable!()));
        }

        #[test]
        fn a_linked_job_wakes_without_waiting() {
            let r = Record::new();
            let a = AtomicU32::new(0);
            // SAFETY: the closure reads nothing.
            unsafe { park(0x1000, &a, &r, |_, _| unreachable!(), |slot| slot == 0x1000) };
            assert_eq!((a.load(SeqCst), r.ticket.load(SeqCst)), (1, 0));
        }

        #[test]
        fn failed_calls_disarm_without_fabricating_claims() {
            let r = Record::new();
            let a = AtomicU32::new(0);
            let before = WAIT_ERRORS.load(Relaxed);
            // SAFETY: `no_job` reads nothing.
            unsafe { park(0x1000, &a, &r, |_, _| u32::MAX, no_job) };
            assert!(WAIT_ERRORS.load(Relaxed) > before);
            assert_eq!(a.load(SeqCst), 0);
            assert_eq!(r.ticket.load(SeqCst), 0);
            r.ticket.store(42, SeqCst);
            a.compare_exchange(0, 1, SeqCst, Relaxed).unwrap();
            let before = SIGNAL_ERRORS.load(Relaxed);
            assert!(!signal(&r, &a, |_| 0));
            assert!(SIGNAL_ERRORS.load(Relaxed) > before);
            assert_eq!(r.ticket.load(SeqCst), 0);
            assert_eq!(a.load(SeqCst), 1);
        }

        #[test]
        fn real_auto_reset_token_and_single_deadline() {
            let r = Record::new();
            let a = AtomicU32::new(0);
            let handle = create_event();
            assert!(!handle.is_null());
            r.handle.store(handle as usize, Relaxed);
            let mut calls = 0;
            let start = Instant::now();
            // SAFETY: a real event of this test; `no_job` reads nothing.
            unsafe {
                assert_ne!(SetEvent(handle), 0);
                park(
                    0x1000,
                    &a,
                    &r,
                    |h, ms| {
                        calls += 1;
                        WaitForSingleObject(h, ms)
                    },
                    no_job,
                );
                assert_eq!(calls, 2);
                assert!(start.elapsed() >= Duration::from_millis(35));
                assert_eq!(a.load(SeqCst), 0);
                std::thread::scope(|scope| {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (r, a) = (&r, &a);
                    scope.spawn(move || {
                        rx.recv_timeout(Duration::from_secs(2)).unwrap();
                        a.compare_exchange(0, 1, SeqCst, Relaxed).unwrap();
                        assert!(signal(r, a, |h| SetEvent(h)));
                        assert!(!signal(r, a, |_| unreachable!()));
                    });
                    park(
                        0x1000,
                        a,
                        r,
                        |h, ms| {
                            tx.send(()).unwrap();
                            let rc = WaitForSingleObject(h, ms);
                            assert_eq!(rc, WAIT_OBJECT_0);
                            rc
                        },
                        no_job,
                    );
                });
                assert_eq!(a.load(SeqCst), 1);
                assert_eq!(WaitForSingleObject(handle, 0), WAIT_TIMEOUT);
                CloseHandle(handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_call_lands_on_the_event_wait() {
        // `call rel32` at +4 of the replaced bytes.
        let rel = i32::from_le_bytes(WAIT_OLD[5..9].try_into().unwrap());
        assert_eq!((WAIT + 9) as i64 + rel as i64, WAIT_EVENT as i64);
    }

    #[test]
    fn the_wake_sets_words_and_counts_the_awake() {
        // A fake pool of 4 slots, one awake: asking for 2 wakes 1 more.
        let mut slots = vec![0u8; 4 * 0x40];
        let s = slots.as_mut_ptr() as usize;
        // SAFETY: inside `slots`.
        unsafe { ((s + 0x10) as *mut u32).write(1) };
        let mut pool = [0usize; 3];
        pool[0] = s;
        // SAFETY: `pool` is 24 bytes: the slots then the count at +0x14.
        unsafe { ((pool.as_mut_ptr() as usize + 0x14) as *mut u32).write(4) };
        READY.store(true, Ordering::Release);
        wake_workers(pool.as_ptr() as usize, 2);
        let set: Vec<u32> = (0..4).map(|i| unsafe { ((s + i * 0x40 + 0x10) as *const u32).read() }).collect();
        assert_eq!(set, [1, 1, 0, 0]);
        READY.store(false, Ordering::Release);
    }

    /// A word is claimed once: a set word is left (awake), a clear one set.
    #[test]
    fn a_word_is_claimed_once() {
        let word = AtomicU32::new(0);
        assert_eq!(claim(&word), Claim::Won);
        assert_eq!(word.load(Ordering::Relaxed), 1);
        assert_eq!(claim(&word), Claim::Awake);
    }

    /// A fake linked pool of `top + 1` queues (`top` its highest priority),
    /// linked from a worker's pool. Returns (the worker's slot, the linked
    /// pool's queues, the linked pool, the worker's pool), kept alive by the
    /// caller; words of eight bytes, so every field is aligned.
    fn linked_pools(top: i32) -> (Vec<u64>, Vec<u64>, Vec<u64>, Vec<u64>) {
        let queues = vec![0u64; (QUEUE_STRIDE * (top.max(0) as usize + 1)).div_ceil(8)];
        let mut linked = vec![0u64; 8];
        let mut own = vec![0u64; 8];
        let mut slot = vec![0u64; 8];
        // SAFETY: inside the vectors.
        unsafe {
            ((linked.as_mut_ptr() as usize + POOL_QUEUES) as *mut usize).write_unaligned(queues.as_ptr() as usize);
            ((linked.as_mut_ptr() as usize + POOL_TOP_PRIORITY) as *mut i32).write_unaligned(top);
            ((own.as_mut_ptr() as usize + POOL_LINKED) as *mut usize).write_unaligned(linked.as_ptr() as usize);
            ((slot.as_mut_ptr() as usize + SLOT_POOL) as *mut usize).write_unaligned(own.as_ptr() as usize);
        }
        (slot, queues, linked, own)
    }

    /// Publishes a job at queue `priority`'s head as the title's push does:
    /// the sequence of position `dequeue` set to `dequeue + 1`.
    fn publish(queues: &mut [u64], priority: usize, dequeue: u32) {
        let q = queues.as_mut_ptr() as usize + priority * QUEUE_STRIDE;
        // SAFETY: inside the queue.
        unsafe {
            ((q + QUEUE_DEQUEUE) as *mut u32).write(dequeue);
            ((q + QUEUE_SEQS + 4 * (dequeue & QUEUE_MASK) as usize) as *mut u32).write(dequeue.wrapping_add(1));
        }
    }

    #[test]
    fn a_published_job_in_the_linked_pool_is_found() {
        let (slot, mut queues, _linked, _own) = linked_pools(1);
        // SAFETY: the fake slot and pools above.
        assert!(!unsafe { linked_job_waiting(slot.as_ptr() as usize) });
        publish(&mut queues, 1, 0x1234);
        assert!(unsafe { linked_job_waiting(slot.as_ptr() as usize) });
    }

    #[test]
    fn a_reserved_but_unpublished_slot_is_not_a_job() {
        let (slot, mut queues, _linked, _own) = linked_pools(0);
        publish(&mut queues, 0, 7);
        // The head moved on (the job was taken): its sequence is behind.
        let q = queues.as_mut_ptr() as usize;
        // SAFETY: inside the queue.
        unsafe { ((q + QUEUE_DEQUEUE) as *mut u32).write(8) };
        assert!(!unsafe { linked_job_waiting(slot.as_ptr() as usize) });
    }

    #[test]
    fn a_pool_with_no_link_or_no_queues_has_no_job() {
        let (slot, mut queues, mut linked, mut own) = linked_pools(0);
        publish(&mut queues, 0, 0);
        // SAFETY: inside the vectors.
        unsafe { ((linked.as_mut_ptr() as usize + POOL_TOP_PRIORITY) as *mut i32).write_unaligned(-1) };
        assert!(!unsafe { linked_job_waiting(slot.as_ptr() as usize) });
        unsafe { ((own.as_mut_ptr() as usize + POOL_LINKED) as *mut usize).write_unaligned(0) };
        assert!(!unsafe { linked_job_waiting(slot.as_ptr() as usize) });
    }

    #[test]
    fn the_mode_reads_event_and_the_switch_words() {
        use std::ffi::OsStr;
        assert_eq!(mode_of(None), Mode::Off);
        for off in ["0", "off", " no ", ""] {
            assert_eq!(mode_of(Some(OsStr::new(off))), Mode::Off, "{off:?}");
        }
        for on in ["1", "on", "YES"] {
            assert_eq!(mode_of(Some(OsStr::new(on))), Mode::Address, "{on:?}");
        }
        for event in ["event", " EVENT ", "Event"] {
            assert_eq!(mode_of(Some(OsStr::new(event))), Mode::Event, "{event:?}");
        }
    }
}
