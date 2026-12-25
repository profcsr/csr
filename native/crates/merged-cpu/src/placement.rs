//! Which of the PC's processors the engine's threads run on (`LARP_CORES`).
//!
//! The console is uniform: eight cores of one kind. A PC may have kinds: cores of a faster class (an Intel hybrid's P-cores) or cores under a
//! larger shared cache (an X3D part's stacked-cache CCD). Upstream passes no placement at all and lets Windows choose (`system/threads.rs`).
//!
//! `LARP_CORES`:
//! - unset or `free` (the default here): nothing is bound, as upstream.
//! - `fast`: the engine's threads are bound to the PC's better cores ([`better`]): of its cores of the fastest class, those under the largest
//!   third-level cache where cache sizes differ. Every other thread (pipeline compiles, the sound's, the driver's) runs on all of the process's
//!   processors. A PC whose cores are all alike to the process binds nothing: every single-CCD Ryzen, and a CPU whose fastest cores sit under
//!   several caches of one size (a symmetric multi-CCD part; binding the engine to one CCD gave more long frames while streaming in larp, #1802).
//! - `ccd`: as `fast`, but on such a symmetric part the engine's threads are bound to the first CCD that holds fourteen processors.
//!
//! Each thread binds itself as it starts, before it runs anything of the engine's ([`title_thread`], hooked in `system/threads.rs` `begins`;
//! [`main_title_thread`], hooked before the engine's entry in `start.rs`): a new thread starts with its process's mask, not its creator's.
//!
//! Default off until an A/B on a hybrid CPU says otherwise (larp's default was `fast`; nothing here could test a hybrid).
//!
//! csr: ported from larp (`crates/larp-hle/src/modules/placement.rs`, its `fast`/`ccd`/`free` modes and their tests). Its `title` mode (the
//! engine's console masks translated to host cores) has no place here: upstream never passes the engine's masks on.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, LOGICAL_PROCESSOR_RELATIONSHIP, RelationCache, RelationProcessorCore,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, GetProcessAffinityMask, SetThreadAffinityMask};

/// Processors the console gives a title.
pub const CONSOLE_PROCESSORS: usize = 14;

/// What `LARP_CORES` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Fast,
    /// `fast`, with one CCD picked on a symmetric multi-CCD CPU.
    Ccd,
    Free,
}

/// `LARP_CORES` as [`csr_core::switch::word_in`] reads it: unset, empty or any other word is [`Mode::Free`].
pub fn parse_mode(value: Option<&std::ffi::OsStr>) -> Mode {
    match csr_core::switch::word_in("LARP_CORES", value, &["fast", "ccd", "free"]) {
        Some("fast") => Mode::Fast,
        Some("ccd") => Mode::Ccd,
        _ => Mode::Free,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| parse_mode(std::env::var_os("LARP_CORES").as_deref()))
}

/// The PC's description of itself by `relation`: of each entry, its bytes.
fn described(relation: LOGICAL_PROCESSOR_RELATIONSHIP) -> Option<Vec<Vec<u8>>> {
    let mut len = 0u32;
    // SAFETY: asks for the size only.
    unsafe { GetLogicalProcessorInformationEx(relation, std::ptr::null_mut(), &mut len) };
    // (In 8-byte words: the entries hold 8-byte masks.)
    let mut words = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: a buffer of `len` bytes.
    if len == 0 || unsafe { GetLogicalProcessorInformationEx(relation, words.as_mut_ptr().cast(), &mut len) } == 0 {
        return None;
    }
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).take(len as usize).collect();
    let mut entries = Vec::new();
    let mut at = 0;
    while at + 8 <= bytes.len() {
        let size = word(&bytes, at + 4, 4) as usize;
        if size < 8 || at + size > bytes.len() {
            return None;
        }
        if word(&bytes, at, 4) as i32 == relation {
            entries.push(bytes[at..at + size].to_vec());
        }
        at += size;
    }
    Some(entries)
}

/// The `n` bytes of `bytes` at `at` as a number.
fn word(bytes: &[u8], at: usize, n: usize) -> u64 {
    bytes[at..at + n].iter().rev().fold(0u64, |v, &b| v << 8 | u64::from(b))
}

/// The PC's cores: of each, its efficiency class and its processors. None where it does not say, or has several processor groups.
fn classed_cores() -> Option<Vec<(u8, u64)>> {
    /// A core's entry: relationship and size, flags, efficiency class at 9, the group count at 30, the group's mask at 32, its number at 40.
    const ENTRY: usize = 48;
    let mut found = Vec::new();
    for entry in described(RelationProcessorCore)? {
        if entry.len() < ENTRY || word(&entry, 30, 2) != 1 || word(&entry, 40, 2) != 0 {
            return None;
        }
        found.push((entry[9], word(&entry, 32, 8)));
    }
    Some(found)
}

/// The processors under the largest L3 cache(s), within the fastest core class `fast`. On symmetric multi-CCD CPUs the equally sized domains
/// are joined (the cores are all alike), unless `one_domain` (`LARP_CORES=ccd`): then the lowest-numbered domain that holds all console
/// processors.
pub fn largest_cache_mask(caches: &[(u64, u64)], fast: u64, one_domain: bool) -> u64 {
    let Some(largest) = caches.iter().filter(|(_, mask)| *mask & fast != 0).map(|(size, _)| *size).max() else {
        return 0;
    };
    let mut masks: Vec<u64> = caches.iter().filter(|(size, mask)| *size == largest && *mask & fast != 0).map(|(_, mask)| *mask & fast).collect();
    masks.sort_unstable();
    masks.dedup();
    masks.sort_unstable_by_key(|mask| mask.trailing_zeros());
    if one_domain
        && masks.len() > 1
        && let Some(mask) = masks.iter().copied().find(|mask| mask.count_ones() >= CONSOLE_PROCESSORS as u32)
    {
        return mask;
    }
    masks.into_iter().fold(0, |all, mask| all | mask)
}

/// The PC's better cores, as a mask of their processors (the module's text).
fn better(one_domain: bool) -> Option<u64> {
    /// A cache's entry: its level at 8, its size at 12, its processors' mask at 40 and their group at 48.
    const ENTRY: usize = 56;
    let cores = classed_cores()?;
    let fastest = cores.iter().map(|core| core.0).max()?;
    let fast = cores.iter().filter(|core| core.0 == fastest).fold(0, |all, core| all | core.1);
    let caches: Vec<(u64, u64)> = described(RelationCache)
        .unwrap_or_default()
        .iter()
        .filter(|entry| entry.len() >= ENTRY && entry[8] == 3 && word(entry, 48, 2) == 0)
        .map(|entry| (word(entry, 12, 4), word(entry, 40, 8)))
        .filter(|cache| cache.1 & fast != 0)
        .collect();
    let under = largest_cache_mask(&caches, fast, one_domain);
    Some(if under & fast != 0 { under & fast } else { fast })
}

/// The processors the engine's threads are bound to, or None: nothing is bound.
pub fn bound_to() -> Option<usize> {
    static BOUND: OnceLock<Option<usize>> = OnceLock::new();
    *BOUND.get_or_init(|| {
        let mode = mode();
        if mode == Mode::Free {
            tracing::info!("thread placement: LARP_CORES=free (the default); nothing is bound, Windows places every thread");
            return None;
        }
        let (mut allowed, mut system) = (0usize, 0usize);
        // SAFETY: our own process and two places for the answer.
        if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system) } == 0 {
            tracing::warn!("thread placement: Windows would not say the process's processors; nothing is bound");
            return None;
        }
        let Some(better) = better(mode == Mode::Ccd) else {
            tracing::info!("thread placement: the PC does not describe its cores in one group; nothing is bound");
            return None;
        };
        let wanted = better & allowed as u64;
        if wanted == 0 || wanted == allowed as u64 {
            tracing::info!(processors = format_args!("{allowed:#x}"), "thread placement: the PC's cores are all alike to the process; nothing is bound");
            return None;
        }
        tracing::info!(
            bound = format_args!("{wanted:#x}"),
            free = format_args!("{allowed:#x}"),
            "thread placement: the engine's threads are bound to the PC's better cores as each starts ({mode:?}); every other thread runs on all \
             of the process's processors"
        );
        Some(wanted as usize)
    })
}

/// Threads bound so far, and binds Windows refused.
static BOUND: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn bind_current() {
    let Some(mask) = bound_to() else { return };
    // SAFETY: this thread's pseudo handle and a mask inside the process's.
    if unsafe { SetThreadAffinityMask(GetCurrentThread(), mask) } == 0 {
        if BOUND[1].fetch_add(1, Relaxed) == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "thread placement: Windows refused to bind a thread; it runs anywhere");
        }
        return;
    }
    BOUND[0].fetch_add(1, Relaxed);
}

/// Called first by every thread the engine makes (`system/threads.rs` `begins`): bound where the engine's threads run, and known to
/// `LARP_CORE_THREADS` ([`crate::cores::title`]).
pub fn title_thread() {
    bind_current();
    if crate::cores::on() {
        // SAFETY: no arguments.
        crate::cores::title(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() });
    }
}

/// Called by the engine's first thread just before its entry point (`start.rs`): bound as the others, and it takes a core of its own under
/// `LARP_CORE_THREADS` ([`crate::cores::main_started`]; nothing when unset).
pub fn main_title_thread() {
    bind_current();
    crate::cores::main_started();
}

/// (bound, refused) so far, for a log line.
pub fn counts() -> (u64, u64) {
    (BOUND[0].load(Relaxed), BOUND[1].load(Relaxed))
}

/// The job workers' processors with `LARP_JOB_CORES=all`: the bound ones and the spare slower ones under the same third-level cache.
/// `None` leaves them bound like the engine's other threads: not asked for, nothing bound (a CPU of one class, as every Ryzen), no slower
/// cores, or none of them shares a cache with the bound ones (a job's data would cross between two caches). `slow`: the process's processors
/// of every class below the fastest; `caches`: each L3's processors.
pub fn job_mask(asked: Option<&str>, bound: Option<usize>, slow: u64, caches: &[u64]) -> Option<usize> {
    let all = asked.is_some_and(|v| v.trim().eq_ignore_ascii_case("all"));
    let bound = bound? as u64;
    if !all {
        return None;
    }
    let shared = caches.iter().filter(|&&cache| cache & bound != 0).fold(0, |all, cache| all | cache);
    let spare = slow & shared & !bound;
    (spare != 0).then_some((bound | spare) as usize)
}

/// The process's processors of every class below the fastest, and each L3's processors (group 0), as [`job_mask`] takes them.
fn slow_and_caches() -> (u64, Vec<u64>) {
    /// A cache's entry: its level at 8, its processors' mask at 40, their group at 48.
    const ENTRY: usize = 56;
    let cores = classed_cores().unwrap_or_default();
    let Some(fastest) = cores.iter().map(|core| core.0).max() else { return (0, Vec::new()) };
    let slow = cores.iter().filter(|core| core.0 < fastest).fold(0, |all, core| all | core.1);
    let (mut allowed, mut system) = (0usize, 0usize);
    // SAFETY: our own process and two places for the answer.
    if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system) } == 0 {
        return (0, Vec::new());
    }
    let caches = described(RelationCache)
        .unwrap_or_default()
        .iter()
        .filter(|entry| entry.len() >= ENTRY && entry[8] == 3 && word(entry, 48, 2) == 0)
        .map(|entry| word(entry, 40, 8))
        .collect();
    (slow & allowed as u64, caches)
}

/// `LARP_JOB_CORES=all` (off by default): an engine job worker (`thread`, asking its usual priority: the hook in `system/threads.rs`) may
/// use a hybrid's spare slower cores too. On a hybrid CPU with `LARP_CORES=fast` the engine's threads are bound to its fast cores; in
/// tequila's samples 1.6 to 2.2 of the thirteen job workers were ready with no core while the slower cores were mostly idle. A job takes
/// longer on a slower core, so this stays off until a run shows a gain. Nothing where nothing is bound.
///
/// Ported from larp (`placement.rs` `job_mask`, `widen_job_worker`), there after tequila v0.6.0 7e37dfe (GPL-3.0).
pub fn widen_job_worker(thread: windows_sys::Win32::Foundation::HANDLE) {
    static MASK: OnceLock<Option<usize>> = OnceLock::new();
    let mask = *MASK.get_or_init(|| {
        let asked = std::env::var("LARP_JOB_CORES").ok();
        let mask = if asked.is_some() {
            let (slow, caches) = slow_and_caches();
            job_mask(asked.as_deref(), bound_to(), slow, &caches)
        } else {
            None
        };
        match mask {
            Some(mask) => tracing::info!(processors = format_args!("{mask:#x}"), "thread placement: the engine's job workers may use the spare slower cores too (LARP_JOB_CORES=all)"),
            None if asked.is_some() => tracing::info!(
                "thread placement: LARP_JOB_CORES: nothing to widen (not `all`, nothing bound, or no slower cores under the bound cores' cache)"
            ),
            None => {}
        }
        mask
    });
    let Some(mask) = mask else { return };
    // SAFETY: the engine's thread handle, as it gave it, and a mask inside the process's.
    if unsafe { SetThreadAffinityMask(thread, mask) } == 0 {
        tracing::warn!(error = %std::io::Error::last_os_error(), "thread placement: Windows refused a job worker the spare cores; it stays bound");
    }
}

#[cfg(test)]
mod tests {
    use super::{CONSOLE_PROCESSORS, Mode, largest_cache_mask, parse_mode};
    use std::ffi::OsStr;

    #[test]
    fn cores_mode_reads_each_word_whatever_its_case_and_defaults_to_free() {
        let mode = |v: &str| parse_mode(Some(OsStr::new(v)));
        assert_eq!(parse_mode(None), Mode::Free, "unset");
        assert_eq!(mode("fast"), Mode::Fast);
        assert_eq!(mode(" FAST\r"), Mode::Fast);
        assert_eq!(mode("ccd"), Mode::Ccd);
        assert_eq!(mode("free"), Mode::Free);
        for value in ["", " ", "fre", "title", "1"] {
            assert_eq!(mode(value), Mode::Free, "{value:?}");
        }
    }

    /// A 5950X / 7950X / 9950X: two CCDs of 8 cores (16 processors) under two 32 MiB caches.
    const FIRST: u64 = 0xffff;
    const SECOND: u64 = 0xffff_0000;

    #[test]
    fn symmetric_l3_domains_are_all_alike_by_default() {
        assert_eq!(largest_cache_mask(&[(32, SECOND), (32, FIRST)], FIRST | SECOND, false), FIRST | SECOND);
    }

    #[test]
    fn symmetric_l3_domains_choose_one_console_sized_domain_with_ccd() {
        assert_eq!(largest_cache_mask(&[(32, SECOND), (32, FIRST)], FIRST | SECOND, true), FIRST);
    }

    #[test]
    fn symmetric_l3_domains_smaller_than_console_keep_the_union() {
        let (first, second) = (0x0fff, 0x0fff_0000);
        for one_domain in [false, true] {
            assert_eq!(largest_cache_mask(&[(32, first), (32, second)], first | second, one_domain), first | second);
        }
    }

    #[test]
    fn symmetric_l3_tie_uses_the_exact_console_processor_threshold() {
        let fourteen = (1u64 << CONSOLE_PROCESSORS) - 1;
        assert_eq!(largest_cache_mask(&[(32, fourteen << 16), (32, fourteen)], fourteen | fourteen << 16, true), fourteen);
        let thirteen = (1u64 << (CONSOLE_PROCESSORS - 1)) - 1;
        assert_eq!(largest_cache_mask(&[(32, thirteen << 16), (32, thirteen)], thirteen | thirteen << 16, true), thirteen | thirteen << 16);
    }

    #[test]
    fn unequal_l3_sizes_keep_the_largest_domain() {
        // An X3D part: the stacked-cache CCD, in either mode.
        for one_domain in [false, true] {
            assert_eq!(largest_cache_mask(&[(32, FIRST), (96, SECOND)], FIRST | SECOND, one_domain), SECOND);
        }
    }

    #[test]
    fn selected_l3_mask_is_limited_to_the_fastest_class() {
        // A hybrid: P-cores 0x00ff under the one L3 that also covers the E-cores.
        assert_eq!(largest_cache_mask(&[(96, 0xffff)], 0x00ff, false), 0x00ff);
    }

    #[test]
    fn no_l3_cache_data_returns_an_empty_mask() {
        assert_eq!(largest_cache_mask(&[], u64::MAX, false), 0);
    }

    /// This PC as Windows describes it: whatever it is, a uniform single-cache part (every single-CCD Ryzen) binds nothing.
    #[test]
    fn the_better_cores_are_some_of_this_pc_or_all() {
        if let Some(better) = super::better(false) {
            assert_ne!(better, 0);
        }
    }
}

#[cfg(test)]
mod job_tests {
    use super::job_mask;

    #[test]
    fn job_workers_widen_only_when_asked_bound_and_under_one_cache() {
        // An Intel hybrid: P-cores 0..16 bound, E-cores 16..24 under the same L3.
        let (bound, slow, one_l3) = (Some(0xffff), 0xff_0000, [0xff_ffff]);
        assert_eq!(job_mask(None, bound, slow, &one_l3), None);
        assert_eq!(job_mask(Some("0"), bound, slow, &one_l3), None);
        assert_eq!(job_mask(Some(" All "), bound, slow, &one_l3), Some(0xff_ffff));
        assert_eq!(job_mask(Some("all"), None, slow, &one_l3), None);
        assert_eq!(job_mask(Some("all"), bound, 0, &one_l3), None);
        assert_eq!(job_mask(Some("all"), bound, slow, &[0xffff, 0xff_0000]), None);
        assert_eq!(job_mask(Some("all"), bound, slow, &[]), None);
    }
}
