//! `LARP_CORE_THREADS=main|busiest` (off unless set): the title's main
//! thread gets one physical core of its own (both of its SMT hardware
//! threads, by CPU Sets), and every thread that is not the title's (the
//! layer's translators, pipeline workers and storage workers, the host
//! D3D12's and the card driver's) is kept off that core by a watcher that
//! looks every 2 s and places a thread the second time it sees it (so a
//! short-lived one is left alone). Title threads are never placed: they may
//! still run on that core. A thread of ours that the watcher placed is not
//! looked at again; one whose selected sets already leave the core out is
//! left as it is.
//!
//! Why: on a uniform 6-core part (the Ryzen 5 5500GT) `LARP_CORES` binds
//! nothing, and with `LARP_DEFER_PRIO=highest` ten HIGHEST translators can
//! preempt the title's main thread on any core; its long joins line up with
//! the frames over 60 ms. CPU Sets are soft (the system may still run other
//! processes there), and translators and pipeline workers get 10 of the 12
//! logical processors instead of all 12.
//!
//! `busiest`: as `main`, and every 10 s the core moves to the title thread
//! that used the most CPU over that window, when it used clearly more than
//! the holder.
//!
//! The processor must have at least six cores of its fastest class in
//! group 0, with SMT; else nothing is placed (logged). Hooked from
//! `placement`: title threads register as they start ([`title`]), and the
//! main thread takes its core first thing ([`main_started`]).
//!
//! Ported (GPL) from ByBogdy/victory-bogdy v2.4.0 `crates/bogdy-gpu/src/cores.rs`
//! (its `BOGDY_CORE_THREADS`, V2.1), by ByBogdy: renamed, and without its
//! AMD-card gate (the switch is opt-in here). Runtime only (`larp_gpu`
//! `pipeline::manifest::RUNTIME_ONLY`).
use std::sync::OnceLock;

/// The switch's name.
pub const CORE_THREADS: &str = "LARP_CORE_THREADS";

/// One processor set of the system, as `GetSystemCpuSetInformation` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Set {
    id: u32,
    group: u16,
    core: u8,
    class: u8,
    /// `LastLevelCacheIndex`: sets under one L3 share it.
    llc: u8,
}
fn select(ids: &[u32]) -> bool {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadSelectedCpuSets};
    // SAFETY: our own thread (pseudo handle) and the system's own set ids.
    unsafe { SetThreadSelectedCpuSets(GetCurrentThread(), ids.as_ptr(), ids.len() as u32) != 0 }
}

fn main_core(sets: &[Set]) -> Option<usize> {
    let best = sets.iter().map(|s| s.class).max()?;
    let mut cores: Vec<_> = sets
        .iter()
        .filter(|s| s.group == 0 && s.class == best)
        .map(|s| (s.llc, s.core))
        .collect();
    cores.sort_unstable();
    let logical = cores.len();
    cores.dedup();
    if cores.len() < 6 || logical == cores.len() {
        return None;
    }
    let (_, core) = cores
        .windows(2)
        .rev()
        .find(|pair| pair[0].0 == pair[1].0)
        .map(|pair| pair[1])
        .or_else(|| cores.last().copied())?;
    Some(core.into())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Off,
    Main,
    Busiest,
}

fn requested(word: Option<&str>) -> Mode {
    match word {
        Some("1" | "main") => Mode::Main,
        Some("busiest") => Mode::Busiest,
        _ => Mode::Off,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = requested(csr_core::switch::word(CORE_THREADS, &["main", "1", "busiest", "off", "0"]));
        if mode != Mode::Off {
            tracing::info!(?mode, "{CORE_THREADS}: the title's main thread gets a core of its own");
        }
        mode
    })
}

/// Whether [`CORE_THREADS`] is on.
pub fn on() -> bool {
    mode() != Mode::Off
}

fn busiest_on() -> bool {
    mode() == Mode::Busiest
}

/// Open only a thread of this process. Windows can reuse an exited thread's ID.
fn local_thread(access: u32, id: u32) -> *mut std::ffi::c_void {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, GetProcessIdOfThread, OpenThread,
    };
    // SAFETY: the handle grants query rights. The caller closes a successful lookup.
    unsafe {
        let h = OpenThread(access, 0, id);
        if !h.is_null() && GetProcessIdOfThread(h) != GetCurrentProcessId() {
            windows_sys::Win32::Foundation::CloseHandle(h);
            return std::ptr::null_mut();
        }
        h
    }
}
/// Watcher passes (2 s each) over which `busiest` measures title threads.
const BUSIEST_WINDOW: u32 = 5;
/// How much more CPU (as a fraction) a title thread must have used over a
/// window than the core's holder to take the core over.
const BUSIEST_MARGIN: f64 = 0.15;
/// The least CPU over a window (100 ns units: 10 % of one processor for
/// 10 s) for a thread to take the core over.
const BUSIEST_LEAST: u64 = 10_000_000;

/// Of the title threads' CPU over a window (`(thread, 100 ns used)`), the
/// one that takes the core from `holder`, if one does
/// (`LARP_CORE_THREADS=busiest`).
fn busiest_pick(used: &[(u32, u64)], holder: u32) -> Option<u32> {
    let &(top, most) = used
        .iter()
        .max_by_key(|&&(t, n)| (n, std::cmp::Reverse(t)))?;
    let held = used
        .iter()
        .find(|&&(t, _)| t == holder)
        .map_or(0, |&(_, n)| n);
    (top != holder && most >= BUSIEST_LEAST && most as f64 > held as f64 * (1.0 + BUSIEST_MARGIN))
        .then_some(top)
}

/// CPU a thread used since it started (kernel + user, 100 ns units).
fn thread_cpu(handle: *mut std::ffi::c_void) -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetThreadTimes;
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: a thread handle with query rights; four FILETIMEs to fill.
    if unsafe { GetThreadTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let n = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Some(n(kernel) + n(user))
}

/// Threads the title made (or ours that run its code), never placed.
static TITLE_THREADS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
/// A thread the title made, or one of ours that runs title code
/// (`placement::title_thread`). Nothing unless `LARP_CORE_THREADS=main`.
pub fn title(thread: u32) {
    if thread == 0 || !on() {
        return;
    }
    let mut known = TITLE_THREADS.lock().unwrap_or_else(|e| e.into_inner());
    if !known.contains(&thread) {
        known.push(thread);
    }
}

/// Called first by the title's main thread. With `LARP_CORE_THREADS=main`
/// it takes its core and the watcher starts.
pub fn main_started() {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    if !on() {
        return;
    }
    // SAFETY: no arguments.
    let thread = unsafe { GetCurrentThreadId() };
    title(thread);
    let sets = cpu_sets();
    let Some(core) = main_core(&sets) else {
        tracing::info!(
            "LARP_CORE_THREADS=main: no core of its own on this processor (fewer than six cores or no SMT)"
        );
        return;
    };
    let Some((own, others)) = split_core(&sets, core) else {
        tracing::info!(
            core,
            "LARP_CORE_THREADS=main: the plan's core is not among the processor sets; nothing placed"
        );
        return;
    };

    let ok = select(&own);
    if !ok {
        return;
    }
    tracing::info!(thread, core, own = ?own, ok, "LARP_CORE_THREADS=main: the title's main thread has a core of its own");
    if busiest_on() {
        tracing::info!(
            window_s = BUSIEST_WINDOW * WATCH_EVERY.as_secs() as u32,
            "LARP_CORE_THREADS=busiest: the core moves to the busiest title thread after each window"
        );
    }
    if let Err(error) = std::thread::Builder::new()
        .name("core-threads".into())
        .spawn(move || watch(thread, own, others))
    {
        tracing::warn!(%error, "LARP_CORE_THREADS=main: no watcher thread; only the main thread is placed");
    }
}

/// The set ids of core `core` (fastest class, group 0) and all the others.
fn split_core(sets: &[Set], core: usize) -> Option<(Vec<u32>, Vec<u32>)> {
    let best = sets.iter().map(|s| s.class).max()?;
    let is_own = |s: &&Set| s.group == 0 && s.class == best && usize::from(s.core) == core;
    let own: Vec<u32> = sets.iter().filter(is_own).map(|s| s.id).collect();
    let others: Vec<u32> = sets.iter().filter(|s| !is_own(s)).map(|s| s.id).collect();
    (!own.is_empty() && !others.is_empty()).then_some((own, others))
}

/// A thread's selected CPU Set ids (empty: none, it may run anywhere).
fn selected(handle: *mut std::ffi::c_void) -> Option<Vec<u32>> {
    use windows_sys::Win32::System::Threading::GetThreadSelectedCpuSets;
    let mut ids = vec![0u32; 64];
    let mut count = 0u32;
    // SAFETY: a thread handle with query rights and a buffer of `ids.len()`.
    let ok =
        unsafe { GetThreadSelectedCpuSets(handle, ids.as_mut_ptr(), ids.len() as u32, &mut count) };
    if ok == 0 {
        return None;
    }
    ids.truncate(count as usize);
    Some(ids)
}

/// The set a thread of ours should have: `others` when it has none, its
/// own without `own` otherwise (`None`: as it is, or nothing would remain).
fn set_for_ours(current: &[u32], own: &[u32], others: &[u32]) -> Option<Vec<u32>> {
    if current.is_empty() {
        return Some(others.to_vec());
    }
    if !current.iter().any(|id| own.contains(id)) {
        return None;
    }
    let kept: Vec<u32> = current
        .iter()
        .copied()
        .filter(|id| !own.contains(id))
        .collect();
    (!kept.is_empty()).then_some(kept)
}

/// `LARP_BG_ECORES=1` (off unless set): on a hybrid CPU (cores of two
/// efficiency classes, as Intel's P- and E-cores), the layer's DirectStorage
/// workers and its pipeline workers while they make a pipeline no draw waits
/// for after the menu's hold select the slower class's processors
/// ([`background_sets`], by CPU Sets), so that this background work never
/// takes a P-core from the title's threads; a pipeline worker selects every
/// processor again for one a draw waits for, and during the hold. A no-op
/// where the CPU has one class (every AMD Ryzen, Intel parts without
/// E-cores) or fewer than four processors of either class. The pipeline
/// workers ask through `larp_gpu::on_background_thread`, registered by
/// `placement::start`. Runtime only.
///
/// After vodka (`vodka/main` `crates/larp-hle/src/modules/placement.rs`
/// `bind_background_ecores`, `background_ecores_mask`, `spare_cores`, and
/// `crates/larp-gpu/src/pipeline/make.rs` `background_thread(!bulk)`, by
/// skuzadev; GPL-3.0), where it is on by default for 4+ E-cores and 4+
/// P-cores; here off unless set, and by CPU Sets (all groups) instead of an
/// affinity mask.
pub const BG_ECORES: &str = "LARP_BG_ECORES";

/// Whether [`BG_ECORES`] asks for it: `1` or `on` (any case).
fn bg_ecores_asked(word: Option<&str>) -> bool {
    word.map(str::trim).is_some_and(|w| w == "1" || w.eq_ignore_ascii_case("on"))
}

/// Of a CPU's processor sets, those of every class below its fastest (the
/// E-cores of a hybrid CPU), if there are at least four of them and at least
/// four of the fastest class; `None` for a CPU of one class, or too few of
/// either (as vodka's `spare_cores`).
fn background_sets(sets: &[Set]) -> Option<Vec<u32>> {
    let best = sets.iter().map(|s| s.class).max()?;
    let fast = sets.iter().filter(|s| s.class == best).count();
    let slow: Vec<u32> = sets.iter().filter(|s| s.class < best).map(|s| s.id).collect();
    (slow.len() >= 4 && fast >= 4).then_some(slow)
}

/// The processor sets background work selects ([`BG_ECORES`]), worked out
/// once; `None` with the switch off or no E-cores (said once).
fn ecores() -> Option<&'static [u32]> {
    static SETS: OnceLock<Option<Vec<u32>>> = OnceLock::new();
    SETS.get_or_init(|| {
        if !bg_ecores_asked(std::env::var(BG_ECORES).ok().as_deref()) {
            return None;
        }
        let all = cpu_sets();
        let slow = background_sets(&all);
        match &slow {
            Some(slow) => tracing::info!(
                ecores = slow.len(),
                of = all.len(),
                "{BG_ECORES}: DirectStorage workers and background pipeline workers select the E-cores"
            ),
            None => tracing::info!(
                sets = all.len(),
                "{BG_ECORES}: this CPU has no E-cores to use (one class, or fewer than four of a class); nothing bound"
            ),
        }
        slow
    })
    .as_deref()
}

/// Whether [`BG_ECORES`] binds anything on this CPU.
pub fn bg_ecores_on() -> bool {
    ecores().is_some()
}

/// Threads bound to the E-cores by [`bind_background`] so far (said at the
/// first of each kind).
static BG_BOUND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The calling thread selects the E-cores (`on`) or what it selected before
/// (`!on`) ([`BG_ECORES`]); nothing without E-cores or when it is already so.
pub fn bind_background(on: bool) {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadSelectedCpuSets};
    thread_local! {
        /// What the thread selected before it was bound (`Some` while bound).
        static BEFORE: std::cell::RefCell<Option<Vec<u32>>> = const { std::cell::RefCell::new(None) };
    }
    let Some(slow) = ecores() else { return };
    BEFORE.with(|before| {
        let mut before = before.borrow_mut();
        if on == before.is_some() {
            return;
        }
        if on {
            // SAFETY: the calling thread's pseudo handle.
            let current = selected(unsafe { GetCurrentThread() }).unwrap_or_default();
            if select(slow) {
                *before = Some(current);
                if BG_BOUND.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
                    tracing::info!("{BG_ECORES}: a background thread selected the E-cores (the first)");
                }
            }
        } else if let Some(current) = before.take() {
            if current.is_empty() {
                // SAFETY: our own thread (pseudo handle); no list clears the selection.
                unsafe { SetThreadSelectedCpuSets(GetCurrentThread(), std::ptr::null(), 0) };
            } else {
                select(&current);
            }
        }
    });
}

/// The process's threads now.
fn process_threads() -> Vec<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    let mut threads = Vec::new();
    // SAFETY: a snapshot of the system's threads, walked with a sized entry
    // and closed.
    unsafe {
        let process = GetCurrentProcessId();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return threads;
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == process {
                threads.push(entry.th32ThreadID);
            }
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    threads
}

const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
/// A report line at most every this many passes (30 s), when something changed.
const WATCH_REPORT_PASSES: u32 = 15;

/// The watcher of `LARP_CORE_THREADS=main` (see [`core_threads_main`]).
fn watch(main: u32, own: Vec<u32>, others: Vec<u32>) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        SetThreadSelectedCpuSets, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SET_LIMITED_INFORMATION,
    };
    let access = THREAD_QUERY_LIMITED_INFORMATION | THREAD_SET_LIMITED_INFORMATION;
    // SAFETY: a thread of this process; the handle is kept for its life.
    let mut main_handle = local_thread(access, main);
    if main_handle.is_null() {
        return;
    }
    // `busiest`: the thread holding the core, the set it had before, and
    // the title threads' CPU at the window's start.
    let busiest = busiest_on();
    let mut holder = main;
    let mut holder_before: Vec<u32> = Vec::new();
    let mut window_start: Vec<(u32, u64)> = Vec::new();
    let mut moves = 0u64;
    // Threads seen once (placed at the second sighting) and those done.
    let mut seen_ids = Vec::new();
    let mut seen_once: Vec<u32> = Vec::new();
    let mut done: Vec<u32> = Vec::new();
    let (mut placed, mut refused, mut main_reset) = (0u64, 0u64, 0u64);
    let mut passes = 0u32;
    let mut said = (u64::MAX, u64::MAX, u64::MAX);
    loop {
        std::thread::sleep(WATCH_EVERY);
        passes += 1;
        // The main thread keeps its core (the title may have moved it).
        if !main_handle.is_null()
            && let Some(current) = selected(main_handle)
            && current != own
        {
            // SAFETY: the main thread's handle with set rights; system set ids.
            if unsafe { SetThreadSelectedCpuSets(main_handle, own.as_ptr(), own.len() as u32) } != 0
            {
                main_reset += 1;
            }
        }
        let now = process_threads();
        if now.is_empty() {
            continue;
        }
        let title = {
            let mut ids = TITLE_THREADS.lock().unwrap_or_else(|e| e.into_inner());
            ids.retain(|id| now.contains(id) || !seen_ids.contains(id));
            seen_ids = now.clone();
            ids.clone()
        };
        if busiest && passes.is_multiple_of(BUSIEST_WINDOW) {
            let at_end = title_cpu(&title, access);
            let used: Vec<(u32, u64)> = at_end
                .iter()
                .filter_map(|&(t, n)| {
                    window_start
                        .iter()
                        .find(|&&(s, _)| s == t)
                        .map(|&(_, m)| (t, n.saturating_sub(m)))
                })
                .collect();
            if let Some(next) = busiest_pick(&used, holder) {
                // SAFETY: a thread of this process; closed when it leaves the core.
                let next_handle = local_thread(access, next);
                if !next_handle.is_null() {
                    let next_before = selected(next_handle).unwrap_or_default();
                    // SAFETY: handles with set rights; system set ids (none: any processor).
                    let ok = unsafe {
                        SetThreadSelectedCpuSets(next_handle, own.as_ptr(), own.len() as u32)
                    } != 0;
                    if ok {
                        if !main_handle.is_null() {
                            // SAFETY: as above.
                            unsafe {
                                SetThreadSelectedCpuSets(
                                    main_handle,
                                    holder_before.as_ptr(),
                                    holder_before.len() as u32,
                                );
                                CloseHandle(main_handle);
                            }
                        }
                        let ms = |t: u32| {
                            used.iter()
                                .find(|&&(u, _)| u == t)
                                .map_or(0, |&(_, n)| n / 10_000)
                        };
                        moves += 1;
                        tracing::info!(
                            from = holder,
                            to = next,
                            from_ms = ms(holder),
                            to_ms = ms(next),
                            window_s = BUSIEST_WINDOW * WATCH_EVERY.as_secs() as u32,
                            moves,
                            "LARP_CORE_THREADS=busiest: the core of its own moves to the busiest title thread"
                        );
                        (main_handle, holder, holder_before) = (next_handle, next, next_before);
                    } else {
                        // SAFETY: opened above.
                        unsafe { CloseHandle(next_handle) };
                    }
                }
            }
            window_start = at_end;
        } else if busiest && window_start.is_empty() {
            window_start = title_cpu(&title, access);
        }
        done.retain(|t| now.contains(t));
        let mut next_once = Vec::new();
        for &t in &now {
            if t == main || t == holder || done.contains(&t) || title.contains(&t) {
                continue;
            }
            if !seen_once.contains(&t) {
                next_once.push(t);
                continue;
            }
            done.push(t);
            // SAFETY: a thread of this process, closed below.
            let handle = local_thread(access, t);
            if handle.is_null() {
                refused += 1;
                continue;
            }
            if let Some(current) = selected(handle)
                && let Some(set) = set_for_ours(&current, &own, &others)
            {
                // SAFETY: the handle has set rights; system set ids.
                if unsafe { SetThreadSelectedCpuSets(handle, set.as_ptr(), set.len() as u32) } != 0
                {
                    placed += 1;
                } else {
                    refused += 1;
                }
            }
            // SAFETY: opened above.
            unsafe { CloseHandle(handle) };
        }
        seen_once = next_once;
        let state = (placed, refused, main_reset);
        // The first placements at once, then at most every 30 s.
        if state != said && (passes <= 2 || passes.is_multiple_of(WATCH_REPORT_PASSES)) {
            said = state;
            tracing::info!(
                placed,
                refused,
                main_reset,
                title_threads = title.len(),
                threads = now.len(),
                "LARP_CORE_THREADS=main: our threads kept off the main thread's core"
            );
        }
    }
}

/// The CPU each of `threads` used so far (`busiest`): those that could be
/// opened.
fn title_cpu(threads: &[u32], access: u32) -> Vec<(u32, u64)> {
    use windows_sys::Win32::Foundation::CloseHandle;

    threads
        .iter()
        .filter_map(|&t| {
            // SAFETY: a thread of this process, closed below.
            let handle = local_thread(access, t);
            if handle.is_null() {
                return None;
            }
            let used = thread_cpu(handle);
            // SAFETY: opened above.
            unsafe { CloseHandle(handle) };
            used.map(|n| (t, n))
        })
        .collect()
}

/// The system's processor sets: each one's id, group, core and efficiency
/// class. (`cpu_sets` of ReVIctory's `cores.rs` at 190cc364 via victory-bogdy,
/// kept to what the lane needs, all groups.)
fn cpu_sets() -> Vec<Set> {
    use windows_sys::Win32::System::SystemInformation::{
        GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut bytes = 0u32;
    // SAFETY: a size query, then the call into a buffer of that size.
    unsafe {
        GetSystemCpuSetInformation(std::ptr::null_mut(), 0, &mut bytes, GetCurrentProcess(), 0)
    };
    let mut buffer = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
    // SAFETY: as above; the buffer holds `bytes` bytes, aligned for the records.
    let ok = unsafe {
        GetSystemCpuSetInformation(
            buffer.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
            GetCurrentProcess(),
            0,
        )
    };
    let mut sets = Vec::new();
    let mut at = 0usize;
    while ok != 0 && at + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= bytes as usize {
        // SAFETY: a record inside the buffer; each says its own size.
        let info = unsafe {
            &*(buffer
                .as_ptr()
                .cast::<u8>()
                .add(at)
                .cast::<SYSTEM_CPU_SET_INFORMATION>())
        };
        if info.Size == 0 {
            break;
        }
        // SAFETY: the record's type is CpuSet (the only one there is).
        let set = unsafe { &info.Anonymous.CpuSet };
        sets.push(Set {
            id: set.Id,
            group: set.Group,
            core: set.CoreIndex,
            class: set.EfficiencyClass,
            llc: set.LastLevelCacheIndex,
        });
        at += info.Size as usize;
    }
    sets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_move_the_core_to_a_much_busier_title_thread() {
        // title-main waits (0.4 s of 10 s), a worker runs 6 s.
        let used = [(1, 4_000_000), (2, 60_000_000), (3, 30_000_000)];
        assert_eq!(busiest_pick(&used, 1), Some(2));
    }

    #[test]
    fn should_keep_the_core_when_the_holder_is_about_as_busy() {
        let used = [(1, 55_000_000), (2, 60_000_000)];
        assert_eq!(busiest_pick(&used, 1), None, "within the margin");
        assert_eq!(busiest_pick(&used, 2), None, "the holder is the busiest");
        assert_eq!(
            busiest_pick(&[(1, 0), (2, 5_000_000)], 1),
            None,
            "below the least"
        );
        assert_eq!(busiest_pick(&[], 1), None);
    }

    #[test]
    fn should_take_the_core_from_a_holder_that_ended() {
        assert_eq!(busiest_pick(&[(2, 20_000_000)], 9), Some(2));
    }

    /// `cores` cores of two logical processors, one class, group 0.
    fn smt(cores: u8) -> Vec<Set> {
        (0..cores * 2)
            .map(|i| Set {
                id: 0x100 + u32::from(i),
                group: 0,
                core: i / 2,
                class: 0,
                llc: 0,
            })
            .collect()
    }

    /// A Ryzen 5 3600X: six cores of two processors, cores 0-2 under one L3
    /// (processors 0-5), 3-5 under the other (6-11).
    fn zen2_3600() -> Vec<Set> {
        (0..12u8)
            .map(|i| Set {
                id: 0x100 + u32::from(i),
                group: 0,
                core: i / 2,
                class: 0,
                llc: if i < 6 { 0 } else { 6 },
            })
            .collect()
    }
    #[test]
    fn should_split_the_main_core_from_the_rest() {
        let (own, others) = split_core(&zen2_3600(), 5).expect("a split");
        assert_eq!(own, vec![0x10A, 0x10B]);
        assert_eq!(others.len(), 10);
        assert!(split_core(&zen2_3600(), 9).is_none());
    }

    #[test]
    fn should_keep_ours_off_the_main_core() {
        let own = [0x10A, 0x10B];
        let others: Vec<u32> = (0x100..0x10A).collect();
        assert_eq!(set_for_ours(&[], &own, &others), Some(others.clone()));
        // A CCX-placed thread on the hot complex loses only the main core.
        assert_eq!(
            set_for_ours(&[0x106, 0x107, 0x10A, 0x10B], &own, &others),
            Some(vec![0x106, 0x107])
        );
        assert_eq!(set_for_ours(&[0x100, 0x101], &own, &others), None);
        assert_eq!(set_for_ours(&[0x10A], &own, &others), None);
    }

    /// A hybrid CPU: `p` P-cores of class 1 with `smt` processors each, then
    /// `e` E-cores of class 0, one processor each.
    fn hybrid(p: u8, smt: u8, e: u8) -> Vec<Set> {
        let mut sets = Vec::new();
        for core in 0..p {
            for t in 0..smt {
                sets.push(Set { id: 0x100 + u32::from(core * smt + t), group: 0, core, class: 1, llc: 0 });
            }
        }
        for core in 0..e {
            sets.push(Set { id: 0x200 + u32::from(core), group: 0, core: p + core, class: 0, llc: 0 });
        }
        sets
    }

    #[test]
    fn background_work_takes_the_e_cores_of_a_hybrid_cpu_only() {
        // 8P (SMT) + 12E: the twelve E-cores.
        let raptor = hybrid(8, 2, 12);
        let slow = background_sets(&raptor).expect("E-cores");
        assert_eq!(slow, (0x200..0x20C).collect::<Vec<u32>>());
        // 8P + 16E without SMT (Arrow Lake): the sixteen E-cores.
        let arrow = hybrid(8, 1, 16);
        assert_eq!(background_sets(&arrow).map(|s| s.len()), Some(16));
        // A uniform 6C/12T (Ryzen 5 5500GT): nothing.
        assert_eq!(background_sets(&smt(6)), None);
        assert_eq!(background_sets(&zen2_3600()), None);
        // Too few of either class: nothing.
        assert_eq!(background_sets(&hybrid(2, 2, 3)), None);
        assert_eq!(background_sets(&hybrid(1, 2, 8)), None, "two P processors");
        assert_eq!(background_sets(&hybrid(2, 2, 4)).map(|s| s.len()), Some(4));
        assert_eq!(background_sets(&[]), None);
    }

    #[test]
    fn background_e_cores_are_off_unless_asked() {
        assert!(!bg_ecores_asked(None));
        assert!(!bg_ecores_asked(Some("0")));
        assert!(!bg_ecores_asked(Some("auto")));
        assert!(bg_ecores_asked(Some("1")));
        assert!(bg_ecores_asked(Some(" ON ")));
    }

    #[test]
    fn the_switch_reads_its_words() {
        assert_eq!(requested(None), Mode::Off);
        assert_eq!(requested(Some("off")), Mode::Off);
        assert_eq!(requested(Some("1")), Mode::Main);
        assert_eq!(requested(Some("main")), Mode::Main);
        assert_eq!(requested(Some("busiest")), Mode::Busiest);
    }

    #[test]
    fn placement_requires_six_fast_cores_and_smt() {
        assert_eq!(main_core(&smt(5)), None);
        assert_eq!(main_core(&zen2_3600()), Some(5));
        assert_eq!(main_core(&smt(8)), Some(7));
        assert_eq!(
            main_core(&smt(6).into_iter().step_by(2).collect::<Vec<_>>()),
            None
        );
    }
}
