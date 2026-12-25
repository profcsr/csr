//! Taking the NVIDIA driver's shader cache files out of the game's working set (`LARP_DRIVER_CACHE_TRIM`). System memory only: nothing the card
//! reads or draws changes.
//!
//! NVIDIA's driver maps its shader cache files (`%LOCALAPPDATA%\NVIDIA\DXCache`, the `.nvph` files and their tables of contents) into the
//! process that makes pipelines, and the pages it touched stay in that process's working set: several GB after a session's pipelines. On a PC
//! with 16 GB they push the title's own memory out. Those pages are clean views of files: dropped from the working set they go to the standby
//! list, which Windows reuses first when memory runs short, and a later read takes them back with a soft fault (or from the file).
//!
//! A thread of ours at idle priority walks the address space (`VirtualQuery`), keeps the committed mapped views whose file
//! (`GetMappedFileNameW`) lies in the driver's cache folders, and drops their resident pages from the working set with `VirtualUnlock` over the
//! range: on pages that are not locked (these never are) that removes them from the working set, and the call fails with `ERROR_NOT_LOCKED`.
//! Nothing is read or written: a view the driver unmaps meanwhile makes the call fail, or trims whatever took its place, which then faults back.
//!
//! The walk runs every [`PERIOD_MS`], and [`QUIET_MS`] after a burst of new pipelines (the driver writes its cache as it compiles), at least
//! [`GAP_MS`] after the last; views are trimmed in [`PIECE`] pieces with [`PIECE_SLEEP_MS`] between them.
//!
//! `auto` (the default) is on for an NVIDIA card on Windows (not under Wine) with 24 GiB of memory or less; `1` on anywhere, `0` off. So on an
//! AMD card nothing of it runs unless asked.
//!
//! From larp 83e1bdb02a, itself from clancy (ka1qux/clancy-larp, GPL-3.0-or-later) `drivercache.rs` as of 36fe69f109 (also forge 55d69928b3 and
//! Vertex 3.2.4), the trim only.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// The walk's period, in milliseconds.
const PERIOD_MS: u64 = 60_000;
/// How long no new pipeline has been made before a burst's walk.
const QUIET_MS: u64 = 150;
/// The least time between two walks.
const GAP_MS: u64 = 5_000;
/// The most bytes trimmed in one call.
const PIECE: usize = 64 << 20;
/// The pause between two pieces.
const PIECE_SLEEP_MS: u64 = 2;
/// The page size of file views.
const PAGE: usize = 4096;
/// The most memory, in whole GiB (rounded down, [`physical_bytes`]), with which `auto` is on.
const SMALL_PC_GIB: u64 = 24;

/// Milliseconds since the first ask, on one clock.
fn now_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// The PC's memory in bytes.
fn physical_bytes() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: a plain query into our own structure, its size said.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.ullTotalPhys)
}

/// Why the trim is on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    AskedOn,
    AskedOff,
    /// `auto`, and an NVIDIA card on Windows with [`SMALL_PC_GIB`] or less.
    SmallNvidiaPc,
    NotNvidia,
    Wine,
    LargePc,
    /// The PC's memory could not be asked.
    Unknown,
}

impl Why {
    fn text(self) -> &'static str {
        match self {
            Why::AskedOn => "asked (LARP_DRIVER_CACHE_TRIM=1)",
            Why::AskedOff => "asked off (LARP_DRIVER_CACHE_TRIM=0)",
            Why::SmallNvidiaPc => "an NVIDIA card on Windows with 24 GiB of memory or less",
            Why::NotNvidia => "not an NVIDIA card",
            Why::Wine => "under Wine",
            Why::LargePc => "more than 24 GiB of memory",
            Why::Unknown => "the physical memory could not be read",
        }
    }
}

/// Whether to trim, for `LARP_DRIVER_CACHE_TRIM`'s value (`asked`), the
/// card, Wine and the PC's memory in whole GiB: `1` (also `on`, `true`,
/// `yes`) on, `0` (also `off`, `false`, `no`) off; unset, empty, `auto` or
/// anything else by the PC.
fn decide(asked: Option<&str>, nvidia: bool, wine: bool, ram_gib: Option<u64>) -> (bool, Why) {
    let asked = asked.map(|v| v.trim().to_ascii_lowercase());
    match asked.as_deref() {
        Some("1" | "on" | "true" | "yes") => (true, Why::AskedOn),
        Some("0" | "off" | "false" | "no") => (false, Why::AskedOff),
        _ if !nvidia => (false, Why::NotNvidia),
        _ if wine => (false, Why::Wine),
        _ => match ram_gib {
            Some(gib) if gib <= SMALL_PC_GIB => (true, Why::SmallNvidiaPc),
            Some(_) => (false, Why::LargePc),
            None => (false, Why::Unknown),
        },
    }
}

/// Whether a mapped file's name (an NT path, `\Device\HarddiskVolume3\...`,
/// as `GetMappedFileNameW` gives it) lies in one of the driver's shader
/// cache folders: `...\NVIDIA\DXCache\` (per user) or the older
/// `...\NVIDIA Corporation\NV_Cache\`. Any case, either slash.
fn is_driver_cache(path: &[u16]) -> bool {
    const FOLDERS: [&str; 2] = ["\\nvidia\\dxcache\\", "\\nvidia corporation\\nv_cache\\"];
    let path: String = char::decode_utf16(path.iter().copied())
        .map(|c| match c {
            Ok('/') => '\\',
            Ok(c) => c.to_ascii_lowercase(),
            Err(_) => '\u{fffd}',
        })
        .collect();
    FOLDERS.iter().any(|folder| path.contains(folder))
}

/// When the next walk is due, given the time now, the last walk's (or the
/// thread's start) and the last new pipeline's if one was made since (ms
/// of one clock): `None` if due now, else how long to wait.
fn wait_ms(now: u64, last_pass: u64, made_since: Option<u64>) -> Option<u64> {
    let mut due = last_pass + PERIOD_MS;
    if let Some(made) = made_since {
        due = due.min((made + QUIET_MS).max(last_pass + GAP_MS));
    }
    (now < due).then(|| due - now)
}

/// Whether the trim runs (its thread started).
static ON: AtomicBool = AtomicBool::new(false);
/// When the last new pipeline was made ([`now_ms`], 0: none).
static LAST_MADE: AtomicU64 = AtomicU64::new(0);
/// Whether the thread was woken for a pipeline and not yet re-armed.
static NOTIFIED: AtomicBool = AtomicBool::new(false);
static THREAD: OnceLock<std::thread::Thread> = OnceLock::new();

/// Decides once, as the card is chosen, and starts the thread if on.
pub(super) fn start(nvidia: bool) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let asked = std::env::var("LARP_DRIVER_CACHE_TRIM").ok();
        let wine = crate::panels::f1::base::rig::on_wine();
        let ram_gib = physical_bytes().map(|b| b >> 30);
        let (on, why) = decide(asked.as_deref(), nvidia, wine, ram_gib);
        tracing::info!(
            on,
            why = why.text(),
            "memory: driver shader cache trim (LARP_DRIVER_CACHE_TRIM; on: the driver's mapped cache files are \
             dropped from our working set every minute and after pipeline bursts)"
        );
        if !on {
            return;
        }
        let spawned = std::thread::Builder::new().name("driver cache trim".into()).spawn(run);
        match spawned {
            Ok(handle) => {
                let _ = THREAD.set(handle.thread().clone());
                ON.store(true, Relaxed);
            }
            Err(e) => tracing::warn!(error = %e, "memory: the driver cache trim's thread did not start"),
        }
    });
}

/// A pipeline was made (`super::pipelines`).
/// Wakes the thread once per burst.
pub(super) fn pipeline_made() {
    if !ON.load(Relaxed) {
        return;
    }
    LAST_MADE.store(now_ms().max(1), Relaxed);
    if !NOTIFIED.swap(true, Relaxed)
        && let Some(thread) = THREAD.get()
    {
        thread.unpark();
    }
}

fn run() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_IDLE,
    };
    // SAFETY: the pseudo handle of this thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE) };
    let mut last_pass = now_ms();
    let mut total = 0u64;
    let mut pages = Vec::new();
    loop {
        let made = LAST_MADE.load(Relaxed);
        let made_since = (made > last_pass).then_some(made);
        if made_since.is_none() {
            // Re-armed only with no burst waiting: during one, the timeout
            // below looks again, so a burst wakes the thread once.
            NOTIFIED.store(false, Relaxed);
        }
        let now = now_ms();
        if let Some(wait) = wait_ms(now, last_pass, made_since) {
            std::thread::park_timeout(std::time::Duration::from_millis(wait));
            continue;
        }
        let began = std::time::Instant::now();
        let views = views();
        let mapped: usize = views.iter().map(|v| v.1).sum();
        let trimmed = trim(&views, &mut pages);
        total += trimmed;
        last_pass = now_ms();
        tracing::debug!(
            views = views.len(),
            mapped_mb = mapped >> 20,
            trimmed_mb = trimmed >> 20,
            total_trimmed_mb = total >> 20,
            ms = began.elapsed().as_millis() as u64,
            burst = made_since.is_some(),
            "memory: driver shader cache trimmed from the working set"
        );
    }
}

/// The committed, accessible regions of mapped views of the driver's
/// cache files: (base, size).
fn views() -> Vec<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut found = Vec::new();
    let mut name = vec![0u16; 1024];
    // The last allocation's base and whether its file is the driver's: a
    // view is one allocation, of one or more regions.
    let mut last: Option<(usize, bool)> = None;
    let mut at = 0usize;
    loop {
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query of our own address space into a local of the size given.
        let got = unsafe {
            VirtualQuery(
                at as *const _,
                &mut info,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0 || info.RegionSize == 0 {
            break;
        }
        let base = info.BaseAddress as usize;
        if info.Type == MEM_MAPPED
            && info.State == MEM_COMMIT
            && info.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
        {
            let allocation = info.AllocationBase as usize;
            let ours = match last {
                Some((b, ours)) if b == allocation => ours,
                _ => {
                    // SAFETY: the buffer holds `name.len()` characters.
                    let n = unsafe {
                        K32GetMappedFileNameW(
                            GetCurrentProcess(),
                            allocation as *const _,
                            name.as_mut_ptr(),
                            name.len() as u32,
                        )
                    } as usize;
                    let ours = n > 0 && is_driver_cache(&name[..n.min(name.len())]);
                    last = Some((allocation, ours));
                    ours
                }
            };
            if ours {
                found.push((base, info.RegionSize));
            }
        }
        match base.checked_add(info.RegionSize) {
            Some(next) if next > at => at = next,
            _ => break,
        }
    }
    found
}

/// Drops `views`' resident pages from the working set, [`PIECE`] at a
/// time; the bytes that left it.
fn trim(
    views: &[(usize, usize)],
    pages: &mut Vec<windows_sys::Win32::System::ProcessStatus::PSAPI_WORKING_SET_EX_INFORMATION>,
) -> u64 {
    use windows_sys::Win32::System::Memory::VirtualUnlock;
    let mut trimmed = 0u64;
    for &(base, size) in views {
        let mut at = base;
        let end = base + size;
        while at < end {
            let len = (end - at).min(PIECE);
            let before = resident(at, len, pages);
            if before > 0 {
                // SAFETY: a range of committed pages of our address space;
                // on pages that are not locked the call only removes them
                // from the working set (and fails with ERROR_NOT_LOCKED).
                unsafe { VirtualUnlock(at as *const _, len) };
                let after = resident(at, len, pages);
                trimmed += (before.saturating_sub(after) * PAGE) as u64;
                std::thread::sleep(std::time::Duration::from_millis(PIECE_SLEEP_MS));
            }
            at += len;
        }
    }
    trimmed
}

/// How many of the pages of `[at, at + len)` are in the working set (0 if
/// it cannot be asked).
fn resident(
    at: usize,
    len: usize,
    pages: &mut Vec<windows_sys::Win32::System::ProcessStatus::PSAPI_WORKING_SET_EX_INFORMATION>,
) -> usize {
    use windows_sys::Win32::System::ProcessStatus::{
        K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let n = len.div_ceil(PAGE);
    pages.clear();
    pages.extend((0..n).map(|k| PSAPI_WORKING_SET_EX_INFORMATION {
        VirtualAddress: (at + k * PAGE) as *mut _,
        ..Default::default()
    }));
    let bytes = (n * size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32;
    // SAFETY: `pages` holds `n` entries, `bytes` long, each naming an address to ask.
    if unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), pages.as_mut_ptr().cast(), bytes) } == 0 {
        return 0;
    }
    // SAFETY: `Flags` is the whole of the union; bit 0 is `Valid`.
    pages
        .iter()
        .filter(|p| unsafe { p.VirtualAttributes.Flags } & 1 != 0)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn decide_by_switch_card_wine_and_memory() {
        // Asked: as asked, whatever the PC.
        for on in ["1", "on", " TRUE ", "yes"] {
            assert_eq!(
                decide(Some(on), false, true, Some(64)),
                (true, Why::AskedOn)
            );
        }
        for off in ["0", "off", "False", "no"] {
            assert_eq!(
                decide(Some(off), true, false, Some(15)),
                (false, Why::AskedOff)
            );
        }
        // Auto (unset, empty, `auto`, anything else).
        for auto in [None, Some(""), Some("auto"), Some("maybe")] {
            assert_eq!(
                decide(auto, true, false, Some(15)),
                (true, Why::SmallNvidiaPc)
            );
            assert_eq!(
                decide(auto, true, false, Some(24)),
                (true, Why::SmallNvidiaPc)
            );
            assert_eq!(decide(auto, true, false, Some(31)), (false, Why::LargePc));
            assert_eq!(decide(auto, true, false, None), (false, Why::Unknown));
            assert_eq!(
                decide(auto, false, false, Some(15)),
                (false, Why::NotNvidia)
            );
            assert_eq!(decide(auto, true, true, Some(15)), (false, Why::Wine));
        }
    }

    #[test]
    fn driver_cache_paths() {
        for yes in [
            r"\Device\HarddiskVolume3\Users\me\AppData\Local\NVIDIA\DXCache\8a1b_0.nvph",
            r"\Device\HarddiskVolume3\Users\me\AppData\Local\NVIDIA\DXCache\8a1b_0.toc",
            r"\device\harddiskvolume1\users\a b\appdata\local\nvidia\dxcache\x.bin",
            r"C:/Users/me/AppData/Local/NVIDIA/DXCache/x.nvph",
            r"\Device\HarddiskVolume2\ProgramData\NVIDIA Corporation\NV_Cache\x.bin",
        ] {
            assert!(is_driver_cache(&wide(yes)), "{yes}");
        }
        for no in [
            "",
            r"\Device\HarddiskVolume3\Users\me\AppData\Local\NVIDIA\DXCache",
            r"\Device\HarddiskVolume3\Users\me\AppData\Local\NVIDIA\GLCache\x.bin",
            r"\Device\HarddiskVolume3\Users\me\AppData\Local\AMD\DxCache\x.bin",
            r"\Device\HarddiskVolume3\Windows\System32\nvidia\nvgpucomp64.dll",
            r"\Device\HarddiskVolume3\Games\NVIDIADXCache\x.nvph",
        ] {
            assert!(!is_driver_cache(&wide(no)), "{no}");
        }
        // A name that is not valid UTF-16 is not matched by its bad unit.
        let mut odd = wide(r"\Device\X\NVIDIA\DXCache\");
        odd.insert(3, 0xd800);
        assert!(is_driver_cache(&odd));
    }

    #[test]
    fn walks_every_minute_and_after_quiet_bursts() {
        // Nothing made: once a minute.
        assert_eq!(wait_ms(1_000, 0, None), Some(PERIOD_MS - 1_000));
        assert_eq!(wait_ms(PERIOD_MS, 0, None), None);
        // A burst: 150 ms after its last pipeline...
        assert_eq!(wait_ms(20_000, 0, Some(20_000)), Some(QUIET_MS));
        assert_eq!(wait_ms(20_150, 0, Some(20_000)), None);
        // ...but not within 5 s of the last walk.
        assert_eq!(wait_ms(10_100, 10_000, Some(10_050)), Some(GAP_MS - 100));
        assert_eq!(wait_ms(15_000, 10_000, Some(10_050)), None);
        // A burst that never goes quiet still has its minute.
        assert_eq!(wait_ms(PERIOD_MS - 10, 0, Some(PERIOD_MS - 20)), Some(10));
    }

    /// A real view: a file mapped from a folder named like the driver's is
    /// found and trimmed, and nothing else is.
    #[test]
    fn finds_and_trims_a_mapped_cache_file() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            PAGE_READONLY, UnmapViewOfFile,
        };
        let dir = std::env::temp_dir()
            .join(format!("csr-drivercache-{}", std::process::id()))
            .join("NVIDIA")
            .join("DXCache");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.nvph");
        let len = 3 * PIECE / 2;
        std::fs::write(&path, vec![7u8; len]).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        // SAFETY: plain calls on a file we own; the view is read and unmapped here.
        unsafe {
            let mapping = CreateFileMappingW(
                file.as_raw_handle() as _,
                std::ptr::null(),
                PAGE_READONLY,
                0,
                0,
                std::ptr::null(),
            );
            assert!(!mapping.is_null());
            let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
            assert!(!view.Value.is_null());
            let at = view.Value as usize;
            let mut sum = 0u64;
            for k in (0..len).step_by(PAGE) {
                sum += u64::from(std::ptr::read_volatile((at + k) as *const u8));
            }
            assert_eq!(sum, 7 * (len / PAGE) as u64);
            let found = views();
            let mine: Vec<_> = found
                .iter()
                .filter(|v| v.0 >= at && v.0 < at + len)
                .collect();
            assert!(!mine.is_empty(), "{found:x?}");
            let mine: Vec<_> = mine.into_iter().copied().collect();
            let mut pages = Vec::new();
            assert!(resident(at, len, &mut pages) > 0);
            let trimmed = trim(&mine, &mut pages);
            assert!(trimmed > 0);
            assert_eq!(resident(at, len, &mut pages), 0);
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.Value });
            windows_sys::Win32::Foundation::CloseHandle(mapping);
        }
        drop(file);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
    }
}
