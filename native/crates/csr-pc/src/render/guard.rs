//! The driver's compiler crashing while it makes a pipeline (`LARP_COMPILER_GUARD`, a port of larp's guard, larp #208).
//!
//! AMD's D3D12 compiler (`amdxc64.dll`) has been seen to read or write next to address nought while it compiled a pipeline, not for the same
//! pipelines in every run (RX 9070 XT, and an indexed write off nought at `0x2000000c` on RDNA2). Without a guard that ends the run. With it, the
//! thread the crash happened on is parked for good where it stands (what the driver held there stays held, so nothing is unwound), the pipeline
//! is told it will not be made, and another thread takes the parked one's place. The handler itself does the least there is: it notes the
//! slot, signals, and sleeps; no allocation, no lock, no file, as the crash may have been under any of them.
//!
//! Only faults at an instruction inside `amdxc64.dll`, on a thread that makes a pipeline, near nought (or that one RDNA2 write) are caught:
//! parking a thread on a wild fault can strand the driver's locks, so every other fault goes on to the next handler. `LARP_COMPILER_GUARD=broad`
//! catches any address inside the compiler, `0`/`off` nothing. Without `amdxc64.dll` (other cards) nothing is installed.
//!
//! A pipeline left out so is a gap in what is drawn (G1), counted as failed; it is still better than a run that ends. After [`MOST`] parked
//! threads, or when nothing is made for [`STUCK`] after a crash while something is being made (the crash left a lock of the driver's held), the
//! run ends, saying why.
//!
//! What it covers, against larp's list of what AMD's compiler crashes on (checked 12-25; nothing of it is left out by default here, gate G1):
//! larp's layer leaves out the breakable-glass alpha pre-pass `cad3ecfdcdcf2a7d` on AMD cards (a compiler crash on RX 9060 XT / 9070 XT; on
//! RDNA2 a precompile that hung in another build) and, on RDNA4 only, the compute programs `a567b9ef845fb680`, `878933b499cfa14d` and
//! `c1eee35dbc50a9ef` (`0xc0000005` at `amdxc64.dll+0x861b9f`, a read at 0x8, Adrenalin 26.11.2). All four are in the RX 6000 pack and are
//! compiled like any other. A read at 0x8 inside the compiler is what the narrow guard catches.
//! - In play (a pipeline a draw or dispatch asks for, or one made ahead of its draw: `pipelines.rs`, `make_one`): covered. The pipeline is left
//!   out (counted failed, a G1 gap the run survives) and the run goes on.
//! - Compiling before play (`prepare.rs`, `Pipelines::keep` on the prepare step's own threads): NOT covered. Those threads never begin a
//!   [`Compiling`], so the handler passes such a crash on and the prepare step ends; the start script then does not start the game. Its threads
//!   are scoped (`prepare::each` joins them all), so a parked one would hang it: covering it needs those threads made unscoped first. Until then a
//!   card where this crash comes back at every compile (RDNA4, by larp's reports) is told by the prepare step's log and exit code.
//! - A compiler that hangs instead of crashing is never caught (only crashes are); [`STUCK`] only counts after a crash.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, HANDLE, NTSTATUS};
use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, EXCEPTION_RECORD};

/// Whoever made a pipeline on a thread that was parked: what is to be done of it.
pub(super) trait Lost: Send + Sync {
    /// The thread is gone with the pipeline it was making: tell those who wait, count it, and start another thread.
    fn lost(&self, why: String);
}

/// What the guard is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Off,
    /// Near-nought reads and writes and the RDNA2 write.
    Narrow,
    /// Any access violation inside the compiler.
    Broad,
}

/// `LARP_COMPILER_GUARD` as written (trimmed, any case): `0`/`off`/`false`/`no` off, `broad` broad, anything else (or nothing) on.
pub(super) fn asked(value: Option<&str>) -> Asked {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => Asked::Off,
        Some("broad") => Asked::Broad,
        _ => Asked::Narrow,
    }
}

/// Threads that can be told apart, over the run.
const SLOTS: usize = 128;
/// So many parked threads, and the run ends: each holds what the driver allocated for its compile (hundreds of MB).
const MOST: u64 = 4;
/// So long without a pipeline made, since a crash, while some are being made, and the driver is taken to be stuck.
const STUCK: Duration = Duration::from_secs(120);

const READ: usize = 0;
const WRITE: usize = 1;
/// The end of the pages near nought.
const LOW: usize = 0x1_0000;
/// Where RDNA2's compiler writes off a null pointer with an index.
const RDNA2_WRITE: usize = 0x2000_000c;

static COMPILER: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static BROAD: AtomicBool = AtomicBool::new(false);
static EVENT: AtomicUsize = AtomicUsize::new(0);
static CRASHED: [AtomicBool; SLOTS] = [const { AtomicBool::new(false) }; SLOTS];
static WHERE: [[AtomicU64; 3]; SLOTS] = [const { [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)] }; SLOTS];
static NEXT: AtomicUsize = AtomicUsize::new(0);
static CAUGHT: AtomicU64 = AtomicU64::new(0);
/// What each slot's thread is making. Never locked by the handler.
static JOBS: Mutex<Vec<Option<Arc<dyn Lost>>>> = Mutex::new(Vec::new());
/// Threads parked for good: nobody may wait for them to end ([`parked`]).
static PARKED: Mutex<Vec<std::thread::ThreadId>> = Mutex::new(Vec::new());
/// The thread of each slot.
static THREADS: Mutex<Vec<Option<std::thread::ThreadId>>> = Mutex::new(Vec::new());
/// How many pipelines were made or refused, and how many are being made: for [`STUCK`].
static PROGRESS: OnceLock<Box<dyn Fn() -> (u64, u64) + Send + Sync>> = OnceLock::new();

thread_local! {
    static SLOT: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
    static COMPILING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn jobs() -> std::sync::MutexGuard<'static, Vec<Option<Arc<dyn Lost>>>> {
    JOBS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the guard is there (installed once, by [`install`]).
fn armed() -> bool {
    EVENT.load(Ordering::Acquire) != 0
}

/// Installs the guard if the compiler is AMD's and it is not switched off. `progress`: pipelines made or refused so far, and being made now.
pub(super) fn install(progress: Box<dyn Fn() -> (u64, u64) + Send + Sync>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let how = asked(std::env::var("LARP_COMPILER_GUARD").ok().as_deref());
        if how == Asked::Off {
            tracing::info!("PC renderer: the driver's compiler crashing is not caught (LARP_COMPILER_GUARD=0)");
            return;
        }
        let Some((base, end)) = compiler() else {
            tracing::info!("PC renderer: no guard for the driver's compiler: amdxc64.dll is not loaded (not AMD's driver)");
            return;
        };
        let _ = PROGRESS.set(progress);
        BROAD.store(how == Asked::Broad, Ordering::Relaxed);
        COMPILER[0].store(base, Ordering::Relaxed);
        COMPILER[1].store(end, Ordering::Release);
        // SAFETY: an unnamed event that resets itself, without attributes.
        let event = unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if event.is_null() {
            tracing::warn!("PC renderer: no event for the driver's compiler crashes: they are not caught");
            return;
        }
        let at = event as usize;
        if let Err(why) = std::thread::Builder::new().name("pc-compiler-guard".into()).spawn(move || watch(at)) {
            tracing::warn!("PC renderer: no thread for the driver's compiler crashes ({why}): they are not caught");
            return;
        }
        EVENT.store(event as usize, Ordering::Release);
        // SAFETY: a handler that lives as long as the process, called first.
        unsafe { windows_sys::Win32::System::Diagnostics::Debug::AddVectoredExceptionHandler(1, Some(crashed)) };
        tracing::info!(
            broad = how == Asked::Broad,
            "PC renderer: the driver's compiler crashing on a pipeline thread is caught (LARP_COMPILER_GUARD=0: not)"
        );
    });
}

/// Where `amdxc64.dll` lies, if it is loaded.
fn compiler() -> Option<(u64, u64)> {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::ProcessStatus::{K32GetModuleInformation, MODULEINFO};
    use windows::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: a module that stays loaded with the device; the query fills `info` only.
    unsafe {
        let module = GetModuleHandleW(windows::core::w!("amdxc64.dll")).ok()?;
        let mut info = MODULEINFO::default();
        K32GetModuleInformation(GetCurrentProcess(), module, &mut info, size_of::<MODULEINFO>() as u32).ok().ok()?;
        Some((info.lpBaseOfDll as u64, info.lpBaseOfDll as u64 + u64::from(info.SizeOfImage)))
    }
}

/// A pipeline being made on this thread, for as long as it lives.
pub(super) struct Compiling {
    slot: usize,
}

impl Compiling {
    /// `job` is told if the thread is parked while this lives. Nothing is noted where the guard is not installed.
    pub(super) fn begin(job: impl FnOnce() -> Arc<dyn Lost>) -> Compiling {
        if !armed() {
            return Compiling { slot: usize::MAX };
        }
        let slot = SLOT.with(|s| {
            if s.get() == usize::MAX {
                s.set(NEXT.fetch_add(1, Ordering::Relaxed));
            }
            s.get()
        });
        if slot < SLOTS {
            let mut jobs = jobs();
            if jobs.len() < SLOTS {
                jobs.resize(SLOTS, None);
            }
            jobs[slot] = Some(job());
            drop(jobs);
            let mut threads = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
            if threads.len() < SLOTS {
                threads.resize(SLOTS, None);
            }
            threads[slot] = Some(std::thread::current().id());
            COMPILING.set(true);
        }
        Compiling { slot }
    }
}

impl Drop for Compiling {
    fn drop(&mut self) {
        if COMPILING.replace(false)
            && let Some(job) = jobs().get_mut(self.slot)
        {
            *job = None;
        }
    }
}

/// Whether the handler parks the thread for `record`: an access violation at an instruction (`rip`) of the compiler (`[from, to)`), on a thread
/// with a slot, near nought or the RDNA2 write; with `broad`, at any address.
fn caught(record: &EXCEPTION_RECORD, rip: u64, compiler: (u64, u64), slot: usize, broad: bool) -> bool {
    if record.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS
        || record.NumberParameters < 2
        || !(compiler.0..compiler.1).contains(&rip)
        || slot >= SLOTS
    {
        return false;
    }
    let (access, at) = (record.ExceptionInformation[0], record.ExceptionInformation[1]);
    broad || (at < LOW && matches!(access, READ | WRITE)) || (access == WRITE && at == RDNA2_WRITE)
}

unsafe extern "system" fn crashed(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows passes a live record and context.
    unsafe {
        if !COMPILING.try_with(std::cell::Cell::get).unwrap_or(false) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let record = &*(*info).ExceptionRecord;
        let rip = (*(*info).ContextRecord).Rip;
        let end = COMPILER[1].load(Ordering::Acquire);
        let slot = SLOT.try_with(std::cell::Cell::get).unwrap_or(usize::MAX);
        if !caught(record, rip, (COMPILER[0].load(Ordering::Relaxed), end), slot, BROAD.load(Ordering::Relaxed)) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let _ = COMPILING.try_with(|c| c.set(false));
        for (n, v) in [record.ExceptionInformation[0] as u64, record.ExceptionInformation[1] as u64, rip].into_iter().enumerate() {
            WHERE[slot][n].store(v, Ordering::Relaxed);
        }
        CRASHED[slot].store(true, Ordering::Release);
        windows_sys::Win32::System::Threading::SetEvent(EVENT.load(Ordering::Acquire) as HANDLE);
        loop {
            windows_sys::Win32::System::Threading::Sleep(u32::MAX - 1);
        }
    }
}

/// The thread that deals with what a crash left.
fn watch(event: usize) {
    use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
    let progress = || PROGRESS.get().map_or((0, 0), |p| p());
    let mut since: Option<(Instant, u64)> = None;
    loop {
        // SAFETY: an event that lives as long as the process.
        unsafe { WaitForSingleObject(event as HANDLE, if since.is_some() { 5_000 } else { INFINITE }) };
        for slot in 0..SLOTS {
            if CRASHED[slot].swap(false, Ordering::AcqRel) {
                lost(slot);
                since = Some((Instant::now(), progress().0));
            }
        }
        if let Some((at, then)) = since {
            let (done, making) = progress();
            if done != then {
                since = None;
            } else if making == 0 {
                since = Some((Instant::now(), then));
            } else if at.elapsed() >= STUCK {
                crate::system::lost(&format!(
                    "no pipeline was made in {} s since the driver's compiler crashed, with {making} being made: the driver is stuck where the \
                     crash left it (LARP_COMPILER_GUARD)",
                    STUCK.as_secs()
                ));
            }
        }
    }
}

fn lost(slot: usize) {
    let Some(job) = jobs().get_mut(slot).and_then(Option::take) else { return };
    if let Some(thread) = THREADS.lock().unwrap_or_else(PoisonError::into_inner).get(slot).copied().flatten() {
        PARKED.lock().unwrap_or_else(PoisonError::into_inner).push(thread);
    }
    let caught = CAUGHT.fetch_add(1, Ordering::AcqRel) + 1;
    let [access, at, rip] = WHERE[slot].each_ref().map(|v| v.load(Ordering::Relaxed));
    let how = match access as usize {
        READ => "a read",
        WRITE => "a write",
        _ => "an access",
    };
    let why = format!("the driver's compiler crashed making it ({how} of {at:#x} at {rip:#x})");
    tracing::error!("PC renderer: {why}: it is left out, and another thread makes pipelines in the parked one's place (LARP_COMPILER_GUARD=0: not caught)");
    if caught > MOST {
        crate::system::lost(&format!("the driver's compiler crashed {caught} times in this run (LARP_COMPILER_GUARD)"));
    }
    job.lost(why);
}

/// Whether `thread` was parked by the guard: it never ends, so nobody is to wait for it.
pub(super) fn parked(thread: std::thread::ThreadId) -> bool {
    PARKED.lock().unwrap_or_else(PoisonError::into_inner).contains(&thread)
}

/// Pipelines left out because the compiler crashed, in this run.
pub(super) fn count() -> u64 {
    CAUGHT.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(code: i32, access: usize, at: usize) -> EXCEPTION_RECORD {
        // SAFETY: a plain structure, all noughts.
        let mut r: EXCEPTION_RECORD = unsafe { std::mem::zeroed() };
        r.ExceptionCode = code;
        r.NumberParameters = 2;
        r.ExceptionInformation[0] = access;
        r.ExceptionInformation[1] = at;
        r
    }

    #[test]
    fn the_switch_reads_off_broad_and_on() {
        assert_eq!(asked(None), Asked::Narrow);
        assert_eq!(asked(Some("1")), Asked::Narrow);
        assert_eq!(asked(Some(" OFF ")), Asked::Off);
        assert_eq!(asked(Some("0")), Asked::Off);
        assert_eq!(asked(Some("Broad")), Asked::Broad);
    }

    #[test]
    fn only_near_nought_faults_of_the_compiler_on_a_pipeline_thread_are_caught() {
        let av = EXCEPTION_ACCESS_VIOLATION as NTSTATUS;
        let dll = (0x7ff0_0000, 0x7ff1_0000);
        let inside = 0x7ff0_1234;
        assert!(caught(&record(av, READ, 0x18), inside, dll, 0, false));
        assert!(caught(&record(av, WRITE, 0xfff0), inside, dll, 3, false));
        assert!(caught(&record(av, WRITE, RDNA2_WRITE), inside, dll, 3, false));
        // A read at that address, a wild address, an execution: not unless broad.
        assert!(!caught(&record(av, READ, RDNA2_WRITE), inside, dll, 3, false));
        assert!(!caught(&record(av, READ, 0x1234_5678), inside, dll, 3, false));
        assert!(caught(&record(av, READ, 0x1234_5678), inside, dll, 3, true));
        assert!(!caught(&record(av, 8, 0x10), inside, dll, 3, false));
        // Outside the compiler, without a slot, or another exception: never.
        assert!(!caught(&record(av, READ, 0x18), 0x1000, dll, 0, true));
        assert!(!caught(&record(av, READ, 0x18), inside, dll, SLOTS, true));
        assert!(!caught(&record(0x8000_0003_u32 as i32, READ, 0x18), inside, dll, 0, true));
    }

    #[test]
    fn a_thread_out_of_a_pipeline_notes_nothing() {
        // (Not installed in tests: nothing is kept for the handler.)
        let c = Compiling::begin(|| unreachable!());
        assert_eq!(c.slot, usize::MAX);
        assert!(!COMPILING.with(std::cell::Cell::get));
    }
}
